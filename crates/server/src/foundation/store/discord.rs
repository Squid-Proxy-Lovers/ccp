// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Owner-managed Discord destinations. No network calls in access transactions.
use super::{AccessStore, Actor, audit};
use crate::foundation::{ContentError, access::unrestricted_owner_key};
use anyhow::{Result, ensure};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use serde::{Deserialize, Serialize};
use std::path::Path;
use uuid::Uuid;

mod queue;
mod secret;
pub(crate) use queue::{Job, Outcome, claim, finish, start_send};

#[derive(Serialize, Deserialize, Default, Clone, Copy)]
#[serde(deny_unknown_fields)]
pub(crate) struct Events {
    pub enrollment: bool,
    pub work: bool,
    pub guidance: bool,
    pub update: bool,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Command {
    List {},
    Save {
        channel_id: String,
        revision: Option<String>,
        webhook_url: Option<String>,
        events: Events,
        include_panel: bool,
    },
    Test {
        revision: String,
        request_id: String,
    },
    Disconnect {
        revision: String,
    },
}

#[derive(Serialize)]
pub(crate) struct Settings {
    pub workspace_id: String,
    pub routes: Vec<Route>,
}

#[derive(Serialize)]
pub(crate) struct Route {
    pub revision: String,
    pub channel_id: String,
    pub events: Events,
    pub include_panel: bool,
    pub enabled: bool,
    pub status: String,
    pub status_at: i64,
    pub next_at: i64,
    pub pending: usize,
}

pub(crate) struct Context<'a> {
    pub directory: &'a Path,
    pub panel: Option<String>,
    pub now: i64,
}

fn snowflake(value: &str) -> bool {
    (15..=20).contains(&value.len())
        && !value.starts_with('0')
        && value.bytes().all(|b| b.is_ascii_digit())
        && value.parse::<u64>().is_ok()
}

// Parse the raw spelling before any normalization. No userinfo, ports, query,
// fragments, percent escapes, dot segments, alternate hosts or thread routing.
fn webhook_id(value: &str) -> Option<&str> {
    let path = value.strip_prefix("https://discord.com/api/")?;
    let (id, token) = path
        .strip_prefix("v10/")
        .unwrap_or(path)
        .strip_prefix("webhooks/")?
        .split_once('/')?;
    (snowflake(id)
        && (32..=200).contains(&token.len())
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')))
    .then_some(id)
}

fn binding(workspace: &str, channel: &str, revision: &str) -> String {
    format!("ccp-discord-v1/{workspace}/{channel}/{revision}")
}

impl AccessStore<'_> {
    pub(crate) fn discord(
        &mut self,
        actor: Actor,
        workspace: Uuid,
        command: Command,
        context: Context<'_>,
    ) -> Result<Settings> {
        let (Actor::AdminKey(key) | Actor::LinkedKey(key, _)) = actor else {
            return Err(ContentError::Forbidden.into());
        };
        let now = context.now;
        self.mutate(|tx| {
            ensure!(
                unrestricted_owner_key(tx, key, workspace, now)?
                    && match actor {
                        Actor::LinkedKey(_, access) =>
                            !access.limited() && access.active(tx, key)?,
                        _ => true,
                    },
                ContentError::Forbidden
            );
            let ws = workspace.to_string();
            let change = match command {
                Command::List {} => None,
                Command::Save {
                    channel_id,
                    revision,
                    webhook_url,
                    events,
                    include_panel,
                } => {
                    let panel = if include_panel {
                        Some(context.panel.ok_or(ContentError::InvalidInput)?)
                    } else {
                        None
                    };
                    let save = Save {
                        workspace: ws.clone(),
                        key,
                        channel_id,
                        revision,
                        webhook_url,
                        events,
                        panel,
                        now,
                    };
                    Some(("save_discord", save.apply(tx, context.directory)?))
                }
                Command::Test {
                    revision,
                    request_id,
                } => {
                    let id = Uuid::parse_str(&request_id)
                        .map_err(|_invalid_id| ContentError::InvalidInput)?;
                    let (active, repeated): (bool, bool) = tx.query_row(
                        "SELECT EXISTS (SELECT 1 FROM ccp_discord_routes
                            WHERE workspace_id=?1 AND id=?2 AND endpoint IS NOT NULL),
                         EXISTS (SELECT 1 FROM ccp_access_audit
                            WHERE workspace_id=?1 AND target_id=?3 AND action='test_discord')",
                        params![ws, revision, id.to_string()],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )?;
                    ensure!(active, ContentError::Conflict);
                    if repeated {
                        None
                    } else {
                        queue::enqueue(tx, &revision, "test")?;
                        Some(("test_discord", id))
                    }
                }
                Command::Disconnect { revision } => {
                    ensure!(
                        tx.execute(
                            "DELETE FROM ccp_discord_routes WHERE workspace_id=?1 AND id=?2",
                            params![ws, revision]
                        )? == 1,
                        ContentError::Conflict
                    );
                    Some(("disconnect_discord", Uuid::parse_str(&revision)?))
                }
            };
            if let Some((action, target)) = change {
                audit(tx, actor, action, Some(workspace), target, now)?;
            }
            settings(tx, ws)
        })
    }
}

