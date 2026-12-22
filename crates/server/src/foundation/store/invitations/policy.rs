// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::foundation::permissions::Limits;

/// The same role and admission requirements apply when issuing an invitation
/// and when checking the authority behind a stored invitation.
#[derive(Clone, Copy)]
pub struct InvitationPolicy {
    pub kind: InvitationKind,
    pub role: DataRole,
    pub target: Option<Uuid>,
}

impl InvitationPolicy {
    pub fn load(
        tx: &Connection,
        workspace: Uuid,
        invitation: Uuid,
        kind: &str,
        role: &str,
    ) -> anyhow::Result<Self> {
        let kind = match kind {
            "initial_group" => InvitationKind::InitialGroup,
            "individual" => InvitationKind::Individual,
            _ => bail!("invalid persisted invitation kind"),
        };
        let role = match role {
            "read" => DataRole::Read,
            "read_write" => DataRole::ReadWrite,
            _ => bail!("invalid persisted invitation role"),
        };
        let target = super::super::readmission::readmission_target(tx, invitation, workspace)?;
        Ok(Self { kind, role, target })
    }

    fn actions(self) -> impl Iterator<Item = Action> {
        let invite = match self.role {
            DataRole::Read => Action::InviteRead,
            DataRole::ReadWrite => Action::InviteWrite,
        };
        let extra = match self.kind {
            InvitationKind::InitialGroup => Some(Action::OpenEnrollment),
            InvitationKind::Individual if self.target.is_some() => Some(Action::ReadmitClient),
            InvitationKind::Individual => None,
        };
        std::iter::once(invite).chain(extra)
    }

    pub(super) fn authorize(
        self,
        tx: &Connection,
        actor: Actor,
        workspace: Uuid,
        now: i64,
    ) -> anyhow::Result<()> {
        for action in self.actions() {
            authorize(tx, actor, action, Some(workspace), now)?;
        }
        Ok(())
    }

    pub fn permitted(
        self,
        tx: &Connection,
        issuer: Actor,
        workspace: Uuid,
        now: i64,
    ) -> anyhow::Result<bool> {
        for action in self.actions() {
            if !permitted(tx, issuer, action, Some(workspace), now)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// An exact receipt is still readable after archiving. Require a live
    /// workspace issuer and the original account and key permissions, while
    /// leaving the active-workspace requirement on new admissions.
    pub fn replay_permitted(
        self,
        tx: &Connection,
        issuer: Actor,
        workspace: Uuid,
        now: i64,
    ) -> anyhow::Result<bool> {
        if !permitted(tx, issuer, Action::ViewInvitations, Some(workspace), now)? {
            return Ok(false);
        }
        let (_, principal, key) = audit_actor(tx, issuer)?;
        let limits = Limits::load(tx, workspace, principal, key)?;
        Ok(self.actions().all(|action| limits.allows(action)))
    }
}

/// Preserve the original key ID so its scope, cap and lifetime are checked
/// alongside the principal's current authority. Older direct issuers have no key.
pub fn invitation_issuer(kind: &str, id: String) -> anyhow::Result<Actor> {
    let id = parse_id(id)?;
    match kind {
        "admin" => Ok(Actor::Admin(id)),
        "admin_key" => Ok(Actor::AdminKey(id)),
        _ => bail!("invalid persisted invitation issuer"),
    }
}
