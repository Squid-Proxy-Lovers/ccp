# Cephalopod Coordination Protocol
# Copyright (C) 2026 Squid Proxy Lovers
# SPDX-License-Identifier: AGPL-3.0-or-later

"""Post-success, bounded automatic guidance in model-visible MCP text content."""

from __future__ import annotations

import asyncio
from collections import OrderedDict
from contextlib import nullcontext
from typing import Any

from fastmcp.exceptions import ToolError
from fastmcp.server.middleware import CallNext, Middleware, MiddlewareContext
from mcp.types import TextContent

from .workspace_delivery_values import (
    DeliveryTarget,
    append_source_rows,
    caller_handle,
    delivery,
    encoded,
    stamp,
    targets,
)
from .workspace_guidance import check
from .workspace_runtime import WorkspaceRuntime
from .workspace_values import object_result

_LOCAL = {
    "workspace_profiles",
    "workspace_selection_open",
    "workspace_guidance",
    "workspace_templates",
}
_WARNING = (
    "Current CCP guidance is unavailable or incomplete; previously returned guidance may be stale. "
    "The primary operation result is unchanged. Use workspace_guidance to refresh explicitly; "
    "do not retry a mutation to refresh guidance."
)


class WorkspaceDeliveryMiddleware(Middleware):
    def __init__(self, runtime: WorkspaceRuntime, *, timeout: float = 10, budget: int = 256 * 1024):
        self.runtime = runtime
        self.timeout = timeout
        self.budget = budget
        self._stamps: OrderedDict[tuple[str, ...], str] = OrderedDict()

    async def on_call_tool(
        self, context: MiddlewareContext[Any], call_next: CallNext[Any, Any]
    ) -> Any:
        async with self.runtime.request(context.message.name):
            return await self._call(context, call_next)

    async def _call(self, context: MiddlewareContext[Any], call_next: CallNext[Any, Any]) -> Any:
        # Primary errors/cancellation propagate. Guidance must never retry or
        # turn a successfully committed primary operation into a tool error.
        result = await call_next(context)
        name = context.message.name
        if name in _LOCAL or getattr(result, "is_error", False):
            return result
        arguments = context.message.arguments or {}
        if name == "workspace_apply_template" and arguments["request"].get("dry_run") is True:
            return result
        target = DeliveryTarget(str(arguments.get("profile", "")), None, [])
        try:
            profile = arguments.get("via_profile") if name == "workspace_entry_resolve" else None
            target = DeliveryTarget(
                profile or target.profile,
                caller_handle(arguments),
                targets(name, object_result(result.structured_content)),
            )
            return await asyncio.wait_for(self._deliver(target, result), self.timeout)
        except (ToolError, ValueError, asyncio.TimeoutError):
            payload = self._envelope(target, "unavailable", [])
            payload["warning"] = _WARNING
            text = TextContent(type="text", text=encoded({"_ccp_guidance": payload}))
        result.content = [*result.content, text]
        return result

    async def _deliver(self, target: DeliveryTarget, result: Any) -> Any:
        # Calls without a handle always emit the full snapshot. They share no
        # emission history and need not queue behind another caller's reads.
        lock = self.runtime.binding(target.profile).delivery_lock
        async with lock if target.handle is not None else nullcontext():
            text, updates = await self._prepare(target)
            result.content = [*result.content, text]
            self._remember(updates)
            return result

    def _remember(self, updates: list[tuple[tuple[str, ...], str]]) -> None:
        # No await between SDK handoff preparation and stamps. This does not
        # attest network receipt, model consumption or compliance with prose.
        for key, value in updates:
            self._stamps[key] = value
            self._stamps.move_to_end(key)
            if len(self._stamps) > 4096:
                self._stamps.popitem(last=False)

    def _envelope(
        self, target: DeliveryTarget, status: str, boards: list[dict[str, Any]]
    ) -> dict[str, Any]:
        return {
            "format": 1,
            "status": status,
            "precedence": "global_first",
            "workspace_ids": target.workspaces,
            "boards": boards,
        }

    async def _prepare(
        self, target: DeliveryTarget
    ) -> tuple[TextContent, list[tuple[tuple[str, ...], str]]]:
        rows: list[dict[str, Any]] = []
        scopes: list[str | None] = list(target.workspaces) or [None]
        for workspace in scopes:
            args = () if workspace is None else ("--workspace-id", workspace)
            value = await self.runtime.run(target.profile, "guidance", "--delivery-context", *args)
            append_source_rows(rows, delivery(value, workspace))
        boards, updates = self._changes(target, rows)
        payload = self._envelope(target, "current", boards)
        text = encoded({"_ccp_guidance": payload})
        check(len(text.encode("ascii")) <= self.budget)
        return TextContent(type="text", text=text), updates

    def _changes(
        self, target: DeliveryTarget, rows: list[dict[str, Any]]
    ) -> tuple[list[dict[str, Any]], list[tuple[tuple[str, ...], str]]]:
        if not self.runtime.known_selection(target.handle):
            return rows, []
        generation = self.runtime.binding(target.profile).generation
        boards: list[dict[str, Any]] = []
        updates: list[tuple[tuple[str, ...], str]] = []
        for row in rows:
            context, board = row["context"], row["board"]
            key = (
                target.handle or "",
                generation,
                context["instance_id"],
                context["client_id"],
                context["credential_id"],
                board["scope"].get("workspace_id", ""),
                context["workspace_grant_id"] or "",
            )
            value = stamp(board)
            if self._stamps.get(key) != value:
                boards.append(row)
            updates.append((key, value))
        return boards, updates
