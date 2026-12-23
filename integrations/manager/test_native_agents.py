# SPDX-License-Identifier: AGPL-3.0-or-later
"""Offline tests with a disposable executable. No installed CLI or account required."""

import json
import os
import signal
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import connector
import native_agents

_FAKE = r"""
import json
import os
import signal
import sys
import time
from pathlib import Path

root = Path(__file__).parent
argv = sys.argv[1:]
env = dict(os.environ)
key = env.pop("ANTHROPIC_API_KEY", None)
record = {
    "argv": argv,
    "env": env,
    "key_present": key == "sk-ant-api" + "x" * 20,
    "cwd": os.getcwd(),
    "pid": os.getpid(),
    "stdin": sys.stdin.read(),
}
if "--output-schema" in argv:
    record["schema"] = json.loads(Path(argv[argv.index("--output-schema") + 1]).read_text())
    record["instructions"] = (Path.home() / "instructions.txt").read_text()

with (root / "calls").open("a") as out:
    print(json.dumps(record), file=out)

mode = (root / "mode").read_text()
if mode.startswith("SIG"):
    os.kill(os.getppid(), getattr(signal, mode))
    time.sleep(60)
if mode == "timeout":
    time.sleep(60)
if mode == "error":
    sys.exit(1)
if "login" in argv:
    if mode != "missing":
        (Path(env["CODEX_HOME"]) / "auth.json").write_text("{}")
    sys.exit(0)
if mode == "large":
    print(" " * 70000)
print("private diagnostic", file=sys.stderr)
plan = {"plan": "invitations"}
if "-p" in argv:
    print(json.dumps({"type": "result", "subtype": "success", "is_error": False,
                      "structured_output": plan}))
else:
    for event in [{"type": "thread.started"}, {"type": "turn.started"},
                  {"type": "item.completed", "item": {"type": "reasoning"}},
                  {"type": "item.completed",
                   "item": {"type": "agent_message", "text": json.dumps(plan)}},
                  {"type": "turn.completed"}]:
        print(json.dumps(event))
"""


