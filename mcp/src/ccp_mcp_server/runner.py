# SPDX-License-Identifier: AGPL-3.0-or-later
"""Run only peer-assigned read-only tasks. Never execute inbox text or arbitrary host commands."""

from __future__ import annotations

import argparse
import asyncio
import json
import os
import subprocess
import sys
import tempfile
from contextlib import suppress
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any
from uuid import uuid4

from fastmcp.exceptions import ToolError

from .activity import record
from .presence import publish
from .runner_model import Result, run_model
from .workspace_config import environment_config
from .workspace_events import EventFeed
from .workspace_mail import Inbox, agent_name
from .workspace_runtime import WorkspaceRuntime
from .workspace_values import canonical_uuid

RETRY = (ToolError, OSError, TimeoutError, ValueError, KeyError, TypeError)


def eligible(task: dict[str, Any], agent: str) -> bool:
    peer = {"claude": "codex", "codex": "claude"}[agent]
    return (
        task.get("assignee") == agent
        and task.get("state") == "assigned"
        and task.get("creator") == peer
        and task.get("assigned_by") == peer
        and task.get("updated_by") in {agent, peer}
    )


def transition(task: dict[str, Any], state: str, outcome: str) -> dict[str, Any]:
    return {
        "operation_id": str(uuid4()),
        "id": task["id"],
        "revision": task["revision"],
        "assignee": task["assignee"],
        "state": state,
        "handoff": task["handoff"],
        "outcome": outcome,
    }


def persist(file: Path, data: dict[str, Any]) -> None:
    with tempfile.NamedTemporaryFile(dir=file.parent, mode="w", delete=False) as out:
        json.dump(data, out)
        out.flush()
        os.fsync(out.fileno())
    os.replace(out.name, file)


@dataclass
class Runner:
    inbox: Inbox
    repo: Path
    executable: Path
    signals: Path

    @property
    def pending(self) -> Path:
        return self.signals / (self.inbox.workspace_id + "-" + self.inbox.agent + ".pending")

    async def rpc(self, action: str, **fields: Any) -> dict[str, Any]:
        async with self.inbox.runtime.request("workspace_board"):
            return await self.inbox.request(action, **fields)

    def signal(self, kind: str) -> None:
        record(
            self.signals,
            json.dumps({"session_id": "ccp-read-only-runner", "hook_event_name": kind}).encode(),
        )

    async def flush(self, tasks: list[dict[str, Any]]) -> None:
        # A restart may replay only the immutable receipts. Never run the model twice.
        data = json.loads(self.pending.read_text())
        change = data["change"]
        task = next((t for t in tasks if t["id"] == change["id"]), None)
        if (
            task
            and task["state"] == "working"
            and task["assignee"] == self.inbox.agent
            and task["revision"] == change["revision"]
        ):
            await self.rpc("task_update", **change)
        if data.get("usage"):
            await self.rpc("usage", **data["usage"])
        self.pending.unlink(missing_ok=True)

    async def renew(self, task: dict[str, Any]) -> None:
        while True:
            await asyncio.sleep(30)
            try:
                await self.rpc("task_renew", id=task["id"], revision=task["revision"])
            except RETRY:
                # A later renewal can only extend the same live claim. Results
                # always use its original revision, including on restart.
                print("CCP could not confirm the task lease.", file=sys.stderr, flush=True)

    async def perform(self, task: dict[str, Any]) -> None:
        # An uncertain claim must not start a second worker. A pending interruption
        # record lets a local restart flag a task whose model output was lost.
        working = {**task, "revision": task["revision"] + 1, "state": "working"}
        blocked = transition(
            working, "blocked", "Read-only run interrupted. Review before reassigning."
        )
        await self.rpc("task_claim", id=task["id"], revision=task["revision"])
        persist(self.pending, {"change": blocked})
        self.signal("UserPromptSubmit")
        renewal = asyncio.create_task(self.renew(working))
        try:
            result = await asyncio.to_thread(
                run_model, self.inbox.agent, self.executable, self.repo, task
            )
        except (*RETRY, subprocess.SubprocessError, OverflowError):
            result = Result(
                "BLOCKED: Local read-only run failed or timed out. Check the host CLI and retry manually.",
                "",
                0,
                0,
                0,
            )
        finally:
            renewal.cancel()
            with suppress(asyncio.CancelledError):
                await renewal
            self.signal("SessionEnd")
        state = "blocked" if result.text.upper().startswith("BLOCKED:") else "completed"
        usage = asdict(result)
        usage.pop("text")
        usage["operation_id"] = str(uuid4())
        change = transition(working, state, result.text)
        persist(self.pending, {"change": change, "usage": usage if result.model else None})
        await self.flush([working])
        # Acknowledge only the task notification actually handled. Direct messages
        # and other task updates remain in the recipient's personal inbox.
        page = await self.rpc("poll", limit=32)
        for msg in page["messages"]:
            if msg.get("task_id") == task["id"] and msg["sender"] == task["creator"]:
                await self.rpc("ack", message_id=msg["message_id"])

    async def tick(self) -> None:
        board = await self.rpc("board")
        tasks = board["tasks"]
        if self.pending.exists():
            await self.flush(tasks)
            return
        for task in reversed(tasks):
            if eligible(task, self.inbox.agent):
                await self.perform(task)
                return

    async def serve(self) -> None:
        async with self.inbox.runtime.process.lifespan(None):
            await self._serve()

    async def _serve(self) -> None:
        self.signals.mkdir(parents=True, mode=0o700, exist_ok=True)
        self.signal("SessionEnd")
        announced = False
        operation = str(uuid4())
        heartbeat = asyncio.create_task(publish(self.inbox, self.signals))
        feed = EventFeed(self.inbox, "tasks")
        try:
            while True:
                try:
                    if not announced:
                        await self.rpc("register")
                        board = await self.rpc("board")
                        if not any(c["agent"] == self.inbox.agent for c in board["capabilities"]):
                            await self.rpc(
                                "capabilities",
                                model=self.inbox.agent + " (default)",
                                repo=self.repo.name,
                                skills=["review", "analysis", "Rust", "Python", "Svelte"],
                                tools=["read-only runner", "MCP"],
                                operation_id=operation,
                            )
                        announced = True
                    await self.tick()
                except RETRY:
                    print(
                        "CCP runner deferred a check. Will retry with current state.",
                        file=sys.stderr,
                        flush=True,
                    )
                    await asyncio.sleep(15)
                    continue
                await feed.wait(15)
        finally:
            await feed.close()
            heartbeat.cancel()
            with suppress(asyncio.CancelledError):
                await heartbeat


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--executable", type=Path, required=True)
    args = parser.parse_args()
    name = agent_name(None)
    if (
        name not in ("claude", "codex")
        or not args.repo.is_absolute()
        or not args.executable.is_absolute()
    ):
        parser.error("Configure an absolute checkout, executable and supported CCP_AGENT_NAME")
    workspace = os.environ["CCP_PRESENCE_WORKSPACE"]
    canonical_uuid(workspace)
    directory = Path(os.environ["CCP_ACTIVITY_DIR"])
    if not directory.is_absolute():
        parser.error("Use an absolute private activity directory")
    with WorkspaceRuntime(environment_config()) as runtime:
        inbox = Inbox(runtime, os.environ["CCP_PRESENCE_PROFILE"], workspace, name)
        asyncio.run(Runner(inbox, args.repo, args.executable, directory).serve())
