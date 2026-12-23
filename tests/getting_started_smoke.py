# SPDX-License-Identifier: AGPL-3.0-or-later
"""Exercise the published CLI and bridge examples against a temporary TLS server."""

import asyncio
import json
import os
import re
import shlex
import subprocess
from pathlib import Path

from ccp_mcp_server.workspace import build_server
from ccp_mcp_server.workspace_config import load_config
from ccp_mcp_server.workspace_runtime import WorkspaceRuntime
from fastmcp import Client
from workspace_mcp_fixture import WorkspaceFixture
from workspace_mcp_smoke import call

GUIDES = Path(__file__).resolve().parents[1] / "getting-started"


async def check(fixture):
    workspace = fixture.setup["workspace_id"]
    invitation = fixture.admin(
        "invitations/link",
        {"workspace_id": workspace, "role": "read"},
    )
    home = fixture.root / "guide"
    home.mkdir(mode=0o700)
    assert "\nccp-client enroll\n" in (GUIDES / "join.md").read_text()
    # Use the noninteractive equivalent of hidden paste. Never pass the link in argv.
    enrolled = subprocess.run(  # noqa: S603 -- fixed arguments and fixture binary
        [fixture.client, "enroll", "-"],
        input=invitation["enrollment_link"],
        env=dict(os.environ, CCP_CLIENT_HOME=str(home)),
        text=True,
        capture_output=True,
        timeout=20,
        check=True,
    )
    profile = home / "workspaces" / "first"
    assert str(profile) in enrolled.stdout
    assert invitation["enrollment_link"] not in enrolled.stdout + enrolled.stderr

    page = (GUIDES / "use.md").read_text()
    commands = re.findall(r"^ccp-client(?:\.exe)? (workspace .+)$", page, re.MULTILINE)
    assert len(commands) == 2 and commands[0] == commands[1]
    args = shlex.split(commands[0])
    assert args == ["workspace", "workspaces", "--profile", "PROFILE_PATH"]
    result = fixture.command(fixture.client, *args[:-1], profile)
    assert [item["id"] for item in result["workspaces"]] == [workspace]

    example = json.loads(page.split("```json\n")[1].split("```")[0])
    assert example["profiles"]["team"] == "PROFILE_PATH"
    example["profiles"]["team"] = str(profile)
    config = home / "workspace-mcp.json"
    config.write_text(json.dumps(example))
    config.chmod(0o600)
    with WorkspaceRuntime(load_config(config, fixture.client)) as runtime:
        async with Client(build_server(runtime)) as client:
            listing = await call(client, "workspace_list", profile="team")
            assert listing["workspaces"][0]["id"] == workspace
            target = await call(client, "workspace_target", profile="team", workspace_id=workspace)
            assert target["workspace"]["id"] == workspace


if __name__ == "__main__":
    with WorkspaceFixture() as fixture:
        asyncio.run(check(fixture))
    print("PASS: enrollment, discovery and explicit workspace targeting")
