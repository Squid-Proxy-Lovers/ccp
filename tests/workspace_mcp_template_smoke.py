"""Real stdio, private template requests, Rust client and a read/write TLS grant."""

import json

from mcp_smoke import data
from workspace_mcp_content_smoke import call, refused
from workspace_mcp_write_smoke import count, no_requests


async def check_templates(fixture, client, scratch):
    workspace = fixture.setup["workspace_id"]
    guidance_args = {"profile": "office", "scope": {"workspace_id": workspace}}
    live = await call(client, "workspace_guidance", **guidance_args)
    profile = fixture.profile / "workspace-profile.sqlite3"
    before = profile.read_bytes()
    catalog = await call(client, "workspace_templates")
    assert {item["name"] for item in catalog["templates"]} == {
        "hill-climbing",
        "code-review",
        "research-handoff",
    }
    manifest = data(await client.call_tool("workspace_templates", {"name": "research-handoff"}))
    assert manifest["version"] == 1
    request = {
        "workspace_id": workspace,
        "name": manifest["name"],
        "variables": {"topic": "café"},
        "shelf_name": "investigation",
    }
    tool = "workspace_apply_template"
    await refused(client, tool, profile="office", request={"name": "code-review"})
    await refused(
        client,
        tool,
        profile="office",
        request={"workspace_id": workspace, "manifest": {**manifest, "version": 999}},
    )
    preview = await call(client, tool, profile="office", request={**request, "dry_run": True})
    shelf = preview["plan"]["shelves"][0]
    assert shelf["name"] == "investigation"
    assert "café" in shelf["books"][0]["seed_entries"][0]["text"]
    assert shelf["books"][0]["seed_entries"][1]["name"] == "Guidance draft"
    assert count(fixture, "ccp_content_shelves") == 0
    assert profile.read_bytes() == before
    no_requests(scratch)
    reply = await client.call_tool(tool, {"profile": "office", "request": request})
    result = data(reply)
    assert result["workspace_id"] == workspace and result["dry_run"] is False
    assert "owner" in result["guidance"]
    assert len(result["steps"]) == 14
    assert all(step["outcome"] == "created" for step in result["steps"])
    delivered = json.loads(reply.content[-1].text)["_ccp_guidance"]
    assert delivered["workspace_ids"] == [workspace] and delivered["status"] == "current"
    del request["name"]
    request["manifest"] = manifest
    again = await call(client, tool, profile="office", request=request)
    assert [step["id"] for step in again["steps"]] == [step["id"] for step in result["steps"]]
    assert all(step["outcome"] == "reused" for step in again["steps"])
    assert count(fixture, "ccp_content_shelves") == 1
    assert count(fixture, "ccp_content_books") == 6
    assert await call(client, "workspace_guidance", **guidance_args) == live
    no_requests(scratch)