struct Save {
    workspace: String,
    key: Uuid,
    channel_id: String,
    revision: Option<String>,
    webhook_url: Option<String>,
    events: Events,
    panel: Option<String>,
    now: i64,
}

impl Save {
    fn apply(self, tx: &Transaction<'_>, directory: &Path) -> Result<Uuid> {
        ensure!(snowflake(&self.channel_id), ContentError::InvalidInput);
        let ws = &self.workspace;
        let channel = &self.channel_id;
        let old = tx
            .query_row(
                "SELECT id,endpoint,next_at,update_seen FROM ccp_discord_routes
             WHERE workspace_id=?1 AND channel_id=?2",
                params![ws, channel],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<Vec<u8>>>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, Option<String>>(3)?,
                    ))
                },
            )
            .optional()?;
        ensure!(
            old.as_ref().map(|o| &o.0) == self.revision.as_ref(),
            ContentError::Conflict
        );
        let (saved, next_at, seen) = if let Some((id, bytes, next, seen)) = old {
            tx.execute("DELETE FROM ccp_discord_routes WHERE id=?1", [&id])?;
            (
                bytes.map(|bytes| (binding(ws, channel, &id), bytes)),
                next,
                seen,
            )
        } else {
            let count: i64 = tx.query_row(
                "SELECT count(*) FROM ccp_discord_routes WHERE workspace_id=?1",
                [ws],
                |r| r.get(0),
            )?;
            ensure!(count < 8, ContentError::Conflict);
            (None, 0, None)
        };
        let url = match self.webhook_url {
            Some(url) => url,
            None => {
                let (binding, bytes) = saved.ok_or(ContentError::InvalidInput)?;
                secret::open(directory, &binding, bytes)?
            }
        };
        let webhook = webhook_id(&url).ok_or(ContentError::InvalidInput)?;
        let id = Uuid::new_v4();
        let bytes = secret::seal(directory, &binding(ws, channel, &id.to_string()), &url)?;
        tx.execute(
            "INSERT INTO ccp_discord_routes
             (id,workspace_id,key_id,channel_id,webhook_id,endpoint,events,panel,
              after_id,status_at,next_at,update_seen)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,
                     (SELECT coalesce(max(id),0) FROM ccp_access_audit),?9,?10,?11)",
            params![
                id.to_string(),
                ws,
                self.key.to_string(),
                channel,
                webhook,
                bytes,
                serde_json::to_string(&self.events)?,
                self.panel,
                self.now,
                next_at,
                seen
            ],
        )?;
        Ok(id)
    }
}

fn settings(db: &Connection, workspace_id: String) -> Result<Settings> {
    let mut stmt = db.prepare(
        "SELECT id,channel_id,events,panel IS NOT NULL,endpoint IS NOT NULL,
                status,status_at,due,(SELECT count(*) FROM ccp_discord_queue WHERE route=r.id)
         FROM ccp_discord_schedule r WHERE workspace_id=?1 ORDER BY channel_id",
    )?;
    let mut rows = stmt.query([&workspace_id])?;
    let mut routes = Vec::new();
    while let Some(row) = rows.next()? {
        routes.push(Route {
            revision: row.get(0)?,
            channel_id: row.get(1)?,
            events: serde_json::from_str(&row.get::<_, String>(2)?)?,
            include_panel: row.get(3)?,
            enabled: row.get(4)?,
            status: row.get(5)?,
            status_at: row.get(6)?,
            next_at: row.get(7)?,
            pending: row.get(8)?,
        });
    }
    Ok(Settings {
        workspace_id,
        routes,
    })
}
