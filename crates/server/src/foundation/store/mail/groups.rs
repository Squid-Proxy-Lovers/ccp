// SPDX-License-Identifier: AGPL-3.0-or-later
use super::coordination::validate_text;
use super::*;

pub(super) fn all(db: &Connection, workspace: &str) -> anyhow::Result<Vec<Group>> {
    let mut q = db.prepare(
        "SELECT id,name,members,revision FROM ccp_agent_groups WHERE workspace_id=? ORDER BY name",
    )?;
    let mut rows = q.query([workspace])?;
    let mut groups = Vec::new();
    while let Some(row) = rows.next()? {
        groups.push(Group {
            id: row.get(0)?,
            name: row.get(1)?,
            members: serde_json::from_str(&row.get::<_, String>(2)?)?,
            revision: row.get(3)?,
        });
    }
    Ok(groups)
}

impl Inbox<'_> {
    pub(super) fn group(&self, id: &str) -> anyhow::Result<Option<Group>> {
        let id = operation_id(id)?;
        Ok(all(self.db, &self.workspace)?
            .into_iter()
            .find(|g| g.id == id))
    }

    pub(super) fn require_group(&self, id: &str) -> anyhow::Result<Group> {
        self.group(id)?.ok_or_else(|| ContentError::NotFound.into())
    }

    fn group_version(&self, id: &str, revision: i64) -> anyhow::Result<Group> {
        let group = self.require_group(id)?;
        if group.revision != revision {
            return Err(ContentError::Conflict.into());
        }
        Ok(group)
    }

    pub(super) fn set_group(
        &self,
        existing: Option<(&str, i64)>,
        label: &str,
        members: &[String],
    ) -> anyhow::Result<String> {
        validate_text(label, 64, false)?;
        if label != label.trim() || members.len() > 128 {
            return Err(ContentError::InvalidInput.into());
        }
        let mut agents = members.to_vec();
        agents.sort();
        agents.dedup();
        if agents.len() != members.len() {
            return Err(ContentError::InvalidInput.into());
        }
        for agent in &agents {
            name(agent)?;
            if !self.active(agent)? {
                return Err(ContentError::NotFound.into());
            }
        }
        let (id, revision) = if let Some((id, revision)) = existing {
            (self.group_version(id, revision)?.id, revision + 1)
        } else {
            (Uuid::new_v4().to_string(), 1)
        };
        let current = all(self.db, &self.workspace)?;
        let mut memberships = agents.len();
        for group in current.iter().filter(|g| g.id != id) {
            if group.name.eq_ignore_ascii_case(label) {
                return Err(ContentError::Conflict.into());
            }
            memberships += group.members.len();
        }
        // Keep every group's complete roster within a single bounded board snapshot.
        if memberships > 1024 || (existing.is_none() && current.len() >= 64) {
            return Err(ContentError::Conflict.into());
        }
        self.db.execute("INSERT INTO ccp_agent_groups(workspace_id,id,name,members,revision) VALUES(?,?,?,?,?)
            ON CONFLICT(workspace_id,id) DO UPDATE SET name=excluded.name,members=excluded.members,revision=excluded.revision",
            params![self.workspace,id,label,serde_json::to_string(&agents)?,revision])?;
        self.event("group", &format!("Saved group {label}"))?;
        Ok(id)
    }

    pub(super) fn delete_group(&self, id: &str, revision: i64) -> anyhow::Result<String> {
        let group = self.group_version(id, revision)?;
        self.db.execute(
            "DELETE FROM ccp_agent_groups WHERE workspace_id=? AND id=?",
            params![self.workspace, group.id],
        )?;
        self.event("group", &format!("Deleted group {}", group.name))?;
        Ok(group.id)
    }

    /// Prefer a connected, non-working peer with few assignments. Presence
    /// is advisory, so offline agents remain eligible when no one is online.
    pub(super) fn choose(&self, group: &Group) -> anyhow::Result<String> {
        self.db.query_row("SELECT a.name FROM ccp_agents a
            JOIN ccp_clients c ON c.id=a.client_id
            LEFT JOIN ccp_agent_presence p ON p.workspace_id=a.workspace_id AND p.name=a.name
            WHERE a.workspace_id=?1 AND c.disabled=0 AND a.name IN (SELECT value FROM json_each(?2))
            AND EXISTS(SELECT 1 FROM ccp_grants g WHERE g.client_id=c.id AND g.workspace_id=a.workspace_id
                AND g.revoked_at IS NULL AND g.role='read_write')
            ORDER BY (a.name=?3), CASE WHEN p.last_seen IS NULL OR p.last_seen<=?4-90 OR p.last_seen>?4 THEN 2
                WHEN p.state='working' THEN 1 ELSE 0 END,
            (SELECT count(*) FROM ccp_agent_tasks t WHERE t.workspace_id=a.workspace_id AND t.state!='completed'
                AND json_extract(t.task,'$.assignee')=a.name),a.name LIMIT 1",
            params![self.workspace,serde_json::to_string(&group.members)?,self.agent,self.now],
            |r|r.get(0)).optional()?.ok_or_else(||ContentError::NotFound.into())
    }
}
