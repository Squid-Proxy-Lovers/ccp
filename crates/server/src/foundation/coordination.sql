-- Per-workspace agent coordination. Agent aliases are stable, not reassignable.
CREATE TABLE IF NOT EXISTS ccp_agent_tasks (
    workspace_id TEXT NOT NULL REFERENCES ccp_workspaces(id),
    id TEXT NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('backlog','assigned','working','blocked','completed')),
    updated_at INTEGER NOT NULL,
    task TEXT NOT NULL,
    PRIMARY KEY(workspace_id,id)
);
CREATE INDEX IF NOT EXISTS ccp_agent_tasks_board
    ON ccp_agent_tasks(workspace_id,(state='completed'),updated_at DESC);

-- Keep per-agent presence and assignment probes proportional to open work.
-- The board index also contains every completed task in the workspace.
CREATE INDEX IF NOT EXISTS ccp_agent_tasks_working
    ON ccp_agent_tasks(workspace_id, state, updated_at DESC) WHERE state='working';
CREATE INDEX IF NOT EXISTS ccp_agent_tasks_open
    ON ccp_agent_tasks(workspace_id) WHERE state!='completed';

CREATE TABLE IF NOT EXISTS ccp_agent_operations (
    workspace_id TEXT NOT NULL REFERENCES ccp_workspaces(id),
    actor TEXT NOT NULL,
    operation_id TEXT NOT NULL,
    digest BLOB NOT NULL,
    result_id TEXT NOT NULL,
    PRIMARY KEY(workspace_id,actor,operation_id)
);

CREATE TABLE IF NOT EXISTS ccp_agent_capabilities (
    workspace_id TEXT NOT NULL,
    agent TEXT NOT NULL,
    capabilities TEXT NOT NULL,
    PRIMARY KEY(workspace_id,agent),
    FOREIGN KEY(workspace_id,agent) REFERENCES ccp_agents(workspace_id,name)
);
CREATE TABLE IF NOT EXISTS ccp_agent_reservations (
    workspace_id TEXT NOT NULL,
    agent TEXT NOT NULL,
    repo TEXT NOT NULL,
    path TEXT NOT NULL,
    expires_at INTEGER NOT NULL,
    PRIMARY KEY(workspace_id,repo,path),
    FOREIGN KEY(workspace_id,agent) REFERENCES ccp_agents(workspace_id,name)
);
CREATE TABLE IF NOT EXISTS ccp_agent_usage (
    workspace_id TEXT NOT NULL,
    agent TEXT NOT NULL,
    model TEXT NOT NULL,
    input_tokens INTEGER NOT NULL CHECK(input_tokens BETWEEN 0 AND 9007199254740991),
    output_tokens INTEGER NOT NULL CHECK(output_tokens BETWEEN 0 AND 9007199254740991),
    cost_micros INTEGER NOT NULL CHECK(cost_micros BETWEEN 0 AND 9007199254740991),
    PRIMARY KEY(workspace_id,agent,model),
    FOREIGN KEY(workspace_id,agent) REFERENCES ccp_agents(workspace_id,name)
);
CREATE TABLE IF NOT EXISTS ccp_agent_events (
    seq INTEGER PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES ccp_workspaces(id),
    at INTEGER NOT NULL,
    actor TEXT NOT NULL,
    kind TEXT NOT NULL,
    summary TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS ccp_agent_events_recent ON ccp_agent_events(workspace_id,seq DESC);
CREATE INDEX IF NOT EXISTS ccp_mail_thread ON ccp_mail(workspace_id,thread_id,sequence DESC);
CREATE TABLE IF NOT EXISTS ccp_agent_groups (
    workspace_id TEXT NOT NULL REFERENCES ccp_workspaces(id),
    id TEXT NOT NULL,
    name TEXT NOT NULL COLLATE NOCASE,
    members TEXT NOT NULL,
    revision INTEGER NOT NULL,
    PRIMARY KEY(workspace_id,id),
    UNIQUE(workspace_id,name)
);
