// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::Action;
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub(super) const ACTIONS: &[(Action, &str)] = &[
    (Action::CreateShelf, "create_shelf"),
    (Action::CreateBook, "create_book"),
    (Action::CreateEntry, "create_entry"),
    (Action::AppendEntry, "append_entry"),
    (Action::ReviseEntry, "revise_entry"),
    (Action::ArchiveEntry, "archive_entry"),
    (Action::RestoreEntry, "restore_entry"),
    (Action::ArchiveShelf, "archive_shelf"),
    (Action::RestoreShelf, "restore_shelf"),
    (Action::PurgeEntry, "purge_entry"),
    (Action::ManageRetention, "manage_retention"),
    (Action::SaveWorkspaceBoard, "publish_guidance"),
    (Action::ClearStatus, "clear_status"),
    (Action::InviteRead, "invite_read"),
    (Action::InviteWrite, "invite_write"),
    (Action::ReadmitClient, "readmit_client"),
    (Action::OpenEnrollment, "open_enrollment"),
    (Action::CloseEnrollment, "close_enrollment"),
    (Action::RevokeInvitation, "revoke_invitation"),
    (Action::RevokeGrant, "revoke_grant"),
    (Action::RecoverWorkspaceClient, "recover_client"),
    (Action::RevokeRecovery, "revoke_recovery"),
];

/// None means unrestricted or inherited. Some([]) allows only baseline reads.
/// Decode persisted limits and HTTP inputs identically, including duplicate checks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct Permissions(#[serde(deserialize_with = "validated")] Vec<String>);

fn validated<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Vec<String>, D::Error> {
    let mut names = Vec::<String>::deserialize(de)?;
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    if names.len() > ACTIONS.len()
        || names.len() != count
        || names
            .iter()
            .any(|name| !ACTIONS.iter().any(|(_, known)| name == known))
    {
        return Err(serde::de::Error::custom(
            "unknown or repeated workspace permission",
        ));
    }
    Ok(names)
}

impl Permissions {
    pub(super) fn read_only() -> Self {
        Self(Vec::new())
    }

    pub(super) fn decode(json: Option<String>) -> anyhow::Result<Option<Self>> {
        json.map(|s| serde_json::from_str(&s))
            .transpose()
            .map_err(Into::into)
    }

    pub(crate) fn retain(&mut self, keep: impl Fn(Action) -> bool) {
        self.0.retain(|name| {
            ACTIONS
                .iter()
                .any(|(action, known)| name == known && keep(*action))
        });
    }

    pub(crate) fn includes(&self, name: &str) -> bool {
        self.0
            .binary_search_by(|item| item.as_str().cmp(name))
            .is_ok()
    }
}

#[derive(Clone, Copy)]
pub(crate) enum PermissionTarget {
    Admin(Uuid),
    Key(Uuid),
}

pub(super) struct Limits {
    account: Option<Permissions>,
    key: Option<Permissions>,
}

impl Limits {
    pub(super) fn load(
        db: &Connection,
        workspace: Uuid,
        principal: Uuid,
        key: Option<Uuid>,
    ) -> anyhow::Result<Self> {
        let (account, cap) = db.query_row(
            "SELECT (SELECT permissions FROM ccp_workspace_admin_permissions
                     WHERE workspace_id=?1 AND admin_id=?2),
                    (SELECT permissions FROM ccp_workspace_key_permissions WHERE key_id=?3)",
            params![
                workspace.to_string(),
                principal.to_string(),
                key.map(|id| id.to_string())
            ],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok(Self {
            account: Permissions::decode(account)?,
            key: Permissions::decode(cap)?,
        })
    }

    pub(super) fn restricted_key(&self) -> bool {
        self.key.is_some()
    }

    pub(super) fn unrestricted(&self) -> bool {
        self.account.is_none() && self.key.is_none()
    }

    fn includes(&self, name: &str) -> bool {
        self.account.as_ref().is_none_or(|set| set.includes(name))
            && self.key.as_ref().is_none_or(|set| set.includes(name))
    }

    pub(super) fn allows(&self, action: Action) -> bool {
        // Unlisted capabilities (including owner powers) cannot be delegated.
        self.unrestricted()
            || ACTIONS
                .iter()
                .any(|&(candidate, name)| candidate == action && self.includes(name))
    }

    pub(super) fn effective(&self, state: &str) -> Permissions {
        let mut names: Vec<_> = ACTIONS
            .iter()
            .filter(|(action, name)| {
                self.includes(name)
                    && super::access::admin_capability(*action, state, false, false, true)
            })
            .map(|(_, name)| (*name).to_owned())
            .collect();
        names.sort_unstable();
        Permissions(names)
    }
}
