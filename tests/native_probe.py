"""Run only in disposable hosted jobs; never print profile or protocol content."""
import asyncio
import json
import os
from pathlib import Path

from fastmcp import Client
from fastmcp.client.transports import StdioTransport
from workspace_mcp_fixture import WorkspaceFixture


async def probe(fixture=None):
    host = Path.home() / ".cursor/mcp.json"
    entry = json.loads(host.read_text(encoding="utf-8-sig"))["mcpServers"]["ccp-workspace"]
    env = entry["env"]
    assert Path(env["CCP_CLIENT_BIN"]).is_file()
    config = Path(env["CCP_WORKSPACE_CONFIG"])
    config.parent.mkdir(mode=0o700, exist_ok=True)
    profile = fixture.profile if fixture else config.parent / "not-enrolled"
    with config.open("x") as output:
        json.dump({"format": 1, "profiles": {"office": str(profile)}}, output)
    config.chmod(0o600)
    transport = StdioTransport(command=entry["command"], args=entry.get("args", []),
                               env=env, keep_alive=False)
    async with Client(transport) as raw:
        assert "workspace_profiles" in {tool.name for tool in await raw.list_tools()}
        print("Registered stdio host initialized and listed workspace tools")
        if not fixture:
            from mcp_smoke import data
            assert data(await raw.call_tool("workspace_profiles", {})) == ["office"]
            print("Windows alias discovery only; no enrollment")
        if fixture:
            from workspace_mcp_smoke import call, choice, selected
            client = await selected(raw)
            assert await call(client, "workspace_profiles") == ["office"]
            workspace = fixture.setup["workspace_id"]
            await call(client, "workspace_select", profile="office", choice=choice(workspace))
            target = await call(client, "workspace_target", profile="office")
            assert target["workspace"]["id"] == workspace
            assert (await call(client, "workspace_profile", profile="office"))["client_id"] == fixture.client_id
            print("MCP target and reopened client identity match")


if __name__ == "__main__":
    try:
        if os.name == "nt":
            asyncio.run(probe())
        else:
            with WorkspaceFixture() as fixture:
                listing = fixture.command(fixture.client, "workspace", "workspaces",
                                          "--profile", fixture.profile)
                assert fixture.setup["workspace_id"] in json.dumps(listing)
                print("CLI enrollment and separate workspace lookup passed")
                asyncio.run(probe(fixture))
    except Exception as error:
        import traceback
        for frame in traceback.extract_tb(error.__traceback__):
            print(Path(frame.filename).name, frame.name, frame.lineno)
        raise SystemExit(type(error).__name__) from None
