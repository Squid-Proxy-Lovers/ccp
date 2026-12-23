// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::read::{id, page_limit, revision_row};
use super::*;
use crate::foundation::{ChangeCursor, EntryChangePage, EntryChangePageRequest, NumberedChange};

impl AccessStore<'_> {
    /// Committed revisions after the position `after`, lowest number first.
    ///
    /// SQLite commits one writer at a time, so a number that becomes visible
    /// is higher than every number visible before it. A reader that continues
    /// from `next` misses nothing.
    ///
    /// Changes in an archived shelf are passed over, as in every other read.
    /// A position that is not in this list is a conflict: the data directory was
    /// replaced by an older copy.
    pub fn entry_changes(
        &mut self,
        actor: Actor,
        workspace: Uuid,
        request: &EntryChangePageRequest,
        now: i64,
    ) -> anyhow::Result<EntryChangePage> {
        page_limit(request.limit)?;
        let tx = self.connection.transaction()?;
        content::content_scope(&tx, actor, workspace, Action::ReadContext, now)?;
        let end = tx
            .query_row(
                "SELECT h.sequence,coalesce(c.mark,p.mark) FROM ccp_content_change_heads h
                 LEFT JOIN ccp_content_changes c
                     ON c.workspace_id=h.workspace_id AND c.sequence=h.sequence
                 LEFT JOIN ccp_content_purged_positions p
                     ON p.workspace_id=h.workspace_id AND p.sequence=h.sequence
                 WHERE h.workspace_id=?1",
                [workspace.to_string()],
                |row| {
                    Ok(ChangeCursor {
                        sequence: row.get(0)?,
                        mark: row.get(1)?,
                    })
                },
            )
            .optional()?
            .unwrap_or_default();
        let after = request.after.as_ref().unwrap_or(&end);
        if after.sequence > end.sequence {
            return Err(ContentError::Conflict.into());
        }
        let position = params![workspace.to_string(), i64::try_from(after.sequence)?];
        let mark: Option<String> = tx
            .query_row(
                "SELECT mark FROM ccp_content_changes WHERE workspace_id=?1 AND sequence=?2
                 UNION ALL
                 SELECT mark FROM ccp_content_purged_positions WHERE workspace_id=?1 AND sequence=?2",
                position,
                |row| row.get(0),
            )
            .optional()?;
        if after.mark.is_some() && after.mark != mark {
            return Err(ContentError::Conflict.into());
        }
        let mut last = None;
        let items = tx
            .prepare(
                "SELECT v.revision,v.action,v.actor_kind,v.actor_id,v.client_id,v.admin_principal_id,
                        v.agent,v.recorded_at,c.sequence,e.id,e.book_id,e.name,c.mark
                 FROM ccp_content_changes c
                 JOIN ccp_content_versions v ON v.entry_id=c.entry_id AND v.revision=c.revision
                 JOIN ccp_content_entries e ON e.id=c.entry_id
                 JOIN ccp_content_books b ON b.id=e.book_id
                 JOIN ccp_content_shelves s ON s.id=b.shelf_id AND s.archived=0
                 WHERE c.workspace_id=?1 AND c.sequence>?2 ORDER BY c.sequence LIMIT ?3",
            )?
            .query_map(
                params![
                    workspace.to_string(),
                    i64::try_from(after.sequence)?,
                    i64::try_from(request.limit)?
                ],
                |row| {
                    last = Some(ChangeCursor {
                        sequence: row.get(8)?,
                        mark: row.get(12)?,
                    });
                    Ok(NumberedChange {
                        revision: revision_row(row)?,
                        sequence: row.get(8)?,
                        entry_id: id(row, 9)?,
                        book_id: id(row, 10)?,
                        name: row.get(11)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        tx.commit()?;
        let next = last.filter(|_| items.len() == request.limit).unwrap_or(end);
        Ok(EntryChangePage { items, next })
    }
}
