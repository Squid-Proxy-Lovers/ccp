// SPDX-License-Identifier: AGPL-3.0-or-later
use super::super::redemption::{authority, csr_request, redeem};
use super::*;
use anyhow::Context;
use rcgen::KeyPair;

const CLOCK: i64 = 1_700_000_000;

fn workspace_key(f: &mut Fixture, principal_id: Uuid) -> anyhow::Result<Uuid> {
    let key = AccessStore::new(&mut f.connection)?.issue_admin_key(
        Actor::Admin(f.owner),
        &AdminKeyRequest {
            principal_id,
            scope: AdminKeyScope::Workspace(f.workspace),
            name: "admission".into(),
            expires_at: None,
        },
        CLOCK,
    )?;
    Ok(key.id)
}

fn cap(f: &Fixture, key: Uuid, actions: &[&str]) -> anyhow::Result<()> {
    f.connection.execute(
        "INSERT INTO ccp_workspace_key_permissions(key_id, permissions) VALUES (?1, ?2)
         ON CONFLICT(key_id) DO UPDATE SET permissions = excluded.permissions",
        params![key.to_string(), serde_json::to_string(actions)?],
    )?;
    Ok(())
}

fn grant(f: &Fixture, actions: &[&str]) -> anyhow::Result<()> {
    f.connection.execute(
        "INSERT INTO ccp_workspace_admin_permissions(workspace_id, admin_id, permissions)
         VALUES (?1, ?2, ?3) ON CONFLICT(workspace_id, admin_id)
         DO UPDATE SET permissions = excluded.permissions",
        params![
            f.workspace.to_string(),
            f.admin.to_string(),
            serde_json::to_string(actions)?
        ],
    )?;
    Ok(())
}

#[test]
fn opening_and_revoking_an_open_group_need_both_actions_even_for_owner_keys() -> anyhow::Result<()>
{
    let mut f = fixture();
    let owner = f.owner;
    let key = workspace_key(&mut f, owner)?;
    let actor = Actor::AdminKey(key);
    let workspace = f.workspace;
    let link = LinkInvitationRequest {
        workspace_id: workspace,
        role: DataRole::ReadWrite,
        admission: LinkAdmission::InitialGroup {
            max_clients: Some(3),
        },
        lifetime: LinkLifetime::Short,
    };
    for actions in [&["open_enrollment"], &["invite_write"]] {
        cap(&f, key, actions)?;
        let mut store = AccessStore::new(&mut f.connection)?;
        let window = store.initial_enrollment_status(actor, workspace, CLOCK)?;
        assert!(!window.can_open);
        assert!(store.issue_link_invitation(actor, link, CLOCK).is_err());
    }
    cap(&f, key, &["invite_read", "open_enrollment"])?;
    let mut store = AccessStore::new(&mut f.connection)?;
    let window = store.initial_enrollment_status(actor, workspace, CLOCK)?;
    assert!(window.can_open);
    assert!(store.issue_link_invitation(actor, link, CLOCK).is_err());
    let invite = store.issue_link_invitation(
        actor,
        LinkInvitationRequest {
            role: DataRole::Read,
            ..link
        },
        CLOCK,
    )?;
    for actions in [
        &[][..],
        &["revoke_grant"],
        &["revoke_invitation"],
        &["close_enrollment"],
    ] {
        cap(&f, key, actions)?;
        let mut store = AccessStore::new(&mut f.connection)?;
        assert!(
            store
                .revoke_invitation(actor, workspace, invite.id, CLOCK)
                .is_err()
        );
        let status = store.invitation_status(actor, workspace, invite.id, CLOCK)?;
        assert!(!status.revoked && !status.initial_closed && !status.issuer_authorized);
        let page = store.workspace_invitations_page(actor, workspace, None, 10, CLOCK)?;
        assert_eq!(page.invitations[0].status, status);
        if !actions.contains(&"close_enrollment") {
            assert!(
                store
                    .close_initial_enrollment(actor, workspace, CLOCK)
                    .is_err()
            );
        }
    }
    cap(&f, key, &["close_enrollment", "revoke_invitation"])?;
    let mut store = AccessStore::new(&mut f.connection)?;
    store.revoke_invitation(actor, workspace, invite.id, CLOCK)?;
    let status = store.invitation_status(actor, workspace, invite.id, CLOCK)?;
    assert!(status.revoked && status.initial_closed);
    Ok(())
}

