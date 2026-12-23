# Cephalopod Coordination Protocol
# Copyright (C) 2026 Squid Proxy Lovers
# SPDX-License-Identifier: AGPL-3.0-or-later

"""Bounded asynchronous execution of the host-selected Rust workspace client."""

from __future__ import annotations

import asyncio
import contextlib
import json
from collections.abc import AsyncIterator
from pathlib import Path
from typing import Any

from anyio import fail_after
from fastmcp.exceptions import ToolError

from .workspace_reader import MAX_CHILDREN, ReadPool, launch, query, read_profile, stop_child
from .workspace_request import private_request


class OutputLimitError(RuntimeError):
    """A child exceeded its public JSON output budget."""


class WorkspaceProcess:
    def __init__(self, binary: Path, *, timeout: float = 60, output_limit: int = 1024 * 1024):
        self.binary = binary
        self.timeout = timeout
        self.output_limit = output_limit
        self.slots = asyncio.Semaphore(MAX_CHILDREN)
        self.event_slots = asyncio.Semaphore(2)
        self._pool: ReadPool | None = None
        self._sessions = 0

    @contextlib.asynccontextmanager
    async def lifespan(self, _server: object) -> AsyncIterator[None]:
        if self._pool is None:
            self._pool = ReadPool(self.binary)
        pool = self._pool
        self._sessions += 1
        try:
            yield
        finally:
            self._sessions -= 1
            if not self._sessions:
                self._pool = None
                await pool.close()

    async def run(self, *arguments: str) -> Any:
        async with self._slot():
            return await self._spawn(arguments)

    async def run_input(self, directory: Path, payload: bytes, arguments: tuple[str, ...]) -> Any:
        if not payload or len(payload) > 2 * 1024 * 1024:
            raise ToolError("workspace request exceeds its input budget")
        async with self._slot():
            try:
                with private_request(directory, payload) as path:
                    return await self._spawn((*arguments, "--request-file", str(path)))
            except OSError:
                raise ToolError("private workspace request staging or cleanup failed") from None

    @contextlib.asynccontextmanager
    async def _slot(self) -> AsyncIterator[None]:
        try:
            with fail_after(2):
                await self.slots.acquire()
        except TimeoutError:
            raise ToolError("workspace client is busy; retry the request") from None
        try:
            yield
        finally:
            self.slots.release()

    async def _spawn(self, arguments: tuple[str, ...]) -> Any:
        try:
            # Keep the deadline and the child in the same task. On Python 3.10
            # wait_for can return on cancellation before child cleanup finishes.
            with fail_after(self.timeout):
                return await self._execute(arguments)
        except (OutputLimitError, OSError):
            raise ToolError("workspace client timed out or exceeded its output budget") from None
        except (ValueError, RecursionError):
            raise ToolError("workspace client returned invalid JSON") from None

    async def _execute(self, arguments: tuple[str, ...]) -> Any:
        # mail-read is a bridge-only routing marker. Both the reader and
        # legacy one-shot clients receive the original private-file command.
        mail = (
            len(arguments) == 5
            and arguments[:2] == ("mail-read", "--profile")
            and arguments[3] == "--request-file"
        )
        if mail:
            arguments = ("mail", *arguments[1:])
        if self._pool is None:
            return await self._once(arguments)
        profile = arguments[2] if mail else read_profile(arguments)
        async with self._pool.slot(profile, mail=mail) as reader:
            if reader is None:
                return await self._once(arguments)
            return await query(reader, arguments, self._budget(arguments))

    async def _once(self, arguments: tuple[str, ...]) -> Any:
        process = await launch(self.binary, arguments)
        try:
            output = await self._read(process, self._budget(arguments))
        except (asyncio.CancelledError, OutputLimitError, OSError):
            await stop_child(process)
            raise
        if process.returncode != 0:
            raise ToolError(
                "workspace request refused; inspect selection or use the CLI for details"
            )
        try:
            return json.loads(output)
        except (ValueError, UnicodeError):
            raise ToolError("workspace client returned invalid JSON") from None

    def _budget(self, arguments: tuple[str, ...]) -> int:
        if (
            len(arguments) >= 4
            and arguments[0] == "content"
            and arguments[1] == "--profile"
            and arguments[3] in {"entry", "native-history"}
        ):
            return 4 * 1024 * 1024
        return self.output_limit

    async def _read(self, process: asyncio.subprocess.Process, limit: int) -> bytes:
        if process.stdout is None:
            raise OutputLimitError("missing stdout")
        chunks: list[bytes] = []
        size = 0
        while chunk := await process.stdout.read(64 * 1024):
            size += len(chunk)
            if size > limit:
                raise OutputLimitError("output budget exceeded")
            chunks.append(chunk)
        await process.wait()
        return b"".join(chunks)
