// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::foundation::permissions::ACTIONS;

fn set(names: &[&str]) -> Permissions {
    serde_json::from_value(serde_json::json!(names)).unwrap()
}

#[test]
fn single_action_grants_are_independent_and_do_not_grant_coarse_authority() {
    let mut f = fixture();
    let admin = f.admin;
    let key = workspace_key(&mut f, admin);
    let owner = Actor::Admin(f.owner);
    let scoped = Actor::AdminKey(key.id);
    let mut expected = None;
    for &(selected, name) in ACTIONS {
        let next = Some(set(&[name]));
        assert!(
            AccessStore::new(&mut f.connection)
                .unwrap()
                .change_permissions(
                    owner,
                    f.workspace,
                    PermissionTarget::Admin(admin),
                    expected,
                    next.clone(),
                    NOW
                )
                .unwrap()
        );
        expected = next;
        for actor in [Actor::Admin(admin), scoped] {
            for &(action, _) in ACTIONS {
                assert_eq!(
                    authorize(&f.connection, actor, action, Some(f.workspace), NOW).is_ok(),
                    action == selected,
                    "{name} checking {action:?}"
                );
            }
            for action in [
                Action::WriteContext,
                Action::ManageArchives,
                Action::AdmitClient,
                Action::AppointAdmin,
                Action::RevokeAdmin,
                Action::TransferOwner,
                Action::ArchiveWorkspace,
                Action::ManageWorkspaceKeys,
            ] {
                assert!(authorize(&f.connection, actor, action, Some(f.workspace), NOW).is_err());
            }
            authorize(
                &f.connection,
                actor,
                Action::ReadContext,
                Some(f.workspace),
                NOW,
            )
            .unwrap();
        }
    }
}

#[test]
fn edits_are_canonical_audited_and_rolled_back_on_audit_failure() {
    let mut f = fixture();
    let owner = f.owner;
    let key = workspace_key(&mut f, owner).id;
    let actor = Actor::AdminKey(key);
    let target = PermissionTarget::Admin(f.admin);
    let mut store = AccessStore::new(&mut f.connection).unwrap();
    assert!(
        store
            .change_permissions(
                actor,
                f.workspace,
                target,
                None,
                Some(set(&["revise_entry", "append_entry"])),
                NOW
            )
            .unwrap()
    );
    assert!(
        store
            .change_permissions(
                actor,
                f.workspace,
                target,
                Some(set(&["append_entry", "revise_entry"])),
                Some(set(&[])),
                NOW + 1
            )
            .unwrap()
    );
    assert!(
        !store
            .change_permissions(actor, f.workspace, target, None, Some(set(&[])), NOW + 2)
            .unwrap()
    );
    assert_eq!(rows(&f.connection, "ccp_permission_audit"), 2);
    let changes: (String, String) = f
        .connection
        .query_row(
            "SELECT previous_permissions,permissions FROM ccp_permission_audit
         WHERE workspace_id=?1 AND actor_id=?2 AND actor_key_id=?3 AND target_kind='admin'
         AND target_id=?4 AND recorded_at=?5",
            params![
                f.workspace.to_string(),
                owner.to_string(),
                key.to_string(),
                f.admin.to_string(),
                NOW + 1
            ],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        changes,
        (r#"["append_entry","revise_entry"]"#.into(), "[]".into())
    );
    f.connection
        .execute_batch(
            "CREATE TRIGGER fail_grant BEFORE INSERT ON ccp_permission_audit
        BEGIN SELECT RAISE(ABORT,'audit unavailable'); END;",
        )
        .unwrap();
    let before = rows(&f.connection, "ccp_access_audit");
    let mut store = AccessStore::new(&mut f.connection).unwrap();
    assert!(
        store
            .change_permissions(actor, f.workspace, target, Some(set(&[])), None, NOW + 3)
            .is_err()
    );
    assert!(
        store
            .issue_with_permissions(
                actor,
                &request(f.admin, AdminKeyScope::Workspace(f.workspace)),
                Some(set(&[])),
                NOW + 3
            )
            .is_err()
    );
    assert_eq!(rows(&f.connection, "ccp_access_audit"), before);
    assert_eq!(rows(&f.connection, "ccp_admin_keys"), 1);
    assert!(
        authorize(
            &f.connection,
            Actor::Admin(f.admin),
            Action::CreateEntry,
            Some(f.workspace),
            NOW + 3
        )
        .is_err()
    );
}

#[test]
fn transfer_requires_an_uncapped_recipient_key_and_keeps_existing_caps() {
    let mut f = fixture();
    let actor = Actor::Admin(f.owner);
    let mut store = AccessStore::new(&mut f.connection).unwrap();
    let request = request(f.admin, AdminKeyScope::Workspace(f.workspace));
    let key = store
        .issue_with_permissions(actor, &request, Some(set(&["append_entry"])), NOW)
        .unwrap();
    assert!(
        store
            .transfer_workspace_owner(actor, f.workspace, f.admin, NOW)
            .is_err()
    );
    let full = store.issue_admin_key(actor, &request, NOW).unwrap();
    store
        .transfer_workspace_owner(actor, f.workspace, f.admin, NOW)
        .unwrap();
    let scope = Some(f.workspace);
    authorize(
        &f.connection,
        Actor::AdminKey(full.id),
        Action::ManageWorkspaceKeys,
        scope,
        NOW,
    )
    .unwrap();
    authorize(
        &f.connection,
        Actor::AdminKey(key.id),
        Action::AppendEntry,
        scope,
        NOW,
    )
    .unwrap();
    assert!(
        authorize(
            &f.connection,
            Actor::AdminKey(key.id),
            Action::ManageWorkspaceKeys,
            scope,
            NOW
        )
        .is_err()
    );
}

#[test]
fn an_ignored_cap_write_cannot_issue_an_unrestricted_key() {
    let mut f = fixture();
    f.connection
        .execute_batch(
            "CREATE TRIGGER ignore_cap BEFORE INSERT ON ccp_workspace_key_permissions
             BEGIN SELECT RAISE(IGNORE); END;",
        )
        .unwrap();
    let before = rows(&f.connection, "ccp_admin_keys");
    let actor = Actor::Admin(f.owner);
    let request = request(f.admin, AdminKeyScope::Workspace(f.workspace));
    let mut store = AccessStore::new(&mut f.connection).unwrap();
    assert!(
        store
            .issue_with_permissions(actor, &request, Some(set(&[])), NOW)
            .is_err()
    );
    assert_eq!(rows(&f.connection, "ccp_admin_keys"), before);
    assert_eq!(rows(&f.connection, "ccp_permission_audit"), 0);
}
