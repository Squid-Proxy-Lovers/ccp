-- Credentials live in private instance files. A fresh registration and a
-- fresh link always have new IDs, including after remove and reconfigure.
CREATE TABLE IF NOT EXISTS ccp_oauth_providers (
    id TEXT PRIMARY KEY NOT NULL,
    provider TEXT NOT NULL UNIQUE CHECK (provider IN ('discord', 'slack')),
    origin TEXT NOT NULL,
    client_id TEXT NOT NULL,
    tenant TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 0 CHECK (enabled IN (0, 1))
);
CREATE TABLE IF NOT EXISTS ccp_oauth_links (
    id TEXT PRIMARY KEY NOT NULL,
    registration TEXT NOT NULL REFERENCES ccp_oauth_providers(id) ON DELETE CASCADE,
    subject TEXT NOT NULL,
    key_id TEXT NOT NULL REFERENCES ccp_admin_keys(id) ON DELETE CASCADE,
    UNIQUE (registration, subject),
    UNIQUE (registration, key_id)
);
CREATE INDEX IF NOT EXISTS ccp_oauth_links_by_key ON ccp_oauth_links(key_id);
CREATE TRIGGER IF NOT EXISTS ccp_oauth_forget_revoked_key
AFTER UPDATE OF revoked_at ON ccp_admin_keys WHEN NEW.revoked_at IS NOT NULL
BEGIN
    DELETE FROM ccp_oauth_links WHERE key_id = NEW.id;
END;

-- Each save, including a reset, invalidates earlier Discord sessions and flows.
CREATE TABLE IF NOT EXISTS ccp_discord_role_policies (
    registration TEXT PRIMARY KEY NOT NULL REFERENCES ccp_oauth_providers(id) ON DELETE CASCADE,
    revision TEXT NOT NULL,
    policy TEXT NOT NULL CHECK (json_valid(policy))
);

-- One owner can open a single destination per Discord application. Rotating the
-- invitation ID makes old sign-in attempts ineligible after closing/reopening.
CREATE TABLE IF NOT EXISTS ccp_discord_signup (
    registration TEXT PRIMARY KEY REFERENCES ccp_oauth_providers(id) ON DELETE CASCADE,
    workspace_id TEXT NOT NULL REFERENCES ccp_workspaces(id) ON DELETE CASCADE,
    invitation TEXT NOT NULL UNIQUE
);
CREATE TRIGGER IF NOT EXISTS ccp_close_discord_signup
AFTER UPDATE OF state, owner_admin_id ON ccp_workspaces
WHEN NEW.state != 'active' OR NEW.owner_admin_id IS NOT OLD.owner_admin_id
BEGIN
    DELETE FROM ccp_discord_signup WHERE workspace_id = OLD.id;
END;

-- Record the browser-only identity separately from the live link. Removing a
-- member or revoking their key must not let them sign up again on next login.
CREATE TABLE IF NOT EXISTS ccp_discord_members (
    registration TEXT NOT NULL REFERENCES ccp_oauth_providers(id) ON DELETE CASCADE,
    subject TEXT NOT NULL,
    key_id TEXT NOT NULL UNIQUE REFERENCES ccp_admin_keys(id) ON DELETE CASCADE,
    PRIMARY KEY (registration, subject)
);
CREATE TRIGGER IF NOT EXISTS ccp_retire_discord_member
AFTER UPDATE OF revoked_at, name ON ccp_admin_keys
WHEN NEW.revoked_at IS NOT NULL AND NEW.name = ''
    AND EXISTS (SELECT 1 FROM ccp_workspaces WHERE id = NEW.workspace_id AND state = 'purged')
BEGIN
    DELETE FROM ccp_discord_members WHERE key_id = OLD.id;
END;
