// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::foundation::ContentError;
use rusqlite::OptionalExtension;

pub(super) fn deadline(tx: &Connection, workspace: Uuid) -> anyhow::Result<Option<i64>> {
    Ok(tx
        .query_row(
            "SELECT archive_at FROM ccp_workspace_expiry WHERE workspace_id=?1",
            [workspace.to_string()],
            |r| r.get(0),
        )
        .optional()?)
}

pub(super) fn save(
    tx: &Transaction<'_>,
    actor: Actor,
    workspace: Uuid,
    at: Option<i64>,
    now: i64,
) -> anyhow::Result<()> {
    let action = if let Some(time) = at {
        if time <= now || time > 253_402_300_799 {
            return Err(ContentError::InvalidInput.into());
        }
        tx.execute(
            "INSERT INTO ccp_workspace_expiry(workspace_id,archive_at) VALUES(?1,?2)
                  ON CONFLICT(workspace_id) DO UPDATE SET archive_at=excluded.archive_at",
            params![workspace.to_string(), time],
        )?;
        "schedule_archive"
    } else {
        tx.execute(
            "DELETE FROM ccp_workspace_expiry WHERE workspace_id=?1",
            [workspace.to_string()],
        )?;
        "cancel_archive"
    };
    audit(tx, actor, action, Some(workspace), workspace, now)
}

impl AccessStore<'_> {
    pub(crate) fn schedule_archive(
        &mut self,
        actor: Actor,
        workspace: Uuid,
        expected: Option<i64>,
        at: Option<i64>,
        now: i64,
    ) -> anyhow::Result<()> {
        self.mutate(|tx| {
            if !permitted(tx, actor, Action::ArchiveWorkspace, Some(workspace), now)? {
                return Err(ContentError::Forbidden.into());
            }
            let old = deadline(tx, workspace)?;
            if old != expected || old.is_some_and(|time| time <= now) {
                return Err(ContentError::Conflict.into());
            }
            save(tx, actor, workspace, at, now)
        })
    }

    /// Scan the due index without a write lock, then recheck inside each
    /// transaction. Concurrent extensions and early archives take precedence.
    pub(crate) fn archive_due(&mut self, now: i64, limit: usize) -> anyhow::Result<usize> {
        let ids = self
            .connection
            .prepare(
                "SELECT workspace_id FROM ccp_workspace_expiry WHERE archive_at<=?1
             ORDER BY archive_at,workspace_id LIMIT ?2",
            )?
            .query_map(params![now, i64::try_from(limit)?], |r| {
                r.get::<_, String>(0)
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut archived = 0;
        for id in ids {
            let workspace = parse_id(id)?;
            archived+=self.mutate(|tx|{
                let Some(at)=deadline(tx,workspace)? else {return Ok(0)};
                if at>now {return Ok(0)}
                // Pause retention at the scheduled instant even after downtime.
                retention::workspace_state(tx,workspace,true,at)?;
                require_changed(tx.execute("UPDATE ccp_workspaces SET state='archived'
                    WHERE id=? AND state='active'",[workspace.to_string()])?)?;
                tx.execute("INSERT INTO ccp_access_audit(actor_kind,actor_id,action,workspace_id,target_id,recorded_at)
                    VALUES('local_operator','workspace-expiry','auto_archive',?1,?1,?2)",params![workspace.to_string(),now])?;
                Ok(1)
            })?;
        }
        Ok(archived)
    }
}
