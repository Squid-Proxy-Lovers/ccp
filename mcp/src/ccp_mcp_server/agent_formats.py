# SPDX-License-Identifier: AGPL-3.0-or-later
"""Stdio launch recipes. The executable and its arguments are always separate."""

from __future__ import annotations

import json
from dataclasses import dataclass
from typing import Any


@dataclass(frozen=True)
class Host:
    location: str
    style: str = "standard"


HOSTS = {
    "claude": Host(".mcp.json (Claude Code)"),
    "claude-desktop": Host("claude_desktop_config.json"),
    "codex": Host("~/.codex/config.toml", "codex"),
    "cursor": Host("~/.cursor/mcp.json"),
    "vscode": Host(".vscode/mcp.json", "vscode"),
    "copilot": Host("~/.copilot/mcp-config.json (GitHub Copilot CLI)", "copilot"),
    "gemini": Host("~/.gemini/settings.json"),
    "qwen": Host("~/.qwen/settings.json"),
    "opencode": Host("opencode.json (v2)", "opencode"),
    "opencode-v1": Host("opencode.json (v1)", "local"),
    "kilo": Host("kilo.json", "local"),
    "cline": Host("cline_mcp_settings.json"),
    "roo": Host(".roo/mcp.json"),
    "windsurf": Host("Cascade mcp_config.json"),
    "devin": Host("~/.config/devin/mcp_config.json (Devin Local)"),
    "antigravity": Host("MCP settings / mcp_config.json"),
    "jetbrains": Host("AI Assistant / MCP Servers / JSON"),
    "junie": Host(".junie/mcp/mcp.json"),
    "air": Host("JetBrains Air MCP Servers / mcp.json"),
    "zed": Host("Zed settings.json", "zed"),
    "amp": Host("~/.config/amp/settings.json", "amp"),
    "kiro": Host("~/.kiro/settings/mcp.json"),
    "amazon-q": Host("Amazon Q Developer IDE / mcp.json (legacy)"),
    "droid": Host("~/.factory/mcp.json", "typed"),
    "codebuddy": Host("CodeBuddy MCP settings / mcp.json"),
    "warp": Host("~/.warp/.mcp.json"),
    "pi": Host(".pi/mcp.json (MCP-capable Pi or pi-mcp-adapter)"),
    "crush": Host("crush.json", "crush"),
    "goose": Host("~/.config/goose/config.yaml", "goose"),
    "continue": Host("Continue config.yaml", "continue"),
    "vibe": Host("Mistral Vibe config.toml", "vibe"),
    "mcphub": Host("Neovim MCPHub servers.json"),
    "openhands": Host("OpenHands SDK mcp_config"),
    "fastmcp": Host("FastMCP Client config"),
    "langchain": Host("MultiServerMCPClient connections", "langchain"),
    "openai-agents": Host("MCPServerStdio params", "params"),
    "claude-sdk": Host("Claude Agent SDK mcp_servers map", "sdk"),
    "google-adk": Host("StdioServerParameters keyword arguments", "params"),
    "generic": Host("MCP client with mcpServers"),
    "stdio": Host("Raw command and args", "params"),
}
TEXT = {"codex", "vibe", "goose", "continue"}


def mapping(style: str, name: str, argv: list[str]) -> dict[str, Any]:
    run = {"command": argv[0], "args": argv[1:]}
    if style in {"opencode", "local"}:
        servers = {name: {"type": "local", "command": argv}}
        return {"mcp": {"servers": servers} if style == "opencode" else servers}
    if style == "copilot":
        return {"mcpServers": {name: {"type": "local", **run, "tools": ["*"]}}}
    if style == "params":
        return run
    if style == "sdk":
        return {name: run}
    if style == "langchain":
        return {name: {"transport": "stdio", **run}}
    formats = {
        "standard": "mcpServers",
        "vscode": "servers",
        "zed": "context_servers",
        "amp": "amp.mcpServers",
        "crush": "mcp",
        "typed": "mcpServers",
    }
    if style in {"crush", "vscode", "typed"}:
        run["type"] = "stdio"
    return {formats[style]: {name: run}}


def render(style: str, name: str, argv: list[str]) -> str:
    # JSON strings and arrays are also valid YAML flow values and TOML basic
    # strings/arrays. Keep non-ASCII characters intact, including on Windows.
    command = json.dumps(argv[0], ensure_ascii=False)
    args = json.dumps(argv[1:], ensure_ascii=False)
    label = json.dumps(name)
    if style == "codex":
        return f"[mcp_servers.{name}]\ncommand = {command}\nargs = {args}\n"
    if style == "vibe":
        return f'[[mcp_servers]]\nname = {label}\ntransport = "stdio"\ncommand = {command}\nargs = {args}\n'
    if style == "goose":
        return f"extensions:\n  {label}:\n    name: {label}\n    enabled: true\n    type: stdio\n    cmd: {command}\n    args: {args}\n"
    if style == "continue":
        return f"mcpServers:\n  - name: {label}\n    command: {command}\n    args: {args}\n"
    return json.dumps(mapping(style, name, argv), indent=2, ensure_ascii=False) + "\n"
