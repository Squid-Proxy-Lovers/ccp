# SPDX-License-Identifier: AGPL-3.0-or-later
"""Single-operator CLI classifiers. The trusted executable is selected at the terminal."""

import getpass
import json
import os
import re
import select
import signal
import stat
import subprocess
import sys
import time
import warnings
from contextlib import ExitStack, contextmanager, suppress
from pathlib import Path
from tempfile import TemporaryDirectory

_LOGIN_SECONDS = 600
_PLAN_SECONDS = 18
_OUTPUT_LIMIT = 65536
_CODEX_AUTH = ('cli_auth_credentials_store="file"', 'forced_login_method="chatgpt"')
_CODEX_POLICY = (
    'approval_policy="never"',
    'web_search="disabled"',
    'history.persistence="none"',
    "analytics.enabled=false",
    "project_doc_max_bytes=0",
    "include_environment_context=false",
    "include_collaboration_mode_instructions=false",
    "include_permissions_instructions=false",
    "skills.include_instructions=false",
    "skills.bundled.enabled=false",
    "mcp_servers={}",
    'mcp_oauth_credentials_store="disabled"',
    "features.shell_tool=false",
    "features.shell_snapshot=false",
    "features.hooks=false",
    "features.apps=false",
    "features.plugins=false",
    "features.remote_plugin=false",
    "features.skill_mcp_dependency_install=false",
    "features.multi_agent=false",
    "features.memories=false",
    "features.goals=false",
    "features.view_image=false",
    "features.image_generation=false",
    "features.code_mode.enabled=false",
    "tools.update_plan.enabled=false",
    "features.unified_exec=false",
    "features.computer_use=false",
)


def _object(data):
    import connector

    result = json.loads(data, object_pairs_hook=connector.unique_object)
    if not isinstance(result, dict):
        raise ValueError
    return result


def _claude_answer(data):
    result = _object(data)
    if (
        result.get("type") != "result"
        or result.get("subtype") != "success"
        or result.get("is_error") is not False
        or result.get("permission_denials")
    ):
        raise ValueError
    return result["structured_output"]


def _codex_answer(data):
    # Fail closed on incomplete turns, retries, tool activity or multiple answers.
    thread, start, *items, end = map(_object, data.splitlines())
    if (
        thread["type"] != "thread.started"
        or start["type"] != "turn.started"
        or end["type"] != "turn.completed"
    ):
        raise ValueError
    answer = None
    for event in items:
        if event["type"] != "item.completed" or answer is not None:
            raise ValueError
        item = event["item"]
        if item["type"] == "reasoning":
            continue
        if (
            item["type"] != "agent_message"
            or item.get("phase") not in (None, "final_answer")
            or not isinstance(item["text"], str)
        ):
            raise ValueError
        answer = _object(item["text"])
    return answer


def _read_output(child, deadline):
    output = bytearray()
    while len(output) <= _OUTPUT_LIMIT:
        remaining = deadline - time.monotonic()
        if remaining <= 0 or not select.select([child.stdout], [], [], remaining)[0]:
            raise TimeoutError
        chunk = os.read(child.stdout.fileno(), _OUTPUT_LIMIT + 1 - len(output))
        if not chunk:
            return output
        output.extend(chunk)
    raise ValueError


def _claude_flags(model):
    import connector

    return [
        "-p",
        "--bare",
        "--tools",
        "",
        "--disallowedTools",
        "mcp__*",
        "--strict-mcp-config",
        "--setting-sources",
        "user",
        "--permission-mode",
        "dontAsk",
        "--max-turns",
        "2",
        "--no-session-persistence",
        "--model",
        model,
        "--effort",
        connector.EFFORT,
        "--system-prompt",
        connector.INSTRUCTIONS,
        "--output-format",
        "json",
        "--json-schema",
        json.dumps(connector.SCHEMA),
    ]


def _codex_flags(home, model):
    import connector

    instructions = home / "instructions.txt"
    instructions.write_text(connector.INSTRUCTIONS, encoding="utf-8")
    schema = home / "schema.json"
    schema.write_text(json.dumps(connector.SCHEMA), encoding="ascii")
    settings = (
        *_CODEX_POLICY,
        "model_instructions_file=" + json.dumps(str(instructions)),
        "model_reasoning_effort=" + json.dumps(connector.EFFORT),
    )
    return [
        "exec",
        "--sandbox",
        "read-only",
        "--ephemeral",
        "--ignore-user-config",
        "--ignore-rules",
        "--skip-git-repo-check",
        "--model",
        model,
        "--json",
        "--output-schema",
        str(schema),
        *(arg for setting in settings for arg in ("-c", setting)),
        "-",
    ]


