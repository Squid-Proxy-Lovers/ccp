"""Use generated launch commands against two disposable, independently enrolled profiles."""

import argparse
import asyncio
import json
import sys
import time
from dataclasses import asdict
from uuid import uuid4

from ccp_mcp_server.agent_formats import HOSTS
from ccp_mcp_server.coordination import Capabilities, NewTask, TaskChange
from fastmcp import Client
from fastmcp.client.transports import StdioTransport
from workspace_mcp_content_smoke import call, refused
from workspace_mcp_fixture import WorkspaceFixture


async def cli(*args, fields=None):
    proc = await asyncio.create_subprocess_exec(
        sys.executable,
        "-I",
        "-m",
        "ccp_mcp_server.agent_hosts",
        *map(str, args),
        stdout=asyncio.subprocess.PIPE,
        stdin=asyncio.subprocess.PIPE,
    )
    try:
        out, _ = await asyncio.wait_for(proc.communicate(json.dumps(fields).encode()), 30)
        assert proc.returncode == 0, args[0]
        return json.loads(out) if out else None
    finally:
        if proc.returncode is None:
            proc.kill()
            await proc.wait()


async def check(fixture):
    workspace = fixture.setup["workspace_id"]
    peer = fixture.root / "second profile"
    fixture.trust_profile(peer)
    invitation = fixture.admin(
        "invitations/individual",
        {
            "workspace_id": workspace,
            "role": "read_write",
            "expires_at": int(time.time()) + 3600,
        },
    )
    fixture.enroll_or_join(peer, "enroll", invitation["secret"])
    common = ["--client", fixture.client, "--workspace-id", workspace]
    first = [*common, "--profile-dir", fixture.profile]
    second = [*common, "--profile-dir", peer, "--team"]
    harness = [*first, "--agent", "cursor"]
    assert (await cli("check", *harness))["ok"]
    schema = await cli("schema", *harness)
    assert "workspace_board" in schema and "workspace_selection_open" not in schema
    cursor = (await cli("config", "cursor", *first))["mcpServers"]["ccp"]
    opencode = (await cli("config", "opencode", *second))["mcp"]["servers"]["ccp"]["command"]
    a = StdioTransport(**cursor, keep_alive=False)
    b = StdioTransport(command=opencode[0], args=opencode[1:], keep_alive=False)
    target = {"profile": "mail", "scope": {"workspace_id": workspace}}
    async with Client(a) as sender, Client(b) as recipient:
        full = {t.name for t in await sender.list_tools()}
        team = {t.name for t in await recipient.list_tools()}
        assert {"workspace_board", "workspace_content_changes", "workspace_presence"} <= team < full
        assert "workspace_selection_open" not in team
        for _ in range(50):
            agents = (await call(sender, "workspace_agents", **target))["agents"]
            if agents == ["cursor", "opencode"]:
                break
            await asyncio.sleep(0.15)
        assert agents == ["cursor", "opencode"]
        await refused(sender, "workspace_poll_messages", agent="opencode", **target)
        receipt = await call(
            sender,
            "workspace_send_message",
            to="opencode",
            body="ready",
            operation_id=str(uuid4()),
            **target,
        )
        messages = (await call(recipient, "workspace_poll_messages", **target))["messages"]
        assert len(messages) == 1 and messages[0]["sender"] == "cursor"
        assert messages[0]["message_id"] == receipt["message_id"]
        await call(recipient, "workspace_ack_message", message_id=receipt["message_id"], **target)
        assert not (await call(recipient, "workspace_poll_messages", **target))["messages"]
        capabilities = Capabilities(model="fixture", repo="ccp", tools=["rust"], skills=["review"])
        await call(
            recipient, "workspace_set_capabilities", capabilities=asdict(capabilities), **target
        )
        board = await call(sender, "workspace_board", **target)
        assert board["capabilities"][0]["skills"] == capabilities.skills
        task = NewTask(title="Review", auto_assign=True)
        receipt = await call(
            sender,
            "workspace_create_task",
            task={"title": task.title, "auto_assign": task.auto_assign},
            **target,
        )
        assert receipt["assignee"] == "opencode"
        board = await call(recipient, "workspace_board", **target)
        row = next(t for t in board["tasks"] if t["id"] == receipt["id"])
        update = TaskChange(
            id=row["id"],
            revision=row["revision"],
            state="assigned",
            assignee="cursor",
            handoff="Check the result",
            outcome="",
        )
        await call(recipient, "workspace_update_task", task=asdict(update), **target)
    result = await cli("call", "workspace_board", *harness, fields={})
    assert result["content"] and result["result"]["workspace_id"] == workspace
    assert result["result"]["tasks"][0]["handoff"] == update.handoff
    print(
        f"Passed generated hosts, registration, delivery, acknowledgment, assignment and JSON harness ({len(full)} full, {len(team)} team)"
    )


async def check_presets(fixture):
    """Parse every snippet and test its argv, without installing commercial hosts."""
    import tomllib
    import yaml

    limit = asyncio.Semaphore(4)

    async def probe(host):
        async with limit:
            file = fixture.root / (host + ".conf")
            await cli(
                "config",
                host,
                "--profile-dir",
                fixture.profile,
                "--client",
                fixture.client,
                "--output",
                file,
            )
            text = file.read_text()
            if host in ("goose", "continue"):
                data = yaml.safe_load(text)
            elif host in ("codex", "vibe"):
                data = tomllib.loads(text)
            else:
                data = json.loads(text)
            while isinstance(data, list) or not ("command" in data or "cmd" in data):
                data = data[0] if isinstance(data, list) else next(iter(data.values()))
            command = data.get("command", data.get("cmd"))
            argv = command if isinstance(command, list) else [command, *data["args"]]
            assert argv[argv.index("--agent") + 1] == host
            transport = StdioTransport(command=argv[0], args=argv[1:], keep_alive=False)
            async with Client(transport, timeout=30) as client:
                assert len(await client.list_tools()) == 51
                page = await call(client, "workspace_list", profile="mail")
                assert page["workspaces"][0]["id"] == fixture.setup["workspace_id"]
            print("Passed", host)

    await asyncio.gather(*(probe(host) for host in HOSTS))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--all-hosts",
        action="store_true",
        help="Also launch every preset (Python 3.11+ and PyYAML)",
    )
    args = parser.parse_args()
    with WorkspaceFixture() as fixture:
        asyncio.run(check(fixture))
        if args.all_hosts:
            asyncio.run(check_presets(fixture))
