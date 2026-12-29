# SPDX-License-Identifier: AGPL-3.0-or-later
"""Single-session topic classifier for a trusted Unix host. See README.md for setup."""

import getpass
import http.client
import json
import os
import re
import resource
import signal
import socket
import stat
import sys
import time
import warnings
from pathlib import Path

MODELS = {
    "claude": ("api.anthropic.com", "claude-sonnet-5-6", "/v1/messages"),
    "codex": ("api.openai.com", "gpt-6.3-astra", "/v1/responses"),
}
EFFORT = "medium"
EFFORTS = ("low", "medium", "high")
TOPICS = {
    "access",
    "active",
    "archived",
    "books",
    "clients",
    "create",
    "design",
    "entries",
    "expiring",
    "grants",
    "guidance",
    "instance",
    "invitations",
    "list",
    "open",
    "overview",
    "pending",
    "reviews",
    "setup",
    "shelves",
    "workspaces",
}
NATIVE = ("codex_cli",)
SKILLS = ("grants", "guidance", "shelves", "invitations", "workspaces")
PLANS = ["overview", *SKILLS, "create_shelf", "create_workspace", "unknown"]
SCHEMA = {
    "type": "object",
    "properties": {"plan": {"type": "string", "enum": PLANS}},
    "required": ["plan"],
    "additionalProperties": False,
}
INSTRUCTIONS = (
    "Classify the unordered topic list for a CCP admin panel. Use invitations for open "
    "invitation questions, workspaces for instance inventory, overview for workspace "
    "content or access counts. Use grants for grant inspection and guidance for board "
    "questions. Use shelves for shelf inspection without creation. "
    "Suggest a create form only with create or setup and an "
    "explicit object (shelves or workspaces). Return unknown when unclear."
)


def validate_fields(frame, fields):
    """Allow an optional effort only on classifier requests."""
    if not isinstance(frame, dict):
        raise ValueError
    if "effort" in frame:
        if frame.get("operation") != "plan" or frame["effort"] not in EFFORTS:
            raise ValueError
        fields = fields | {"effort"}
    if set(frame) != fields:
        raise ValueError


def validate_topics(topics):
    if (
        not isinstance(topics, list)
        or not topics
        or any(type(word) is not str or word not in TOPICS for word in topics)
        or topics != sorted(set(topics))
    ):
        raise ValueError


def inference(provider, topics, *, effort=EFFORT):
    """Build the complete model context from the canonical vocabulary only."""
    validate_topics(topics)
    if effort not in EFFORTS:
        raise ValueError
    _, model, _ = MODELS[provider]
    message = [{"role": "user", "content": json.dumps(topics)}]
    fmt = {"type": "json_schema", "schema": SCHEMA}
    if provider == "claude":
        return {
            "model": model,
            "max_tokens": 1024,
            "system": INSTRUCTIONS,
            "messages": message,
            "output_config": {"format": fmt, "effort": effort},
        }
    return {
        "model": model,
        "store": False,
        "max_output_tokens": 1024,
        "reasoning": {"effort": effort},
        "instructions": INSTRUCTIONS,
        "input": message,
        "text": {"format": {**fmt, "name": "task", "strict": True}},
    }


def unique_object(pairs):
    value = dict(pairs)
    if len(value) != len(pairs):
        raise ValueError
    return value


def response_message(result):
    if result["status"] != "completed" or result.get("error"):
        raise ValueError
    (message,) = [item for item in result["output"] if item["type"] != "reasoning"]
    if message["type"] != "message" or message["role"] != "assistant":
        raise ValueError
    return message


def parse_plan(provider, result):
    if provider == "claude":
        if result["stop_reason"] != "end_turn":
            raise ValueError
        # Sonnet can include thinking blocks before the single structured answer.
        (block,) = [
            item
            for item in result["content"]
            if item["type"] not in ("thinking", "redacted_thinking")
        ]
        if block["type"] != "text":
            raise ValueError
    else:
        message = response_message(result)
        (block,) = message["content"]
        if block["type"] != "output_text":
            raise ValueError
    plan = json.loads(block["text"], object_pairs_hook=unique_object)
    if not isinstance(plan, dict) or set(plan) != {"plan"} or plan["plan"] not in PLANS:
        raise ValueError
    return plan["plan"]


