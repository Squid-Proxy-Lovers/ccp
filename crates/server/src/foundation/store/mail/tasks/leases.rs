// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

const LEASE_SECONDS: i64 = 120;

impl Inbox<'_> {
    // The post-claim revision fences late results. A lost claim response must
    // never grant a second worker permission to start the same attempt.
    pub(in crate::foundation::store::mail) fn claim(
        &self,
        id: &str,
        revision: i64,
    ) -> anyhow::Result<Reply> {
        let mut task = self.get_task(&operation_id(id)?)?;
        if task.revision != revision
            || task.updated_at > self.now
            || !matches!(task.state.as_str(), "assigned" | "backlog")
            || self.waiting(&task.dependencies)?
        {
            return Err(ContentError::Conflict.into());
        }
        if task.assignee.as_deref().is_some_and(|a| a != self.agent)
            || (task.assignee.is_none() && group_excludes(self, &task)?)
        {
            return Err(ContentError::Forbidden.into());
        }
        if task.assignee.is_none() {
            task.assignee = Some(self.agent.into());
            task.assigned_by = task.assignee.clone();
        }
        task.state = "working".into();
        task.revision += 1;
        task.updated_by = self.agent.into();
        task.updated_at = self.now;
        task.lease_until = Some(self.now.saturating_add(LEASE_SECONDS));
        self.save(&task, "claimed")?;
        Ok(Reply::Changed { id: task.id })
    }

    pub(in crate::foundation::store::mail) fn renew_claim(
        &self,
        id: &str,
        revision: i64,
    ) -> anyhow::Result<Reply> {
        let task = self.get_task(&operation_id(id)?)?;
        if task.assignee.as_deref() != Some(self.agent) {
            return Err(ContentError::Forbidden.into());
        }
        let until = task.lease_until.ok_or(ContentError::Conflict)?;
        if task.revision != revision
            || task.state != "working"
            || self.now >= until
            || self.now < task.updated_at
        {
            return Err(ContentError::Conflict.into());
        }
        // Never advance the fencing revision on a keepalive.
        let next = until.max(self.now.saturating_add(LEASE_SECONDS));
        self.db.execute("UPDATE ccp_agent_tasks SET task=json_set(task,'$.lease_until',?1) WHERE workspace_id=?2 AND id=?3",params![next,self.workspace,task.id])?;
        Ok(Reply::Changed { id: task.id })
    }

    fn replacement(&self, task: &Task) -> anyhow::Result<Option<String>> {
        let Some(group_id) = &task.group_id else {
            return Ok(None);
        };
        let Some(group) = self.group(group_id)? else {
            return Ok(None);
        };
        // Only a live, idle peer within the original delegation boundary.
        Ok(self.db.query_row("SELECT a.name FROM ccp_agents a
            JOIN ccp_clients c ON c.id=a.client_id AND c.disabled=0
            JOIN ccp_agent_presence p ON p.workspace_id=a.workspace_id AND p.name=a.name
            WHERE a.workspace_id=?1 AND a.name IN (SELECT value FROM json_each(?2))
            AND a.name!=?3 AND a.name!=?4 AND p.state!='working' AND p.last_seen>?5-90 AND p.last_seen<=?5
            AND EXISTS(SELECT 1 FROM ccp_grants g WHERE g.client_id=c.id AND g.workspace_id=a.workspace_id
                AND g.revoked_at IS NULL AND g.role='read_write')
            AND NOT EXISTS(SELECT 1 FROM ccp_agent_tasks t WHERE t.workspace_id=a.workspace_id
                AND t.state='working' AND json_extract(t.task,'$.assignee')=a.name)
            ORDER BY (SELECT count(*) FROM ccp_agent_tasks t WHERE t.workspace_id=a.workspace_id
                AND t.state!='completed' AND json_extract(t.task,'$.assignee')=a.name),a.name LIMIT 1",
            params![self.workspace,serde_json::to_string(&group.members)?,task.assignee,task.creator,self.now],
            |r|r.get(0)).optional()?)
    }
}

fn group_excludes(inbox: &Inbox<'_>, task: &Task) -> anyhow::Result<bool> {
    if let Some(id) = &task.group_id
        && let Some(group) = inbox.group(id)?
    {
        return Ok(!group.members.iter().any(|member| member == inbox.agent));
    }
    Ok(false)
}

impl AccessStore<'_> {
    pub(crate) fn recover_tasks(&mut self, now: i64, limit: usize) -> anyhow::Result<Vec<Uuid>> {
        // Read only the partial working-task index. Never acquire a writer
        // transaction on an idle tick. Recheck each deadline under the lock.
        let due=self.connection.prepare("SELECT t.workspace_id,t.id FROM ccp_agent_tasks t
            JOIN ccp_workspaces w ON w.id=t.workspace_id AND w.state='active'
            WHERE t.state='working' AND json_extract(t.task,'$.lease_until')<=?1
            AND NOT EXISTS(SELECT 1 FROM ccp_workspace_expiry e WHERE e.workspace_id=w.id AND e.archive_at<=?1)
            ORDER BY json_extract(t.task,'$.lease_until'),t.id LIMIT ?2")?
            .query_map(params![now,i64::try_from(limit)?],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if due.is_empty() {
            return Ok(Vec::new());
        }
        self.mutate(|tx| {
            let mut changed=Vec::new();
            for (workspace,id) in due {
                let active:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM ccp_workspaces w WHERE id=?1 AND state='active'
                  AND NOT EXISTS(SELECT 1 FROM ccp_workspace_expiry WHERE workspace_id=w.id AND archive_at<=?2))",params![workspace,now],|r|r.get(0))?;
                if !active {continue}
                let inbox=Inbox{db:tx,workspace,agent:"@recovery",admin_key:None,now};
                let mut task=inbox.get_task(&id)?;
                if task.state!="working" || task.lease_until.is_none_or(|until|until>now){continue}
                task.assignee=inbox.replacement(&task)?;
                task.assigned_by=task.assignee.as_ref().map(|_|inbox.agent.to_owned());
                task.state=ready(&task.assignee);
                task.updated_by=inbox.agent.to_owned();
                task.lease_until=None;
                task.recoveries=task.recoveries.saturating_add(1);
                task.updated_at=now;
                task.revision+=1;
                inbox.save(&task, "lease expired")?;
                changed.push(Uuid::parse_str(&inbox.workspace)?);
            }
            Ok(changed)
        })
    }
}
