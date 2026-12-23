"""Host config round trips, non-destructive merges and profile selection."""

from __future__ import annotations

import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import AsyncMock, patch
from uuid import uuid4

from ccp_mcp_server.agent_formats import HOSTS, TEXT, render
from ccp_mcp_server.agent_hosts import (
    SetupError,
    check_access,
    configure,
    launch,
    merge_config,
    parser,
)

ARGV = [
    '/tools/α "test"/python',
    "-I",
    "-m",
    "ccp_mcp_server.agent_hosts",
    "serve",
    "--profile-dir",
    r"C:\profile with spaces\a&b",
]


class HostFormatTests(unittest.TestCase):
    def test_json(self):
        keys = {
            "opencode": ("mcp", "servers"),
            "opencode-v1": ("mcp",),
            "kilo": ("mcp",),
            "crush": ("mcp",),
            "vscode": ("servers",),
            "amp": ("amp.mcpServers",),
            "zed": ("context_servers",),
            "claude-sdk": (),
            "langchain": (),
        }
        for host, info in HOSTS.items():
            if info.style in TEXT:
                continue
            with self.subTest(host=host):
                data = json.loads(render(info.style, "ccp", ARGV))
                if host not in {"stdio", "openai-agents", "google-adk"}:
                    for key in keys.get(host, ("mcpServers",)):
                        data = data[key]
                    data = data["ccp"]
                if host in {"opencode", "opencode-v1", "kilo"}:
                    self.assertEqual(data, {"type": "local", "command": ARGV})
                else:
                    self.assertEqual([data["command"], *data["args"]], ARGV)
                if host in {"vscode", "droid", "crush"}:
                    self.assertEqual(data["type"], "stdio")
                if host == "copilot":
                    self.assertEqual(data["tools"], ["*"])
                if host == "langchain":
                    self.assertEqual(data["transport"], "stdio")

    @unittest.skipUnless(sys.version_info >= (3, 11), "tomllib requires Python 3.11")
    def test_toml(self):
        import tomllib

        for host in ("codex", "vibe"):
            servers = tomllib.loads(render(HOSTS[host].style, "ccp", ARGV))["mcp_servers"]
            row = servers["ccp"] if host == "codex" else servers[0]
            self.assertEqual([row["command"], *row["args"]], ARGV)

    def test_yaml(self):
        try:
            import yaml
        except ImportError:
            self.skipTest("YAML round trips require PyYAML")
        ext = yaml.safe_load(render("goose", "ccp", ARGV))["extensions"]["ccp"]
        self.assertEqual([ext["cmd"], *ext["args"]], ARGV)
        row = yaml.safe_load(render("continue", "ccp", ARGV))["mcpServers"][0]
        self.assertEqual([row["command"], *row["args"]], ARGV)


class HostSetupTests(unittest.IsolatedAsyncioTestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.dest = self.root / "config.json"
        self.backup = self.root / "config.json.before-ccp"
        self.args = parser().parse_args(
            [
                "config",
                "cursor",
                "--client",
                sys.executable,
                "--profile-dir",
                str(self.root),
                "--output",
                str(self.dest),
            ]
        )

    def test_existing_settings_and_backup(self):
        raw = b'{"theme": "light", "mcp":{"servers":{"other":{}}}}'
        self.dest.write_bytes(raw)
        text = render("opencode", "ccp", ARGV)
        merge_config(self.dest, text)
        merge_config(self.dest, text)
        data = json.loads(self.dest.read_text())
        self.assertEqual(data["theme"], "light")
        self.assertEqual(list(data["mcp"]["servers"]), ["other", "ccp"])
        self.assertEqual(self.backup.read_bytes(), raw)
        self.assertEqual(self.backup.stat().st_mode & 0o077, 0)
        with self.assertRaises(SetupError):
            merge_config(self.dest, render("opencode", "ccp", ["other"]))
        with self.assertRaises(FileExistsError):
            merge_config(self.dest, render("opencode", "second", ARGV))
        self.assertEqual(json.loads(self.dest.read_text()), data)

    def test_conflicts(self):
        for raw in (
            '{"mcp":1,"mcp":2}',
            '{"mcp":null}',
            "[]",
            '{"mcp":{"servers":{"ccp":{}}}}',
            "// comments",
        ):
            self.dest.write_text(raw)
            with self.assertRaises(ValueError):
                merge_config(self.dest, render("opencode", "ccp", ARGV))
            self.assertEqual(self.dest.read_text(), raw)
            self.assertFalse(self.backup.exists())
        link = self.root / "link"
        link.symlink_to(self.dest)
        with self.assertRaises(SetupError):
            merge_config(link, render("standard", "ccp", ARGV))

    def test_output(self):
        spec = launch(self.args)
        configure(self.args, spec)
        self.assertEqual(self.dest.stat().st_mode & 0o077, 0)
        self.assertEqual(
            json.loads(self.dest.read_text())["mcpServers"]["ccp"]["args"], spec.argv()[1:]
        )
        with self.assertRaises(FileExistsError):
            configure(self.args, spec)
        for key, value in (("workspace_id", "invalid"), ("agent", "a b"), ("alias", "x\ny")):
            with patch.object(self.args, key, value), self.assertRaises(SetupError):
                launch(self.args)

    def test_environment(self):
        self.args.workspace_id = str(uuid4())
        spec = launch(self.args)
        with patch.dict(
            os.environ,
            CCP_AGENT_NAME="other",
            CCP_ACTIVITY_DIR="/other",
            CCP_PRESENCE_PROFILE="parent",
        ):
            spec.environment(heartbeat=True)
            self.assertEqual(os.environ["CCP_AGENT_NAME"], "cursor")
            self.assertEqual(os.environ["CCP_PRESENCE_WORKSPACE"], spec.workspace)
            self.assertNotIn("CCP_ACTIVITY_DIR", os.environ)
            spec.environment(heartbeat=False)
            self.assertNotIn("CCP_PRESENCE_WORKSPACE", os.environ)
            self.assertNotIn("CCP_PRESENCE_PROFILE", os.environ)

    async def test_access_checks_later_pages(self):
        self.args.workspace_id = str(uuid4())
        spec = launch(self.args)
        page = SimpleNamespace(
            is_error=False, structured_content={"workspaces": [], "next_cursor": "next"}
        )
        last = SimpleNamespace(
            is_error=False, structured_content={"workspaces": [{"id": spec.workspace}]}
        )
        client = AsyncMock()
        client.call_tool.side_effect = [page, last]
        self.assertTrue((await check_access(client, spec, 51))["ok"])
        self.assertEqual(client.call_tool.call_args.args[1]["after"], "next")
        client.call_tool.side_effect = [SimpleNamespace(is_error=True)]
        with self.assertRaises(SetupError):
            await check_access(client, spec, 51)
