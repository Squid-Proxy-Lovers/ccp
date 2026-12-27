CREATE TABLE IF NOT EXISTS ccp_structure_policy_versions (
    workspace_id TEXT NOT NULL REFERENCES ccp_workspaces(id) ON DELETE RESTRICT,
    revision INTEGER NOT NULL CHECK(revision>0),
    clients_create_shelves INTEGER NOT NULL CHECK(clients_create_shelves IN (0,1)),
    clients_create_books INTEGER NOT NULL CHECK(clients_create_books IN (0,1)),
    operation_id TEXT NOT NULL,
    actor_kind TEXT NOT NULL CHECK(actor_kind IN ('admin','key')),
    actor_id TEXT NOT NULL,
    changed_at INTEGER NOT NULL CHECK(changed_at>=0),
    PRIMARY KEY(workspace_id,revision),
    UNIQUE(workspace_id,operation_id)
);
CREATE TRIGGER IF NOT EXISTS ccp_immutable_structure_policy_version
BEFORE UPDATE ON ccp_structure_policy_versions
BEGIN SELECT RAISE(ABORT,'structure policy history is immutable'); END;
