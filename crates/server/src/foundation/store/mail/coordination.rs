// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

pub(in crate::foundation::store) fn record(
    db: &Connection,
    workspace: &str,
    actor: &str,
    kind: &str,
    summary: &str,
    now: i64,
) -> anyhow::Result<()> {
    db.execute(
        "INSERT INTO ccp_agent_events(workspace_id,at,actor,kind,summary) VALUES(?,?,?,?,?)",
        params![workspace, now, actor, kind, summary],
    )?;
    db.execute("DELETE FROM ccp_agent_events WHERE workspace_id=?1 AND seq <= (
        SELECT seq FROM ccp_agent_events WHERE workspace_id=?1 ORDER BY seq DESC LIMIT 1 OFFSET 512)",[workspace])?;
    Ok(())
}

pub(super) fn validate_text(text: &str, limit: usize, optional: bool) -> anyhow::Result<()> {
    if (!optional && text.trim().is_empty())
        || text.len() > limit
        || text
            .chars()
            .any(|c| c.is_control() && !(optional && matches!(c, '\t' | '\r' | '\n')))
    {
        return Err(ContentError::InvalidInput.into());
    }
    Ok(())
}

impl Inbox<'_> {
    pub(super) fn event(&self, kind: &str, summary: &str) -> anyhow::Result<()> {
        record(
            self.db,
            &self.workspace,
            self.agent,
            kind,
            summary,
            self.now,
        )
    }

    pub(super) fn active(&self, agent: &str) -> anyhow::Result<bool> {
        Ok(self.db.query_row("SELECT EXISTS(SELECT 1 FROM ccp_agents a JOIN ccp_clients c ON c.id=a.client_id
              JOIN ccp_grants g ON g.workspace_id=a.workspace_id AND g.client_id=a.client_id
              WHERE a.workspace_id=? AND a.name=? AND c.disabled=0 AND g.revoked_at IS NULL AND g.role='read_write')",
            params![self.workspace,agent],|r|r.get(0))?)
    }

    /// Replay the original result, never the side effect (even if a lease has expired).
    pub(super) fn change(
        &self,
        op: &str,
        command: &impl Serialize,
        apply: impl FnOnce() -> anyhow::Result<String>,
    ) -> anyhow::Result<Reply> {
        let operation = operation_id(op)?;
        let digest = Sha256::digest(serde_json::to_vec(command)?).to_vec();
        let previous: Option<(Vec<u8>, String)> = self
            .db
            .query_row(
                "SELECT digest,result_id FROM ccp_agent_operations
            WHERE workspace_id=? AND actor=? AND operation_id=?",
                params![self.workspace, self.agent, operation],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        if let Some((hash, id)) = previous {
            if hash != digest {
                return Err(ContentError::Conflict.into());
            }
            return Ok(Reply::Changed { id });
        }
        let id = apply()?;
        self.db.execute("INSERT INTO ccp_agent_operations(workspace_id,actor,operation_id,digest,result_id) VALUES(?,?,?,?,?)",
                        params![self.workspace,self.agent,operation,digest,id])?;
        Ok(Reply::Changed { id })
    }

    pub(super) fn advertise(
        &self,
        repo: &str,
        model: &str,
        tools: &[String],
        skills: &[String],
    ) -> anyhow::Result<String> {
        validate_text(repo, 128, true)?;
        validate_text(model, 96, false)?;
        for tags in [tools, skills] {
            if tags.len() > 16 {
                return Err(ContentError::InvalidInput.into());
            }
            for tag in tags {
                validate_text(tag, 64, false)?;
            }
        }
        let descriptor = serde_json::to_string(&Capabilities {
            agent: self.agent.to_owned(),
            repo: repo.to_owned(),
            model: model.to_owned(),
            tools: tools.to_vec(),
            skills: skills.to_vec(),
        })?;
        let changed=self.db.execute("INSERT INTO ccp_agent_capabilities(workspace_id,agent,capabilities) VALUES(?,?,?)
            ON CONFLICT(workspace_id,agent) DO UPDATE SET capabilities=excluded.capabilities WHERE capabilities!=excluded.capabilities",
            params![self.workspace,self.agent,descriptor])?;
        if changed > 0 {
            self.event("capabilities", "Updated capabilities")?;
        }
        Ok(self.agent.into())
    }

    pub(super) fn reserve(
        &self,
        repo: &str,
        path: &str,
        seconds: Option<i64>,
    ) -> anyhow::Result<String> {
        validate_text(repo, 128, false)?;
        validate_text(path, 384, false)?;
        if path.contains(['\\', ':'])
            || path.split('/').any(|p| matches!(p, "" | ".." | "."))
            || repo.trim() != repo
            || path.trim() != path
        {
            return Err(ContentError::InvalidInput.into());
        }
        self.db.execute(
            "DELETE FROM ccp_agent_reservations WHERE workspace_id=? AND expires_at<=?",
            params![self.workspace, self.now],
        )?;
        if let Some(ttl) = seconds {
            if !(1..=86400).contains(&ttl) {
                return Err(ContentError::InvalidInput.into());
            }
            let end = self
                .now
                .checked_add(ttl)
                .ok_or(ContentError::InvalidInput)?;
            let changed=self.db.execute("INSERT INTO ccp_agent_reservations(workspace_id,agent,repo,path,expires_at) VALUES(?,?,?,?,?)
                ON CONFLICT(workspace_id,repo,path) DO UPDATE SET expires_at=excluded.expires_at WHERE agent=excluded.agent",
                params![self.workspace,self.agent,repo,path,end])?;
            if changed == 0 {
                return Err(ContentError::Conflict.into());
            }
            self.event("reserve", "Reserved a file")?;
        } else {
            let removed=self.db.execute("DELETE FROM ccp_agent_reservations WHERE workspace_id=? AND agent=? AND repo=? AND path=?",
                params![self.workspace,self.agent,repo,path])?;
            if removed == 0 {
                return Err(ContentError::NotFound.into());
            }
            self.event("release", "Released a file")?;
        }
        Ok(path.into())
    }

    pub(super) fn usage(
        &self,
        model: &str,
        input: i64,
        output: i64,
        cost: i64,
    ) -> anyhow::Result<String> {
        validate_text(model, 96, false)?;
        if [input, output, cost]
            .iter()
            .any(|n| !(0..=9_007_199_254_740_991_i64).contains(n))
        {
            return Err(ContentError::InvalidInput.into());
        }
        let changed=self.db.execute("INSERT INTO ccp_agent_usage(workspace_id,agent,model,input_tokens,output_tokens,cost_micros) VALUES(?,?,?,?,?,?)
            ON CONFLICT(workspace_id,agent,model) DO UPDATE SET input_tokens=input_tokens+excluded.input_tokens,
            output_tokens=output_tokens+excluded.output_tokens,cost_micros=cost_micros+excluded.cost_micros
            WHERE input_tokens+excluded.input_tokens<=9007199254740991 AND output_tokens+excluded.output_tokens<=9007199254740991 AND cost_micros+excluded.cost_micros<=9007199254740991",
            params![self.workspace,self.agent,model,input,output,cost])?;
        if changed == 0 {
            return Err(ContentError::Conflict.into());
        }
        Ok(self.agent.into())
    }
}
