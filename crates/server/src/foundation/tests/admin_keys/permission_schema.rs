// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

#[test]
fn schema27_upgrade_preserves_memberships_keys_and_client_rights() {
    let mut f = fixture();
    let owner = f.owner;
    let admin = f.admin;
    let owner_key = workspace_key(&mut f, owner);
    let admin_key = workspace_key(&mut f, admin);
    let client = enroll(&mut f, DataRole::ReadWrite);
    let audit = rows(&f.connection, "ccp_access_audit");
    // Keep an installed completion guard that predates permission payloads.
    f.connection
        .execute_batch(
            "DROP TRIGGER ccp_no_incomplete_workspace_deletion;
             CREATE TRIGGER ccp_no_incomplete_workspace_deletion
             BEFORE UPDATE OF completed_at ON ccp_workspace_deletions
             WHEN EXISTS (SELECT 1 FROM ccp_access_audit WHERE workspace_id=NEW.workspace_id)
             BEGIN SELECT RAISE(ABORT, 'old completion guard'); END;
             DROP TRIGGER ccp_remove_admin_permissions;
             DROP TRIGGER ccp_remove_key_permissions;
             DROP TRIGGER ccp_retire_key_permissions;
             DROP TABLE ccp_workspace_admin_permissions;
             DROP TABLE ccp_workspace_key_permissions;
             DROP TABLE ccp_permission_audit;
             DROP TABLE ccp_structure_policy_versions;
             DROP TABLE ccp_manager_chats;
             DELETE FROM schema_version;
             INSERT INTO schema_version(version) VALUES (27);",
        )
        .unwrap();
    let path = std::env::temp_dir().join(format!("ccp-permissions-{}.db", Uuid::new_v4()));
    f.connection
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()])
        .unwrap();
    drop(f.connection);
    crate::init::init_sqlite(&path).unwrap();
    let mut db = Connection::open(&path).unwrap();
    let version: u32 = db
        .query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(version, crate::init::SCHEMA_VERSION);
    for table in [
        "ccp_workspace_admin_permissions",
        "ccp_workspace_key_permissions",
        "ccp_permission_audit",
        "ccp_structure_policy_versions",
        "ccp_manager_chats",
    ] {
        assert_eq!(rows(&db, table), 0, "{table}");
    }
    assert_eq!(rows(&db, "ccp_access_audit"), audit);
    assert_eq!(rows(&db, "pragma_foreign_key_check"), 0);
    let guard: String = db
        .query_row(
            "SELECT sql FROM sqlite_schema WHERE name='ccp_no_incomplete_workspace_deletion'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(guard.contains("ccp_permission_audit"));
    assert!(guard.contains("ccp_manager_chats"));
    assert!(guard.contains("ccp_structure_policy_versions"));
    assert!(guard.contains("ccp_workspace_admin_permissions"));
    for key in [&owner_key, &admin_key] {
        let actor = AccessStore::new(&mut db)
            .unwrap()
            .authenticate_admin_key(key.secret(), NOW)
            .unwrap();
        assert_eq!(actor, Actor::AdminKey(key.id));
    }
    let scope = Some(f.workspace);
    for (actor, action) in [
        (Actor::AdminKey(owner_key.id), Action::ManageWorkspaceKeys),
        (Actor::Admin(admin), Action::ManageRetention),
        (Actor::Credential(client.credential_id), Action::CreateShelf),
        (Actor::Credential(client.credential_id), Action::CreateBook),
        (Actor::AdminKey(admin_key.id), Action::AdmitClient),
        (
            Actor::Credential(client.credential_id),
            Action::WriteContext,
        ),
    ] {
        authorize(&db, actor, action, scope, NOW).unwrap();
    }
    drop(db);
    fs::remove_file(path).unwrap();
}

#[test]
fn explicit_arrays_survive_repeat_migration_and_follow_their_parent_rows() {
    let mut f = fixture();
    let admin = f.admin;
    let key = workspace_key(&mut f, admin);
    let db = &mut f.connection;
    let workspace = f.workspace.to_string();
    let principal = admin.to_string();
    let id = key.id.to_string();
    let grant = "INSERT INTO ccp_workspace_admin_permissions VALUES (?1, ?2, ?3)";
    let cap = "INSERT INTO ccp_workspace_key_permissions VALUES (?1, ?2)";
    for invalid in ["null", "{}", "bad json"] {
        assert!(
            db.execute(grant, params![workspace, principal, invalid])
                .is_err()
        );
        assert!(db.execute(cap, params![id, invalid]).is_err());
    }
    assert!(
        db.execute(grant, params![workspace, "missing", "[]"])
            .is_err()
    );
    assert!(db.execute(cap, ["missing", "[]"]).is_err());
    let actions = r#"["create_entry"]"#;
    db.execute(grant, params![workspace, principal, actions])
        .unwrap();
    db.execute(cap, params![id, "[]"]).unwrap();
    db.execute(
        "INSERT INTO ccp_permission_audit
         (workspace_id, actor_id, target_kind, target_id, previous_permissions, permissions, recorded_at)
         VALUES (?1, ?2, 'admin', ?3, ?4, NULL, ?5)",
        params![workspace, f.owner.to_string(), principal, actions, NOW],
    )
    .unwrap();
    let tx = db.transaction().unwrap();
    migrate(&tx).unwrap();
    tx.commit().unwrap();
    for (table, expected) in [
        ("ccp_workspace_admin_permissions", actions),
        ("ccp_workspace_key_permissions", "[]"),
    ] {
        let stored: String = db
            .query_row(&format!("SELECT permissions FROM {table}"), [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(stored, expected);
    }

    let other = f.other_workspace.to_string();
    let appoint = "INSERT INTO ccp_workspace_admins VALUES (?1, ?2)";
    let remove = "DELETE FROM ccp_workspace_admins WHERE workspace_id=?1 AND admin_id=?2";
    db.execute(appoint, params![other, principal]).unwrap();
    db.execute(grant, params![other, principal, "[]"]).unwrap();
    db.pragma_update(None, "foreign_keys", false).unwrap();
    db.execute(remove, params![other, principal]).unwrap();
    db.execute(appoint, params![other, principal]).unwrap();
    let remaining: String = db
        .query_row(
            "SELECT workspace_id FROM ccp_workspace_admin_permissions",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(remaining, workspace);
    assert_eq!(rows(db, "ccp_workspace_admin_permissions"), 1);

    // Transfer removes the promoted principal's membership but keeps the key cap.
    db.execute(
        "UPDATE ccp_workspaces SET owner_admin_id=?2 WHERE id=?1",
        params![workspace, principal],
    )
    .unwrap();
    db.execute(remove, params![workspace, principal]).unwrap();
    assert_eq!(rows(db, "ccp_workspace_admin_permissions"), 0);
    assert_eq!(rows(db, "ccp_workspace_key_permissions"), 1);
    db.execute("DELETE FROM ccp_admin_keys WHERE id=?1", [id])
        .unwrap();
    assert_eq!(rows(db, "ccp_workspace_key_permissions"), 0);
    assert_eq!(rows(db, "ccp_permission_audit"), 1);
}
