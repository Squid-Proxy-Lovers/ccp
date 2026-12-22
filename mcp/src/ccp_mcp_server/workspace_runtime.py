# Cephalopod Coordination Protocol
# Copyright (C) 2026 Squid Proxy Lovers
# SPDX-License-Identifier: AGPL-3.0-or-later

"""Runtime-owned selection handles and directories, separate from MCP request state."""

from __future__ import annotations

import asyncio
import shutil
import tempfile
from collections.abc import AsyncIterator
from contextlib import asynccontextmanager
from contextvars import ContextVar
from dataclasses import dataclass, field
from pathlib import Path
from types import TracebackType
from typing import Any
from uuid import uuid4
from weakref import WeakValueDictionary

from fastmcp.exceptions import ToolError

from .workspace_config import WorkspaceConfig, load_config
from .workspace_process import WorkspaceProcess


@dataclass
class CallerSelection:
    directory: Path
    lock: asyncio.Lock = field(default_factory=asyncio.Lock)
    initialized: bool = False


@dataclass
class ProfileBinding:
    path: Path
    delivery_lock: asyncio.Lock
    generation: str = field(default_factory=lambda: uuid4().hex)
    active: int = 0


class WorkspaceRuntime:
    def __init__(self, config: WorkspaceConfig):
        self._temporary = tempfile.TemporaryDirectory(prefix="ccp-workspace-mcp-")
        self.root = Path(self._temporary.name)
        self._source = config.source
        self._reload = asyncio.Lock()
        # An in-flight request can still be collecting guidance for a path
        # removed and later restored. Share its lock while any binding lives.
        self._locks: WeakValueDictionary[Path, asyncio.Lock] = WeakValueDictionary()
        self.process = WorkspaceProcess(config.binary)
        self._handles: dict[str, str] = {}
        self._selections: dict[str, dict[str, CallerSelection]] = {}
        self._profiles: dict[str, ProfileBinding] = {}
        self._request: ContextVar[dict[str, ProfileBinding]] = ContextVar("workspace_profiles")
        self._replace(config.profiles)

    def __enter__(self) -> WorkspaceRuntime:
        return self

    def __exit__(
        self,
        _kind: type[BaseException] | None,
        _error: BaseException | None,
        _traceback: TracebackType | None,
    ) -> None:
        self._temporary.cleanup()

    def _replace(self, profiles: dict[str, Path]) -> None:
        updated: dict[str, ProfileBinding] = {}
        for alias, path in profiles.items():
            current = self._profiles.get(alias)
            if current is not None and str(current.path) == str(path):
                updated[alias] = current
            else:
                updated[alias] = ProfileBinding(path, self._locks.setdefault(path, asyncio.Lock()))
        if updated == self._profiles:
            return
        previous, self._profiles = self._profiles, updated
        self._retire(previous)

    def _retire(self, snapshot: dict[str, ProfileBinding]) -> None:
        for alias, binding in snapshot.items():
            if binding.active or self._profiles.get(alias) is binding:
                continue
            if self._selections.pop(binding.generation, None):
                # Cleanup cannot invalidate a completed write. Shutdown also
                # removes any remaining private directories under this root.
                shutil.rmtree(self.root / binding.generation, ignore_errors=True)

    async def _refresh(self, name: str) -> None:
        if self._source is None:
            return
        # Keep file IO off the event loop. Serialize reads with publication
        # so a slower previous read cannot roll back a newer mapping.
        async with self._reload:
            try:
                updated = await asyncio.to_thread(load_config, self._source, self.process.binary)
            except (OSError, ValueError):
                if name == "workspace_profiles":
                    raise ToolError(
                        "Cannot reload workspace configuration. Other tools still use the last valid profiles."
                    ) from None
            else:
                self._replace(updated.profiles)

    @asynccontextmanager
    async def request(self, name: str) -> AsyncIterator[None]:
        """Pin one validated mapping through the tool call and guidance delivery."""
        await self._refresh(name)
        snapshot = self._profiles
        token = self._request.set(snapshot)
        for binding in snapshot.values():
            binding.active += 1
        try:
            yield
        finally:
            self._request.reset(token)
            for binding in snapshot.values():
                binding.active -= 1
            if snapshot is not self._profiles:
                self._retire(snapshot)

    def aliases(self) -> list[str]:
        return sorted(self._request.get(self._profiles))

    def binding(self, alias: str) -> ProfileBinding:
        binding = self._request.get(self._profiles).get(alias)
        if binding is None:
            raise ToolError("unknown workspace profile alias; list the configured profiles")
        return binding

    def profile(self, alias: str) -> Path:
        return self.binding(alias).path

    async def run(self, alias: str, *arguments: str) -> Any:
        return await self.process.run(*arguments, "--profile", str(self.profile(alias)))

    async def content(
        self, alias: str, workspace: str, action: str, arguments: tuple[str, ...] = ()
    ) -> Any:
        return await self.process.run(
            "content",
            "--profile",
            str(self.profile(alias)),
            action,
            "--workspace-id",
            workspace,
            *arguments,
        )

    async def submit(self, alias: str, action: str, payload: bytes) -> Any:
        arguments = ("content", "--profile", str(self.profile(alias)), action)
        return await self.process.run_input(self.root, payload, arguments)

    async def control(self, alias: str, action: str, arguments: tuple[str, ...]) -> Any:
        return await self.process.run(
            "content",
            "--profile",
            str(self.profile(alias)),
            action,
            *arguments,
        )

    async def status(self, alias: str, action: str, arguments: tuple[str, ...]) -> Any:
        return await self.process.run(
            "status", "--profile", str(self.profile(alias)), action, *arguments
        )

    async def status_submit(self, alias: str, payload: bytes) -> Any:
        arguments = ("status", "--profile", str(self.profile(alias)), "mutate")
        return await self.process.run_input(self.root, payload, arguments)

    async def explicit_target(self, alias: str, workspace: str) -> Any:
        return await self.process.run(
            "selection",
            "--profile",
            str(self.profile(alias)),
            "target",
            "--workspace-id",
            workspace,
        )

    def open_selection(self) -> str:
        if len(self._handles) >= 64:
            raise ToolError("workspace selection budget is exhausted; restart the bridge")
        handle = str(uuid4())
        self._handles[handle] = uuid4().hex
        return handle

    def known_selection(self, handle: str | None) -> bool:
        return handle is not None and handle in self._handles

    def _scope(self, handle: str, alias: str) -> CallerSelection:
        generation = self.binding(alias).generation
        if handle not in self._handles:
            raise ToolError("unknown selection handle; open a new selection explicitly")
        selections = self._selections.setdefault(generation, {})
        if handle not in selections:
            directory = self.root / generation / self._handles[handle]
            selections[handle] = CallerSelection(directory)
        return selections[handle]

    async def selection(
        self, handle: str, alias: str, action: str, arguments: tuple[str, ...] = ()
    ) -> Any:
        scope = self._scope(handle, alias)
        prefix = ("selection", "--profile", str(self.profile(alias)))
        async with scope.lock:
            if not scope.initialized:
                try:
                    await self.process.run(*prefix, "init", "--selection-dir", str(scope.directory))
                    scope.initialized = True
                finally:
                    if not scope.initialized:
                        # Init can publish the empty database before cancellation.
                        # No selection update has run in this directory yet.
                        shutil.rmtree(scope.directory, ignore_errors=True)
                        scope.directory = scope.directory.with_name(uuid4().hex)
            return await self.process.run(
                *prefix, action, "--selection-dir", str(scope.directory), *arguments
            )
