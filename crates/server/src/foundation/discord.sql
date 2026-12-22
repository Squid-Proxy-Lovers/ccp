-- Opt-in only. A random route ID is the revision and the queue generation.
CREATE TABLE IF NOT EXISTS ccp_discord_routes (
    id TEXT PRIMARY KEY NOT NULL,
    workspace_id TEXT NOT NULL REFERENCES ccp_workspaces(id),
    key_id TEXT NOT NULL REFERENCES ccp_admin_keys(id),
    channel_id TEXT NOT NULL,
    webhook_id TEXT NOT NULL,
    endpoint BLOB,
    events TEXT NOT NULL CHECK (json_valid(events)),
    panel TEXT,
    after_id INTEGER NOT NULL,
    update_seen TEXT,
    next_at INTEGER NOT NULL DEFAULT 0,
    status TEXT NOT NULL DEFAULT 'ready',
    status_at INTEGER NOT NULL,
    UNIQUE (workspace_id, channel_id)
);
CREATE INDEX IF NOT EXISTS ccp_discord_key ON ccp_discord_routes(key_id);
-- A rate limit still applies when a webhook is reconnected or used elsewhere.
-- Only the public webhook snowflake (or '*' for a global limit) and deadline.
CREATE TABLE IF NOT EXISTS ccp_discord_limits (
    bucket TEXT PRIMARY KEY NOT NULL,
    until_at INTEGER NOT NULL
);
CREATE VIEW IF NOT EXISTS ccp_discord_schedule AS
SELECT r.*, max(r.next_at, coalesce(g.until_at,0), coalesce(h.until_at,0)) AS due
FROM ccp_discord_routes r
LEFT JOIN ccp_discord_limits g ON g.bucket='*'
LEFT JOIN ccp_discord_limits h ON h.bucket=r.webhook_id;
CREATE UNIQUE INDEX IF NOT EXISTS ccp_discord_test_request
ON ccp_access_audit(workspace_id, target_id) WHERE action='test_discord';
CREATE INDEX IF NOT EXISTS ccp_discord_activity ON ccp_access_audit(workspace_id, id)
    WHERE action IN ('register_client','admit_client','redeem_invitation',
                     'change_work_status','clear_client_work_status','save_workspace_guidance');

-- Coalesce bursts. At most five rows per channel, no event payloads or tokens.
CREATE TABLE IF NOT EXISTS ccp_discord_queue (
    id INTEGER PRIMARY KEY,
    route TEXT NOT NULL REFERENCES ccp_discord_routes(id) ON DELETE CASCADE,
    kind TEXT NOT NULL CHECK (kind IN ('enrollment','work','guidance','update','test')),
    attempts INTEGER NOT NULL DEFAULT 0,
    sending INTEGER NOT NULL DEFAULT 0,
    UNIQUE (route, kind)
);

-- Discard consent and outstanding deliveries at the same commit as revocation.
CREATE TRIGGER IF NOT EXISTS ccp_discord_workspace
AFTER UPDATE OF state, owner_admin_id ON ccp_workspaces
WHEN NEW.state != 'active' OR OLD.owner_admin_id IS NOT NEW.owner_admin_id
BEGIN
    DELETE FROM ccp_discord_routes WHERE workspace_id = OLD.id;
END;
CREATE TRIGGER IF NOT EXISTS ccp_discord_revoke
AFTER UPDATE OF revoked_at ON ccp_admin_keys WHEN NEW.revoked_at IS NOT NULL
BEGIN
    DELETE FROM ccp_discord_routes WHERE key_id = OLD.id;
END;
CREATE TRIGGER IF NOT EXISTS ccp_discord_restrict
AFTER INSERT ON ccp_workspace_key_permissions
BEGIN
    DELETE FROM ccp_discord_routes WHERE key_id = NEW.key_id;
END;
CREATE TRIGGER IF NOT EXISTS ccp_discord_disabled
AFTER UPDATE OF enabled ON ccp_admin_principals WHEN NEW.enabled = 0
BEGIN
    DELETE FROM ccp_discord_routes WHERE key_id IN
        (SELECT id FROM ccp_admin_keys WHERE admin_id = NEW.id);
END;

CREATE VIEW IF NOT EXISTS ccp_discord_activity_feed AS
SELECT workspace_id, id, CASE
    WHEN action IN ('register_client','admit_client','redeem_invitation') THEN 'enrollment'
    WHEN action IN ('change_work_status','clear_client_work_status') THEN 'work'
    WHEN action = 'save_workspace_guidance' THEN 'guidance'
END AS kind
FROM ccp_access_audit
WHERE action IN ('register_client','admit_client','redeem_invitation',
                 'change_work_status','clear_client_work_status','save_workspace_guidance');
