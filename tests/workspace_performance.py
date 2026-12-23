# SPDX-License-Identifier: AGPL-3.0-or-later
"""Compare workspace read paths on a disposable local server. No production profiles."""

import asyncio
import json
import os
import sqlite3
import statistics
import sys
import time
from contextlib import closing
from uuid import UUID

from ccp_mcp_server.workspace_config import WorkspaceConfig
from ccp_mcp_server.workspace_mail import Inbox
from ccp_mcp_server.workspace_runtime import WorkspaceRuntime
from workspace_mcp_fixture import WorkspaceFixture


def report(label, samples):
    print(
        f"{label:32} median {statistics.median(samples) * 1000:8.2f} ms ({len(samples)} calls)",
        flush=True,
    )


async def measure(label, operation, n=11):
    expected = await operation()
    samples = []
    for _ in range(n):
        start = time.perf_counter()
        result = await operation()
        samples.append(time.perf_counter() - start)
        assert result == expected
    report(label, samples)
    return expected


async def client_reads(f):
    workspace = f.setup["workspace_id"]
    with WorkspaceRuntime(WorkspaceConfig(f.client, {"work": f.profile})) as runtime:
        inbox = Inbox(runtime, "work", workspace, "codex")
        await inbox.request("register")

        async def poll():
            return (await inbox.poll(10, 0))["messages"]

        assert await measure("one-shot mail poll", poll) == []
        async with runtime.process.lifespan(None):
            assert await measure("pooled mail poll", poll) == []

    config = f.root / "settings.json"
    config.write_text(json.dumps({"format": 1, "profiles": {"work": str(f.profile)}}))
    config.chmod(0o600)
    env = dict(
        os.environ,
        CCP_AGENT_NAME="codex",
        CCP_CLIENT_BIN=str(f.client),
        CCP_WORKSPACE_CONFIG=str(config),
    )

    async def hook():
        child = await asyncio.create_subprocess_exec(
            sys.executable,
            "-m",
            "ccp_mcp_server.inbox",
            "--profile",
            "work",
            "--workspace",
            workspace,
            "--hook",
            env=env,
            stdout=asyncio.subprocess.PIPE,
        )
        out, _ = await child.communicate()
        assert child.returncode == 0
        return out

    assert not await measure("prompt hook (empty)", hook, 5)


def seed(db, f):
    w = f.setup["workspace_id"]
    c = f.client_id
    now = int(time.time())
    names = ["codex", *(f"worker{i}" for i in range(1, 32))]
    db.executemany(
        "INSERT INTO ccp_agents(workspace_id,name,client_id) VALUES(?,?,?)",
        [(w, a, c) for a in names[1:]],
    )

    db.executemany(
        "INSERT INTO ccp_agent_presence(workspace_id,name,last_seen,state) VALUES(?,?,?,?)",
        [(w, a, now, "working" if i < 8 else "online") for i, a in enumerate(names)],
    )

    def rows():
        for i in range(10008):
            state = "working" if i < 8 else "completed"
            agent = names[i % len(names)]
            task = dict(
                id=str(UUID(int=i + 1)),
                state=state,
                assignee=agent,
                creator="codex",
                assigned_by="codex",
                updated_by=agent,
                dependencies=[],
                title=f"Review task {i}",
                details="a" * 384,
                handoff="",
                outcome="",
                group_id=None,
                group_name=None,
                revision=2,
                updated_at=now - i // 4,
            )
            yield (
                w,
                task["id"],
                state,
                task["updated_at"],
                json.dumps(task, separators=(",", ":")),
            )

    db.executemany(
        "INSERT INTO ccp_agent_tasks(workspace_id,id,state,updated_at,task) VALUES(?,?,?,?,?)",
        rows(),
    )
    shelf, book = str(UUID(int=1)), str(UUID(int=2))
    ids = [str(UUID(int=10_000_000 + i)) for i in range(31000)]
    db.execute(
        "INSERT INTO ccp_content_shelves(id,workspace_id,name,description,created_at) VALUES(?,?,'s','',?)",
        (shelf, w, now - 50000),
    )
    db.execute(
        "INSERT INTO ccp_content_books(id,workspace_id,shelf_id,name,description,created_at) VALUES(?,?,?,'b','',?)",
        (book, w, shelf, now - 50000),
    )
    db.executemany(
        "INSERT INTO ccp_content_entries(id,workspace_id,book_id,name,owner_client_id,revision,archived,created_at,updated_at) VALUES(?,?,?,?,?,1,0,?,?)",
        ((v, w, book, v, c, now - i, now - i) for i, v in enumerate(ids)),
    )
    db.executemany(
        "INSERT INTO ccp_content_versions(entry_id,workspace_id,revision,action,actor_kind,actor_id,client_id,recorded_at,content_json) VALUES(?,?,1,'create','credential',?,?,?,?)",
        ((v, w, c, c, now - i, json.dumps({"text": "a" * 1024})) for i, v in enumerate(ids)),
    )


def endpoints(f, phase):
    w = f.setup["workspace_id"]

    def directory():
        return f.admin("agents", {"workspace_id": w, "command": {"action": "list"}})["agents"]

    def overview():
        result = f.admin("workspaces/overview", {"workspace_id": w, "days": 30})
        result.pop("generated_at")
        return result

    results = []
    for name, fn in (("directory", directory), ("overview", overview)):
        first = fn()
        samples = []
        for _ in range(9):
            start = time.perf_counter()
            result = fn()
            samples.append(time.perf_counter() - start)
            assert result == first
        report(phase + " " + name, samples)
        results.append(first)
    assert len(results[0]) == 32
    assert sum(bool(agent["task"]) for agent in results[0]) == 8
    return results


def run():
    with WorkspaceFixture() as f:
        asyncio.run(client_reads(f))
        # Every index change here is confined to the fixture's temporary database.
        with closing(sqlite3.connect(f.data / "ccp.sqlite3", timeout=10)) as db:
            db.execute("PRAGMA foreign_keys=ON")
            with db:
                seed(db, f)
            definitions = db.execute("""SELECT sql FROM sqlite_schema WHERE type='index' AND name IN
                ('ccp_agent_tasks_open','ccp_agent_tasks_working','ccp_content_versions_overview')""").fetchall()
            assert len(definitions) == 3
            db.executescript("""
                DROP INDEX ccp_agent_tasks_working;
                DROP INDEX ccp_agent_tasks_open;
                DROP INDEX ccp_content_versions_overview;
                CREATE INDEX ccp_content_versions_recorded ON ccp_content_versions(workspace_id,recorded_at);
            """)
            previous = endpoints(f, "old indexes")
            db.execute("DROP INDEX ccp_content_versions_recorded")
            for (ddl,) in definitions:
                db.execute(ddl)
            assert endpoints(f, "new indexes") == previous
            print("PASS identical dashboard results and empty inbox reads")


if __name__ == "__main__":
    run()
