# SPDX-License-Identifier: AGPL-3.0-or-later
"""Connect coding hosts to an explicitly selected, enrolled CCP profile."""

from __future__ import annotations

import argparse
import asyncio
import json
import os
import re
import shutil
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path
from typing import Any
from uuid import UUID

from .agent_formats import HOSTS, TEXT, render
from .workspace_config import WorkspaceConfig, unique_object

MAX_JSON = 4 * 1024 * 1024


class SetupError(ValueError):
    """Safe to show without leaking profile, stdin or configuration contents."""


@dataclass(frozen=True)
class Launch:
    profile: Path
    client: Path
    alias: str
    agent: str
    workspace: str | None
    team: bool

    def argv(self) -> list[str]:
        # Bind to this installation even when a GUI host starts with a minimal
        # PATH or from a repository containing unrelated Python modules.
        args = [
            sys.executable,
            "-I",
            "-m",
            "ccp_mcp_server.agent_hosts",
            "serve",
            "--profile-dir",
            str(self.profile),
            "--client",
            str(self.client),
            "--alias",
            self.alias,
            "--agent",
            self.agent,
        ]
        if self.workspace:
            args.extend(("--workspace-id", self.workspace))
        if self.team:
            args.append("--team")
        return args

    def environment(self, *, heartbeat: bool) -> None:
        # A parent process may itself be an agent in a different workspace.
        for key in ("CCP_PRESENCE_PROFILE", "CCP_PRESENCE_WORKSPACE", "CCP_ACTIVITY_DIR"):
            os.environ.pop(key, None)
        os.environ["CCP_AGENT_NAME"] = self.agent
        if heartbeat and self.workspace:
            os.environ["CCP_PRESENCE_PROFILE"] = self.alias
            os.environ["CCP_PRESENCE_WORKSPACE"] = self.workspace


def launch(args: argparse.Namespace) -> Launch:
    client = args.client or shutil.which("ccp-client")
    if not client:
        raise SetupError("Supply --client or put ccp-client on PATH")
    binary = Path(client).expanduser().absolute()
    profile = Path(args.profile_dir).expanduser().absolute()
    if not binary.is_file() or not os.access(binary, os.X_OK) or not profile.is_dir():
        raise SetupError("Check the client executable and enrolled profile directory")
    if not all(s.isprintable() for s in (str(binary), str(profile), sys.executable)):
        raise SetupError("Unsupported control characters in paths")
    agent = args.agent or getattr(args, "host", None)
    if not agent or not re.fullmatch(r"[A-Za-z0-9_.][A-Za-z0-9_.-]{0,63}", agent):
        raise SetupError(
            "Supply an agent name with 1 to 64 letters, digits, dots, dashes or underscores"
        )
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,63}", args.alias):
        raise SetupError("Invalid profile alias")
    if args.workspace_id is not None:
        try:
            canonical = str(UUID(args.workspace_id))
        except ValueError:
            canonical = ""
        if not canonical or canonical != args.workspace_id:
            raise SetupError("Use a canonical workspace UUID")
    return Launch(profile, binary, args.alias, agent, args.workspace_id, args.team)


def private_file(path: Path, data: bytes) -> None:
    with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "wb") as stream:
        stream.write(data)


def merge_config(path: Path, text: str) -> None:
    """Merge one new JSON server into an ordinary file. Never replace an existing definition."""
    if path.is_symlink() or not path.is_file() or path.stat().st_size > MAX_JSON:
        raise SetupError("Use a regular JSON file of at most 4 MiB")
    original = path.read_bytes()
    target = json.loads(original, object_pairs_hook=unique_object)
    if not isinstance(target, dict):
        raise SetupError("Expected a JSON object")
    root = target
    addition = json.loads(text)
    while True:
        key, value = next(iter(addition.items()))
        if key not in target:
            target[key] = value
            break
        if target[key] == value:
            return
        if not isinstance(target[key], dict) or not isinstance(value, dict) or len(value) != 1:
            raise SetupError("Config entry already exists or conflicts")
        target, addition = target[key], value
    updated = (json.dumps(root, ensure_ascii=False, allow_nan=False, indent=2) + "\n").encode()
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as out:
        tmp = Path(out.name)
        out.write(updated)
    try:
        private_file(path.with_name(path.name + ".before-ccp"), original)
        if path.is_symlink() or path.read_bytes() != original:
            raise SetupError("Configuration changed during setup")
        os.replace(tmp, path)
    finally:
        tmp.unlink(missing_ok=True)


def configure(args: argparse.Namespace, spec: Launch) -> None:
    if not re.fullmatch(r"[A-Za-z0-9_-]{1,48}", args.name):
        raise SetupError("Invalid MCP server name")
    style = HOSTS[args.host].style
    text = render(style, args.name, spec.argv())
    if args.merge:
        if style in TEXT or style == "params":
            raise SetupError("For this format use config without --merge")
        merge_config(args.merge, text)
    elif args.output:
        private_file(args.output, text.encode())
    else:
        print(text, end="")


def read_arguments() -> dict[str, Any]:
    raw = sys.stdin.buffer.read(MAX_JSON + 1)
    if len(raw) > MAX_JSON:
        raise SetupError("Input too large")
    value = json.loads(raw, object_pairs_hook=unique_object)
    if not isinstance(value, dict):
        raise SetupError("Expected a JSON object on stdin")
    return value


