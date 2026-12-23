"""Workspace reader transport tests with disposable real child processes."""

import asyncio
import contextlib
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from anyio import CancelScope
from ccp_mcp_server.workspace_config import WorkspaceConfig
from ccp_mcp_server.workspace_mail import Inbox
from ccp_mcp_server.workspace_process import WorkspaceProcess
from ccp_mcp_server.workspace_reader import read_profile
from ccp_mcp_server.workspace_runtime import WorkspaceRuntime
from fastmcp.exceptions import ToolError

_READ = ("workspaces", "--profile", "/profile A")
_GREETING = "import json,sys,time; print('CCP-READ/2',flush=True)\n"
_SERVE = (
    _GREETING
    + """
for raw in sys.stdin:
    request_id, args = json.loads(raw)
    response = [] if args[0] == "selection" else {"command":args[0],"profile":sys.argv[-1]}
    print(request_id, json.dumps(response), flush=True)
"""
)


class WorkspaceReaderTests(unittest.IsolatedAsyncioTestCase):
    @contextlib.asynccontextmanager
    async def bridge(self, code=_SERVE, **options):
        self.calls = []
        self.children = []
        self.launched = asyncio.Event()
        original = asyncio.create_subprocess_exec

        async def spawn(*argv, **kwargs):
            self.calls.append(argv)
            program = code if argv[2] == "mcp-read" else "print('{}')"
            child = await original(sys.executable, "-c", program, *argv[2:], **kwargs)
            self.children.append(child)
            self.launched.set()
            return child

        runner = WorkspaceProcess(Path(sys.executable), **options)
        with patch("asyncio.create_subprocess_exec", side_effect=spawn):
            async with runner.lifespan(None):
                yield runner
        self.assertTrue(all(c.returncode is not None for c in self.children))
        self.assertEqual(runner.slots._value, 8)

    async def test_reuse_is_per_profile_and_selection_results_can_be_arrays(self):
        async with self.bridge() as runner:
            self.assertEqual((await runner.run(*_READ))["command"], "workspaces")
            async with runner.lifespan(None):
                result = await runner.run("guidance", "--delivery-context", *_READ[1:])
                self.assertEqual(result["profile"], _READ[-1])
            self.assertEqual(await runner.run("selection", *_READ[1:], "resolve"), [])
            self.assertEqual(len(self.calls), 1)
            other = await runner.run("status", "--profile", "/B", "get")
            self.assertEqual(other["profile"], "/B")
            self.assertEqual(len(self.calls), 2)
            self.assertEqual((await runner.run(*_READ))["profile"], _READ[-1])
            self.assertEqual(len(self.calls), 2)

    async def test_mutations_and_local_commands_never_enter_the_read_pipe(self):
        async with self.bridge() as runner:
            await runner.run(*_READ)
            for args in [
                ("selection", *_READ[1:], "set"),
                ("content", *_READ[1:], "resume"),
                ("content", *_READ[1:], "resolve"),
                ("status", *_READ[1:], "forget"),
                ("info", *_READ[1:]),
                ("renew", *_READ[1:]),
            ]:
                self.assertIsNone(read_profile(args))
                self.assertEqual(await runner.run(*args), {})
                self.assertEqual(self.calls[-1][2:], args)
            with tempfile.TemporaryDirectory() as d:
                await runner.run_input(Path(d), b"{}", ("content", *_READ[1:], "mutate"))
                self.assertEqual(self.calls[-1][5:7], ("mutate", "--request-file"))
            self.assertEqual(sum(c[2] == "mcp-read" for c in self.calls), 1)

    async def test_v3_reuses_only_mail_reads_and_keeps_writes_one_shot(self):
        config = WorkspaceConfig(Path(sys.executable), {"work": Path(_READ[-1])})
        with WorkspaceRuntime(config) as runtime:
            async with self.bridge(_SERVE.replace("READ/2", "READ/3")) as runner:
                runtime.process = runner
                box = Inbox(runtime, "work", "workspace", "codex")
                for action in ("poll", "list", "board", "presence", "thread"):
                    self.assertEqual((await box.request(action))["command"], "mail")
                self.assertEqual(len(self.calls), 1)
                self.assertEqual(self.calls[0][2], "mcp-read")
                for action in ("register", "heartbeat", "ack", "task_create", "send"):
                    await box.request(action)
                    self.assertEqual(self.calls[-1][2], "mail")
                self.assertEqual(len(self.calls), 6)
                self.assertFalse(list(runtime.root.glob("request-*.json")))

    async def test_v2_keeps_original_reads_but_sends_mail_one_shot(self):
        async with self.bridge() as runner:
            with tempfile.TemporaryDirectory() as root:
                for _ in range(2):
                    await runner.run_input(Path(root), b"{}", ("mail-read", *_READ[1:]))
                self.assertEqual([c[2] for c in self.calls], ["mcp-read", "mail", "mail"])
                self.assertEqual((await runner.run(*_READ))["command"], "workspaces")
                await runner.run(*_READ)
                self.assertEqual(len(self.calls), 4)

    async def test_old_binary_falls_back_only_before_any_request(self):
        async with self.bridge("import sys; sys.exit(2)") as runner:
            self.assertEqual(await runner.run(*_READ), {})
            self.assertEqual(await runner.run(*_READ), {})
            self.assertEqual([c[2] for c in self.calls], ["mcp-read", "workspaces", "workspaces"])

    async def test_failures_are_redacted_and_never_replayed(self):
        for reply in [
            "print('PRIVATE_VALUE')",
            "print('null')",
            "print('[]')",
            "print('x'*1000000)",
            "print('{}',end='')",
            "sys.exit(2)",
        ]:
            with self.subTest(reply=reply):
                prefix = "print(json.loads(input())[0], end=' ')\n"
                async with self.bridge(_GREETING + prefix + reply, output_limit=256) as runner:
                    with self.assertRaises(ToolError) as error:
                        await asyncio.wait_for(runner.run(*_READ), 3)
                    self.assertNotIn("PRIVATE_VALUE", str(error.exception))
                    self.assertEqual(len(self.calls), 1)
                    self.assertIsNotNone(self.children[0].returncode)

    async def test_delayed_duplicate_cannot_be_used_for_the_next_read(self):
        code = (
            _GREETING
            + """
request_id, args = json.loads(input())
print(request_id, '{"first":true}', flush=True)
input()
print(request_id, '{"first":true}', flush=True)
"""
        )
        async with self.bridge(code) as runner:
            self.assertEqual(await runner.run(*_READ), {"first": True})
            with self.assertRaises(ToolError):
                await runner.run("guidance", *_READ[1:])
            self.assertEqual(len(self.calls), 1)
            self.assertIsNotNone(self.children[0].returncode)

    async def test_cancellation_and_timeouts_reap_children(self):
        async with self.bridge(_GREETING + "input(); time.sleep(30)", timeout=0.3) as runner:
            with self.assertRaises(ToolError):
                await runner.run(*_READ)
            self.assertIsNotNone(self.children[0].returncode)
            self.launched.clear()
            task = asyncio.create_task(runner.run(*_READ))
            await asyncio.wait_for(self.launched.wait(), 3)
            task.cancel()
            with self.assertRaises(asyncio.CancelledError):
                await task
            self.assertIsNotNone(self.children[1].returncode)

    async def test_idle_expiration_and_parallel_read_bound(self):
        async with self.bridge() as runner:
            with patch("ccp_mcp_server.workspace_reader.IDLE_SECONDS", 0.05):
                await runner.run(*_READ)
                await asyncio.wait_for(self.children[0].wait(), 3)
            calls = [runner.run(*_READ) for _ in range(8)]
            values = await asyncio.gather(*calls)
            self.assertEqual(len(values), 8)
            self.assertTrue(all(r["profile"] == _READ[-1] for r in values))
            self.assertEqual(sum(c.returncode is None for c in self.children), 1)
            self.assertLessEqual(len(self.calls), 9)

    async def test_cancelled_lifespan_reaps_an_idle_reader(self):
        with CancelScope() as scope:
            async with self.bridge() as runner:
                await runner.run(*_READ)
                scope.cancel()
                await asyncio.sleep(0)
        self.assertIsNone(runner._pool)
        self.assertIsNotNone(self.children[0].returncode)

    async def test_cancelled_launch_waits_for_the_process_handle_and_reaps_it(self):
        async with self.bridge() as runner:
            original = asyncio.create_subprocess_exec
            with CancelScope() as scope:

                async def delayed(*args, **kwargs):
                    child = await original(*args, **kwargs)
                    scope.cancel()
                    await asyncio.sleep(0.05)
                    return child

                with patch("asyncio.create_subprocess_exec", side_effect=delayed):
                    await runner.run(*_READ)
            self.assertTrue(scope.cancel_called)
            self.assertIsNotNone(self.children[0].returncode)
            self.assertEqual(runner.slots._value, 8)

    async def test_recently_used_third_profile_keeps_its_reader(self):
        async with self.bridge() as runner:
            for alias in ("A", "B", "C", "C", "B"):
                await runner.run("workspaces", "--profile", "/" + alias)
            self.assertEqual(len(self.calls), 3)

    async def test_replaced_binary_invalidates_a_warm_reader(self):
        with patch(
            "ccp_mcp_server.workspace_reader.executable_version", side_effect=[(1,), (1,), (2,)]
        ):
            async with self.bridge() as runner:
                for _ in range(3):
                    await runner.run(*_READ)
                self.assertEqual(len(self.calls), 2)

    async def test_late_legacy_probe_does_not_disable_a_replaced_client(self):
        # An old executable finishes its probe after a newer one is running.
        async with self.bridge() as runner:
            original = asyncio.create_subprocess_exec
            started = asyncio.Event()
            release = asyncio.Event()

            async def delayed(*argv, **kwargs):
                if not started.is_set():
                    started.set()
                    await release.wait()
                    return await original(sys.executable, "-c", "import sys; sys.exit(2)", **kwargs)
                return await original(*argv, **kwargs)

            with (
                patch("asyncio.create_subprocess_exec", side_effect=delayed),
                patch(
                    "ccp_mcp_server.workspace_reader.executable_version",
                    side_effect=[(1,), (2,), (2,)],
                ),
            ):
                old = asyncio.create_task(runner.run(*_READ))
                await asyncio.wait_for(started.wait(), 2)
                try:
                    self.assertEqual((await runner.run(*_READ))["command"], "workspaces")
                finally:
                    release.set()
                self.assertEqual(await old, {})
                result = await runner.run("workspaces", "--profile", "/B")
                self.assertEqual(result["profile"], "/B")

    async def test_missing_or_unlaunchable_binary_reports_startup_failure(self):
        with tempfile.TemporaryDirectory() as root:
            runner = WorkspaceProcess(Path(root) / "PRIVATE_BINARY")
            async with runner.lifespan(None):
                for args in [_READ, ("info", *_READ[1:])]:
                    with self.assertRaisesRegex(ToolError, "unable to start") as error:
                        await runner.run(*args)
                    self.assertNotIn("PRIVATE_BINARY", str(error.exception))
        runner = WorkspaceProcess(Path(sys.executable))
        with patch("asyncio.create_subprocess_exec", side_effect=OSError("PRIVATE_FAILURE")):
            async with runner.lifespan(None):
                with self.assertRaisesRegex(ToolError, "unable to start") as error:
                    await runner.run(*_READ)
                self.assertNotIn("PRIVATE_FAILURE", str(error.exception))
