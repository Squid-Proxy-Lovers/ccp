# SPDX-License-Identifier: AGPL-3.0-or-later
"""Local-only lifecycle markers. Never persist or transmit a host's prompt or tool input."""

from __future__ import annotations

import hashlib
import json
import os
import sys
import tempfile
import time
from pathlib import Path

WORKING_SECONDS = 900
EXPIRE_SECONDS = 86400
MAX_EVENT = 2 * 1024 * 1024


def record(directory: Path, data: bytes) -> None:
    if len(data) > MAX_EVENT or not directory.is_absolute():
        return
    event = json.loads(data)
    if not isinstance(event, dict):
        return
    session = event.get("session_id")
    kind = event.get("hook_event_name")
    if not isinstance(session, str) or not session or not isinstance(kind, str):
        return
    target = directory / (hashlib.sha256(session.encode()).hexdigest() + ".activity")
    if kind == "SessionEnd":
        target.unlink(missing_ok=True)
        return
    if kind in {"UserPromptSubmit", "PreToolUse"}:
        state = b"working"
    elif kind in {"Stop", "Interrupt", "StopFailure"}:
        state = b"idle"
    elif kind == "SessionStart":
        state = b"online"
    else:
        return
    directory.mkdir(parents=True, mode=0o700, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=directory, delete=False) as marker:
        marker.write(state)
    try:
        os.replace(marker.name, target)
    finally:
        Path(marker.name).unlink(missing_ok=True)


def current(directory: Path | None) -> str:
    state = "online"
    if directory is None:
        return state
    now = time.time()
    for marker in directory.glob("*.activity"):
        try:
            if marker.is_symlink() or not marker.is_file():
                continue
            age = now - marker.stat().st_mtime
            if age >= EXPIRE_SECONDS:
                marker.unlink(missing_ok=True)
                continue
            with marker.open("rb") as stream:
                value = stream.read(8)
            if value == b"working" and 0 <= age < WORKING_SECONDS:
                state = "working"
            elif value in {b"idle", b"working"} and state != "working":
                state = "idle"
        except OSError:
            continue
    return state


def main() -> None:
    # Hooks are advisory. A failed marker must never block a turn.
    try:
        if len(sys.argv) == 2:
            record(Path(sys.argv[1]), sys.stdin.buffer.read(MAX_EVENT + 1))
    except (ValueError, OSError, RecursionError):
        return
