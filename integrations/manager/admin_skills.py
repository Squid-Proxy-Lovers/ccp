# SPDX-License-Identifier: AGPL-3.0-or-later
"""Private-terminal reads from the bundled CCP admin skills. Unix only."""

import json
import os
import re
import selectors
import signal
import subprocess
import time
from contextlib import contextmanager, suppress
from dataclasses import dataclass
from urllib.parse import urlsplit

_TIMEOUT = 10
_MAX_OUTPUT = 1 << 20
_INTERRUPTS = {signal.SIGINT, signal.SIGTERM, signal.SIGHUP, signal.SIGALRM}


def _uuid(value):
    if type(value) is not str or not re.fullmatch(
        r"[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}", value
    ):
        raise ValueError


def _absolute(path):
    path = os.fspath(path)
    if type(path) is not str or not os.path.isabs(path) or "\0" in path:
        raise ValueError
    return path


def _origin(origin):
    if (
        type(origin) is not str
        or len(origin) > 2048
        or not re.fullmatch(r"https://[^/@\\?#\s\x00-\x1f\x7f]+/?", origin)
    ):
        raise ValueError
    parsed = urlsplit(origin)
    if not parsed.hostname or parsed.port == 0 or parsed.netloc.endswith(":"):
        raise ValueError


def _remaining(deadline):
    seconds = deadline - time.monotonic()
    if seconds <= 0:
        raise TimeoutError
    return seconds


def _capture(process, deadline):
    # communicate() would buffer an arbitrary amount before enforcing the limit.
    output = bytearray()
    with selectors.DefaultSelector() as events:
        events.register(process.stdout, selectors.EVENT_READ)
        while events.select(_remaining(deadline)):
            chunk = os.read(process.stdout.fileno(), 65536)
            if not chunk:
                if process.wait(timeout=_remaining(deadline)) != 0:
                    raise ValueError
                return output.decode("utf-8")
            if len(output) + len(chunk) > _MAX_OUTPUT:
                raise ValueError
            output.extend(chunk)
    raise TimeoutError


@contextmanager
def _defer_interrupts():
    mask = signal.pthread_sigmask(signal.SIG_BLOCK, _INTERRUPTS)
    try:
        yield
    finally:
        signal.pthread_sigmask(signal.SIG_SETMASK, mask)


def _execute(argv, deadline):
    _remaining(deadline)
    # Don't let the connector's alarm or shutdown handler interrupt Popen between
    # fork and registering cleanup. A separate group makes teardown deterministic.
    process = None
    try:
        with _defer_interrupts():
            process = subprocess.Popen(  # noqa: S603 -- Absolute operator CLI, fixed reads, no shell.
                argv,
                stdin=subprocess.DEVNULL,
                stdout=subprocess.PIPE,
                stderr=subprocess.DEVNULL,
                cwd="/",
                env={},
                start_new_session=True,
            )
        return _capture(process, deadline)
    finally:
        if process is not None:
            with _defer_interrupts():
                process.stdout.close()
                if process.returncode is None:
                    with suppress(ProcessLookupError):
                        os.killpg(process.pid, signal.SIGKILL)
                    process.wait(timeout=1)


