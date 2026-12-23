"""Offline runner tests. No host credentials, model calls or user workspace writes."""

import asyncio
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import AsyncMock, Mock, patch

from ccp_mcp_server.coordination import NewTask, recommend
from ccp_mcp_server.runner import Runner, eligible
from ccp_mcp_server.runner_model import command, excerpts, parse, run_model
from fastmcp.exceptions import ToolError

TASK = dict(
    id="task",
    revision=1,
    state="assigned",
    creator="claude",
    assigned_by="claude",
    updated_by="claude",
    assignee="codex",
    handoff="",
    outcome="",
    title="Review",
    details="Review README.md",
)


class RunnerTests(unittest.IsolatedAsyncioTestCase):
    def test_no_execution_for_other_authors_or_assignment_types(self):
        assert eligible(TASK, "codex")
        for edit in [
            dict(creator="stranger"),
            dict(assigned_by="@admin"),
            dict(assigned_by="@recovery", updated_by="@recovery"),
            dict(updated_by="third"),
            dict(state="blocked"),
            dict(assignee="other"),
            dict(creator="codex"),
            dict(state="working"),
        ]:
            assert not eligible({**TASK, **edit}, "codex")

    async def test_renewal_uses_the_same_claim_after_a_transport_failure(self):
        runner = Runner(Mock(), Path("/unused"), Path("/unused"), Path("/unused"))
        runner.rpc = AsyncMock(side_effect=[TimeoutError(), {}])
        with (
            patch(
                "ccp_mcp_server.runner.asyncio.sleep",
                side_effect=[None, None, asyncio.CancelledError()],
            ) as wait,
            self.assertRaises(asyncio.CancelledError),
        ):
            await runner.renew({**TASK, "revision": 2})
        assert wait.call_args.args == (30,)
        assert runner.rpc.await_count == 2
        for request in runner.rpc.await_args_list:
            assert request.args == ("task_renew",)
            assert request.kwargs == {"id": "task", "revision": 2}

    def test_group_and_online_filter(self):
        presence = {"agents": [{"name": n, "state": "online"} for n in ["a", "b", "c"]]}
        board = {
            "groups": [{"id": "team", "members": ["a", "c"]}],
            "tasks": [],
            "capabilities": [{"agent": "b", "skills": ["rust"]}],
        }
        assert recommend(NewTask("rust"), board, presence, "a") == "b"
        assert recommend(NewTask("rust", group_id="team"), board, presence, "a") == "c"
        presence["agents"][-1]["state"] = "offline"
        with self.assertRaises(ToolError):
            recommend(NewTask("rust", group_id="team"), board, presence, "a")

    def test_read_only_cmd(self):
        cmd = command("codex", Path("/bin/codex"))
        assert "read-only" in cmd and "shell_tool" in cmd and "--ignore-user-config" in cmd
        cmd = command("claude", Path("/bin/claude"))
        assert cmd[cmd.index("--tools") + 1] == "" and "--strict-mcp-config" in cmd

    def test_no_worktree_or_symlink_reads(self):
        tree = (
            b"120000 blob a 1\tlink.md\x00100644 blob b 1\tREADME.md\x00100644 blob c 1\t.env\x00"
        )
        with patch("ccp_mcp_server.runner_model.git", side_effect=[b"abc", tree, b"public"]) as git:
            snap = excerpts(Path("/unused"), "README.md link.md .env")
            assert snap == {"commit": "abc", "excerpts": {"README.md": "public"}}
            assert git.call_args.args[-1] == "b"

    def test_cli_parsing(self):
        output = b'{"type":"item.completed","item":{"type":"agent_message","text":"Done"}}\n{"type":"turn.completed","usage":{"input_tokens":30,"output_tokens":5}}'
        result = parse("codex", output)
        assert (result.text, result.input_tokens, result.output_tokens) == ("Done", 30, 5)
        receipt = dict(
            result="Done",
            subtype="success",
            usage={"input_tokens": 4, "cache_read_input_tokens": 5},
            total_cost_usd=0.002,
        )
        result = parse("claude", json.dumps(receipt).encode())
        assert (result.input_tokens, result.cost_micros) == (9, 2000)
        with self.assertRaises(ValueError):
            parse("claude", b'{"is_error":true}')

    def test_model_subprocess_in_disposable_directory(self):
        with tempfile.TemporaryDirectory() as root:
            exe = Path(root) / "host"
            exe.write_text(
                '#!/bin/sh\ncat >/dev/null\nprintf \'%s\\n\' \'{"type":"item.completed","item":{"type":"agent_message","text":"Done"}}\'\n'
            )
            exe.chmod(0o700)
            with patch("ccp_mcp_server.runner_model.excerpts", return_value={}):
                assert run_model("codex", exe, Path(root), TASK).text == "Done"

    async def test_interrupted_result_delivery_never_starts_a_second_run(self):
        with tempfile.TemporaryDirectory() as root:
            inbox = Mock(agent="codex", workspace_id="w")
            runner = Runner(inbox, Path(root), Path("/fixture"), Path(root))
            result = parse(
                "claude", b'{"result":"ok","subtype":"success","usage":{"input_tokens":100}}'
            )
            runner.rpc = AsyncMock(side_effect=[{}, TimeoutError()])
            with patch("ccp_mcp_server.runner.run_model", return_value=result) as invoke:
                with self.assertRaises(TimeoutError):
                    await runner.perform(TASK)
                assert runner.pending.exists()
                original = json.loads(runner.pending.read_text())
                working = {**TASK, "revision": 2, "state": "working"}
                runner.rpc = AsyncMock(side_effect=[{"tasks": [working]}, {}, {}])
                await runner.tick()
                assert not runner.pending.exists()
                assert invoke.call_count == 1
                assert runner.rpc.call_args_list[1].kwargs == original["change"]
                assert runner.rpc.call_args_list[2].kwargs == original["usage"]
