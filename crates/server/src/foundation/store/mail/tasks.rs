// SPDX-License-Identifier: AGPL-3.0-or-later
use super::coordination::validate_text;
use super::*;
mod leases;

fn ready(assignee: &Option<String>) -> String {
    if assignee.is_some() {
        "assigned"
    } else {
        "backlog"
    }
    .to_owned()
}

impl Inbox<'_> {
    fn check_assignee(&self, to: &Option<String>) -> anyhow::Result<()> {
        if let Some(agent) = to {
            name(agent)?;
            if !self.active(agent)? {
                return Err(ContentError::NotFound.into());
            }
        }
        Ok(())
    }

    fn waiting(&self, dependencies: &[String]) -> anyhow::Result<bool> {
        let mut waiting = false;
        for id in dependencies {
            let state: String = self
                .db
                .query_row(
                    "SELECT state FROM ccp_agent_tasks WHERE workspace_id=? AND id=?",
                    params![self.workspace, id],
                    |r| r.get(0),
                )
                .optional()?
                .ok_or(ContentError::NotFound)?;
            waiting |= state != "completed";
        }
        Ok(waiting)
    }

    pub(super) fn create(&self, input: &TaskCreate) -> anyhow::Result<String> {
        validate_text(&input.title, 160, false)?;
        validate_text(&input.details, 2048, true)?;
        let group = input
            .group_id
            .as_deref()
            .map(|id| self.require_group(id))
            .transpose()?;
        let assignee = match (&group, &input.assignee) {
            (Some(g), None) => Some(self.choose(g)?),
            (Some(g), Some(to)) if !g.members.contains(to) => {
                return Err(ContentError::InvalidInput.into());
            }
            _ => input.assignee.clone(),
        };
        self.check_assignee(&assignee)?;
        if input.dependencies.len() > 16 {
            return Err(ContentError::InvalidInput.into());
        }
        let full: bool = self.db.query_row(
            "SELECT count(*)>=64 FROM ccp_agent_tasks WHERE workspace_id=? AND state!='completed'",
            [&self.workspace],
            |r| r.get(0),
        )?;
        if full {
            return Err(ContentError::Conflict.into());
        }
        // Dependencies can only refer to already-created tasks. Neither end can
        // change later, so cycles and cross-workspace edges are impossible.
        let mut dependencies = Vec::new();
        for raw in &input.dependencies {
            let id = operation_id(raw)?;
            if dependencies.contains(&id) {
                return Err(ContentError::InvalidInput.into());
            }
            dependencies.push(id);
        }
        let state = if self.waiting(&dependencies)? {
            "blocked".into()
        } else {
            ready(&assignee)
        };
        let task = Task {
            lease_until: None,
            recoveries: 0,
            id: Uuid::new_v4().to_string(),
            title: input.title.clone(),
            details: input.details.clone(),
            state,
            group_id: group.as_ref().map(|g| g.id.clone()),
            group_name: group.map(|g| g.name),
            assignee: assignee.clone(),
            creator: self.agent.into(),
            assigned_by: assignee.as_ref().map(|_| self.agent.into()),
            updated_by: self.agent.into(),
            dependencies,
            handoff: String::new(),
            outcome: String::new(),
            revision: 1,
            updated_at: self.now,
        };
        self.save(&task, "created")?;
        self.notify(&task, task.assignee.as_deref())?;
        Ok(task.id)
    }

    fn save(&self, task: &Task, action: &str) -> anyhow::Result<()> {
        let json = serde_json::to_string(task)?;
        self.db.execute("INSERT INTO ccp_agent_tasks(workspace_id,id,state,updated_at,task) VALUES(?,?,?,?,?)
            ON CONFLICT(workspace_id,id) DO UPDATE SET state=excluded.state,updated_at=excluded.updated_at,task=excluded.task",
            params![self.workspace,task.id,task.state,task.updated_at,json])?;
        self.event(
            "task",
            &format!("{} · {action} ({})", task.title, task.state),
        )
    }

    fn get_task(&self, id: &str) -> anyhow::Result<Task> {
        let json: String = self
            .db
            .query_row(
                "SELECT task FROM ccp_agent_tasks WHERE workspace_id=? AND id=?",
                params![self.workspace, id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or(ContentError::NotFound)?;
        Ok(serde_json::from_str(&json)?)
    }

    fn notify(&self, task: &Task, to: Option<&str>) -> anyhow::Result<()> {
        let Some(agent) = to else {
            return Ok(());
        };
        if self.agent == agent || !self.active(agent)? {
            return Ok(());
        }
        let body = format!("Task {} · {} · {}", task.id, task.state, task.title);
        let id = self.deliver(agent, &body)?;
        self.db.execute(
            "UPDATE ccp_mail SET task_id=? WHERE workspace_id=? AND message_id=?",
            params![task.id, self.workspace, id],
        )?;
        Ok(())
    }

    fn check_update(&self, task: &Task, update: &TaskUpdate) -> anyhow::Result<()> {
        let claim = task.state == "backlog"
            && task.assignee.is_none()
            && matches!(update.state.as_str(), "assigned" | "working")
            && update.assignee.as_deref() == Some(self.agent);
        if self.admin_key.is_none()
            && task.creator != self.agent
            && task.assignee.as_deref() != Some(self.agent)
            && !claim
        {
            return Err(ContentError::Forbidden.into());
        }
        if task.lease_until.is_some_and(|until| until <= self.now)
            || task.revision != update.revision
            || task.state == "completed"
            || task.updated_at > self.now
        {
            return Err(ContentError::Conflict.into());
        }
        let valid = match update.state.as_str() {
            "backlog" => update.assignee.is_none(),
            "assigned" | "working" => update.assignee.is_some(),
            "blocked" | "completed" => true,
            _ => false,
        };
        if !valid {
            return Err(ContentError::InvalidInput.into());
        }
        if update.state != "blocked" && self.waiting(&task.dependencies)? {
            return Err(ContentError::Conflict.into());
        }
        if task.assignee != update.assignee {
            self.check_assignee(&update.assignee)?;
            if let (Some(group), Some(to)) = (&task.group_id, &update.assignee)
                && self.group(group)?.is_some_and(|g| !g.members.contains(to))
            {
                return Err(ContentError::InvalidInput.into());
            }
        }
        validate_text(&update.handoff, 2048, true)?;
        validate_text(&update.outcome, 2048, true)
    }

    pub(super) fn update(&self, input: &TaskUpdate) -> anyhow::Result<String> {
        let mut task = self.get_task(&operation_id(&input.id)?)?;
        self.check_update(&task, input)?;
        let old = task.assignee.clone();
        if old != input.assignee {
            task.assignee.clone_from(&input.assignee);
            task.assigned_by = task.assignee.as_ref().map(|_| self.agent.to_owned());
        }
        if input.state != "working" || old != input.assignee {
            task.lease_until = None;
        }
        task.updated_by = self.agent.into();
        task.revision += 1;
        task.updated_at = self.now;
        task.handoff.clone_from(&input.handoff);
        task.outcome.clone_from(&input.outcome);
        task.state.clone_from(&input.state);
        self.save(
            &task,
            if old != task.assignee {
                "reassigned"
            } else {
                "updated"
            },
        )?;
        self.notify(&task, task.assignee.as_deref())?;
        if old != task.assignee && old.as_ref() != Some(&task.creator) {
            self.notify(&task, old.as_deref())?;
        }
        if task.assignee.as_ref() != Some(&task.creator)
            && matches!(task.state.as_str(), "completed" | "blocked")
        {
            self.notify(&task, Some(&task.creator))?;
        }
        if task.state == "completed" {
            self.unblock(&task.id)?;
        }
        Ok(task.id)
    }

    fn unblock(&self, completed: &str) -> anyhow::Result<()> {
        // At most 64 open tasks. A manual block on a task whose dependencies
        // already finished must survive unrelated completions.
        let blocked = self
            .db
            .prepare("SELECT task FROM ccp_agent_tasks WHERE workspace_id=? AND state='blocked'")?
            .query_map([&self.workspace], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for raw in blocked {
            let mut task: Task = serde_json::from_str(&raw)?;
            if task.dependencies.iter().any(|id| id == completed)
                && !self.waiting(&task.dependencies)?
            {
                task.state = ready(&task.assignee);
                task.updated_at = self.now;
                task.revision += 1;
                // This actor completed a prerequisite. Do not attribute another
                // principal's handoff or instructions to the completing agent.
                self.save(&task, "unblocked")?;
                self.notify(&task, task.assignee.as_deref())?;
            }
        }
        Ok(())
    }
}