#[test]
fn closing_a_group_and_revoking_a_closed_invitation_are_independent() -> anyhow::Result<()> {
    let mut f = fixture();
    let workspace = f.workspace;
    let admin = Actor::Admin(f.admin);
    let invite = AccessStore::new(&mut f.connection)?.issue_initial_invitation(
        Actor::Admin(f.owner),
        initial(workspace),
        NOW,
    )?;
    grant(&f, &["close_enrollment"])?;
    let mut store = AccessStore::new(&mut f.connection)?;
    store.close_initial_enrollment(admin, workspace, NOW)?;
    let status = store.invitation_status(admin, workspace, invite.id, NOW)?;
    assert!(status.initial_closed && !status.revoked);
    assert!(
        store
            .revoke_invitation(admin, workspace, invite.id, NOW)
            .is_err()
    );
    grant(&f, &["revoke_invitation"])?;
    let mut store = AccessStore::new(&mut f.connection)?;
    store.revoke_invitation(admin, workspace, invite.id, NOW)?;
    let status = store.invitation_status(admin, workspace, invite.id, NOW)?;
    assert!(status.initial_closed && status.revoked);
    assert_eq!(rows(&f.connection, "ccp_enrollment_events"), 2);
    Ok(())
}

#[test]
fn a_group_with_a_target_remains_visible_but_cannot_replay_a_receipt() -> anyhow::Result<()> {
    let mut f = fixture();
    let workspace = f.workspace;
    let reader = Actor::Admin(f.admin);
    grant(&f, &[])?;
    let invite = AccessStore::new(&mut f.connection)?.issue_initial_invitation(
        Actor::Admin(f.owner),
        InitialInvitationRequest {
            expires_at: Some(CLOCK + 600),
            ..initial(workspace)
        },
        CLOCK,
    )?;
    let (ca, _) = authority();
    let request = csr_request(&KeyPair::generate()?);
    let receipt = redeem(&mut f, &invite, &request, &ca, CLOCK)?;
    f.connection.execute(
        "INSERT INTO ccp_readmission_targets(invitation_id, client_id, workspace_id)
         VALUES (?1, ?2, ?3)",
        params![
            invite.id.to_string(),
            receipt.client_id.to_string(),
            workspace.to_string()
        ],
    )?;
    assert!(redeem(&mut f, &invite, &request, &ca, CLOCK).is_err());
    let mut store = AccessStore::new(&mut f.connection)?;
    let status = store.invitation_status(reader, workspace, invite.id, CLOCK)?;
    assert_eq!(status.uses, 1);
    assert_eq!(status.target_client_id, Some(receipt.client_id));
    let page = store.workspace_invitations_page(reader, workspace, None, 10, CLOCK)?;
    assert_eq!(page.invitations[0].kind, InvitationKind::InitialGroup);
    assert_eq!(page.invitations[0].status, status);
    let window = store.initial_enrollment_status(reader, workspace, CLOCK)?;
    assert_eq!(window.invitation, Some(status));
    assert!(!window.can_open);
    Ok(())
}

#[test]
fn current_account_and_key_limit_both_admission_and_exact_receipts() -> anyhow::Result<()> {
    let mut f = fixture();
    let admin = f.admin;
    let key = workspace_key(&mut f, admin)?;
    let workspace = f.workspace;
    let owner = Actor::Admin(f.owner);
    let actor = Actor::AdminKey(key);
    let actions = ["invite_write", "open_enrollment"];
    grant(&f, &actions)?;
    cap(&f, key, &actions)?;
    let invite = AccessStore::new(&mut f.connection)?.issue_initial_invitation(
        actor,
        InitialInvitationRequest {
            expires_at: Some(CLOCK + 600),
            ..initial(workspace)
        },
        CLOCK,
    )?;
    let (ca, _) = authority();
    let request = csr_request(&KeyPair::generate()?);
    let first = redeem(&mut f, &invite, &request, &ca, CLOCK)?;
    let second = csr_request(&KeyPair::generate()?);
    for remaining in [["open_enrollment"], ["invite_write"]] {
        cap(&f, key, &remaining)?;
        let status = AccessStore::new(&mut f.connection)?
            .initial_enrollment_status(owner, workspace, CLOCK)?
            .invitation
            .context("missing initial invitation")?;
        assert!(!status.issuer_authorized);
        assert_eq!(status.uses, 1);
        assert!(redeem(&mut f, &invite, &second, &ca, CLOCK).is_err());
        assert!(redeem(&mut f, &invite, &request, &ca, CLOCK).is_err());
    }
    cap(&f, key, &actions)?;
    grant(&f, &["invite_write"])?;
    assert!(redeem(&mut f, &invite, &request, &ca, CLOCK).is_err());
    assert!(redeem(&mut f, &invite, &second, &ca, CLOCK).is_err());
    grant(&f, &actions)?;
    AccessStore::new(&mut f.connection)?.set_archived(owner, workspace, true, CLOCK)?;
    assert_eq!(redeem(&mut f, &invite, &request, &ca, CLOCK)?, first);
    assert!(redeem(&mut f, &invite, &second, &ca, CLOCK).is_err());
    cap(&f, key, &["recover_client"])?;
    assert!(redeem(&mut f, &invite, &request, &ca, CLOCK).is_err());
    assert_eq!(rows(&f.connection, "ccp_grants"), 1);
    Ok(())
}

