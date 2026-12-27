-- Absence preserves full membership or an inheriting key. An explicit [] is read-only.
CREATE TABLE IF NOT EXISTS ccp_workspace_admin_permissions (
    workspace_id TEXT NOT NULL,
    admin_id TEXT NOT NULL,
    permissions TEXT NOT NULL CHECK (json_valid(permissions) AND json_type(permissions) = 'array'),
    PRIMARY KEY (workspace_id, admin_id),
    FOREIGN KEY (workspace_id, admin_id)
        REFERENCES ccp_workspace_admins(workspace_id, admin_id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS ccp_workspace_key_permissions (
    key_id TEXT PRIMARY KEY NOT NULL REFERENCES ccp_admin_keys(id) ON DELETE CASCADE,
    permissions TEXT NOT NULL CHECK (json_valid(permissions) AND json_type(permissions) = 'array')
);
CREATE TABLE IF NOT EXISTS ccp_permission_audit (
    id INTEGER PRIMARY KEY,
    workspace_id TEXT NOT NULL REFERENCES ccp_workspaces(id) ON DELETE RESTRICT,
    actor_id TEXT NOT NULL,
    actor_key_id TEXT,
    target_kind TEXT NOT NULL,
    target_id TEXT NOT NULL,
    previous_permissions TEXT CHECK (previous_permissions IS NULL OR
        (json_valid(previous_permissions) AND json_type(previous_permissions) = 'array')),
    permissions TEXT CHECK (permissions IS NULL OR
        (json_valid(permissions) AND json_type(permissions) = 'array')),
    recorded_at INTEGER NOT NULL CHECK (recorded_at >= 0)
);

-- Also clean up on connections without foreign key enforcement. Revocation and
-- transfer both remove memberships. The new owner's keys keep their own caps.
CREATE TRIGGER IF NOT EXISTS ccp_remove_admin_permissions
AFTER DELETE ON ccp_workspace_admins
BEGIN
    DELETE FROM ccp_workspace_admin_permissions
    WHERE workspace_id = OLD.workspace_id AND admin_id = OLD.admin_id;
END;
CREATE TRIGGER IF NOT EXISTS ccp_remove_key_permissions
AFTER DELETE ON ccp_admin_keys
BEGIN
    DELETE FROM ccp_workspace_key_permissions WHERE key_id = OLD.id;
END;

-- Workspace cleanup retires keys in batches and retains their identities.
CREATE TRIGGER IF NOT EXISTS ccp_retire_key_permissions
AFTER UPDATE OF revoked_at, name ON ccp_admin_keys
WHEN NEW.revoked_at IS NOT NULL AND NEW.name = ''
    AND EXISTS (SELECT 1 FROM ccp_workspaces WHERE id = NEW.workspace_id AND state = 'purged')
BEGIN
    DELETE FROM ccp_workspace_key_permissions WHERE key_id = NEW.id;
END;
CREATE TRIGGER IF NOT EXISTS ccp_validate_key_permissions
BEFORE INSERT ON ccp_workspace_key_permissions
WHEN NOT EXISTS (
    SELECT 1 FROM ccp_admin_keys k JOIN ccp_workspaces w ON w.id = k.workspace_id
    WHERE k.id = NEW.key_id AND w.state != 'purged'
)
BEGIN SELECT RAISE(ABORT, 'permissions require a workspace key'); END;
CREATE TRIGGER IF NOT EXISTS ccp_validate_key_permissions_update
BEFORE UPDATE OF key_id ON ccp_workspace_key_permissions
WHEN NOT EXISTS (
    SELECT 1 FROM ccp_admin_keys k JOIN ccp_workspaces w ON w.id = k.workspace_id
    WHERE k.id = NEW.key_id AND w.state != 'purged'
)
BEGIN SELECT RAISE(ABORT, 'permissions require a workspace key'); END;