class _Session:
    def __init__(self, provider, home, executable):
        self.provider = provider
        self.home = home
        self.work = home / "work"
        self.work.mkdir(mode=0o700)
        self.env = {"HOME": str(home), "PATH": "/usr/bin:/bin", "TMPDIR": str(home)}
        self.command = [str(executable)]

    def login(self):
        if self.provider == "claude_code":
            with warnings.catch_warnings():
                warnings.simplefilter("error", getpass.GetPassWarning)
                key = getpass.getpass("Your Anthropic Console API key for Claude Code: ")
            if not re.fullmatch(r"sk-ant-api[a-zA-Z0-9_.-]{12,512}", key):
                raise PermissionError
            self.env.update(
                ANTHROPIC_API_KEY=key,
                CLAUDE_CONFIG_DIR=str(self.home / ".claude"),
                CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1",
            )
        else:
            profile = self.home / ".codex"
            profile.mkdir(mode=0o700)
            self.env["CODEX_HOME"] = str(profile)
            for setting in _CODEX_AUTH:
                self.command.extend(("-c", setting))
            self._run(["login", "--device-auth"])
            # Check only the file type and permissions. The CLI owns its credentials.
            info = (profile / "auth.json").lstat()
            if (
                not stat.S_ISREG(info.st_mode)
                or info.st_uid != os.geteuid()
                or info.st_mode & 0o077
            ):
                raise PermissionError

    def _run(self, flags, topics=None):
        # Only native device login has access to the operator's private display.
        login = topics is None
        deadline = time.monotonic() + (_LOGIN_SECONDS if login else _PLAN_SECONDS)
        with subprocess.Popen(  # noqa: S603 -- Trusted absolute path, fixed flags, no shell.
            [*self.command, *flags],
            cwd=self.work,
            env=self.env,
            umask=0o077,
            start_new_session=True,
            stdin=subprocess.DEVNULL if login else subprocess.PIPE,
            stdout=sys.stdout if login else subprocess.PIPE,
            stderr=sys.stdout if login else subprocess.DEVNULL,
        ) as child:
            try:
                data = None
                if not login:
                    with child.stdin:
                        child.stdin.write(topics.encode("ascii"))
                    data = _read_output(child, deadline)
                if child.wait(timeout=max(0, deadline - time.monotonic())):
                    raise PermissionError
                return data
            except subprocess.TimeoutExpired:
                raise TimeoutError from None
            finally:
                # Also stop descendants holding pipes after a timeout or cancellation.
                with suppress(ProcessLookupError):
                    os.killpg(child.pid, signal.SIGKILL)

    def verify(self):
        # A completed probe checks the actual model, flags and structured output.
        self.plan(["overview"])

    def plan(self, topics):
        import connector

        if not self.env:
            raise PermissionError
        if self.provider == "claude_code":
            body = connector.inference("claude", topics)
            flags = _claude_flags(body["model"])
            answer = _claude_answer(self._run(flags, body["messages"][0]["content"]))
        else:
            body = connector.inference("codex", topics)
            flags = _codex_flags(self.home, body["model"])
            answer = _codex_answer(self._run(flags, body["input"][0]["content"]))
        if (
            not isinstance(answer, dict)
            or set(answer) != {"plan"}
            or answer["plan"] not in connector.PLANS
        ):
            raise ValueError
        return answer["plan"]


@contextmanager
def native_session(provider, directory, executable):
    """Authenticate interactively before opening the Manager socket."""
    import connector

    path = Path(executable)
    if (
        provider not in ("claude_code", "codex_cli")
        or not sys.stdin.isatty()
        or not sys.stdout.isatty()
        or not path.is_absolute()
        or not path.is_file()
        or not os.access(path, os.X_OK)
        or path.stat().st_mode & 0o022
    ):
        raise PermissionError
    with ExitStack() as stack:
        for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP, signal.SIGALRM):
            handler = connector.timeout if sig == signal.SIGALRM else connector.stop
            previous = signal.signal(sig, handler)
            stack.callback(signal.signal, sig, previous)
        home = Path(stack.enter_context(TemporaryDirectory())).resolve()
        if Path(directory).resolve() in home.parents or any(
            (parent / ".git").exists() for parent in home.parents
        ):
            raise PermissionError
        session = _Session(provider, home, path)
        stack.callback(session.env.clear)
        session.login()
        yield session