def api(provider, key, body, *, chatgpt=False, limit=65536):
    host, model, endpoint = MODELS[provider]
    headers = {"Content-Type": "application/json", "Authorization": "Bearer " + key}
    if provider == "claude":
        headers["anthropic-version"] = "2026-10-21"
    # Fixed HTTPS destinations, system trust, no redirects, proxies or retries.
    connection = http.client.HTTPSConnection(host, timeout=15)
    try:
        if body is None:
            path = "/v1/models" if chatgpt else "/v1/models/" + model
            connection.request("GET", path, headers=headers)
        else:
            connection.request("POST", endpoint, body=json.dumps(body), headers=headers)
        with connection.getresponse() as response:
            if response.status in (401, 403):
                raise PermissionError
            if chatgpt and response.status == 429:
                print("Check ChatGPT limits at https://chatgpt.com/settings/usage")
            if response.status != 200:
                raise ValueError
            if chatgpt and body is None:
                limit = 2_097_152
            data = response.read(limit + 1)
            if len(data) > limit:
                raise ValueError
            if chatgpt and body is not None:
                return completed_response(data)
            return json.loads(data, object_pairs_hook=unique_object)
    finally:
        connection.close()


def completed_response(data):
    """Only the completed Responses event can supply an answer. Never act on deltas."""
    result = None
    for line in data.splitlines():
        if not line or line.startswith((b":", b"event:")):
            continue
        if not line.startswith(b"data:"):
            raise ValueError
        value = line[5:].strip()
        if value == b"[DONE]" and result is not None:
            continue
        event = json.loads(value, object_pairs_hook=unique_object)
        kind = event["type"]
        if result is not None or kind in ("error", "response.failed", "response.incomplete"):
            raise ValueError
        if kind == "response.completed":
            result = event["response"]
            if not isinstance(result, dict):
                raise ValueError
        elif kind in ("response.output_item.added", "response.output_item.done") and event["item"][
            "type"
        ] not in ("message", "reasoning"):
            raise ValueError
    if result is None:
        raise ValueError
    return result


class Connector:
    def __init__(self, provider, key):
        self.provider = provider
        self.key = key
        self.connected = False

    def verify(self):
        if api(self.provider, self.key, None)["id"] != MODELS[self.provider][1]:
            raise ValueError

    def classify(self, topics, *, effort=EFFORT):
        return api(self.provider, self.key, inference(self.provider, topics, effort=effort))

    def plan(self, topics, *, effort=EFFORT):
        return parse_plan(self.provider, self.classify(topics, effort=effort))

    def handle(self, frame):
        validate_fields(frame, {"operation", "topics", "provider"})
        if frame["provider"] != self.provider:
            raise ValueError
        operation, topics = frame["operation"], frame["topics"]
        if operation == "disconnect" and topics == []:
            self.connected = False
            self.key = None
            return {"status": "disconnected"}
        if operation == "connect" and topics == [] and not self.connected and self.key:
            self.verify()
            self.connected = True
            return {"status": "connected"}
        if operation == "plan" and self.connected:
            plan = self.plan(topics, effort=frame.get("effort", EFFORT))
            return {"status": "planned", "plan": plan}
        raise ValueError

    def exchange(self, peer):
        try:
            with peer.makefile("rb") as stream:
                data = stream.read(1025)
            if len(data) > 1024:
                raise ValueError
            outcome = self.handle(json.loads(data, object_pairs_hook=unique_object))
        except PermissionError:
            outcome = {"status": "denied"}
        except (
            ValueError,
            KeyError,
            TypeError,
            OSError,
            http.client.HTTPException,
            RecursionError,
        ):
            # No raw errors, provider body or key in the return channel.
            outcome = {"status": "unavailable"}
        peer.sendall(json.dumps(outcome).encode())
        return outcome["status"] in ("connected", "planned", "ran", "disabled")


