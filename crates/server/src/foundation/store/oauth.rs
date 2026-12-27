// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
mod registration;
mod roles;
use crate::foundation::admin::live_admin_key;
pub use roles::LinkedAccess;
pub(crate) use roles::Policy;
use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Provider {
    Discord,
    Slack,
}

impl Provider {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Discord => "discord",
            Self::Slack => "slack",
        }
    }
}

pub(crate) struct Registration {
    pub id: Uuid,
    pub provider: Provider,
    pub origin: String,
    pub client_id: String,
    // A Slack team or a Discord guild. Only Discord allows an empty restriction.
    pub tenant: String,
    pub enabled: bool,
    pub revision: Option<Uuid>,
    pub policy: Policy,
}

pub(crate) struct Link {
    pub id: Uuid,
    pub key: Uuid,
    pub subject: String,
}

impl AccessStore<'_> {
    pub(crate) fn oauth_registration(
        &self,
        provider: Provider,
    ) -> anyhow::Result<Option<Registration>> {
        let row=self.connection.query_row(
            "SELECT p.id, p.origin, p.client_id, p.tenant, p.enabled,r.revision,r.policy
             FROM ccp_oauth_providers p LEFT JOIN ccp_discord_role_policies r ON p.id=r.registration WHERE provider=?1",
            [provider.name()],
            |row| Ok((row.get::<_,String>(0)?,row.get(1)?,row.get(2)?,row.get::<_,String>(3)?,row.get(4)?,row.get::<_,Option<String>>(5)?,row.get::<_,Option<String>>(6)?))
        ).optional()?;
        row.map(
            |(id, origin, client_id, tenant, enabled, revision, policy)| {
                let policy = if let Some(json) = policy {
                    let policy: Policy = serde_json::from_str(&json)?;
                    anyhow::ensure!(provider == Provider::Discord && policy.valid(&tenant));
                    policy
                } else {
                    Policy::default()
                };
                Ok(Registration {
                    id: parse_id(id)?,
                    revision: revision.map(parse_id).transpose()?,
                    policy,
                    provider,
                    origin,
                    client_id,
                    tenant,
                    enabled,
                })
            },
        )
        .transpose()
    }

    pub(crate) fn oauth_configure(
        &mut self,
        key: Uuid,
        config: &Registration,
        now: i64,
    ) -> anyhow::Result<bool> {
        self.mutate(|tx| {
            let actor = Actor::AdminKey(key);
            authorize(tx, actor, Action::ManageInstanceKeys, None, now)?;
            let changed = tx.execute(
                "INSERT INTO ccp_oauth_providers(id,provider,origin,client_id,tenant)
                 VALUES(?1,?2,?3,?4,?5) ON CONFLICT(provider) DO NOTHING",
                params![
                    config.id.to_string(),
                    config.provider.name(),
                    config.origin,
                    config.client_id,
                    config.tenant
                ],
            )?;
            if changed == 0 {
                return Ok(false);
            }
            audit(tx, actor, "configure_oauth", None, config.id, now)?;
            Ok(true)
        })
    }

    pub(crate) fn oauth_change(
        &mut self,
        key: Uuid,
        registration: Uuid,
        remove: bool,
        now: i64,
    ) -> anyhow::Result<()> {
        self.mutate(|tx| {
            let actor = Actor::AdminKey(key);
            authorize(tx, actor, Action::ManageInstanceKeys, None, now)?;
            let (sql, action) = if remove {
                tx.execute(
                    "UPDATE ccp_admin_keys SET revoked_at=?2 WHERE revoked_at IS NULL
                     AND id IN (SELECT key_id FROM ccp_discord_members WHERE registration=?1)",
                    params![registration.to_string(), now],
                )?;
                (
                    "DELETE FROM ccp_oauth_providers WHERE id=?1",
                    "remove_oauth",
                )
            } else {
                (
                    "UPDATE ccp_oauth_providers SET enabled=1 WHERE id=?1 AND enabled=0",
                    "enable_oauth",
                )
            };
            require_changed(tx.execute(sql, [registration.to_string()])?)?;
            audit(tx, actor, action, None, registration, now)
        })
    }

    pub(crate) fn oauth_for_key(
        &self,
        registration: Uuid,
        key: Uuid,
    ) -> anyhow::Result<Option<Link>> {
        self.connection
            .query_row(
                "SELECT id,subject FROM ccp_oauth_links WHERE registration=?1 AND key_id=?2",
                params![registration.to_string(), key.to_string()],
                |row| Ok((row.get::<_, String>(0)?, row.get(1)?)),
            )
            .optional()?
            .map(|(id, subject)| {
                Ok(Link {
                    id: parse_id(id)?,
                    key,
                    subject,
                })
            })
            .transpose()
    }

    pub(crate) fn oauth_link(
        &mut self,
        key: Uuid,
        registration: Uuid,
        subject: &str,
        now: i64,
    ) -> anyhow::Result<bool> {
        self.mutate(|tx| {
            let (_, workspace) = live_admin_key(tx, key, now)?.context("inactive key")?;
            // An expired key can no longer sign in to release its own link.
            tx.execute(
                "DELETE FROM ccp_oauth_links WHERE registration=?1 AND subject=?2
                AND key_id IN (SELECT id FROM ccp_admin_keys WHERE expires_at <= ?3)",
                params![registration.to_string(), subject, now],
            )?;
            let id = Uuid::new_v4();
            let changed = tx.execute(
                "INSERT INTO ccp_oauth_links(id, registration, subject, key_id)
                SELECT ?1,id,?3,?4 FROM ccp_oauth_providers WHERE id=?2 AND enabled=1
                ON CONFLICT DO NOTHING",
                params![
                    id.to_string(),
                    registration.to_string(),
                    subject,
                    key.to_string()
                ],
            )?;
            if changed == 0 {
                return Ok(false);
            }
            audit(tx, Actor::AdminKey(key), "link_oauth", workspace, id, now)?;
            Ok(true)
        })
    }

    pub(crate) fn oauth_unlink(&mut self, key: Uuid, id: Uuid, now: i64) -> anyhow::Result<()> {
        self.mutate(|tx| {
            let (_, workspace) = live_admin_key(tx, key, now)?.context("inactive key")?;
            require_changed(tx.execute(
                "DELETE FROM ccp_oauth_links WHERE id=?1 AND key_id=?2",
                params![id.to_string(), key.to_string()],
            )?)?;
            audit(tx, Actor::AdminKey(key), "unlink_oauth", workspace, id, now)
        })
    }

    pub(crate) fn oauth_login(
        &self,
        registration: Uuid,
        subject: &str,
    ) -> anyhow::Result<Option<Link>> {
        let record=self.connection.query_row(
            "SELECT l.id,l.key_id FROM ccp_oauth_links l JOIN ccp_oauth_providers p ON p.id=l.registration
             WHERE l.registration=?1 AND l.subject=?2 AND p.enabled=1",
            params![registration.to_string(),subject],
            |row| Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?))
        ).optional()?;
        record
            .map(|(id, key)| {
                Ok(Link {
                    id: parse_id(id)?,
                    key: parse_id(key)?,
                    subject: subject.into(),
                })
            })
            .transpose()
    }
}
