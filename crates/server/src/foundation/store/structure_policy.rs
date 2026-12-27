// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::foundation::{
    ContentError,
    structure_policy::{Change, Policy, current},
};
use rusqlite::OptionalExtension;

fn require_owner(db: &Connection, actor: Actor, workspace: Uuid, now: i64) -> anyhow::Result<()> {
    content::content_scope(db, actor, workspace, Action::ManageWorkspaceKeys, now)?;
    let active: bool = db.query_row(
        "SELECT state='active' FROM ccp_workspaces WHERE id=?1",
        [workspace.to_string()],
        |row| row.get(0),
    )?;
    if !active {
        return Err(ContentError::Forbidden.into());
    }
    Ok(())
}

impl AccessStore<'_> {
    pub(crate) fn structure_policy(
        &mut self,
        actor: Actor,
        workspace: Uuid,
        now: i64,
    ) -> anyhow::Result<Policy> {
        let tx = self.connection.transaction()?;
        require_owner(&tx, actor, workspace, now)?;
        let policy = current(&tx, workspace)?;
        tx.commit()?;
        Ok(policy)
    }

    pub(crate) fn change_structure_policy(
        &mut self,
        actor: Actor,
        workspace: Uuid,
        change: &Change,
        now: i64,
    ) -> anyhow::Result<Policy> {
        if change.operation_id.is_nil() || change.expected_revision >= i64::MAX.unsigned_abs() {
            return Err(ContentError::InvalidInput.into());
        }
        self.mutate(|tx| {
            require_owner(tx, actor, workspace, now)?;
            let (kind, id) = match actor {
                Actor::Admin(id) => ("admin", id),
                Actor::AdminKey(id) | Actor::LinkedKey(id, _) => ("key", id),
                Actor::Credential(_) => return Err(ContentError::Forbidden.into()),
            };
            let next = Policy {
                revision: change.expected_revision + 1,
                clients_create_shelves: change.clients_create_shelves,
                clients_create_books: change.clients_create_books,
            };
            let replay: Option<bool> = tx
                .query_row(
                    "SELECT actor_kind=?3 AND actor_id=?4 AND revision=?5
                            AND clients_create_shelves=?6 AND clients_create_books=?7
                     FROM ccp_structure_policy_versions WHERE workspace_id=?1 AND operation_id=?2",
                    params![
                        workspace.to_string(),
                        change.operation_id.to_string(),
                        kind,
                        id.to_string(),
                        i64::try_from(next.revision)?,
                        next.clients_create_shelves,
                        next.clients_create_books
                    ],
                    |row| row.get(0),
                )
                .optional()?;
            match replay {
                Some(true) => return Ok(next),
                Some(false) => return Err(ContentError::Conflict.into()),
                None => {}
            }
            let previous = current(tx, workspace)?;
            if previous.revision != change.expected_revision
                || (previous.clients_create_shelves == next.clients_create_shelves
                    && previous.clients_create_books == next.clients_create_books)
            {
                return Err(ContentError::Conflict.into());
            }
            require_changed(tx.execute(
                "INSERT INTO ccp_structure_policy_versions
                 (workspace_id, operation_id, actor_kind, actor_id, revision,
                  clients_create_shelves, clients_create_books, changed_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    workspace.to_string(),
                    change.operation_id.to_string(),
                    kind,
                    id.to_string(),
                    i64::try_from(next.revision)?,
                    next.clients_create_shelves,
                    next.clients_create_books,
                    now
                ],
            )?)?;
            audit(
                tx,
                actor,
                "configure_structure_policy",
                Some(workspace),
                change.operation_id,
                now,
            )?;
            Ok(next)
        })
    }
}
