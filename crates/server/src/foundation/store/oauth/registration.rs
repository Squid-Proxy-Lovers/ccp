// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

fn destination(db: &Connection, registration: Uuid) -> anyhow::Result<Option<(Uuid, Uuid)>> {
    let row = db
        .query_row(
            "SELECT s.workspace_id, s.invitation FROM ccp_discord_signup s
         JOIN ccp_workspaces w ON w.id=s.workspace_id
         JOIN ccp_oauth_providers p ON p.id=s.registration
         WHERE p.id=?1 AND p.provider='discord' AND p.enabled=1 AND p.tenant<>''
         AND w.state='active' AND w.owner_admin_id IS NOT NULL",
            [registration.to_string()],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?;
    row.map(|(id, invitation)| Ok((parse_id(id)?, parse_id(invitation)?)))
        .transpose()
}

impl AccessStore<'_> {
    pub(crate) fn discord_signup(
        &self,
        registration: Uuid,
    ) -> anyhow::Result<Option<(Uuid, Uuid)>> {
        destination(self.connection, registration)
    }

    pub(crate) fn set_discord_signup(
        &mut self,
        key: Uuid,
        workspace: Uuid,
        reg: &Registration,
        close: Option<Uuid>,
        now: i64,
    ) -> anyhow::Result<()> {
        self.mutate(|tx| {
            let actor = Actor::AdminKey(key);
            authorize(tx,actor,Action::AppointAdmin,Some(workspace),now)?;
            let target = if let Some(expected) = close {
                require_changed(tx.execute(
                    "DELETE FROM ccp_discord_signup WHERE registration=?1 AND workspace_id=?2 AND invitation=?3",
                    params![reg.id.to_string(),workspace.to_string(),expected.to_string()])?)?;
                expected
            } else {
                let invitation = Uuid::new_v4();
                require_changed(tx.execute(
                    "INSERT INTO ccp_discord_signup(registration, workspace_id, invitation)
                     SELECT id,?2,?3 FROM ccp_oauth_providers WHERE id=?1 AND enabled=1 AND provider='discord'
                     AND tenant=?4 AND tenant<>'' ON CONFLICT DO NOTHING",
                    params![reg.id.to_string(),workspace.to_string(),invitation.to_string(),reg.tenant])?)?;
                invitation
            };
            let action = if close.is_some() { "close_discord_signup" } else { "open_discord_signup" };
            audit(tx, actor, action, Some(workspace), target, now)
        })
    }

    pub(crate) fn discord_member(&self, key: Uuid) -> anyhow::Result<bool> {
        Ok(self.connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM ccp_discord_members WHERE key_id=?1)",
            [key.to_string()],
            |r| r.get(0),
        )?)
    }

    /// Only called after a verified Discord login and same-browser finalization.
    /// Never claim a principal by name or fall back to signup for a broken link.
    pub(crate) fn join_discord(
        &mut self,
        reg: &Registration,
        invitation: Uuid,
        subject: &str,
        name: &str,
        now: i64,
    ) -> anyhow::Result<Link> {
        self.mutate(|tx| {
            let (workspace, active) = destination(tx, reg.id)?.context("registration closed")?;
            anyhow::ensure!(invitation==active,"registration changed");
            let current: bool = tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM ccp_oauth_providers p
                 LEFT JOIN ccp_discord_role_policies r ON p.id=r.registration
                 WHERE p.id=?1 AND p.tenant=?2 AND r.revision IS ?3
                 AND NOT EXISTS(SELECT 1 FROM ccp_oauth_links WHERE registration=p.id AND subject=?4)
                 AND NOT EXISTS(SELECT 1 FROM ccp_discord_members WHERE registration=p.id AND subject=?4))",
                params![reg.id.to_string(),reg.tenant,reg.revision.map(|v|v.to_string()),subject],
                |r|r.get(0))?;
            anyhow::ensure!(current,"registration unavailable");
            let principal = insert_principal(tx, validate_name(name)?)?;
            let actor = Actor::Admin(principal);
            let key = Uuid::new_v4();
            let id = Uuid::new_v4();
            tx.execute("INSERT INTO ccp_workspace_admins(workspace_id,admin_id) VALUES(?1,?2)",
                params![workspace.to_string(),principal.to_string()])?;
            limits::persist(
                tx, actor, workspace, PermissionTarget::Admin(principal),
                None, Some(&Permissions::read_only()), now,
            )?;
            // A session handle for the existing authorization layer. No bearer
            // token is generated, stored, returned, or needed by the member.
            tx.execute("INSERT INTO ccp_admin_keys(id,admin_id,workspace_id,name,token_hash)
                VALUES(?1,?2,?3,'Discord sign-in',randomblob(32))",
                params![key.to_string(),principal.to_string(),workspace.to_string()])?;
            tx.execute("INSERT INTO ccp_discord_members(registration,subject,key_id) VALUES(?1,?2,?3)",
                params![reg.id.to_string(),subject,key.to_string()])?;
            tx.execute("INSERT INTO ccp_oauth_links(id,registration,subject,key_id) VALUES(?1,?2,?3,?4)",
                params![id.to_string(),reg.id.to_string(),subject,key.to_string()])?;
            audit(tx,actor,"join_discord",Some(workspace),invitation,now)?;
            Ok(Link {id,key,subject:subject.into()})
        })
    }
}
