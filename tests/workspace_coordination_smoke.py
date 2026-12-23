"""Two real enrolled MCP hosts, temporary lifecycle and a simulated model on a real task."""

import asyncio
import json
import time
import urllib.error
from pathlib import Path
from unittest.mock import patch
from uuid import uuid4

from ccp_mcp_server.runner import Runner
from ccp_mcp_server.runner_model import Result
from ccp_mcp_server.workspace_config import WorkspaceConfig
from ccp_mcp_server.workspace_mail import Inbox
from ccp_mcp_server.workspace_runtime import WorkspaceRuntime
from fastmcp import Client
from workspace_mail_smoke import bridge
from workspace_mcp_content_smoke import call, refused
from workspace_mcp_fixture import WorkspaceFixture


def operation():
    return str(uuid4())


def expiry(f):
    key = f.setup["instance_admin_key"]["secret"]
    now = int(time.time())
    w = f.admin(
        "workspaces/create",
        {
            "name": "Temporary",
            "owner": {"kind": "new_principal", "name": "owner"},
            "archive_at": now + 3,
        },
        key,
    )
    target = {"workspace_id": w["workspace_id"]}

    def inspect():
        return f.admin("workspaces/inspect", target, key)["workspace"]

    assert inspect()["archive_at"] == now + 3
    edit = {**target, "expected_archive_at": now + 3, "archive_at": now + 5}
    assert f.admin("workspaces/expiry", edit, w["owner_key"])["completed"]
    try:
        f.admin("workspaces/expiry", edit, key)
    except urllib.error.HTTPError as e:
        assert e.code == 409
    else:
        raise AssertionError("stale reschedule accepted")
    assert inspect()["archive_at"] == now + 5
    for _ in range(50):
        if inspect()["archived"]:
            break
        time.sleep(0.2)
    assert inspect()["archived"] and not inspect().get("archive_at")
    f.admin("workspaces/reactivate", target, key)
    assert not inspect()["archived"]
    f.admin(
        "workspaces/expiry", {**target, "expected_archive_at": None, "archive_at": now + 240}, key
    )
    f.admin("workspaces/archive", target, key)
    assert inspect()["archived"] and not inspect().get("archive_at")
    print("PASS expiry, extension, stale edit rejection, auto-archive, restore and early archive")


async def test_agents(f, a, b, peer):
    w = f.setup["workspace_id"]
    target = {"profile": "work", "scope": {"workspace_id": w}}

    async def use(client, tool, **args):
        return await call(client, "workspace_" + tool, **target, **args)

    def admin(action, **args):
        command = {"action": action, "operation_id": operation(), **args}
        return f.admin("agents", {"workspace_id": w, "command": command})

    for client in (a, b):
        await use(client, "register_agent")
    await use(
        b,
        "set_capabilities",
        capabilities=dict(model="fixture", repo="ccp", skills=["review"], tools=["rust"]),
    )
    group = admin("group_create", name="Review", members=["claude"])["id"]
    assert (await use(a, "board"))["groups"][0]["members"] == ["claude"]
    lease = {"repo": "ccp", "path": "src/main.rs"}
    await use(a, "reserve_file", reservation=lease)
    await refused(b, "workspace_reserve_file", **target, reservation=lease)
    await use(a, "release_file", **lease)
    await use(b, "reserve_file", reservation=lease)
    assert (await use(a, "board"))["reservations"][0]["agent"] == "claude"
    await use(a, "broadcast", group_id=group, body="group notice")
    msg = (await use(b, "poll_messages"))["messages"][0]
    assert msg["body"] == "group notice"
    await use(b, "reply", message_id=msg["message_id"], body="Ready")
    thread = await use(a, "thread", message_id=msg["message_id"])
    assert [m["body"] for m in thread["messages"]] == ["group notice", "Ready"]
    task = {"title": "Review src/main.rs", "group_id": group, "auto_assign": True}
    one = await use(a, "create_task", task=task)
    assert one["assignee"] == "claude"
    two = await use(
        a, "create_task", task={"title": "Next", "dependencies": [one["id"]], "assignee": "codex"}
    )

    async def by_id(k):
        return next(t for t in (await use(a, "board"))["tasks"] if t["id"] == k["id"])

    assert (await by_id(two))["state"] == "blocked"
    cfg = WorkspaceConfig(f.client, {"work": peer})
    signals = f.root / "signals"
    signals.mkdir()
    with WorkspaceRuntime(cfg) as rt:
        runner = Runner(Inbox(rt, "work", w, "claude"), Path.cwd(), Path("/unused"), signals)
        with patch(
            "ccp_mcp_server.runner.run_model", return_value=Result("Reviewed", "stub", 32, 5, 70)
        ) as model:
            await runner.tick()
            await runner.tick()
            assert model.call_count == 1
    assert (await by_id(one))["outcome"] == "Reviewed"
    current = await by_id(two)
    assert current["state"] == "assigned"
    update = {k: current[k] for k in ("id", "revision", "assignee", "state", "handoff", "outcome")}
    update.update(assignee="claude", handoff="Check results")
    await use(a, "update_task", task=update)
    assert (await by_id(two))["handoff"] == "Check results"
    await verify_claims(use, a, b, by_id, target)
    op = operation()
    for _ in range(2):
        await use(
            b,
            "record_usage",
            usage=dict(model="stub", input_tokens=10, output_tokens=5, cost_micros=12),
            operation_id=op,
        )
    board = await use(a, "board")
    assert board["usage"][0]["cost_micros"] == 82 and board["events"]
    assert not any("group notice" in json.dumps(event) for event in board["events"])
    print(
        "PASS capabilities, groups, reservations, broadcast, thread, task notifications, claims, dependencies, handoff, usage and feed"
    )


async def verify_claims(use, a, b, by_id, target):
    item = await use(a, "create_task", task={"title": "leased work", "assignee": "claude"})
    claim = await use(b, "claim_task", task_id=item["id"], revision=1)
    assert claim["revision"] == 2 and (await by_id(item))["lease_until"]
    await refused(a, "workspace_renew_task", **target, task_id=item["id"], revision=2)
    await use(b, "renew_task", task_id=item["id"], revision=2)
    assert (await by_id(item))["revision"] == 2


async def main():
    with WorkspaceFixture() as f:
        peer = f.root / "peer"
        f.trust_profile(peer)
        token = f.admin(
            "invitations/individual",
            {
                "workspace_id": f.setup["workspace_id"],
                "role": "read_write",
                "expires_at": int(time.time()) + 3600,
            },
        )
        f.enroll_or_join(peer, "enroll", token["secret"])
        ta = bridge(f, "codex", f.profile)
        tb = bridge(f, "claude", peer)
        async with Client(ta) as a, Client(tb) as b:
            await test_agents(f, a, b, peer)
        await ta.close()
        await tb.close()
        expiry(f)


if __name__ == "__main__":
    asyncio.run(main())
