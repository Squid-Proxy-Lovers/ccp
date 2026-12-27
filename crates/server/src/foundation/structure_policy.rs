// SPDX-License-Identifier: AGPL-3.0-or-later

use super::Action;
use rusqlite::{Connection, OptionalExtension};
use uuid::Uuid;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Policy {
    pub revision: u64,
    pub clients_create_shelves: bool,
    pub clients_create_books: bool,
}

pub(crate) struct Change {
    pub operation_id: Uuid,
    pub expected_revision: u64,
    pub clients_create_shelves: bool,
    pub clients_create_books: bool,
}

pub(super) fn current(db: &Connection, workspace: Uuid) -> anyhow::Result<Policy> {
    // An untouched workspace preserves the original read/write grant. Query
    // failures must propagate rather than falling back to the default.
    let saved = db
        .query_row(
            "SELECT revision, clients_create_shelves, clients_create_books
             FROM ccp_structure_policy_versions WHERE workspace_id=?1
             ORDER BY revision DESC LIMIT 1",
            [workspace.to_string()],
            |row| {
                Ok(Policy {
                    revision: row.get(0)?,
                    clients_create_shelves: row.get(1)?,
                    clients_create_books: row.get(2)?,
                })
            },
        )
        .optional()?;
    Ok(saved.unwrap_or(Policy {
        revision: 0,
        clients_create_shelves: true,
        clients_create_books: true,
    }))
}

/// Additional restriction after verifying the client's live read/write grant.
pub(super) fn client_allowed(
    connection: &Connection,
    workspace: Uuid,
    action: Action,
) -> anyhow::Result<bool> {
    Ok(match action {
        Action::CreateShelf => current(connection, workspace)?.clients_create_shelves,
        Action::CreateBook => current(connection, workspace)?.clients_create_books,
        _ => true,
    })
}
