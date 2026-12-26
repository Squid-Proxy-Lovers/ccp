# Cephalopod Coordination Platform
# Copyright (C) 2026 Squid Proxy Lovers
# SPDX-License-Identifier: AGPL-3.0-or-later

"""Offline template discovery and private submissions to the Rust renderer."""

from __future__ import annotations

import re
from typing import Any
from uuid import UUID

from fastmcp.exceptions import ToolError
from pydantic import BaseModel, Field

from .workspace_payload import encode_request
from .workspace_runtime import WorkspaceRuntime
from .workspace_values import canonical_uuid, object_result


def builtin_name(value: Any) -> None:
    if not isinstance(value, str) or not re.fullmatch("[a-z][a-z0-9-]{0,63}", value):
        raise ToolError("choose a built-in template name from workspace_templates")


class TemplateRequest(BaseModel, extra="forbid", strict=True, hide_input_in_errors=True):
    workspace_id: str
    name: str | None = Field(default=None, description="Built-in name, exclusive with manifest.")
    manifest: dict[str, Any] | None = Field(
        default=None, description="Inline version 1 JSON manifest, exclusive with name."
    )
    variables: dict[str, str] = Field(default_factory=dict)
    shelf_name: str | None = None
    dry_run: bool = False

    def payload(self) -> bytes:
        canonical_uuid(self.workspace_id)
        if UUID(self.workspace_id).int == 0:
            raise ToolError("template workspace UUID cannot be nil")
        if (self.name is None) == (self.manifest is None):
            raise ToolError("choose one built-in name or one inline manifest")
        if self.name is not None:
            builtin_name(self.name)
        if any(
            not re.fullmatch("[a-zA-Z0-9_]{1,64}", key) or not value.strip()
            for key, value in self.variables.items()
        ):
            raise ToolError("invalid template variable name or blank value")
        return encode_request(self.model_dump(exclude_none=True), 512 * 1024)


def validate_template_arguments(name: str, arguments: dict[str, Any] | None) -> None:
    if name == "workspace_templates":
        if arguments and set(arguments) - {"name"}:
            raise ToolError("template discovery accepts only a built-in name")
        if arguments and arguments.get("name") is not None:
            builtin_name(arguments["name"])
    elif name == "workspace_apply_template":
        if (
            not arguments
            or set(arguments) != {"profile", "request"}
            or not isinstance(arguments["profile"], str)
        ):
            raise ToolError("template application requires a profile alias and explicit request")
        TemplateRequest.model_validate(arguments["request"]).payload()


class WorkspaceTemplateTools:
    def __init__(self, runtime: WorkspaceRuntime):
        self.runtime = runtime

    async def workspace_templates(self, name: str | None = None) -> dict[str, Any]:
        """List built-ins offline or show one complete manifest by name."""
        if name is None:
            return object_result(await self.runtime.process.run("template", "list"))
        builtin_name(name)
        return object_result(await self.runtime.process.run("template", "show", name))

    async def workspace_apply_template(
        self, profile: str, request: TemplateRequest
    ) -> dict[str, Any]:
        """Preview offline with dry_run or create missing items at an explicit workspace UUID.

        Guidance remains a draft entry. To resume, repeat the same plan on the original profile.
        """
        args = ("template", "apply-request", "--profile", str(self.runtime.profile(profile)))
        payload = request.payload()
        try:
            result = object_result(
                await self.runtime.process.run_input(self.runtime.root, payload, args)
            )
            if (
                result.get("workspace_id") != request.workspace_id
                or result.get("dry_run") is not request.dry_run
                or (request.dry_run and not isinstance(result.get("plan"), dict))
                or (not request.dry_run and not isinstance(result.get("steps"), list))
            ):
                raise ToolError("unexpected template result")
        except ToolError:
            if request.dry_run:
                raise ToolError(
                    "preview failed, check the manifest and declared variables"
                ) from None
            raise ToolError(
                "template application unconfirmed, inspect the explicit workspace and pending "
                "entry metadata before resuming with the same plan and profile"
            ) from None
        return result
