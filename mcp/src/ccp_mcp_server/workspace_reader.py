# Cephalopod Coordination Protocol
# Copyright (C) 2026 Squid Proxy Lovers
# SPDX-License-Identifier: AGPL-3.0-or-later

"""Short-lived private stdio readers for repeated workspace MCP calls."""

from __future__ import annotations

import asyncio
import contextlib
import itertools
import json
from collections.abc import AsyncIterator
from pathlib import Path
from typing import Any

from anyio import CancelScope
from fastmcp.exceptions import ToolError

MAX_CHILDREN = 8
# Idle HTTPS connections take a server slot. Release them before the server's
# ten-second header timeout, and keep at most one per profile, two in total.
IDLE_SECONDS = 4
MAX_IDLE = 2
_REQUEST_IDS = itertools.count(1)
_READS = {
    "content": {
        "shelves",
        "archived-shelves",
        "shelf-state",
        "books",
        "shelf",
        "book",
        "entries",
        "entry",
        "history",
        "native-history",
    },
    "selection": {"resolve", "target"},
    "status": {"get", "list"},
}


def read_profile(args: tuple[str, ...]) -> str | None:
    """Only the bridge's fixed read argument layouts are eligible."""
    match args:
        case ("workspaces" | "guidance", *_, "--profile", profile):
            return profile
        case (area, "--profile", profile, action, *_) if action in _READS.get(area, set()):
            return profile
        case _:
            return None


async def stop_child(process: asyncio.subprocess.Process) -> None:
    if process.returncode is None:
        with contextlib.suppress(ProcessLookupError):
            process.kill()
    # Drain a full stdout pipe after killing the child. Otherwise wait() can
    # block forever while the asyncio stream is paused at its buffer limit.
    with CancelScope(shield=True):
        await process.communicate()


async def launch(
    binary: Path, arguments: tuple[str, ...], *, reader: bool = False
) -> asyncio.subprocess.Process:
    # Shield creation so cancellation cannot lose a child before we get its handle.
    task = asyncio.create_task(
        asyncio.create_subprocess_exec(
            str(binary),
            "workspace",
            *arguments,
            stdin=asyncio.subprocess.PIPE if reader else asyncio.subprocess.DEVNULL,
            stdout=asyncio.subprocess.PIPE,
            stderr=asyncio.subprocess.DEVNULL,
        )
    )
    try:
        return await asyncio.shield(task)
    except (OSError, ValueError):
        raise ToolError("unable to start the configured workspace client") from None
    except asyncio.CancelledError:
        # An MCP cancellation scope can keep cancelling every await. Finish
        # taking ownership and reaping the child before releasing its slot.
        with CancelScope(shield=True):
            try:
                process = await task
            except (OSError, ValueError):
                raise asyncio.CancelledError from None
            await stop_child(process)
        raise


async def frame(process: asyncio.subprocess.Process, limit: int) -> bytes:
    if process.stdout is None:
        raise ValueError
    data = bytearray()
    while True:
        chunk = await process.stdout.read(min(65536, limit + 1 - len(data)))
        if not chunk or len(data) + len(chunk) > limit:
            raise ValueError
        data.extend(chunk)
        if b"\n" in chunk:
            if not data.endswith(b"\n") or data.count(b"\n") != 1:
                raise ValueError
            return bytes(data)


def executable_version(binary: Path) -> tuple[int, ...]:
    # A standalone upgrade can atomically replace the client at the same path.
    try:
        info = binary.stat()
    except (OSError, ValueError):
        raise ToolError("unable to start the configured workspace client") from None
    return (info.st_dev, info.st_ino, info.st_mode, info.st_size, info.st_mtime_ns)


