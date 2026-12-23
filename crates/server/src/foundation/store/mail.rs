// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use protocol::workspace::mail::{
    Board, Capabilities, Event, Group, Reservation, Task, TaskCreate, TaskUpdate, ThreadMessage,
    Usage,
};
use serde::Serialize;
mod board;
mod coordination;
mod groups;
pub(super) use coordination::record;
mod tasks;
mod threads;
use crate::foundation::ContentError;
use protocol::workspace::mail::{Activity, Agent, DashboardCommand};
use protocol::workspace::mail::{Command, Message, Request, Result as Reply};
use rusqlite::OptionalExtension;
use sha2::{Digest, Sha256};

fn name(value: &str) -> anyhow::Result<()> {
    if !(1..=64).contains(&value.len())
        || !value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
    {
        return Err(ContentError::InvalidInput.into());
    }
    Ok(())
}

fn operation_id(value: &str) -> anyhow::Result<String> {
    let id = Uuid::parse_str(value).map_err(|_parse| ContentError::InvalidInput)?;
    if id.is_nil() {
        return Err(ContentError::InvalidInput.into());
    }
    Ok(id.to_string())
}

struct Inbox<'a> {
    db: &'a Connection,
    workspace: String,
    agent: &'a str,
    admin_key: Option<String>,
    now: i64,
}

impl AccessStore<'_> {
    pub(crate) fn agent_dashboard(
        &mut self,
        actor: Actor,
        workspace: Uuid,
        cmd: &DashboardCommand,
        now: i64,
    ) -> anyhow::Result<Reply> {
        let Actor::AdminKey(key) = actor else {
            return Err(ContentError::Forbidden.into());
        };
        if matches!(cmd, DashboardCommand::List | DashboardCommand::Board) {
            let tx = self.connection.transaction()?;
            content::content_scope(&tx, actor, workspace, Action::ReadContext, now)?;
            let page = if matches!(cmd, DashboardCommand::Board) {
                board::read(&tx, &workspace.to_string(), now)?
            } else {
                presence(&tx, workspace, now)?
            };
            tx.commit()?;
            return Ok(page);
        }
        self.mutate(|tx| {
            content::content_scope(tx, actor, workspace, Action::SendAgentMessage, now)?;
            let inbox = Inbox {
                db: tx,
                workspace: workspace.to_string(),
                agent: &format!("@admin:{key}"),
                admin_key: Some(key.to_string()),
                now,
            };
            match cmd {
                DashboardCommand::GroupCreate {
                    name,
                    members,
                    operation_id,
                } => inbox.change(operation_id, cmd, || inbox.set_group(None, name, members)),
                DashboardCommand::GroupUpdate {
                    id,
                    revision,
                    name,
                    members,
                    operation_id,
                } => inbox.change(operation_id, cmd, || {
                    inbox.set_group(Some((id, *revision)), name, members)
                }),
                DashboardCommand::GroupDelete {
                    id,
                    revision,
                    operation_id,
                } => inbox.change(operation_id, cmd, || inbox.delete_group(id, *revision)),
                DashboardCommand::TaskCreate(v) => {
                    inbox.change(&v.operation_id, cmd, || inbox.create(v))
                }
                DashboardCommand::TaskUpdate(v) => {
                    inbox.change(&v.operation_id, cmd, || inbox.update(v))
                }
                DashboardCommand::Broadcast {
                    body,
                    group_id,
                    operation_id,
                } => inbox.change(operation_id, cmd, || {
                    inbox.broadcast(body, group_id.as_deref())
                }),
                DashboardCommand::Send {
                    to,
                    body,
                    operation_id,
                } => inbox.send(to, body, operation_id),
                _ => Err(ContentError::InvalidInput.into()),
            }
        })
    }

    pub(crate) fn mail(
        &mut self,
        actor: Actor,
        workspace: Uuid,
        request: &Request,
        now: i64,
    ) -> anyhow::Result<Reply> {
        name(&request.agent)?;
        let execute = |tx: &Transaction<'_>| {
            content::content_scope(tx, actor, workspace, Action::WriteContext, now)?;
            let Actor::Credential(credential) = actor else {
                return Err(ContentError::Forbidden.into());
            };
            let client = authenticated_client(tx, credential, now)?.to_string();
            let inbox = Inbox {
                db: tx,
                workspace: workspace.to_string(),
                agent: &request.agent,
                admin_key: None,
                now,
            };
            inbox.execute(&client, &request.command)
        };
        if matches!(
            request.command,
            Command::List
                | Command::Presence
                | Command::Poll { .. }
                | Command::Board
                | Command::Thread { .. }
        ) {
            let tx = self.connection.transaction()?;
            let reply = execute(&tx)?;
            tx.commit()?;
            Ok(reply)
        } else {
            self.mutate(execute)
        }
    }
}

