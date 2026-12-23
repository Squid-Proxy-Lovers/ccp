# SPDX-License-Identifier: AGPL-3.0-or-later
"""Opt-in, workspace-pinned heartbeats for the lifetime of a stdio bridge."""

from __future__ import annotations

import asyncio
import os
import sys
from collections.abc import AsyncIterator, Callable
from contextlib import AbstractAsyncContextManager, asynccontextmanager, suppress
from pathlib import Path

from fastmcp.exceptions import ToolError

from .activity import current
from .workspace_mail import Inbox, agent_name
from .workspace_runtime import WorkspaceRuntime
from .workspace_values import canonical_uuid

INTERVAL = 30
CHECK_SECONDS = 2


async def publish(inbox: Inbox, directory: Path | None) -> None:
    loop = asyncio.get_running_loop()
    previous = ""
    due = loop.time()
    unavailable = False
    while True:
        state = await asyncio.to_thread(current, directory)
        if previous != state or loop.time() >= due:
            try:
                async with inbox.runtime.request("workspace_presence"):
                    await inbox.request("heartbeat", state=state)
            except (ToolError, OSError, TimeoutError, ValueError):
                if not unavailable:
                    print(
                        "CCP presence unavailable. Check profile, name and workspace grant.",
                        file=sys.stderr,
                    )
                unavailable = True
            else:
                unavailable = False
            previous = state
            due = loop.time() + INTERVAL
        await asyncio.sleep(CHECK_SECONDS)


def lifespan(runtime: WorkspaceRuntime) -> Callable[[object], AbstractAsyncContextManager[None]]:
    @asynccontextmanager
    async def start(server: object) -> AsyncIterator[None]:
        async with runtime.process.lifespan(server):
            profile = os.environ.get("CCP_PRESENCE_PROFILE")
            workspace = os.environ.get("CCP_PRESENCE_WORKSPACE")
            location = os.environ.get("CCP_ACTIVITY_DIR")
            if not profile or not workspace:
                yield
                return
            canonical_uuid(workspace)
            inbox = Inbox(runtime, profile, workspace, agent_name(None))
            directory = Path(location) if location else None
            if directory and not directory.is_absolute():
                raise ValueError("CCP_ACTIVITY_DIR must be absolute")
            task = asyncio.create_task(publish(inbox, directory))
            try:
                yield
            finally:
                task.cancel()
                with suppress(asyncio.CancelledError):
                    await task

    return start
