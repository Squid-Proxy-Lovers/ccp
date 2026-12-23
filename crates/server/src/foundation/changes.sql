-- One number per committed version, in commit order and without gaps. Every
-- workspace counts for itself, so a number says nothing about the others.
-- Versions from before this table have no number. A mark tells a change from the
-- one that gets its number after an older copy of the data was restored.
CREATE TABLE IF NOT EXISTS ccp_content_change_heads (
    workspace_id TEXT PRIMARY KEY REFERENCES ccp_workspaces(id) ON DELETE RESTRICT,
    sequence INTEGER NOT NULL CHECK(sequence > 0)
);
CREATE TABLE IF NOT EXISTS ccp_content_changes (
    workspace_id TEXT NOT NULL,
    sequence INTEGER NOT NULL CHECK(sequence > 0),
    mark TEXT NOT NULL,
    entry_id TEXT NOT NULL,
    revision INTEGER NOT NULL,
    PRIMARY KEY(workspace_id, sequence),
    FOREIGN KEY(entry_id, revision, workspace_id)
        REFERENCES ccp_content_versions(entry_id, revision, workspace_id) ON DELETE CASCADE
);
-- The cascade from a purged version looks its row up by entry.
CREATE INDEX IF NOT EXISTS ccp_content_changes_entry
    ON ccp_content_changes(entry_id, revision, workspace_id);
CREATE TRIGGER IF NOT EXISTS ccp_number_content_change
AFTER INSERT ON ccp_content_versions
BEGIN
    INSERT INTO ccp_content_change_heads(workspace_id, sequence) VALUES (NEW.workspace_id, 1)
        ON CONFLICT(workspace_id) DO UPDATE SET sequence = sequence + 1;
    INSERT INTO ccp_content_changes(workspace_id, sequence, mark, entry_id, revision)
        SELECT workspace_id, sequence, lower(hex(randomblob(8))), NEW.entry_id, NEW.revision
        FROM ccp_content_change_heads WHERE workspace_id = NEW.workspace_id;
END;
CREATE TRIGGER IF NOT EXISTS ccp_immutable_content_change
BEFORE UPDATE ON ccp_content_changes
BEGIN SELECT RAISE(ABORT, 'content changes are immutable'); END;
CREATE TRIGGER IF NOT EXISTS ccp_monotonic_content_change_head
BEFORE UPDATE ON ccp_content_change_heads
WHEN NEW.workspace_id != OLD.workspace_id OR NEW.sequence != OLD.sequence + 1
BEGIN SELECT RAISE(ABORT, 'content change numbers must advance by one'); END;

-- Purging an entry removes all revision metadata. Keep only its opaque
-- position so a cursor from a different post-restore history cannot match.
CREATE TABLE IF NOT EXISTS ccp_content_purged_positions (
    workspace_id TEXT NOT NULL REFERENCES ccp_workspaces(id) ON DELETE RESTRICT,
    sequence INTEGER NOT NULL CHECK(sequence > 0),
    mark TEXT NOT NULL,
    PRIMARY KEY(workspace_id, sequence)
);
CREATE TRIGGER IF NOT EXISTS ccp_keep_purged_position
AFTER DELETE ON ccp_content_changes
WHEN EXISTS(SELECT 1 FROM ccp_workspaces WHERE id=OLD.workspace_id AND state!='purged')
BEGIN
    INSERT INTO ccp_content_purged_positions(workspace_id, sequence, mark)
        VALUES (OLD.workspace_id, OLD.sequence, OLD.mark);
END;
CREATE TRIGGER IF NOT EXISTS ccp_immutable_purged_position
BEFORE UPDATE ON ccp_content_purged_positions
BEGIN SELECT RAISE(ABORT, 'purged positions are immutable'); END;
