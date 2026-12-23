-- Names stay bound to a client across certificate renewals.
CREATE TABLE IF NOT EXISTS ccp_agents (
    workspace_id TEXT NOT NULL REFERENCES ccp_workspaces(id),
    name TEXT NOT NULL CHECK(length(name) BETWEEN 1 AND 64),
    client_id TEXT NOT NULL REFERENCES ccp_clients(id),
    PRIMARY KEY(workspace_id,name)
);
CREATE TABLE IF NOT EXISTS ccp_mail (
    sequence INTEGER PRIMARY KEY,
    workspace_id TEXT NOT NULL,
    message_id TEXT NOT NULL UNIQUE,
    sender TEXT NOT NULL,
    admin_key_id TEXT REFERENCES ccp_admin_keys(id),
    agent_sender TEXT GENERATED ALWAYS AS (CASE WHEN admin_key_id IS NULL THEN sender END) VIRTUAL,
    recipient TEXT NOT NULL,
    operation_id TEXT NOT NULL,
    digest BLOB NOT NULL,
    body TEXT,
    sent_at INTEGER NOT NULL,
    ack_at INTEGER,
    CHECK ((body IS NULL) = (ack_at IS NOT NULL)),
    UNIQUE (workspace_id,sender,operation_id),
    CHECK (admin_key_id IS NULL OR sender = '@admin:' || admin_key_id),
    FOREIGN KEY(workspace_id,agent_sender) REFERENCES ccp_agents(workspace_id,name),
    FOREIGN KEY(workspace_id,recipient) REFERENCES ccp_agents(workspace_id,name)
);
CREATE INDEX IF NOT EXISTS ccp_mail_inbox ON ccp_mail(workspace_id,recipient,sequence) WHERE ack_at IS NULL;
CREATE INDEX IF NOT EXISTS ccp_mail_receipts ON ccp_mail(workspace_id,ack_at) WHERE ack_at IS NOT NULL;

CREATE TABLE IF NOT EXISTS ccp_agent_presence (
    workspace_id TEXT NOT NULL,
    name TEXT NOT NULL,
    last_seen INTEGER NOT NULL,
    state TEXT NOT NULL CHECK(state IN ('online','working','idle')),
    PRIMARY KEY(workspace_id,name),
    FOREIGN KEY(workspace_id,name) REFERENCES ccp_agents(workspace_id,name)
);
