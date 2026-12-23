"""Two real stdio MCP bridges, two enrolled clients and one disposable CCP server."""

import asyncio
import json
import os
import sys
import time
from uuid import uuid4

from ccp_mcp_server.activity import record
from fastmcp import Client
from fastmcp.client.transports import StdioTransport
from workspace_mcp_content_smoke import call, refused
from workspace_mcp_fixture import WorkspaceFixture


def bridge(fixture, name, profile):
    config = fixture.root / f"{name}.json"
    config.write_text(json.dumps({"format": 1, "profiles": {"work": str(profile)}}))
    config.chmod(0o600)
    return StdioTransport(
        command=sys.executable,
        args=["-m", "ccp_mcp_server.workspace"],
        env={
            "CCP_WORKSPACE_CONFIG": str(config),
            "CCP_CLIENT_BIN": str(fixture.client),
            "CCP_AGENT_NAME": name,
            "CCP_PRESENCE_PROFILE": "work",
            "CCP_PRESENCE_WORKSPACE": fixture.setup["workspace_id"],
            "CCP_ACTIVITY_DIR": str(fixture.root / name),
        },
        keep_alive=False,
    )


async def probe(fixture, workspace, mode):
    env = {
        **os.environ,
        "CCP_WORKSPACE_CONFIG": str(fixture.root / "claude.json"),
        "CCP_CLIENT_BIN": str(fixture.client),
        "CCP_AGENT_NAME": "claude",
    }
    proc = await asyncio.create_subprocess_exec(
        sys.executable,
        "-m",
        "ccp_mcp_server.inbox",
        "--profile",
        "work",
        "--workspace",
        workspace,
        mode,
        stdout=asyncio.subprocess.PIPE,
        env=env,
    )
    try:
        if mode == "--watch":
            return json.loads(await asyncio.wait_for(proc.stdout.readline(), 15))
        out, _ = await asyncio.wait_for(proc.communicate(), 15)
        assert proc.returncode == 0
        return json.loads(out) if out else {}
    finally:
        if proc.returncode is None:
            proc.terminate()
            await proc.wait()


async def presence(fixture, sender, recipient, target):
    w = target["scope"]["workspace_id"]

    def dashboard(command):
        return fixture.admin(
            "agents",
            {"workspace_id": w, "command": command},
            fixture.setup["instance_admin_key"]["secret"],
        )

    async def observe(state):
        for _ in range(60):
            page = dashboard({"action": "list"})
            if len(page["agents"]) == 2 and page["agents"][0]["state"] == state:
                return page["agents"][0]
            await asyncio.sleep(0.15)
        raise AssertionError("expected auto-registration and state " + state)

    assert (await observe("online"))["pending"] == 0
    marker = fixture.root / "claude"
    record(
        marker,
        b'{"hook_event_name":"UserPromptSubmit","session_id":"test","prompt":"NEVER_SHARED"}',
    )
    await observe("working")
    await call(
        recipient,
        "workspace_update_status",
        profile="work",
        request={
            "workspace_id": w,
            "agent": "claude",
            "message": "Testing delivery",
            "operation_id": str(uuid4()),
            "status_id": str(uuid4()),
            "expected_revision": 0,
        },
    )
    page = await call(sender, "workspace_presence", **target)
    assert page["agents"][0]["task"] == "Testing delivery"
    assert "NEVER_SHARED" not in json.dumps(page)
    cmd = {"action": "send", "to": "claude", "operation_id": str(uuid4()), "body": "Admin test"}
    receipt = dashboard(cmd)
    assert receipt == dashboard(cmd)
    assert (await observe("working"))["pending"] == 1
    delivery = (await call(recipient, "workspace_poll_messages", **target))["messages"]
    assert (
        len(delivery) == 1
        and delivery[0]["sender"] == "@admin:" + delivery[0]["sender_admin_key_id"]
    )
    assert delivery[0]["message_id"] == receipt["message_id"]
    await call(recipient, "workspace_ack_message", message_id=receipt["message_id"], **target)
    record(marker, b'{"hook_event_name":"Stop","session_id":"test"}')
    assert (await observe("idle"))["pending"] == 0
    print("PASS: auto-registration, hook transitions, task, admin delivery and inbox count")


async def check():
    with WorkspaceFixture() as fixture:
        peer = fixture.root / "second"
        fixture.trust_profile(peer)
        workspace = fixture.setup["workspace_id"]
        token = fixture.admin(
            "invitations/individual",
            {
                "workspace_id": workspace,
                "role": "read_write",
                "expires_at": int(time.time()) + 3600,
            },
        )
        fixture.enroll_or_join(peer, "enroll", token["secret"])
        target = {"profile": "work", "scope": {"workspace_id": workspace}}
        a = bridge(fixture, "codex", fixture.profile)
        b = bridge(fixture, "claude", peer)
        async with Client(a) as sender, Client(b) as recipient:
            await presence(fixture, sender, recipient, target)
            for client in (sender, recipient):
                result = await call(client, "workspace_register_agent", **target)
                assert result["result"] == "registered"
            directory = await call(sender, "workspace_agents", **target)
            assert directory["agents"] == ["claude", "codex"]
            await refused(sender, "workspace_poll_messages", agent="claude", **target)
            poll = asyncio.create_task(
                call(recipient, "workspace_poll_messages", wait_seconds=8, **target)
            )
            await asyncio.sleep(0.5)
            assert not poll.done()
            request = {
                **target,
                "to": "claude",
                "body": "Line 1\nReady 🌊",
                "operation_id": str(uuid4()),
            }
            receipt = await call(sender, "workspace_send_message", **request)
            again = await call(sender, "workspace_send_message", **request)
            assert receipt == again
            messages = (await poll)["messages"]
            assert len(messages) == 1
            assert messages[0]["body"] == request["body"]
            assert await probe(fixture, workspace, "--watch") == messages[0]
            notice = await probe(fixture, workspace, "--hook")
            assert notice["hookSpecificOutput"]["hookEventName"] == "UserPromptSubmit"
            assert "Line 1" not in json.dumps(notice)
            stopped = await probe(fixture, workspace, "--after")
            assert "pending" in stopped["systemMessage"] and "Line 1" not in json.dumps(stopped)
            assert messages[0]["sender"] == "codex"
            assert messages[0]["sender_client_id"] == fixture.client_id
            assert messages[0]["message_id"] == receipt["message_id"]
            assert not (await call(sender, "workspace_poll_messages", **target))["messages"]
            assert (await call(recipient, "workspace_poll_messages", **target))[
                "messages"
            ] == messages
            await call(
                recipient, "workspace_ack_message", message_id=receipt["message_id"], **target
            )
            assert not (await call(recipient, "workspace_poll_messages", **target))["messages"]
            assert not await probe(fixture, workspace, "--hook")
            assert not await probe(fixture, workspace, "--after")
        await a.close()
        await b.close()
    print("PASS: two stdio hosts, mTLS delivery during wait, retry, redelivery and acknowledgement")


if __name__ == "__main__":
    asyncio.run(check())
