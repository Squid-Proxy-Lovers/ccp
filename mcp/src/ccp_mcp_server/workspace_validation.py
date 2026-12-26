# Cephalopod Coordination Platform
# Copyright (C) 2026 Squid Proxy Lovers
# SPDX-License-Identifier: AGPL-3.0-or-later

"""Validate sensitive write arguments before SDK parsing and error logging."""

from typing import Any

from fastmcp.exceptions import ToolError, ValidationError
from fastmcp.server.middleware import CallNext, Middleware, MiddlewareContext

from .workspace_content import PAGE_LIMIT_MAX, WORKSPACE_PAGE_LIMIT_MAX, validate_limit
from .workspace_entry_request import validate_entry_arguments
from .workspace_guidance import validate_guidance_arguments
from .workspace_native import validate_native_arguments
from .workspace_status_request import validate_status_arguments
from .workspace_template import validate_template_arguments
from .workspace_write import validate_creation_arguments

_PAGED_TOOLS = {
    "workspace_shelves",
    "workspace_archived_shelves",
    "workspace_books",
    "workspace_entries",
    "workspace_history",
    "workspace_native_history",
    "workspace_status_messages",
}


def _validate_page_limit(name: str, arguments: dict[str, Any] | None) -> None:
    # Give callers the bounds before SDK parsing turns the failure into a
    # generic validation error. Never include submitted values in the message.
    if not arguments:
        return
    if name == "workspace_list" and "limit" in arguments:
        validate_limit(arguments["limit"], WORKSPACE_PAGE_LIMIT_MAX)
    elif name in _PAGED_TOOLS:
        query = arguments.get("query")
        if isinstance(query, dict) and "limit" in query:
            validate_limit(query["limit"], PAGE_LIMIT_MAX)


class WorkspaceValidationMiddleware(Middleware):
    async def on_call_tool(
        self, context: MiddlewareContext[Any], call_next: CallNext[Any, Any]
    ) -> Any:
        _validate_page_limit(context.message.name, context.message.arguments)
        try:
            validate_native_arguments(context.message.name, context.message.arguments)
            validate_guidance_arguments(context.message.name, context.message.arguments)
            validate_creation_arguments(context.message.name, context.message.arguments)
            validate_template_arguments(context.message.name, context.message.arguments)
            validate_entry_arguments(context.message.name, context.message.arguments)
            validate_status_arguments(context.message.name, context.message.arguments)
            return await call_next(context)
        except (ValueError, ValidationError):
            raise ToolError(
                "invalid workspace tool arguments; check the schema and original targets"
            ) from None
