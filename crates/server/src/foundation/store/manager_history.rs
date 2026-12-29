// SPDX-License-Identifier: AGPL-3.0-or-later

//! Private Manager transcripts. Every read and revision check uses only the
//! partition derived from the caller's live access in the same transaction.

use super::*;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const MAX_CHATS: i64 = 100;
const MAX_MESSAGES: usize = 200;
const MAX_BYTES: usize = 256 * 1024;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Role {
    User,
    Assistant,
    Planner,
    Reviewer,
    Researcher,
    Analyst,
    LocalUser,
    LocalAssistant,
    Action,
    Result,
}

#[derive(Serialize)]
pub(crate) struct Message {
    pub(crate) role: Role,
    pub(crate) content: String,
}

impl<'de> Deserialize<'de> for Message {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        use serde::de::{
            MapAccess, Visitor,
            value::{MapAccessDeserializer, StringDeserializer},
        };
        // Derived structs also accept positional arrays and unit enums accept
        // objects. Persist exactly two named string fields, no alternate forms.
        struct Object;

        impl<'de> Visitor<'de> for Object {
            type Value = Message;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a Manager message object")
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Message, A::Error> {
                #[derive(Deserialize)]
                #[serde(deny_unknown_fields)]
                struct Fields {
                    role: String,
                    content: String,
                }

                let fields = Fields::deserialize(MapAccessDeserializer::new(map))?;
                Ok(Message {
                    role: Role::deserialize(StringDeserializer::<A::Error>::new(fields.role))?,
                    content: fields.content,
                })
            }
        }
        de.deserialize_map(Object)
    }
}

pub(crate) enum Operation {
    List(Option<String>),
    Get(Uuid),
    Edit {
        id: Uuid,
        expected_revision: u64,
        change: Change,
    },
}

pub(crate) enum Change {
    Append {
        title: Option<String>,
        messages: Vec<Message>,
    },
    Rename(String),
    Delete,
}

#[derive(Serialize)]
pub(crate) struct Summary {
    id: String,
    title: String,
    updated_at: i64,
    revision: u64,
    count: usize,
}

pub(crate) enum Outcome {
    List(Vec<Summary>),
    Get(Summary, Vec<Message>),
    Saved(Summary),
    Deleted(String),
    Missing,
    Conflict,
    Full,
}

struct Scope {
    digest: [u8; 32],
    workspace: Option<String>,
}

fn scope(
    tx: &Transaction<'_>,
    actor: Actor,
    selected: Option<Uuid>,
    now: i64,
) -> anyhow::Result<Scope> {
    let (key, linked) = match actor {
        Actor::AdminKey(key) => (key, None),
        Actor::LinkedKey(key, access) if access.active(tx, key)? => (key, Some(access)),
        _ => bail!("a live browser identity is required"),
    };
    let mut identity = keys::browser_identity(tx, key, now)?.context("inactive browser key")?;
    if let Some(access) = linked {
        access.filter(&mut identity);
    }
    if let Some(id) = identity.scope.workspace() {
        anyhow::ensure!(selected == Some(id), "workspace selection mismatch");
    }
    if let Some(id) = selected {
        management::require_reader(tx, actor, id, now)?;
    }
    // Stable across sessions. A new link or a different set of effective
    // permissions must never inherit a more privileged transcript.
    let workspace = selected.map(|id| id.to_string());
    let binding = serde_json::to_vec(&(
        "ccp-manager-history-v1",
        identity.principal_id.to_string(),
        key.to_string(),
        linked.map(|access| access.link_id().to_string()),
        identity.scope.workspace().is_some(),
        &workspace,
        identity.is_owner,
        identity.key_restricted,
        identity.permissions,
    ))?;
    Ok(Scope {
        digest: Sha256::digest(binding).into(),
        workspace,
    })
}

impl AccessStore<'_> {
    pub(crate) fn manager_history(
        &mut self,
        actor: Actor,
        selected: Option<Uuid>,
        operation: Operation,
        now: i64,
    ) -> anyhow::Result<Outcome> {
        let behavior = match operation {
            Operation::List(_) | Operation::Get(_) => TransactionBehavior::Deferred,
            Operation::Edit { .. } => TransactionBehavior::Immediate,
        };
        let tx = self.connection.transaction_with_behavior(behavior)?;
        let scope = scope(&tx, actor, selected, now)?;
        let result = match operation {
            Operation::List(query) => scope.list(&tx, query)?,
            Operation::Get(id) => match scope.get(&tx, &id.to_string())? {
                Some((summary, messages)) => Outcome::Get(summary, messages),
                None => Outcome::Missing,
            },
            Operation::Edit {
                id,
                expected_revision,
                change,
            } => scope.edit(&tx, id.to_string(), expected_revision, change, now)?,
        };
        tx.commit()?;
        Ok(result)
    }
}