class ReadPool:
    """Each borrowed child serves exactly one caller until its response is complete."""

    def __init__(self, binary: Path):
        self.binary = binary
        self._idle: dict[str, tuple[asyncio.subprocess.Process, asyncio.TimerHandle]] = {}
        self._closing: set[asyncio.Task[None]] = set()
        self._busy = 0
        self._legacy = False
        self._mail_supported: bool | None = None
        self._version: tuple[int, ...] | None = None
        self._closed = False

    def _take(self, profile: str) -> asyncio.subprocess.Process:
        process, timer = self._idle.pop(profile)
        timer.cancel()
        return process

    def _expire(self, profile: str) -> None:
        process = self._take(profile)
        task = asyncio.create_task(stop_child(process))
        self._closing.add(task)
        task.add_done_callback(self._closing.discard)

    async def close(self) -> None:
        self._closed = True
        for profile in list(self._idle):
            self._expire(profile)
        if self._closing:
            with CancelScope(shield=True):
                await asyncio.shield(asyncio.gather(*self._closing))

    async def _prepare(
        self, profile: str | None, version: tuple[int, ...]
    ) -> asyncio.subprocess.Process | None:
        # A one-shot command also occupies one of the eight child slots.
        if profile is not None and profile in self._idle:
            child = self._take(profile)
            if child.returncode is None:
                return child
            await stop_child(child)
        elif self._busy + len(self._idle) > MAX_CHILDREN:
            await stop_child(self._take(next(iter(self._idle))))
        if profile is None or self._legacy:
            return None
        child = await launch(self.binary, ("mcp-read", "--profile", profile), reader=True)
        # Older clients exit before the greeting. No request has been sent yet.
        ready = False
        try:
            greeting = await child.stdout.readline() if child.stdout is not None else b""
            ready = greeting in {b"CCP-READ/2\n", b"CCP-READ/3\n"}
            if ready and self._version == version:
                self._mail_supported = greeting == b"CCP-READ/3\n"
            if ready:
                return child
            if self._version == version:
                self._legacy = True
            return None
        finally:
            if not ready:
                await stop_child(child)

    def _store(self, profile: str, process: asyncio.subprocess.Process) -> bool:
        if self._closed or profile in self._idle:
            return False
        if len(self._idle) >= MAX_IDLE:
            # Borrow removes an entry, so insertion order is last use order.
            self._expire(next(iter(self._idle)))
        timer = asyncio.get_running_loop().call_later(IDLE_SECONDS, self._expire, profile)
        self._idle[profile] = process, timer
        return True

    @contextlib.asynccontextmanager
    async def slot(
        self, profile: str | None, *, mail: bool = False
    ) -> AsyncIterator[asyncio.subprocess.Process | None]:
        version = executable_version(self.binary)
        if version != self._version:
            self._version = version
            self._legacy = False
            self._mail_supported = None
            for path in list(self._idle):
                self._expire(path)
        self._busy += 1
        child = None
        try:
            if mail and self._mail_supported is False:
                profile = None
            child = await self._prepare(profile, version)
            # Version 2 can still serve all original reads. For mail, fall
            # back before sending any frame and keep the child budget intact.
            if (
                mail
                and child is not None
                and (version != self._version or not self._mail_supported)
            ):
                await stop_child(child)
                child = None
            yield child
            if (
                child is not None
                and profile is not None
                and version == self._version
                and self._store(profile, child)
            ):
                child = None
        finally:
            self._busy -= 1
            if child is not None:
                await stop_child(child)


async def query(process: asyncio.subprocess.Process, args: tuple[str, ...], limit: int) -> Any:
    # Only the initial greeting may fall back to a legacy invocation. Even a
    # read can cause renewal, so never replay a request after writing to stdin.
    request_id = next(_REQUEST_IDS)
    request = json.dumps([request_id, args]).encode("ascii") + b"\n"
    if process.stdin is None or len(request) > 65536:
        raise ValueError
    process.stdin.write(request)
    await process.stdin.drain()
    prefix = f"{request_id} ".encode("ascii")
    reply = await frame(process, limit + len(prefix))
    if not reply.startswith(prefix):
        raise ValueError
    result = json.loads(reply[len(prefix) :])
    if result is None:
        raise ToolError("workspace request refused; inspect selection or use the CLI for details")
    expected = list if args[0] == "selection" and args[3] == "resolve" else dict
    if not isinstance(result, expected):
        raise ValueError
    return result
