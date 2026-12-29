// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use super::{content::NodeWrite, entries::EntryWrite};
use crate::foundation::{ContentError, EntryChange, EntryContent, EntryMutation};
use crate::setup_templates::Manifest;
use sha2::{Digest, Sha256};

impl AccessStore<'_> {
    pub(crate) fn preview_template(
        &mut self,
        actor: Actor,
        workspace: Uuid,
        plan: &Manifest,
        now: i64,
    ) -> anyhow::Result<String> {
        let tx = self.connection.transaction()?;
        let preview = check_plan(&tx, actor, workspace, plan, now)?;
        tx.commit()?;
        Ok(preview)
    }

    pub(crate) fn apply_template(
        &mut self,
        actor: Actor,
        workspace: Uuid,
        plan: Manifest,
        expected_preview: &str,
        now: i64,
    ) -> anyhow::Result<Uuid> {
        self.mutate(|tx| {
            if check_plan(tx, actor, workspace, &plan, now)? != expected_preview {
                return Err(ContentError::Conflict.into());
            }
            seed_workspace(tx, actor, workspace, plan, now)
        })
    }
}

// The fingerprint is a precondition, never authority. Recheck all permissions
// and name conflicts under the same writer lock as the ordinary content writes.
fn check_plan(
    db: &Connection,
    actor: Actor,
    workspace: Uuid,
    plan: &Manifest,
    now: i64,
) -> anyhow::Result<String> {
    let key = match actor {
        Actor::AdminKey(id) | Actor::LinkedKey(id, _) => id,
        _ => return Err(ContentError::Forbidden.into()),
    };
    for action in [Action::CreateShelf, Action::CreateBook, Action::CreateEntry] {
        content::content_scope(db, actor, workspace, action, now)?;
    }
    let mut hash = Sha256::new();
    hash.update(key.as_bytes());
    hash.update(workspace.as_bytes());
    hash.update(serde_json::to_vec(plan)?);
    for shelf in &plan.shelves {
        // A new preview may reuse an archived name. A delayed duplicate of
        // an earlier apply must still fail after its shelf has been archived.
        let (total, active): (i64, bool) = db.query_row(
            "SELECT COUNT(*), COUNT(*) FILTER (WHERE archived=0) > 0
             FROM ccp_content_shelves WHERE workspace_id=?1 AND name=?2",
            params![workspace.to_string(), shelf.name],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if active {
            return Err(ContentError::Conflict.into());
        }
        hash.update(total.to_be_bytes());
    }
    Ok(format!("{:x}", hash.finalize()))
}

// Both first boot and an existing workspace consume a rendered built-in.
// Guidance is an ordinary entry in the first book, never a published instruction.
pub(super) fn seed_workspace(
    tx: &Transaction<'_>,
    actor: Actor,
    workspace: Uuid,
    plan: Manifest,
    now: i64,
) -> anyhow::Result<Uuid> {
    let mut first = None;
    for shelf in plan.shelves {
        let parent = NodeWrite::new(&shelf.name, &shelf.description, None)?
            .create_shelf(tx, actor, workspace, now)?
            .node;
        first.get_or_insert(parent.id);
        for book in shelf.books {
            let child = NodeWrite::new(&book.name, &book.description, None)?
                .create_book(tx, actor, workspace, parent.id, now)?
                .node;
            for seed in book.seed_entries {
                let request = EntryMutation {
                    operation_id: Uuid::new_v4(),
                    agent: None,
                    change: EntryChange::Create {
                        book_id: child.id,
                        name: seed.name,
                        content: EntryContent {
                            text: seed.text,
                            description: seed.description,
                            labels: seed.labels,
                        },
                    },
                };
                EntryWrite::new(&request)?.apply(tx, actor, workspace, now)?;
            }
        }
    }
    first.context("template has no shelves")
}
