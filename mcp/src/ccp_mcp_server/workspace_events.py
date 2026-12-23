# SPDX-License-Identifier: AGPL-3.0-or-later
"""One bounded event stream per watcher. Only authenticated reads deliver data."""

from __future__ import annotations

import asyncio
import json
from typing import TYPE_CHECKING, Literal

from fastmcp.exceptions import ToolError

from .workspace_reader import launch, stop_child

if TYPE_CHECKING:
    from .workspace_mail import Inbox


class EventFeed:
    def __init__(
        self, inbox: Inbox, topic: Literal["tasks", "messages", "status", "board", "content"]
    ):
        self.inbox = inbox
        self.topic = topic
        self.child: asyncio.subprocess.Process | None = None
        self.retry_at = 0.0
        self.started: float | None = None

    async def close(self) -> None:
        if self.child is not None:
            child, self.child = self.child, None
            self.started = None
            try:
                await stop_child(child)
            finally:
                self.inbox.runtime.process.event_slots.release()

    async def _connect(self) -> None:
        process = self.inbox.runtime.process
        args = (
            "events",
            "--profile",
            str(self.inbox.runtime.profile(self.inbox.profile)),
            "--workspace-id",
            self.inbox.workspace_id,
            "--agent",
            self.inbox.agent,
            "--topic",
            self.topic,
        )
        if process.event_slots.locked():
            raise ToolError("event slots busy")
        await process.event_slots.acquire()
        try:
            self.child = await launch(process.binary, args)
        finally:
            if self.child is None:
                process.event_slots.release()

    async def _notice(self) -> str:
        if self.child is None:
            await self._connect()
        if self.child is None or self.child.stdout is None:
            raise ToolError("event stream unavailable")
        line = await self.child.stdout.readline()
        if not line or len(line) > 256:
            raise ToolError("event stream closed")
        item = json.loads(line)
        if not isinstance(item, dict) or item.get("kind") not in ("sync", "ping", self.topic):
            raise ToolError("invalid event")
        if self.started is None:
            self.started = asyncio.get_running_loop().time()
        return str(item["kind"])

    async def wait(self, fallback: float, *, deadline: float | None = None) -> str:
        """Re-read after sync, notification, disconnect or a bounded safety interval."""
        loop = asyncio.get_running_loop()
        end = deadline if deadline is not None else loop.time() + 60
        if loop.time() < self.retry_at:
            await asyncio.sleep(min(fallback, max(0, end - loop.time())))
            return "poll"
        while loop.time() < end:
            try:
                wait = min(25.0 if self.child else 6.0, end - loop.time())
                kind = await asyncio.wait_for(self._notice(), wait)
                if kind != "ping":
                    return kind
            except (ToolError, OSError, asyncio.TimeoutError, ValueError, RecursionError):
                if loop.time() >= end:
                    # The safety read leaves a healthy stream open.
                    return "poll"
                # Healthy streams rotate on the server. Immediately subscribe
                # again, then reconcile. Throttle refused or flapping streams.
                rotate = self.started is not None and loop.time() - self.started >= 5
                await self.close()
                if rotate:
                    continue
                self.retry_at = loop.time() + max(5, fallback)
                await asyncio.sleep(min(fallback, max(0, end - loop.time())))
                return "poll"
        return "poll"
