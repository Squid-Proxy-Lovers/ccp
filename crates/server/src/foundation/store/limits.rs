// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::foundation::admin::live_admin_key;

impl AccessStore<'_> {
    /// Check the stored grant, not its intersection with another grant. A false
    /// result means that the owner edited a stale version of the permission set.
    pub(crate) fn change_permissions(
        &mut self,
        actor: Actor,
        workspace: Uuid,
        target: PermissionTarget,
        expected: Option<Permissions>,
        permissions: Option<Permissions>,
        now: i64,
    ) -> anyhow::Result<bool> {
        self.mutate(|tx| {
            authorize(tx, actor, Action::ManageWorkspaceKeys, Some(workspace), now)?;
            let current = match target {
                PermissionTarget::Admin(id) => {
                    let eligible: bool = tx.query_row(
                        "SELECT EXISTS(SELECT 1 FROM ccp_workspace_admins a
                         JOIN ccp_admin_principals p ON p.id=a.admin_id
                         JOIN ccp_workspaces w ON w.id=a.workspace_id
                         WHERE a.workspace_id=?1 AND a.admin_id=?2 AND p.enabled=1
                         AND w.owner_admin_id<>a.admin_id)",
                        params![workspace.to_string(), id.to_string()],
                        |r| r.get(0),
                    )?;
                    if !eligible {
                        bail!("expected a current workspace administrator");
                    }
                    tx.query_row(
                        "SELECT (SELECT permissions FROM ccp_workspace_admin_permissions
                        WHERE workspace_id=?1 AND admin_id=?2)",
                        params![workspace.to_string(), id.to_string()],
                        |r| r.get(0),
                    )?
                }
                PermissionTarget::Key(id) => {
                    if matches!(actor, Actor::AdminKey(key) | Actor::LinkedKey(key,_) if key == id)
                        || !matches!(live_admin_key(tx,id,now)?,
                        Some((_,Some(scope))) if scope == workspace)
                    {
                        bail!("expected a different live key for this workspace");
                    }
                    tx.query_row(
                        "SELECT (SELECT permissions FROM ccp_workspace_key_permissions
                        WHERE key_id=?1)",
                        [id.to_string()],
                        |r| r.get(0),
                    )?
                }
            };
            if Permissions::decode(current)? != expected {
                return Ok(false);
            }
            if expected != permissions {
                persist(
                    tx,
                    actor,
                    workspace,
                    target,
                    expected.as_ref(),
                    permissions.as_ref(),
                    now,
                )?;
            }
            Ok(true)
        })
    }
}

/// Called only after the owner and target have been verified in this transaction,
/// or while creating a new membership or key under the same authorization.
pub(super) fn persist(
    tx: &Transaction<'_>,
    actor: Actor,
    workspace: Uuid,
    target: PermissionTarget,
    previous: Option<&Permissions>,
    next: Option<&Permissions>,
    now: i64,
) -> anyhow::Result<()> {
    let value = next.map(serde_json::to_string).transpose()?;
    let (kind, id, action) = match target {
        PermissionTarget::Admin(id) => {
            if let Some(value) = &value {
                require_changed(tx.execute("INSERT INTO ccp_workspace_admin_permissions(workspace_id,admin_id,permissions)
                    VALUES (?1,?2,?3) ON CONFLICT(workspace_id,admin_id) DO UPDATE SET permissions=excluded.permissions",
                    params![workspace.to_string(),id.to_string(),value])?)?;
            } else {
                require_changed(tx.execute(
                    "DELETE FROM ccp_workspace_admin_permissions
                    WHERE workspace_id=?1 AND admin_id=?2",
                    params![workspace.to_string(), id.to_string()],
                )?)?;
            }
            ("admin", id, "change_workspace_admin_permissions")
        }
        PermissionTarget::Key(id) => {
            if let Some(value) = &value {
                require_changed(tx.execute("INSERT INTO ccp_workspace_key_permissions(key_id,permissions)
                    VALUES (?1,?2) ON CONFLICT(key_id) DO UPDATE SET permissions=excluded.permissions",
                    params![id.to_string(),value])?)?;
            } else {
                require_changed(tx.execute(
                    "DELETE FROM ccp_workspace_key_permissions WHERE key_id=?1",
                    [id.to_string()],
                )?)?;
            }
            ("key", id, "change_workspace_key_permissions")
        }
    };
    let (_, principal, key) = audit_actor(tx, actor)?;
    audit(tx, actor, action, Some(workspace), id, now)?;
    require_changed(tx.execute("INSERT INTO ccp_permission_audit
        (workspace_id,actor_id,actor_key_id,target_kind,target_id,previous_permissions,permissions,recorded_at)
        VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
        params![workspace.to_string(),principal.to_string(),key.map(|k|k.to_string()),kind,id.to_string(),
            previous.map(serde_json::to_string).transpose()?,value,now])?)
}
