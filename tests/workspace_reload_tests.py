"""Workspace alias reloads across tool calls and in-flight requests."""

import asyncio
import json
import os
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest.mock import AsyncMock, patch
from uuid import uuid4

from ccp_mcp_server.workspace import build_server
from ccp_mcp_server.workspace_config import WorkspaceConfig, environment_config, load_config
from ccp_mcp_server.workspace_runtime import WorkspaceRuntime
from fastmcp import Client
from fastmcp.exceptions import ToolError
from mcp_smoke import data
from workspace_guidance_tests import bundle


class WorkspaceReloadTests(unittest.IsolatedAsyncioTestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.path = self.root / "PRIVATE_CONFIG.json"
        self.first = self.root / "first"
        self.other = self.root / "other"
        self.save(office=self.first)
        with patch.dict(
            os.environ, CCP_WORKSPACE_CONFIG=str(self.path), CCP_CLIENT_BIN=sys.executable
        ):
            self.runtime = WorkspaceRuntime(environment_config())
        self.addCleanup(self.runtime.__exit__, None, None, None)
        self.server = build_server(self.runtime)

    def save(self, **profiles):
        temporary = self.root / "replacement"
        temporary.write_text(json.dumps({"format": 1, "profiles": profiles}, default=str))
        temporary.chmod(0o600)
        temporary.replace(self.path)

    async def test_atomic_reload_and_same_size_same_timestamp_edit(self):
        self.runtime.process.run = AsyncMock(return_value=bundle())
        async with Client(self.server) as client:
            self.assertEqual(data(await client.call_tool("workspace_profiles", {})), ["office"])
            self.save(office=self.first, extra=self.first)
            await client.call_tool("workspace_guidance", {"profile": "extra"})
            self.runtime.process.run.assert_awaited_once_with(
                "guidance", "--profile", str(self.first)
            )
            self.assertEqual(
                data(await client.call_tool("workspace_profiles", {})), ["extra", "office"]
            )
            stamp = self.path.stat()
            self.path.write_text(self.path.read_text().replace(str(self.first), str(self.other)))
            os.utime(self.path, ns=(stamp.st_atime_ns, stamp.st_mtime_ns))
            await client.call_tool("workspace_guidance", {"profile": "office"})
            self.runtime.process.run.assert_awaited_with("guidance", "--profile", str(self.other))
            self.save(office=self.other)
            removed = await client.call_tool(
                "workspace_guidance", {"profile": "extra"}, raise_on_error=False
            )
            self.assertTrue(removed.is_error)
            self.assertEqual(self.runtime.process.run.await_count, 2)

    async def test_bad_reload_reports_no_paths_and_keeps_last_valid_mapping_until_repair(self):
        self.runtime.process.run = AsyncMock(return_value=bundle())
        async with Client(self.server) as client:
            self.save(office=self.other)
            await client.call_tool("workspace_profiles", {})
            for malformed in [
                b'{"PRIVATE_VALUE":',
                b'{"format":1,"format":1,"profiles":{"office":"/PRIVATE_VALUE"}}',
                b'{"format":1,"profiles":{"office":"/PRIVATE_VALUE","x":"relative"}}',
                b'{"format":1,"profiles":{"office":"/PRIVATE_VALUE\\u0000"}}',
                b'{"format":1,"profiles":{"office":"/PRIVATE_VALUE\\ud800"}}',
                b"[" * 10000,
                b"x" * 65537,
            ]:
                self.path.write_bytes(malformed)
                result = await client.call_tool("workspace_profiles", {}, raise_on_error=False)
                self.assertTrue(result.is_error)
                self.assertIn("last valid", str(result.content))
                self.assertNotIn("PRIVATE", str(result.content))
                self.assertNotIn(str(self.root), str(result.content))
                await client.call_tool("workspace_guidance", {"profile": "office"})
                self.runtime.process.run.assert_awaited_with(
                    "guidance", "--profile", str(self.other)
                )
            self.path.unlink()
            self.assertTrue(
                (await client.call_tool("workspace_profiles", {}, raise_on_error=False)).is_error
            )
            self.save(repaired=self.first)
            self.assertEqual(data(await client.call_tool("workspace_profiles", {})), ["repaired"])

    async def test_static_configuration_does_not_pick_up_environment_edits(self):
        with (
            WorkspaceRuntime(
                WorkspaceConfig(Path(sys.executable), {"static": self.other})
            ) as runtime,
            patch.dict(
                os.environ, CCP_WORKSPACE_CONFIG=str(self.path), CCP_CLIENT_BIN=sys.executable
            ),
        ):
            async with Client(build_server(runtime)) as client:
                self.assertEqual(data(await client.call_tool("workspace_profiles", {})), ["static"])

    def test_swap_between_stat_and_open_is_rejected(self):
        real_open = os.open

        def swap(path, flags):
            self.save(new=self.other)
            return real_open(path, flags)

        with (
            patch.object(os, "open", side_effect=swap),
            self.assertRaisesRegex(ValueError, "changed"),
        ):
            load_config(self.path, Path(sys.executable))

    async def test_guidance_stamps_follow_each_binding_even_when_a_path_returns(self):
        workspace = str(uuid4())
        guidance = {
            "format": 1,
            "context": {
                key: str(uuid4())
                for key in ("instance_id", "client_id", "credential_id", "workspace_grant_id")
            },
            "guidance": bundle(workspace),
        }

        async def run(action, *_args):
            return guidance if action == "guidance" else {"items": []}

        self.runtime.process.run = AsyncMock(side_effect=run)
        scope = {"workspace_id": workspace, "selection_id": self.runtime.open_selection()}
        async with Client(self.server) as client:

            async def delivered():
                result = await client.call_tool(
                    "workspace_shelves", {"profile": "office", "scope": scope}
                )
                envelope = json.loads(result.content[-1].text)["_ccp_guidance"]
                self.assertEqual(envelope["status"], "current")
                return len(envelope["boards"])

            self.assertEqual(await delivered(), 2)
            self.save(office=self.first, another=self.other)
            self.assertEqual(await delivered(), 0)
            self.save(office=self.other)
            self.assertEqual(await delivered(), 2)
            self.save(office=self.first)
            self.assertEqual(await delivered(), 2)

    async def test_rebinding_during_write_preserves_its_guidance_profile(self):
        started = asyncio.Event()
        finish = asyncio.Event()
        workspace = str(uuid4())

        async def submit(_directory, _payload, args):
            self.assertEqual(args, ("content", "--profile", str(self.first), "create-shelf"))
            started.set()
            await finish.wait()
            return {"accepted": True}

        self.runtime.process.run_input = AsyncMock(side_effect=submit)
        self.runtime.process.run = AsyncMock(side_effect=ToolError("guidance unavailable"))
        async with Client(self.server) as writer, Client(self.server) as observer:
            task = asyncio.create_task(
                writer.call_tool(
                    "workspace_create_shelf",
                    {"profile": "office", "request": {"workspace_id": workspace, "name": "notes"}},
                )
            )
            try:
                await asyncio.wait_for(started.wait(), timeout=5)
                self.save(office=self.other)
                await observer.call_tool("workspace_profiles", {})
                self.assertEqual(self.runtime.profile("office"), self.other)
            finally:
                finish.set()
            result = await asyncio.wait_for(task, timeout=5)
            self.assertTrue(data(result)["data"]["accepted"])
            self.runtime.process.run_input.assert_awaited_once()
            self.runtime.process.run.assert_awaited_once_with(
                "guidance",
                "--delivery-context",
                "--workspace-id",
                workspace,
                "--profile",
                str(self.first),
            )

    async def test_invalid_edits_are_read_off_the_event_loop(self):
        thread = threading.get_ident()

        def reject(_source, _binary):
            self.assertNotEqual(threading.get_ident(), thread)
            raise ValueError("invalid config")

        with patch("ccp_mcp_server.workspace_runtime.load_config", side_effect=reject):
            async with self.runtime.request("workspace_list"):
                self.assertEqual(self.runtime.profile("office"), self.first)

    async def test_changes_release_old_path_locks_and_selection_state(self):
        handle = self.runtime.open_selection()
        self.runtime.process.run = AsyncMock(return_value={})
        for number in range(12):
            self.save(office=self.root / str(number))
            async with self.runtime.request("workspace_selection"):
                await self.runtime.selection(handle, "office", "show")
        self.assertEqual(len(self.runtime._locks), 1)
        self.assertEqual(len(self.runtime._selections), 1)

    async def test_returning_alias_waits_for_the_original_delivery_lock(self):
        async with self.runtime.request("workspace_shelves"):
            original = self.runtime.binding("office")
            async with original.delivery_lock:
                self.save(office=self.other)
                async with self.runtime.request("workspace_profiles"):
                    self.assertEqual(self.runtime.profile("office"), self.other)
                self.save(office=self.first)
                async with self.runtime.request("workspace_shelves"):
                    rebound = self.runtime.binding("office")
                    self.assertNotEqual(original.generation, rebound.generation)
                    self.assertTrue(rebound.delivery_lock.locked())
                    self.assertIs(original.delivery_lock, rebound.delivery_lock)

    async def test_selections_are_retired_after_the_last_pinned_call(self):
        async def selection(*args):
            path = Path(args[-1])
            if args[3] == "init":
                path.mkdir(parents=True)
            return {"revision": 0}

        self.runtime.process.run = AsyncMock(side_effect=selection)
        handle = self.runtime.open_selection()

        async def show(alias):
            await self.runtime.selection(handle, alias, "show")
            return Path(self.runtime.process.run.await_args.args[-1])

        self.save(office=self.first, shared=self.first)
        async with self.runtime.request("workspace_selection"):
            original = await show("office")
            shared = await show("shared")
            old = self.runtime.binding("office")
            self.assertIs(old.delivery_lock, self.runtime.binding("shared").delivery_lock)
            self.save(office=self.other, shared=self.first)
            async with self.runtime.request("workspace_selection"):
                self.assertEqual(self.runtime.profile("office"), self.other)
                self.assertEqual(await show("shared"), shared)
                rebound = await show("office")
                self.assertNotEqual(rebound, original)
                self.assertIsNot(old.delivery_lock, self.runtime.binding("office").delivery_lock)
                self.assertTrue(original.exists())
            self.assertEqual(self.runtime.profile("office"), self.first)
            self.assertEqual(await show("office"), original)
        self.assertFalse(original.exists())
        self.assertTrue(rebound.exists())
        self.assertTrue(shared.exists())
        self.save(shared=self.first)
        async with self.runtime.request("workspace_profiles"):
            self.assertEqual(self.runtime.aliases(), ["shared"])
            self.assertFalse(rebound.exists())
        self.save(office=self.first, shared=self.first)
        async with self.runtime.request("workspace_selection"):
            self.assertNotEqual(await show("office"), original)
            self.assertEqual(await show("shared"), shared)