class Native(Connector):
    """A model may propose an action. Only a separate operator request can run a read."""

    def __init__(self, provider, agent, skills=None):
        if provider not in NATIVE:
            raise ValueError
        super().__init__(provider, agent)
        self.skills = skills

    def verify(self):
        self.key.verify()

    def plan(self, topics, *, effort=EFFORT):
        return self.key.plan(topics, effort=effort)

    def handle(self, frame):
        if not isinstance(frame, dict) or frame.get("operation") != "skill":
            return super().handle(frame)
        if (
            not self.connected
            or frame.get("provider") != self.provider
            or set(frame)
            != {"operation", "provider", "topics", "skill", "instance_id", "workspace_id"}
            or frame["topics"] != []
            or frame["skill"] not in SKILLS
        ):
            raise ValueError
        if self.skills is None or (frame["skill"] == "shelves" and not self.skills.shelf_id):
            return {"status": "disabled"}
        receipt = self.skills.run(frame["skill"], frame["instance_id"], frame["workspace_id"])
        print(receipt, flush=True)
        return {"status": "ran"}


class ChatGPT(Connector):
    """Same codex wire protocol. Authentication is chosen only at the private terminal."""

    def __init__(self, access):
        super().__init__("codex", access)

    def verify(self):
        catalog = api(self.provider, self.key, None, chatgpt=True)
        _, model_id, _ = MODELS[self.provider]
        if not any(
            model["slug"] == model_id and model["visibility"] == "list"
            for model in catalog["models"]
        ):
            raise PermissionError

    def classify(self, topics, *, effort=EFFORT):
        body = inference(self.provider, topics, effort=effort)
        # The ChatGPT plan route requires streaming and excludes max_output_tokens.
        del body["max_output_tokens"]
        body["stream"] = True
        return api(self.provider, self.key, body, chatgpt=True)


def timeout(_signum, _frame):
    raise TimeoutError


def serve(path, connector):
    deadline = time.monotonic() + 900
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as listener:
        # A fresh name is required. Never replace another connector.
        listener.bind(str(path))
        try:
            path.chmod(0o600)
            listener.listen(1)
            print("Ready. Choose Connect in Manager. Press Ctrl+C to stop.", flush=True)
            while time.monotonic() < deadline:
                listener.settimeout(max(0.01, deadline - time.monotonic()))
                peer, _ = listener.accept()
                with peer:
                    signal.setitimer(
                        signal.ITIMER_REAL, min(21, max(0.01, deadline - time.monotonic()))
                    )
                    try:
                        if not connector.exchange(peer):
                            return
                    finally:
                        signal.setitimer(signal.ITIMER_REAL, 0)
        finally:
            path.unlink(missing_ok=True)


def stop(_signum, _frame):
    raise KeyboardInterrupt


def chatgpt_session(directory, code):
    if not re.fullmatch("chatgpt-[a-f0-9]{32}", code):
        sys.exit("Choose Continue with ChatGPT and enter the full pairing code.")
    if not sys.stdin.isatty() or not sys.stdout.isatty():
        sys.exit("Use a private terminal for ChatGPT sign-in.")
    # -I excludes the script directory. Load the supplied sibling from this trusted copy.
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    try:
        from chatgpt_login import sign_in
    finally:
        sys.path.pop(0)
    signal.signal(signal.SIGTERM, stop)
    signal.signal(signal.SIGHUP, stop)
    try:
        with sign_in(directory) as access:
            session = ChatGPT(access)
            try:
                serve(directory / code.removeprefix("chatgpt-"), session)
            finally:
                session.key = None
                session.connected = False
    except PermissionError:
        sys.exit("Check the private profile, ChatGPT account and plan permission before pairing.")