async def check_access(client: Any, spec: Launch, count: int) -> dict[str, Any]:
    cursor = None
    scanned = 0
    for _ in range(100):
        page = await client.call_tool(
            "workspace_list",
            {"profile": spec.alias, "limit": 500, "after": cursor},
            raise_on_error=False,
        )
        if page.is_error or not isinstance(page.structured_content, dict):
            raise SetupError("Workspace discovery failed. Check enrollment and connectivity")
        rows = page.structured_content["workspaces"]
        scanned += len(rows)
        if not spec.workspace or any(item["id"] == spec.workspace for item in rows):
            break
        cursor = page.structured_content.get("next_cursor")
        if not cursor:
            raise SetupError("Workspace unavailable to this profile")
    else:
        raise SetupError("Reached the workspace discovery page limit")
    return {
        "agent": spec.agent,
        "tools": count,
        "profile": spec.alias,
        "workspaces_scanned": scanned,
        "ok": True,
    }


def input_schema(tool: Any) -> dict[str, Any]:
    # MCP SDK v2 uses snake case. Older versions expose the wire spelling.
    schema: dict[str, Any] = (
        tool.input_schema if hasattr(tool, "input_schema") else tool.inputSchema
    )
    return schema


async def invoke(server: Any, spec: Launch, args: argparse.Namespace) -> dict[str, Any]:
    from fastmcp import Client

    async with Client(server) as client:
        tools = {tool.name: tool for tool in await client.list_tools()}
        if args.action == "check":
            return await check_access(client, spec, len(tools))
        # A fresh one-shot process cannot preserve a selection handle.
        for name in (
            "workspace_selection_open",
            "workspace_selection",
            "workspace_select",
            "workspace_resolve",
        ):
            tools.pop(name, None)
        if args.action == "schema":
            return {
                name: {"description": t.description, "inputSchema": input_schema(t)}
                for name, t in tools.items()
            }
        if args.tool not in tools:
            raise SetupError("Unknown workspace tool")
        fields = read_arguments()
        properties = input_schema(tools[args.tool]).get("properties", {})
        if "profile" in properties:
            fields.setdefault("profile", spec.alias)
        if "scope" in properties and spec.workspace:
            fields.setdefault("scope", {"workspace_id": spec.workspace})
        reply = await client.call_tool(args.tool, fields, raise_on_error=False)
        if reply.is_error:
            raise SetupError("Tool failed. Check schema, scope and permissions before retrying")
        return {
            "result": reply.structured_content,
            "content": [item.model_dump(mode="json", exclude_none=True) for item in reply.content],
        }


def execute(args: argparse.Namespace, spec: Launch) -> None:
    from .workspace import build_server
    from .workspace_runtime import WorkspaceRuntime

    spec.environment(heartbeat=args.action == "serve")
    with WorkspaceRuntime(WorkspaceConfig(spec.client, {spec.alias: spec.profile})) as runtime:
        hint = f"Use profile {spec.alias} and agent {spec.agent}. "
        if spec.workspace:
            hint += f"Your presence workspace is {spec.workspace}. "
        server = build_server(runtime, team=spec.team, host_hint=hint)
        if args.action == "serve":
            server.run(transport="stdio")
        else:
            print(json.dumps(asyncio.run(invoke(server, spec, args)), allow_nan=False))


def parser() -> argparse.ArgumentParser:
    root = argparse.ArgumentParser(prog="ccp-agents", description=__doc__)
    sub = root.add_subparsers(dest="action", required=True)
    sub.add_parser("list", help="Show supported coding hosts and configuration locations")
    shared = argparse.ArgumentParser(add_help=False)
    shared.add_argument("--profile-dir", required=True, help="One enrolled CCP profile directory")
    shared.add_argument("--client", help="Client executable (default ccp-client on PATH)")
    shared.add_argument("--alias", default="mail", help="Profile alias exposed to the agent")
    shared.add_argument(
        "--agent", help="Unique inbox name (config defaults to the host identifier)"
    )
    shared.add_argument(
        "--workspace-id",
        help="Workspace UUID for automatic presence on serve and default call scope",
    )
    shared.add_argument("--team", action="store_true", help="Smaller coordination tool set")
    config = sub.add_parser(
        "config", parents=[shared], help="Generate one host's stdio configuration"
    )
    config.add_argument("host", choices=sorted(HOSTS))
    config.add_argument("--name", default="ccp")
    output = config.add_mutually_exclusive_group()
    output.add_argument("--output", type=Path, help="Create a new private file")
    output.add_argument(
        "--merge", type=Path, help="Add to an existing strict JSON file with a private backup"
    )
    sub.add_parser("serve", parents=[shared], help="Run the MCP stdio server")
    sub.add_parser("check", parents=[shared], help="Check MCP discovery without registering")
    sub.add_parser("schema", parents=[shared], help="Print tool schemas for a custom harness")
    call = sub.add_parser(
        "call", parents=[shared], help="Invoke one MCP tool with a JSON object on stdin"
    )
    call.add_argument("tool")
    return root


def main() -> None:
    args = parser().parse_args()
    if args.action == "list":
        for name, host in sorted(HOSTS.items()):
            print(f"{name:18} {host.location}")
        return
    try:
        spec = launch(args)
        if args.action == "config":
            configure(args, spec)
        else:
            execute(args, spec)
        return
    except SetupError as exc:
        message = str(exc)
    except FileExistsError:
        message = "Output or .before-ccp backup already exists. Choose a new destination"
    except (ValueError, RecursionError):
        message = "Invalid input. Use strict JSON with unique keys for --merge and call"
    except OSError:
        message = "Check the client, directory paths and file permissions"
    print(message, file=sys.stderr)
    raise SystemExit(2) from None


if __name__ == "__main__":
    main()
