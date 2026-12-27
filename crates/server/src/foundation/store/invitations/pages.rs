// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::foundation::InvitationPage;

impl AccessStore<'_> {
    /// Current scoped security metadata. Like individual status reads, persists
    /// observed expiry closures; one page is atomic, never an admission lease.
    pub fn workspace_invitations_page(
        &mut self,
        actor: Actor,
        workspace: Uuid,
        after: Option<Uuid>,
        limit: usize,
        now: i64,
    ) -> anyhow::Result<InvitationPage> {
        if limit == 0 || limit > 500 {
            bail!("invitation page limit must be 1..500");
        }
        self.mutate(|tx| {
            authorize(tx, actor, Action::ViewInvitations, Some(workspace), now)?;
            let mut rows = tx
                .prepare(
                    "SELECT id FROM ccp_invitations WHERE workspace_id=?1
                 AND (?2 IS NULL OR id>?2) ORDER BY id LIMIT ?3",
                )?
                .query_map(
                    params![
                        workspace.to_string(),
                        after.map(|id| id.to_string()),
                        i64::try_from(limit + 1)?
                    ],
                    |r| r.get::<_, String>(0),
                )?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let next_cursor = if rows.len() > limit {
                rows.pop();
                Some(parse_id(
                    rows.last().context("missing invitation cursor")?.clone(),
                )?)
            } else {
                None
            };
            let invitations = rows
                .into_iter()
                .map(|id| summary(tx, workspace, parse_id(id)?, now))
                .collect::<anyhow::Result<Vec<_>>>()?;
            Ok(InvitationPage {
                invitations,
                next_cursor,
            })
        })
    }
}
