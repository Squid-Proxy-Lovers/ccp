"""Template MCP schemas, profile isolation, private payloads and offline behavior."""

from __future__ import annotations

import json
import re
import sys
import unittest
from pathlib import Path
from unittest.mock import AsyncMock
from uuid import uuid4

from ccp_mcp_server.workspace import build_server
from ccp_mcp_server.workspace_config import WorkspaceConfig
from ccp_mcp_server.workspace_runtime import WorkspaceRuntime
from fastmcp import Client
from jsonschema import validate

ROOT = Path(__file__).resolve().parents[1]


class WorkspaceTemplateTests(unittest.IsolatedAsyncioTestCase):
    def setUp(self):
        self.workspace = str(uuid4())
        self.profile = Path("/configured/profile")
        self.runtime = WorkspaceRuntime(
            WorkspaceConfig(Path(sys.executable), {"office": self.profile})
        )
        self.addCleanup(self.runtime.__exit__, None, None, None)
        self.runtime.process.run = AsyncMock()
        self.runtime.process.run_input = AsyncMock()
        self.runtime.run = AsyncMock()

    async def test_documented_examples_fit_discovered_tool_schemas(self):
        reference = (ROOT / "templates/README.md").read_text()
        async with Client(build_server(self.runtime)) as client:
            tools = {tool.name: tool.inputSchema for tool in await client.list_tools()}
        sections = re.split(r"^### `(workspace_[a-z_]+)`$", reference, flags=re.M)
        self.assertCountEqual(sections[1::2], ["workspace_templates", "workspace_apply_template"])
        for name, section in zip(sections[1::2], sections[2::2], strict=True):
            examples = re.findall(r"```json\n(.*?)\n```", section, re.S)
            self.assertGreaterEqual(len(examples), 2)
            for example in examples:
                validate(json.loads(example), tools[name])

    def test_manifest_schema_covers_builtins_and_both_documented_layouts(self):
        schema = json.loads((ROOT / "templates/manifest-v1.schema.json").read_text())
        files = list((ROOT / "crates/client/src/workspace/cli/template").glob("*.json"))
        self.assertEqual(len(files), 3)
        for path in files:
            manifest = json.loads(path.read_text())
            self.assertEqual(manifest["name"], path.stem)
            validate(manifest, schema)
        reference = (ROOT / "templates/README.md").read_text()
        examples = [json.loads(raw) for raw in re.findall(r"```json\n(.*?)\n```", reference, re.S)]
        layouts = [value for value in examples if "shelves" in value]
        layouts.extend(
            value["request"]["manifest"]
            for value in examples
            if "manifest" in value.get("request", {})
        )
        self.assertEqual(len(layouts), 2)
        for layout in layouts:
            validate(layout, schema)

    async def test_catalog_and_preview_use_the_same_client_without_profile_reads_or_delivery(self):
        process = self.runtime.process
        process.run.side_effect = [{"templates": []}, {"name": "code-review", "version": 1}]
        process.run_input.return_value = {
            "workspace_id": self.workspace,
            "dry_run": True,
            "plan": {"name": "custom"},
        }
        request = {
            "workspace_id": self.workspace,
            "manifest": {"name": "custom", "description": "PRIVATE_BODY"},
            "variables": {"topic": "PRIVATE_BODY=é"},
            "shelf_name": "PRIVATE_BODY",
            "dry_run": True,
        }
        async with Client(build_server(self.runtime)) as client:
            await client.call_tool("workspace_templates", {})
            await client.call_tool("workspace_templates", {"name": "code-review"})
            result = await client.call_tool(
                "workspace_apply_template", {"profile": "office", "request": request}
            )
        self.assertEqual(len(result.content), 1)
        self.assertEqual(
            [call.args for call in process.run.await_args_list],
            [("template", "list"), ("template", "show", "code-review")],
        )
        process.run_input.assert_awaited_once()
        root, body, args = process.run_input.await_args.args
        self.assertEqual(root, self.runtime.root)
        self.assertEqual(json.loads(body), request)
        self.assertEqual(args, ("template", "apply-request", "--profile", str(self.profile)))
        self.runtime.run.assert_not_awaited()

    async def test_malformed_requests_and_paths_never_spawn_or_echo_payloads(self):
        valid = {"workspace_id": self.workspace, "name": "code-review"}
        invalid = [
            {},
            {"name": "code-review", "selection_id": self.workspace},
            {"workspace_id": self.workspace},
            {**valid, "workspace_id": "00000000-0000-0000-0000-000000000000"},
            {**valid, "workspace_id": "PRIVATE_BODY"},
            {**valid, "name": "--file=PRIVATE_BODY"},
            {**valid, "manifest": {}},
            {**valid, "variables": {"scope": 1}},
            {**valid, "variables": {"scope": " "}},
            {**valid, "variables": {"invalid-name": "PRIVATE_BODY"}},
            {**valid, "variables": {"scope": "x" * (512 * 1024)}},
            {**valid, "dry_run": "false"},
            {**valid, "file": "/PRIVATE_BODY"},
            {**valid, "publish": True},
        ]
        async with Client(build_server(self.runtime)) as client:
            for request in invalid:
                reply = await client.call_tool(
                    "workspace_apply_template",
                    {"profile": "office", "request": request},
                    raise_on_error=False,
                )
                self.assertTrue(reply.is_error)
                self.assertNotIn("PRIVATE_BODY", str(reply.content))
            for tool, args in [
                ("workspace_templates", {"name": "../PRIVATE_BODY"}),
                ("workspace_templates", {"file": "PRIVATE_BODY"}),
                ("workspace_apply_template", {"profile": "/PRIVATE_BODY", "request": valid}),
            ]:
                reply = await client.call_tool(tool, args, raise_on_error=False)
                self.assertTrue(reply.is_error)
                self.assertNotIn("PRIVATE_BODY", str(reply.content))
        self.runtime.process.run_input.assert_not_awaited()
        self.runtime.process.run.assert_not_awaited()
        self.runtime.run.assert_not_awaited()

    async def test_wrong_result_binding_cannot_trigger_delivery_or_retry(self):
        self.runtime.process.run_input.side_effect = [
            {"workspace_id": str(uuid4()), "dry_run": False, "steps": []},
            {"workspace_id": self.workspace, "dry_run": True, "plan": {}},
        ]
        request = {"workspace_id": self.workspace, "name": "code-review"}
        async with Client(build_server(self.runtime)) as client:
            for _ in range(2):
                reply = await client.call_tool(
                    "workspace_apply_template",
                    {"profile": "office", "request": request},
                    raise_on_error=False,
                )
                self.assertTrue(reply.is_error)
                self.assertIn("same plan", str(reply.content))
        self.assertEqual(self.runtime.process.run_input.await_count, 2)
        self.runtime.run.assert_not_awaited()