fn summary(row: &rusqlite::Row<'_>) -> rusqlite::Result<Summary> {
    Ok(Summary {
        id: row.get(0)?,
        title: row.get(1)?,
        updated_at: row.get(2)?,
        revision: row.get(3)?,
        count: row.get(4)?,
    })
}

impl Scope {
    fn list(&self, tx: &Transaction<'_>, query: Option<String>) -> anyhow::Result<Outcome> {
        // Search literal text, excluding role names and JSON keys. No message
        // bodies cross the database boundary for this operation.
        let mut statement = tx.prepare(
            "SELECT id, title, updated_at, revision, message_count FROM ccp_manager_chats
             WHERE scope=?1 AND workspace_id IS ?2
               AND (?3 IS NULL OR instr(lower(title), lower(?3)) > 0 OR EXISTS (
                   SELECT 1 FROM json_each(messages) AS m
                   WHERE instr(lower(json_extract(m.value, '$.content')), lower(?3)) > 0))
             ORDER BY sequence DESC LIMIT ?4",
        )?;
        let chats = statement
            .query_map(
                params![self.digest, self.workspace, query, MAX_CHATS],
                summary,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Outcome::List(chats))
    }

    fn get(
        &self,
        tx: &Transaction<'_>,
        id: &str,
    ) -> anyhow::Result<Option<(Summary, Vec<Message>)>> {
        let row = tx.query_row(
            "SELECT id, title, updated_at, revision, message_count, messages FROM ccp_manager_chats
             WHERE scope=?1 AND workspace_id IS ?2 AND id=?3",
            params![self.digest, self.workspace, id],
            |r| Ok((summary(r)?, r.get::<_, String>(5)?)),
        ).optional()?;
        row.map(|(summary, json)| Ok((summary, serde_json::from_str(&json)?)))
            .transpose()
    }

    fn edit(
        &self,
        tx: &Transaction<'_>,
        id: String,
        expected: u64,
        change: Change,
        now: i64,
    ) -> anyhow::Result<Outcome> {
        // The immediate transaction serializes creator quotas, appends and
        // revision checks, including two tabs writing in the same second.
        let current = self.get(tx, &id)?;
        if current.is_none() && expected != 0 {
            return Ok(Outcome::Missing);
        }
        if current.as_ref().map_or(0, |(s, _)| s.revision) != expected {
            return Ok(Outcome::Conflict);
        }
        if matches!(change, Change::Delete) {
            require_changed(tx.execute(
                "DELETE FROM ccp_manager_chats
                 WHERE scope=?1 AND workspace_id IS ?2 AND id=?3 AND revision=?4",
                params![self.digest, self.workspace, id, expected],
            )?)?;
            return Ok(Outcome::Deleted(id));
        }
        let (title, messages) = match (current, change) {
            (
                None,
                Change::Append {
                    title: Some(title),
                    messages,
                },
            ) => (title, messages),
            (
                Some((s, mut previous)),
                Change::Append {
                    title: None,
                    messages,
                },
            ) => {
                previous.extend(messages);
                (s.title, previous)
            }
            (Some((_, messages)), Change::Rename(title)) => (title, messages),
            _ => bail!("invalid history change"),
        };
        let count = messages.len();
        let json = serde_json::to_string(&messages)?;
        if count > MAX_MESSAGES || json.len() > MAX_BYTES {
            return Ok(Outcome::Full);
        }
        let (total, sequence): (i64, i64) = tx.query_row(
            "SELECT count(*), coalesce(max(sequence), 0) + 1 FROM ccp_manager_chats
             WHERE scope=?1 AND workspace_id IS ?2",
            params![self.digest, self.workspace],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if expected == 0 && total >= MAX_CHATS {
            return Ok(Outcome::Full);
        }
        let revision = expected
            .checked_add(1)
            .context("history revision overflow")?;
        require_changed(tx.execute(
            "INSERT INTO ccp_manager_chats
             (scope, workspace_id, id, title, updated_at, revision, sequence, messages)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
             ON CONFLICT(scope, id) DO UPDATE SET
                title=excluded.title, updated_at=excluded.updated_at, revision=excluded.revision,
                sequence=excluded.sequence, messages=excluded.messages
             WHERE workspace_id IS ?2 AND revision=?9",
            params![
                self.digest,
                self.workspace,
                id,
                title,
                now,
                revision,
                sequence,
                json,
                expected
            ],
        )?)?;
        Ok(Outcome::Saved(Summary {
            id,
            title,
            updated_at: now,
            revision,
            count,
        }))
    }
}