impl Inbox<'_> {
    fn execute(&self, client: &str, cmd: &Command) -> anyhow::Result<Reply> {
        let owner: Option<String> = self
            .db
            .query_row(
                "SELECT client_id FROM ccp_agents WHERE workspace_id=? AND name=?",
                params![self.workspace, self.agent],
                |r| r.get(0),
            )
            .optional()?;
        match owner.as_deref() {
            None if matches!(cmd, Command::Register | Command::Heartbeat { .. }) => {
                self.register(client)?
            }
            None => return Err(ContentError::NotFound.into()),
            Some(other) if other != client => return Err(ContentError::Forbidden.into()),
            Some(_) => {}
        }
        match cmd {
            Command::Board => board::read(self.db, &self.workspace, self.now),
            Command::Thread { message_id } => self.thread(message_id),
            Command::TaskClaim { id, revision } => self.claim(id, *revision),
            Command::TaskRenew { id, revision } => self.renew_claim(id, *revision),
            Command::TaskCreate(v) => self.change(&v.operation_id, cmd, || self.create(v)),
            Command::TaskUpdate(v) => self.change(&v.operation_id, cmd, || self.update(v)),
            Command::Broadcast {
                body,
                group_id,
                operation_id,
            } => self.change(operation_id, cmd, || {
                self.broadcast(body, group_id.as_deref())
            }),
            Command::Reply {
                message_id,
                body,
                operation_id,
            } => self.change(operation_id, cmd, || self.reply(message_id, body)),
            Command::Capabilities {
                repo,
                model,
                tools,
                skills,
                operation_id,
            } => self.change(operation_id, cmd, || {
                self.advertise(repo, model, tools, skills)
            }),
            Command::Reserve {
                repo,
                path,
                seconds,
                operation_id,
            } => self.change(operation_id, cmd, || {
                self.reserve(repo, path, Some(*seconds))
            }),
            Command::Release {
                repo,
                path,
                operation_id,
            } => self.change(operation_id, cmd, || self.reserve(repo, path, None)),
            Command::Usage {
                model,
                input_tokens,
                output_tokens,
                cost_micros,
                operation_id,
            } => self.change(operation_id, cmd, || {
                self.usage(model, *input_tokens, *output_tokens, *cost_micros)
            }),
            Command::Register => Ok(Reply::Registered {
                client_id: client.to_owned(),
            }),
            Command::List => self.directory(),
            Command::Presence => presence(self.db, Uuid::parse_str(&self.workspace)?, self.now),
            Command::Heartbeat { state } => {
                let label = match state {
                    Activity::Online => "online",
                    Activity::Idle => "idle",
                    Activity::Working => "working",
                };
                let changed:bool=self.db.query_row(
                    "SELECT NOT EXISTS(SELECT 1 FROM ccp_agent_presence WHERE workspace_id=?1 AND name=?2 AND state=?3 AND last_seen>?4-90 AND last_seen<=?4)",
                    params![self.workspace,self.agent,label,self.now],|r|r.get(0))?;
                if changed {
                    self.event("presence", label)?;
                }
                self.db.execute("INSERT INTO ccp_agent_presence(workspace_id,name,last_seen,state) VALUES(?,?,?,?)
                    ON CONFLICT(workspace_id,name) DO UPDATE SET last_seen=excluded.last_seen,state=excluded.state",
                    params![self.workspace,self.agent,self.now,label])?;
                Ok(Reply::Heartbeat {
                    last_seen: self.now,
                })
            }
            Command::Poll { limit } => self.poll(*limit),
            Command::Send {
                to,
                body,
                operation_id,
            } => self.send(to, body, operation_id),
            Command::Ack { message_id } => self.ack(message_id),
        }
    }

    fn register(&self, client: &str) -> anyhow::Result<()> {
        let full: bool = self.db.query_row(
            "SELECT count(*)>=512 OR count(*) FILTER(WHERE client_id=?1)>=32
             FROM ccp_agents WHERE workspace_id=?2",
            params![client, self.workspace],
            |r| r.get(0),
        )?;
        if full {
            return Err(ContentError::Conflict.into());
        }
        self.db.execute(
            "INSERT INTO ccp_agents(workspace_id,name,client_id) VALUES(?,?,?)",
            params![self.workspace, self.agent, client],
        )?;
        Ok(())
    }

    fn directory(&self) -> anyhow::Result<Reply> {
        let mut q = self.db.prepare(
            "SELECT DISTINCT a.name FROM ccp_agents a
          JOIN ccp_clients c ON c.id=a.client_id AND c.disabled=0
          JOIN ccp_grants g ON g.client_id=a.client_id AND g.workspace_id=a.workspace_id
          WHERE a.workspace_id=? AND g.role='read_write' AND g.revoked_at IS NULL ORDER BY a.name",
        )?;
        let agents = q
            .query_map([&self.workspace], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Reply::Directory { agents })
    }

    fn send(&self, to: &str, body: &str, operation: &str) -> anyhow::Result<Reply> {
        self.enqueue(to, body, operation, true)
    }

    fn enqueue(
        &self,
        to: &str,
        body: &str,
        operation: &str,
        direct: bool,
    ) -> anyhow::Result<Reply> {
        name(to)?;
        if body.trim().is_empty() || body.len() > 4096 {
            return Err(ContentError::InvalidInput.into());
        }
        let op = operation_id(operation)?;
        let digest = Sha256::digest(body.as_bytes()).to_vec();
        self.db.execute(
            "DELETE FROM ccp_mail WHERE workspace_id=? AND ack_at<?",
            params![self.workspace, self.now - 86400],
        )?;
        let existing: Option<(String, String, Vec<u8>, bool)> = self
            .db
            .query_row(
                "SELECT message_id,recipient,digest,ack_at IS NOT NULL FROM ccp_mail
             WHERE workspace_id=? AND sender=? AND operation_id=?",
                params![self.workspace, self.agent, op],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .optional()?;
        if let Some((message_id, recipient, prior, acknowledged)) = existing {
            if recipient != to || prior != digest {
                return Err(ContentError::Conflict.into());
            }
            return Ok(Reply::Sent {
                message_id,
                acknowledged,
            });
        }
        if !self.active(to)? {
            return Err(ContentError::NotFound.into());
        }
        let full:bool=self.db.query_row(
            "SELECT count(*)>=1000 FROM ccp_mail WHERE workspace_id=? AND recipient=? AND ack_at IS NULL",
            params![self.workspace,to],|r|r.get(0))?;
        if full {
            return Err(ContentError::Conflict.into());
        }
        let message_id = Uuid::new_v4().to_string();
        self.db.execute("INSERT INTO ccp_mail(workspace_id,message_id,sender,recipient,operation_id,digest,body,sent_at,admin_key_id)
            VALUES(?,?,?,?,?,?,?,?,?)",params![self.workspace,message_id,self.agent,to,op,digest,body,self.now,self.admin_key])?;
        if direct {
            self.event("message", "Sent a direct message")?;
        }
        Ok(Reply::Sent {
            message_id,
            acknowledged: false,
        })
    }

    fn poll(&self, limit: u8) -> anyhow::Result<Reply> {
        if !(1..=32).contains(&limit) {
            return Err(ContentError::InvalidInput.into());
        }
        let mut q=self.db.prepare("SELECT m.message_id,m.sender,coalesce(a.client_id,''),m.body,m.sent_at,m.admin_key_id,coalesce(m.thread_id,m.message_id),m.reply_to,m.task_id FROM ccp_mail m
          LEFT JOIN ccp_agents a ON a.name=m.sender AND a.workspace_id=m.workspace_id
          WHERE m.workspace_id=? AND m.recipient=? AND m.ack_at IS NULL ORDER BY m.sequence LIMIT ?")?;
        let messages = q
            .query_map(params![self.workspace, self.agent, limit], |r| {
                Ok(Message {
                    message_id: r.get(0)?,
                    sender: r.get(1)?,
                    sender_client_id: r.get(2)?,
                    sender_admin_key_id: r.get(5)?,
                    body: r.get(3)?,
                    sent_at: r.get(4)?,
                    thread_id: r.get(6)?,
                    reply_to: r.get(7)?,
                    task_id: r.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Reply::Inbox { messages })
    }
    fn ack(&self, message: &str) -> anyhow::Result<Reply> {
        let message_id = operation_id(message)?;
        let n = self.db.execute(
            "UPDATE ccp_mail SET body=NULL,ack_at=coalesce(ack_at,?1)
            WHERE workspace_id=?2 AND recipient=?3 AND message_id=?4",
            params![self.now, self.workspace, self.agent, message_id],
        )?;
        if n == 0 {
            return Err(ContentError::NotFound.into());
        }
        Ok(Reply::Acknowledged { message_id })
    }
}

fn presence(db: &Connection, workspace: Uuid, now: i64) -> anyhow::Result<Reply> {
    const OFFLINE: i64 = 90;
    // Prefer a fresh status from this agent, then its newest working task.
    // A clock rollback or an expired heartbeat never implies a live connection.
    let mut q=db.prepare("SELECT a.name,p.last_seen,p.state,
        (SELECT count(*) FROM ccp_mail m WHERE m.workspace_id=a.workspace_id AND m.recipient=a.name AND m.ack_at IS NULL),
        coalesce((SELECT substr(s.message,1,160) FROM ccp_work_status s
            WHERE s.workspace_id=a.workspace_id AND s.client_id=a.client_id AND s.agent=a.name
              AND s.message IS NOT NULL AND s.updated_at>?2-300 AND s.updated_at<=?2
            ORDER BY s.updated_at DESC,s.id LIMIT 1),
            (SELECT json_extract(t.task,'$.title') FROM ccp_agent_tasks t WHERE t.workspace_id=a.workspace_id
            AND t.state='working' AND json_extract(t.task,'$.assignee')=a.name ORDER BY t.updated_at DESC,t.rowid DESC LIMIT 1))
        FROM ccp_agents a JOIN ccp_clients c ON a.client_id=c.id
        LEFT JOIN ccp_agent_presence p ON p.workspace_id=a.workspace_id AND p.name=a.name
        WHERE a.workspace_id=?1 AND c.disabled=0 AND EXISTS (
            SELECT 1 FROM ccp_grants g WHERE g.workspace_id=a.workspace_id AND g.client_id=a.client_id
              AND g.revoked_at IS NULL AND g.role='read_write')
        ORDER BY a.name")?;
    let agents = q
        .query_map(params![workspace.to_string(), now], |r| {
            let last_seen: Option<i64> = r.get(1)?;
            let live = last_seen.is_some_and(|t| t <= now && t > now - OFFLINE);
            Ok(Agent {
                name: r.get(0)?,
                last_seen,
                state: if live { r.get(2)? } else { "offline".into() },
                pending: r.get(3)?,
                task: if live { r.get(4)? } else { None },
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Reply::Presence {
        observed_at: now,
        offline_after: OFFLINE,
        agents,
    })
}

impl AccessStore<'_> {
    /// Recheck stream permission on each delivery. Never copy message text
    /// or a peer's queue state into the notification channel.
    pub(crate) fn event_access(
        &mut self,
        actor: Actor,
        workspace: Uuid,
        agent: Option<&str>,
        now: i64,
    ) -> anyhow::Result<(i64, i64)> {
        let tx = self.connection.transaction()?;
        let snapshot = match (actor, agent) {
            (Actor::Credential(credential), Some(agent)) => {
                name(agent)?;
                content::content_scope(&tx, actor, workspace, Action::WriteContext, now)?;
                let client = authenticated_client(&tx, credential, now)?;
                let owned:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM ccp_agents WHERE workspace_id=? AND name=? AND client_id=?)",params![workspace.to_string(),agent,client.to_string()], |r|r.get(0))?;
                if !owned {
                    return Err(ContentError::Forbidden.into());
                }
                tx.query_row("SELECT count(*),coalesce(max(sequence),0) FROM ccp_mail WHERE workspace_id=? AND recipient=? AND ack_at IS NULL",
                    params![workspace.to_string(),agent], |r|Ok((r.get(0)?,r.get(1)?)))?
            }
            (Actor::AdminKey(_), None) => {
                content::content_scope(&tx, actor, workspace, Action::ReadContext, now)?;
                (0, 0)
            }
            _ => return Err(ContentError::Forbidden.into()),
        };
        tx.commit()?;
        Ok(snapshot)
    }
}