def configure_skills():
    from admin_skills import AdminSkills

    print("Only pair your own Manager tab. Each confirmed read runs under your chosen key.")
    client = input("Absolute path to ccp-client: ")
    origin = input("Verified HTTPS origin: ")
    ca = input("Absolute path to the instance CA: ")
    key = getpass.getpass("Absolute path to your private admin key file (not the key): ")
    instance = input("Trusted instance UUID: ")
    workspace = input("Workspace UUID (leave empty for instance reads only): ") or None
    shelf = None
    if workspace:
        shelf = input("Optional shelf UUID for state checks: ") or None
    skills = AdminSkills(client, origin, ca, key, instance, workspace, shelf)
    print(f"Read-only target: {instance} / {workspace or 'instance'}")
    if shelf:
        print(f"Configured shelf: {shelf}")
    if input("Type ENABLE to allow confirmed reads for this pairing: ") != "ENABLE":
        raise PermissionError
    return skills


def run_native(provider, directory, code, executable, enable_skills):
    prefix = provider + "-"
    if not re.fullmatch(prefix + r"[a-f0-9]{32}", code):
        sys.exit("Choose the matching CLI in Manager and paste the complete pairing code.")
    if not sys.stdin.isatty() or not sys.stdout.isatty():
        sys.exit("Use a private terminal to connect a native CLI.")
    # Isolated Python omits the script directory. Load only trusted siblings.
    sys.modules["connector"] = sys.modules[__name__]
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    try:
        from native_agents import native_session

        skills = configure_skills() if enable_skills else None
    finally:
        sys.path.pop(0)
    print("Connect sends a fixed model check. Provider usage may be billed.")
    with native_session(provider, directory, executable) as agent:
        serve(directory / code.removeprefix(prefix), Native(provider, agent, skills))


def main():
    native = len(sys.argv) in (4, 5) and sys.argv[1] in NATIVE
    if not (
        (native and sys.argv[4:] in ([], ["--skills"]))
        or (len(sys.argv) == 3 and sys.argv[1] in (*MODELS, "chatgpt"))
    ):
        sys.exit(
            "Usage: python3 -I -S connector.py {claude|codex} /absolute/private/directory\n"
            "   or: python3 -I connector.py chatgpt /absolute/private/directory\n"
            "   or: python3 -I -S connector.py codex_cli /absolute/private/directory /absolute/path/to/codex [--skills]"
        )
    provider, directory = sys.argv[1], Path(sys.argv[2])
    os.environ.clear()
    os.umask(0o077)
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    warnings.simplefilter("error", getpass.GetPassWarning)
    signal.signal(signal.SIGALRM, timeout)
    signal.signal(signal.SIGTERM, stop)
    signal.signal(signal.SIGHUP, stop)
    info = directory.lstat()
    if (
        not directory.is_absolute()
        or not stat.S_ISDIR(info.st_mode)
        or info.st_uid != os.geteuid()
        or info.st_mode & 0o077
    ):
        sys.exit("Use your private directory with mode 0700.")
    code = getpass.getpass("Pairing code from your Manager tab: ")
    if native:
        return run_native(provider, directory, code, sys.argv[3], len(sys.argv) == 5)
    if provider == "chatgpt":
        return chatgpt_session(directory, code)
    if not re.fullmatch("[a-f0-9]{32}", code):
        sys.exit("Invalid pairing code.")
    label = "Claude" if provider == "claude" else "OpenAI"
    key = getpass.getpass(f"Your {label} API key: ")
    prefix = "sk-ant-api" if provider == "claude" else "sk-(?!ant-)"
    if not re.fullmatch(prefix + r"[a-zA-Z0-9_.-]{12,512}", key):
        sys.exit("Expected a provider API key. Check the provider and start again.")
    serve(directory / code, Connector(provider, key))


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        sys.exit("Stopped.")
    except (
        OSError,
        ValueError,
        TypeError,
        KeyError,
        EOFError,
        RecursionError,
        http.client.HTTPException,
        getpass.GetPassWarning,
    ):
        # Terminal and HTTP library exceptions can contain sensitive values.
        sys.exit("Connector stopped. Check the private directory, pairing and network.")