class Tests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.cli = self.root / "private cli"
        self.cli.write_text(f"#!{sys.executable} -I\n" + _FAKE)
        self.cli.chmod(0o700)
        self.mode = self.root / "mode"
        self.mode.write_text("ok")
        self.key = "sk-ant-api" + "x" * 20
        self.credentials = self.start_patch(patch("getpass.getpass", return_value=self.key))
        self.start_patch(patch.object(sys.stdin, "isatty", return_value=True))
        self.start_patch(patch.object(sys.stdout, "isatty", return_value=True))
        self.start_patch(
            patch.dict(
                os.environ,
                {
                    "CCP_KEY": "private",
                    "CODEX_HOME": "private",
                    "CLAUDE_CONFIG_DIR": "private",
                    "ANTHROPIC_API_KEY": "private",
                    "OPENAI_API_KEY": "private",
                    "HTTPS_PROXY": "private",
                },
            )
        )

    def start_patch(self, mock):
        self.addCleanup(mock.stop)
        return mock.start()

    def session(self, provider="claude_code"):
        return native_agents.native_session(provider, self.root, self.cli)

    def calls(self):
        return [json.loads(line) for line in (self.root / "calls").read_text().splitlines()]

    def test_claude_hidden_key_and_no_tools(self):
        with self.session() as session:
            session.verify()
            self.assertEqual(session.plan(["invitations", "open"]), "invitations")
            probe, call = self.calls()
            self.assertEqual(json.loads(probe["stdin"]), ["overview"])
            self.assertEqual(json.loads(call["stdin"]), ["invitations", "open"])
            self.assertTrue(call["key_present"])
            self.assertNotIn(self.key, json.dumps(call))
            home = Path(call["env"]["HOME"])
            self.assertEqual(call["env"]["CLAUDE_CONFIG_DIR"], str(home / ".claude"))
            self.assertNotIn("CODEX_HOME", call["env"])
            self.check_isolation(call, home)
            flags = call["argv"]
            for flag in ["-p", "--bare", "--strict-mcp-config", "--no-session-persistence"]:
                self.assertIn(flag, flags)
            self.assertEqual(flags[flags.index("--tools") + 1], "")
            self.assertEqual(flags[flags.index("--system-prompt") + 1], connector.INSTRUCTIONS)
            self.assertEqual(flags[flags.index("--model") + 1], connector.MODELS["claude"][1])
            self.assertEqual(flags[flags.index("--effort") + 1], "medium")
            self.assertEqual(json.loads(flags[flags.index("--json-schema") + 1]), connector.SCHEMA)
        self.assertFalse(home.exists())
        self.assertFalse(session.env)
        with self.assertRaises(PermissionError):
            session.plan(["open"])

    def check_isolation(self, call, home):
        self.assertEqual(home.stat().st_mode & 0o777, 0o700)
        self.assertEqual(Path(call["cwd"]).parent, home)
        self.assertNotIn(self.root, home.parents)
        self.assertNotIn(str(self.root), json.dumps(call))
        self.assertNotIn("private", call["env"].values())
        self.assertNotIn("CCP_KEY", call["env"])
        self.assertNotIn("OPENAI_API_KEY", call["env"])
        self.assertNotIn("HTTPS_PROXY", call["env"])

    def test_codex_interactive_login_distinct_homes_and_read_only_planning(self):
        homes = []
        for _ in range(2):
            with self.session("codex_cli") as session:
                self.assertEqual(session.plan(["open"]), "invitations")
                login, call = self.calls()[-2:]
                self.assertEqual(login["argv"][-2:], ["login", "--device-auth"])
                self.assertEqual(login["stdin"], "")
                self.assertEqual(login["env"], call["env"])
                self.assertFalse(call["key_present"])
                home = Path(call["env"]["HOME"])
                self.assertNotIn(home, homes)
                homes.append(home)
                self.check_isolation(call, home)
                self.assertEqual(call["env"]["CODEX_HOME"], str(home / ".codex"))
                self.assertEqual(json.loads(call["stdin"]), ["open"])
                self.assertEqual(call["schema"], connector.SCHEMA)
                self.assertEqual(call["instructions"], connector.INSTRUCTIONS)
                flags = call["argv"]
                self.assertEqual(flags[flags.index("--sandbox") + 1], "read-only")
                self.assertEqual(flags[flags.index("--model") + 1], connector.MODELS["codex"][1])
                for flag in [
                    "exec",
                    "--ignore-user-config",
                    "--ephemeral",
                    "--json",
                    'cli_auth_credentials_store="file"',
                    'model_reasoning_effort="medium"',
                    'approval_policy="never"',
                    "project_doc_max_bytes=0",
                    "mcp_servers={}",
                    "features.apps=false",
                    "features.computer_use=false",
                    "features.unified_exec=false",
                    "features.hooks=false",
                    "features.shell_tool=false",
                    "features.multi_agent=false",
                    'web_search="disabled"',
                ]:
                    self.assertIn(flag, flags)
            self.assertFalse(home.exists())
        self.credentials.assert_not_called()

    def test_invalid_key_path_provider_or_topics_never_launch(self):
        for provider, path in [("other", self.cli), ("codex_cli", "codex")]:
            with (
                self.assertRaises(PermissionError),
                native_agents.native_session(provider, self.root, path),
            ):
                self.fail()
        with self.session() as session:
            for topics in [[], ["raw question"], ["open", "open"], ["open", "access"], [123]]:
                with self.assertRaises(ValueError):
                    session.plan(topics)
        self.credentials.return_value = "subscription"
        with self.assertRaises(PermissionError), self.session():
            self.fail()
        self.assertFalse((self.root / "calls").exists())

    def test_missing_fresh_login_is_rejected_and_cleaned_up(self):
        self.mode.write_text("missing")
        with self.assertRaises(FileNotFoundError), self.session("codex_cli"):
            self.fail()
        (login,) = self.calls()
        self.assertFalse(Path(login["env"]["HOME"]).exists())

    def test_malformed_or_ambiguous_results(self):
        with self.session() as session:
            for value in [
                '{"plan":"open"}',
                '{"plan":"overview","plan":"invitations"}',
                '{"plan":"overview","target":"extra"}',
                '["overview"]',
                "null",
            ]:
                data = (
                    '{"type":"result","subtype":"success","is_error":false,'
                    '"structured_output":' + value + "}"
                )
                with (
                    patch.object(session, "_run", return_value=data),
                    self.assertRaises(ValueError),
                ):
                    session.plan(["open"])
            with patch.object(session, "_run", return_value="{}"), self.assertRaises(ValueError):
                session.plan(["open"])

    def test_codex_rejects_errors_tool_calls_and_multiple_messages(self):
        start = ['{"type":"thread.started"}', '{"type":"turn.started"}']
        end = '{"type":"turn.completed"}'
        item = {"type": "agent_message", "text": '{"plan":"unknown"}'}
        message = json.dumps({"type": "item.completed", "item": item})
        for extra in [
            '{"type":"error"}',
            '{"type":"item.completed","item":{"type":"command_execution"}}',
            '{"type":"item.completed","item":{"type":"mcp_tool_call"}}',
            json.dumps({"type": "item.completed", "item": {**item, "phase": "commentary"}}),
            message,
        ]:
            with self.assertRaises(ValueError):
                native_agents._codex_answer("\n".join([*start, extra, message, end]))

    def test_bounded_process_and_cleanup_on_cancellation(self):
        previous_term = signal.getsignal(signal.SIGTERM)
        for mode, failure in [
            ("large", ValueError),
            ("error", PermissionError),
            ("timeout", TimeoutError),
            ("SIGALRM", TimeoutError),
            ("SIGTERM", KeyboardInterrupt),
            ("SIGINT", KeyboardInterrupt),
        ]:
            self.mode.write_text(mode)
            seconds = 0.5 if mode == "timeout" else 5
            with (
                self.subTest(mode=mode),
                patch.object(native_agents, "_PLAN_SECONDS", seconds),
                self.assertRaises(failure),
                self.session() as session,
            ):
                session.verify()
            call = self.calls()[-1]
            self.assertFalse(Path(call["env"]["HOME"]).exists())
            with self.assertRaises(ProcessLookupError):
                os.kill(call["pid"], 0)
            self.assertEqual(signal.getsignal(signal.SIGTERM), previous_term)


if __name__ == "__main__":
    unittest.main()