def _unique(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise ValueError
    return result


def _read(argv, deadline):
    result = json.loads(_execute(argv, deadline), object_pairs_hook=_unique)
    if type(result["api_version"]) is not int or result["api_version"] != 1:
        raise ValueError
    return result["data"]


def _command(skill, workspace, shelf):
    if workspace is None:
        if skill == "workspaces":
            return ["workspaces"]
        if skill == "guidance":
            return ["guidance", "get", "--global"]
        raise ValueError
    target = ["--workspace-id", workspace]
    if skill == "shelves" and shelf is not None:
        return ["shelves", "state", *target, "--shelf-id", shelf]
    commands = {
        "guidance": ["guidance", "get"],
        "grants": ["grants"],
        "invitations": ["invitations", "list"],
    }
    return commands[skill] + target


def _revision(data):
    revision = data["revision"]
    if type(revision) is not int or not 0 <= revision < 2**64:
        raise ValueError
    return revision


def _grant_status(rows):
    active = disabled = revoked = 0
    for row in rows:
        flag, when = row["client_disabled"], row["revoked_at"]
        if type(flag) is not bool or (when is not None and type(when) is not int):
            raise ValueError
        active += not flag and when is None
        disabled += flag
        revoked += when is not None
    return (
        f", {active} active, {disabled} with disabled clients, "
        f"{revoked} revoked (disabled and revoked can overlap)"
    )


def _receipt(skill, data, workspace, shelf):
    # Never forward CLI output, identifiers, names, board text or cursor values.
    if skill == "guidance":
        if data["global"]["scope"] != {"kind": "global"}:
            raise ValueError
        board = data["workspace"]
        if workspace is None and board is None:
            return f"Global guidance revision {_revision(data['global'])}."
        if workspace is None or board["scope"] != {"kind": "workspace", "workspace_id": workspace}:
            raise ValueError
        return f"Workspace guidance revision {_revision(board)}."
    if skill == "shelves":
        if data["workspace_id"] != workspace or data["shelf_id"] != shelf:
            raise ValueError
        if type(data["archived"]) is not bool:
            raise ValueError
        state = "archived" if data["archived"] else "active"
        return f"Shelf {state} at revision {_revision(data)}."
    return _page_receipt(skill, data)


def _page_receipt(skill, data):
    rows, cursor = data[skill], data["next_cursor"]
    if not isinstance(rows, list) or len(rows) > 500 or not all(isinstance(r, dict) for r in rows):
        raise ValueError
    if cursor is not None and (not isinstance(cursor, str) or not cursor):
        raise ValueError
    label = skill if len(rows) != 1 else skill.removesuffix("s")
    counts = f"{len(rows)} {label}"
    if skill == "grants":
        counts += _grant_status(rows)
    more = "More results available." if cursor is not None else "No further results."
    return f"First page contains {counts}. {more}"


@dataclass(frozen=True, repr=False)
class AdminSkills:
    """Bind one operator-supplied target. Only return receipts to the private terminal."""

    client: str | os.PathLike
    origin: str
    ca_file: str | os.PathLike
    key_file: str | os.PathLike
    instance_id: str
    workspace_id: str | None
    shelf_id: str | None = None

    def __post_init__(self):
        try:
            _uuid(self.instance_id)
            if self.workspace_id is not None:
                _uuid(self.workspace_id)
            if self.shelf_id is not None:
                _uuid(self.shelf_id)
                if self.workspace_id is None:
                    raise ValueError
            _origin(self.origin)
            for name in ("client", "ca_file", "key_file"):
                object.__setattr__(self, name, _absolute(getattr(self, name)))
        except (TypeError, ValueError):
            raise ValueError("Invalid operator configuration.") from None

    def _admin(self):
        # The CLI checks CA trust, key file permissions and instance health.
        return [
            self.client,
            "admin",
            "--https-origin",
            self.origin,
            "--instance-id",
            self.instance_id,
            "--ca-file",
            self.ca_file,
            "--key-file",
            self.key_file,
        ]

    def run(self, skill, instance_id, workspace_id):
        if (
            type(skill) is not str
            or instance_id != self.instance_id
            or workspace_id != self.workspace_id
        ):
            raise ValueError("Skill scope mismatch.")
        deadline = time.monotonic() + _TIMEOUT
        try:
            command = _command(skill, self.workspace_id, self.shelf_id)
            if self.workspace_id is not None:
                inspect = ["inspect", "--workspace-id", self.workspace_id]
                target = _read(self._admin() + inspect, deadline)["workspace"]
                if target["id"] != self.workspace_id or target["archived"] is not False:
                    raise ValueError
            data = _read(self._admin() + command, deadline)
            return _receipt(skill, data, self.workspace_id, self.shelf_id)
        except (
            ValueError,
            TypeError,
            KeyError,
            RecursionError,
            OSError,
            subprocess.SubprocessError,
        ):
            raise ValueError("Admin read unavailable.") from None
