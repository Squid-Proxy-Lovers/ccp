-- SPDX-License-Identifier: AGPL-3.0-or-later

-- The scope digest includes the authorized selection and effective identity.
-- Keep the selection separately so workspace cleanup can find every partition.
CREATE TABLE IF NOT EXISTS ccp_manager_chats (
    scope BLOB NOT NULL CHECK (length(scope) = 32),
    workspace_id TEXT REFERENCES ccp_workspaces(id) ON DELETE RESTRICT,
    id TEXT NOT NULL CHECK (length(id) = 36),
    title TEXT NOT NULL CHECK (length(CAST(title AS BLOB)) BETWEEN 1 AND 160),
    revision INTEGER NOT NULL CHECK (revision > 0),
    updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
    sequence INTEGER NOT NULL CHECK (sequence > 0),
    messages TEXT NOT NULL CHECK (length(CAST(messages AS BLOB)) <= 262144
        AND json_valid(messages) AND json_type(messages) = 'array'),
    message_count INTEGER GENERATED ALWAYS AS (json_array_length(messages)) STORED
        CHECK (message_count BETWEEN 1 AND 200),
    PRIMARY KEY (scope, id)
);
