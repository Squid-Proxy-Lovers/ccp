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
