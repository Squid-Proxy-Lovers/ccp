"""Count live mTLS connections across real workspace MCP reads and grant changes."""

from __future__ import annotations

import asyncio
import time

from ccp_mcp_server.workspace import build_server
from ccp_mcp_server.workspace_config import WorkspaceConfig
from ccp_mcp_server.workspace_runtime import WorkspaceRuntime
from fastmcp import Client
from mcp_smoke import data
from workspace_mcp_delivery import sideband
from workspace_mcp_fixture import WorkspaceFixture


async def forward(reader, writer):
    try:
        while chunk := await reader.read(65536):
            writer.write(chunk)
            await writer.drain()
    finally:
        writer.close()


class CountedFixture(WorkspaceFixture):
    """Forward encrypted loopback traffic without terminating TLS or recording payloads."""

    connections = 0

    def wait_ready(self):
        startup = super().wait_ready()
        self.upstream = int(startup["mtls_address"].rsplit(":", 1)[1])
        startup["mtls_address"] = f"127.0.0.1:{self.port}"
        return startup

    async def accept(self, reader, writer):
        self.connections += 1
        try:
            upstream, stream = await asyncio.open_connection("127.0.0.1", self.upstream)
            await asyncio.gather(forward(reader, stream), forward(upstream, writer))
        except OSError:
            # Either peer may close while the other finishes writing.
            writer.close()

    def enroll_peer(self):
        self.trust_profile(self.peer)
        token = self.admin(
            "invitations/individual",
            {
                "workspace_id": self.setup["workspace_id"],
                "role": "read",
                "expires_at": int(time.time()) + 3600,
            },
        )
        return self.enroll_or_join(self.peer, "enroll", token["secret"])["client_id"]


async def shelves(client, workspace, profile, client_id):
    reply = await client.call_tool(
        "workspace_shelves", {"scope": {"workspace_id": workspace}, "profile": profile}
    )
    assert data(reply)["workspace_id"] == workspace
    guidance = sideband(reply)
    assert guidance["status"] == "current" and len(guidance["boards"]) == 2
    for board in guidance["boards"]:
        assert board["context"]["client_id"] == client_id
    return guidance["boards"][1]["context"]


async def check_reads(fixture, client, peer_id):
    workspace = fixture.setup["workspace_id"]
    start = fixture.connections
    for _ in range(3):
        listing = await client.call_tool("workspace_list", {"profile": "first"})
        assert data(listing)["workspaces"][0]["id"] == workspace
        assert sideband(listing)["status"] == "current"
        original = await shelves(client, workspace, "first", fixture.client_id)
    # Six primary calls plus automatic guidance. Require reuse across calls
    # without relying on elapsed time or a fixed number of pooled sockets.
    assert 0 < fixture.connections - start < 6, "workspace reads did not reuse mTLS connections"

    await shelves(client, workspace, "peer", peer_id)
    rotated = await asyncio.to_thread(
        fixture.command, fixture.client, "workspace", "renew", "--profile", fixture.profile
    )
    assert rotated["credential_id"] != original["credential_id"]
    after_rotation = fixture.connections
    current = await shelves(client, workspace, "first", fixture.client_id)
    assert current["credential_id"] == rotated["credential_id"]
    assert fixture.connections > after_rotation

    fixture.admin("grants/revoke", {"grant_id": current["workspace_grant_id"]})
    denied = await client.call_tool(
        "workspace_shelves",
        {"scope": {"workspace_id": workspace}, "profile": "first"},
        raise_on_error=False,
    )
    assert denied.is_error
    await shelves(client, workspace, "peer", peer_id)


async def check():
    fixture = CountedFixture()
    async with await asyncio.start_server(fixture.accept, "127.0.0.1", 0) as relay:
        fixture.port = relay.sockets[0].getsockname()[1]
        with fixture:
            fixture.peer = fixture.root / "peer"
            peer_id = fixture.enroll_peer()
            assert peer_id != fixture.client_id
            config = WorkspaceConfig(
                fixture.client, {"first": fixture.profile, "peer": fixture.peer}
            )
            with WorkspaceRuntime(config) as runtime:
                async with Client(build_server(runtime)) as client:
                    await check_reads(fixture, client, peer_id)
    print("PASS: workspace connection reuse, credential rotation and per-profile revocation")
