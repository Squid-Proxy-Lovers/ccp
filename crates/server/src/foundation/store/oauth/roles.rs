// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::foundation::{AdminKeyIdentity, Permissions, permissions::ACTIONS};

#[derive(Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Match {
    #[default]
    Any,
    All,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Condition {
    mode: Match,
    require: Vec<String>,
    block: Vec<String>,
}

impl Condition {
    fn valid(&self, guild: &str) -> bool {
        let mut seen = std::collections::HashSet::new();
        self.require.len() + self.block.len() <= 64
            && self.require.iter().chain(&self.block).all(|id| {
                id != guild
                    && seen.insert(id)
                    && !id.starts_with('0')
                    && id.bytes().all(|b| b.is_ascii_digit())
                    && id.parse::<u64>().is_ok()
            })
    }

    fn accepts(&self, roles: &[String]) -> bool {
        !self.block.iter().any(|id| roles.contains(id))
            && (self.require.is_empty()
                || match self.mode {
                    Match::Any => self.require.iter().any(|id| roles.contains(id)),
                    Match::All => self.require.iter().all(|id| roles.contains(id)),
                })
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Rule {
    actions: Permissions,
    condition: Condition,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Policy {
    login: Condition,
    instance: Condition,
    rules: Vec<Rule>,
    pub minutes: u8,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            login: Condition::default(),
            instance: Condition::default(),
            rules: vec![],
            minutes: 15,
        }
    }
}

impl Policy {
    pub(crate) fn valid(&self, guild: &str) -> bool {
        !guild.is_empty()
            && (1..=15).contains(&self.minutes)
            && self.login.valid(guild)
            && self.instance.valid(guild)
            && self.rules.len() <= 32
            && self.rules.iter().all(|rule| {
                rule.condition.valid(guild)
                    && !(rule.condition.require.is_empty() && rule.condition.block.is_empty())
                    && ACTIONS.iter().any(|(_, name)| rule.actions.includes(name))
            })
    }

    pub(crate) fn accepts(&self, roles: &[String], instance: bool) -> bool {
        self.login.accepts(roles) && (!instance || self.instance.accepts(roles))
    }

    pub(crate) fn scope(
        &self,
        link: Uuid,
        revision: Option<Uuid>,
        roles: &[String],
        instance: bool,
    ) -> LinkedAccess {
        // The mask exists only in memory. Persisted rules always use stable names.
        const {
            assert!(ACTIONS.len() <= u64::BITS as usize);
        }
        let mut denied = 0;
        if !instance {
            for rule in &self.rules {
                if !rule.condition.accepts(roles) {
                    for (i, (_, name)) in ACTIONS.iter().enumerate() {
                        if rule.actions.includes(name) {
                            denied |= 1 << i;
                        }
                    }
                }
            }
        }
        LinkedAccess {
            link,
            revision,
            denied,
            minutes: self.minutes,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkedAccess {
    link: Uuid,
    revision: Option<Uuid>,
    denied: u64,
    pub(crate) minutes: u8,
}

impl LinkedAccess {
    pub(in crate::foundation::store) fn link_id(self) -> Uuid {
        self.link
    }

    pub(crate) fn active(self, db: &rusqlite::Connection, key: Uuid) -> anyhow::Result<bool> {
        Ok(db.query_row(
            "SELECT EXISTS(SELECT 1 FROM ccp_oauth_links l JOIN ccp_oauth_providers p ON p.id=l.registration
             LEFT JOIN ccp_discord_role_policies r ON r.registration=p.id
             WHERE l.id=?1 AND l.key_id=?2 AND p.enabled=1 AND r.revision IS ?3)",
            params![self.link.to_string(),key.to_string(),self.revision.map(|id|id.to_string())], |row| row.get(0))?)
    }

    pub(crate) fn limited(self) -> bool {
        self.denied != 0
    }

    pub(crate) fn permits(self, action: Action) -> bool {
        // As with restricted workspace keys, retain baseline reads but never
        // expose owner-only operations that could issue a new unrestricted key.
        !self.limited()
            || matches!(
                action,
                Action::ReadContext | Action::ViewInvitations | Action::ViewRecovery
            )
            || ACTIONS
                .iter()
                .enumerate()
                .any(|(i, (candidate, _))| *candidate == action && self.denied & (1 << i) == 0)
    }

    pub(crate) fn filter(self, identity: &mut AdminKeyIdentity) {
        if let Some(permissions) = &mut identity.permissions {
            permissions.retain(|action| self.permits(action));
            identity.key_restricted |= self.limited();
        }
    }
}

impl AccessStore<'_> {
    pub(crate) fn oauth_save_roles(
        &mut self,
        key: Uuid,
        reg: &Registration,
        guild: &str,
        policy: &Policy,
        now: i64,
    ) -> anyhow::Result<()> {
        let revision = Uuid::new_v4();
        let json = serde_json::to_string(policy)?;
        self.mutate(|tx| {
            let actor = Actor::AdminKey(key);
            authorize(tx, actor, Action::ManageInstanceKeys, None, now)?;
            // A previously unscoped registration can be bound once. Do this
            // atomically with the revision check, retaining the existing links.
            require_changed(tx.execute(
                "UPDATE ccp_oauth_providers SET tenant=?2
                 WHERE id=?1 AND provider='discord' AND (tenant='' OR tenant=?2)",
                params![reg.id.to_string(),guild],
            )?)?;
            require_changed(tx.execute(
                "INSERT INTO ccp_discord_role_policies(registration,revision,policy)
                 SELECT p.id,?2,?3 FROM ccp_oauth_providers p
                 LEFT JOIN ccp_discord_role_policies r ON p.id=r.registration
                 WHERE p.id=?1 AND p.provider='discord' AND p.tenant<>'' AND r.revision IS ?4
                 ON CONFLICT(registration) DO UPDATE SET revision=excluded.revision,policy=excluded.policy",
                params![reg.id.to_string(),revision.to_string(),json,reg.revision.map(|id|id.to_string())],
            )?)?;
            audit(tx, actor, "set_discord_roles", None, reg.id, now)
        })
    }

    pub(crate) fn oauth_active(&self, key: Uuid, access: LinkedAccess) -> anyhow::Result<bool> {
        access.active(self.connection, key)
    }
}
