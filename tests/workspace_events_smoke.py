"""Exercise real HTTPS and mTLS streams against a disposable workspace."""

import asyncio
import json
import urllib.request
from contextlib import AsyncExitStack
from uuid import uuid4

from ccp_mcp_server.workspace_config import WorkspaceConfig
from ccp_mcp_server.workspace_events import EventFeed
from ccp_mcp_server.workspace_mail import Inbox
from ccp_mcp_server.workspace_runtime import WorkspaceRuntime
from workspace_mcp_content_smoke import populate
from workspace_mcp_fixture import WorkspaceFixture


async def notice(feed, expected):
    assert await asyncio.wait_for(feed.wait(1), 5) == expected, expected


async def main():
    with (
        WorkspaceFixture() as f,
        WorkspaceRuntime(WorkspaceConfig(f.client, {"work": f.profile})) as rt,
    ):
        w = f.setup["workspace_id"]
        a = Inbox(rt, "work", w, "alpha")
        b = Inbox(rt, "work", w, "beta")
        async with AsyncExitStack() as stack:
            for agent in (a, b):
                await agent.request("register")
            denied = EventFeed(Inbox(rt, "work", w, "unregistered"), "tasks")
            stack.push_async_callback(denied.close)
            await notice(denied, "poll")
            mail = EventFeed(b, "messages")
            tasks = EventFeed(a, "tasks")
            for feed in (mail, tasks):
                stack.push_async_callback(feed.close)
                await notice(feed, "sync")
            # The fixture owns the loopback HTTPS origin and the path is fixed.
            request = urllib.request.Request(  # noqa: S310
                f.https + "/api/v1/admin/events",
                data=json.dumps({"workspace_id": w}).encode(),
                headers={
                    "content-type": "application/json",
                    "authorization": "Bearer " + f.setup["workspace_owner_key"]["secret"],
                },
            )
            stream = stack.enter_context(f.opener.open(request, timeout=5))
            assert stream.readline() == b'data: {"kind":"sync"}\n'
            assert stream.readline() == b"\n"
            await b.request("heartbeat", state="online")
            assert stream.readline() == b'data: {"kind":"status"}\n'
            await b.request("send", to="alpha", operation_id=str(uuid4()), body="unrelated")
            try:
                await asyncio.wait_for(mail.wait(1), 0.35)
            except TimeoutError:
                pass
            else:
                raise AssertionError("unrelated message signaled")
            await a.request("send", to="beta", operation_id=str(uuid4()), body="first")
            await notice(mail, "messages")
            await mail.close()
            await a.request("send", to="beta", operation_id=str(uuid4()), body="offline")
            await notice(mail, "sync")
            messages = (await b.poll(10, 0))["messages"]
            assert [msg["body"] for msg in messages] == ["first", "offline"]
            await a.request("task_create", title="test", assignee="beta", operation_id=str(uuid4()))
            await notice(tasks, "tasks")
            await tasks.close()
            content = EventFeed(a, "content")
            stack.push_async_callback(content.close)
            await notice(content, "sync")
            await asyncio.to_thread(populate, f)
            await notice(content, "content")
            print("PASS content revision event")
            await notice(mail, "messages")
            print(
                "PASS event authorization, status, recipient filtering, reconnect, queued mail and assignment"
            )


if __name__ == "__main__":
    asyncio.run(main())