#[test]
fn readmission_adds_a_live_requirement_to_the_exact_role() -> anyhow::Result<()> {
    let mut f = fixture();
    let old = enroll(&mut f, DataRole::ReadWrite);
    let actor = Actor::Admin(f.admin);
    let workspace = f.workspace;
    let request = ReadmissionInvitationRequest {
        workspace_id: workspace,
        client_id: old.client_id,
        role: DataRole::Read,
        expires_at: CLOCK + 600,
    };
    let regular = IndividualInvitationRequest {
        workspace_id: workspace,
        role: DataRole::Read,
        expires_at: request.expires_at,
    };
    grant(&f, &["invite_read"])?;
    let mut store = AccessStore::new(&mut f.connection)?;
    store.revoke_grant(Actor::Admin(f.owner), old.grant_id, CLOCK)?;
    store.issue_individual_invitation(actor, regular, CLOCK)?;
    assert!(
        store
            .issue_readmission_invitation(actor, request, CLOCK)
            .is_err()
    );
    grant(&f, &["invite_write", "readmit_client"])?;
    let mut store = AccessStore::new(&mut f.connection)?;
    assert!(
        store
            .issue_individual_invitation(actor, regular, CLOCK)
            .is_err()
    );
    assert!(
        store
            .issue_readmission_invitation(actor, request, CLOCK)
            .is_err()
    );
    grant(&f, &["invite_read", "readmit_client"])?;
    let invite =
        AccessStore::new(&mut f.connection)?.issue_readmission_invitation(actor, request, CLOCK)?;
    grant(&f, &["invite_read"])?;
    let status = AccessStore::new(&mut f.connection)?
        .invitation_status(actor, workspace, invite.id, CLOCK)?;
    assert_eq!(status.target_client_id, Some(old.client_id));
    assert!(!status.issuer_authorized);
    let (ca, _) = authority();
    let csr = csr_request(&KeyPair::generate()?);
    assert!(redeem(&mut f, &invite, &csr, &ca, CLOCK).is_err());
    grant(&f, &["invite_read", "readmit_client"])?;
    let receipt = redeem(&mut f, &invite, &csr, &ca, CLOCK)?;
    assert_eq!(receipt.client_id, old.client_id);
    grant(&f, &["readmit_client"])?;
    assert!(redeem(&mut f, &invite, &csr, &ca, CLOCK).is_err());
    Ok(())
}

#[test]
fn recovery_metadata_issuance_replay_and_revocation_are_independent() -> anyhow::Result<()> {
    let mut f = fixture();
    let old = enroll(&mut f, DataRole::Read);
    let owner = f.owner;
    let key = workspace_key(&mut f, owner)?;
    let actor = Actor::AdminKey(key);
    let scope = RecoveryScope::Workspace(f.workspace);
    let request = RecoveryInvitationRequest {
        client_id: old.client_id,
        scope,
        expires_at: CLOCK + 600,
    };
    cap(&f, key, &["recover_client"])?;
    let mut store = AccessStore::new(&mut f.connection)?;
    let token = store.issue_recovery_invitation(actor, request, CLOCK)?;
    assert!(
        store
            .revoke_recovery_invitation(actor, token.id, CLOCK)
            .is_err()
    );
    let (ca, _) = authority();
    let csr = csr_request(&KeyPair::generate()?);
    let redeem = RecoveryRedemptionRequest {
        request_id: csr.request_id,
        csr_pem: csr.csr_pem,
    };
    cap(&f, key, &[])?;
    let mut store = AccessStore::new(&mut f.connection)?;
    let status = store.recovery_invitation_status(actor, token.id, CLOCK)?;
    assert!(!status.issuer_authorized && !status.redeemed);
    let page = store.recovery_invitations_page(
        actor,
        RecoveryPageRequest {
            client_id: old.client_id,
            scope,
            after: None,
            limit: 10,
        },
        CLOCK,
    )?;
    assert_eq!(page.invitations[0].status, status);
    assert!(
        store
            .issue_recovery_invitation(actor, request, CLOCK)
            .is_err()
    );
    assert!(
        store
            .redeem_recovery_invitation(token.secret(), &redeem, &ca, CLOCK)
            .is_err()
    );
    cap(&f, key, &["recover_client"])?;
    let mut store = AccessStore::new(&mut f.connection)?;
    let receipt = store.redeem_recovery_invitation(token.secret(), &redeem, &ca, CLOCK)?;
    assert_eq!(receipt.grant_ids, [old.grant_id]);
    cap(&f, key, &["revoke_recovery"])?;
    let mut store = AccessStore::new(&mut f.connection)?;
    assert!(
        store
            .issue_recovery_invitation(actor, request, CLOCK)
            .is_err()
    );
    assert!(
        store
            .redeem_recovery_invitation(token.secret(), &redeem, &ca, CLOCK)
            .is_err()
    );
    store.revoke_recovery_invitation(actor, token.id, CLOCK)?;
    assert!(
        store
            .recovery_invitation_status(actor, token.id, CLOCK)?
            .revoked
    );
    Ok(())
}
