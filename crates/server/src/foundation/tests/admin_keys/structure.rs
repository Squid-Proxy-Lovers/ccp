// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::foundation::structure_policy::Change;

fn change(expected_revision: u64, shelves: bool, books: bool) -> Change {
    Change {
        operation_id: Uuid::new_v4(),
        expected_revision,
        clients_create_shelves: shelves,
        clients_create_books: books,
    }
}

#[test]
fn structure_rules_are_independent_and_leave_entries_and_admin_limits_intact() {
    let mut f = fixture();
    let owner = Actor::Admin(f.owner);
    let ws = f.workspace;
    let client = Actor::Credential(enroll(&mut f, DataRole::ReadWrite).credential_id);
    let reader = Actor::Credential(enroll(&mut f, DataRole::Read).credential_id);
    let limited = AccessStore::new(&mut f.connection)
        .unwrap()
        .issue_with_permissions(
            owner,
            &request(f.admin, AdminKeyScope::Workspace(ws)),
            Permissions::decode(Some(r#"["create_book"]"#.into())).unwrap(),
            NOW,
        )
        .unwrap();
    for (revision, shelves, books) in [
        (0, true, true),
        (1, false, true),
        (2, true, false),
        (3, false, false),
        (4, true, true),
    ] {
        if revision > 0 {
            AccessStore::new(&mut f.connection)
                .unwrap()
                .change_structure_policy(owner, ws, &change(revision - 1, shelves, books), NOW)
                .unwrap();
        }
        let allowed =
            |actor, action| authorize(&f.connection, actor, action, Some(ws), NOW).is_ok();
        assert_eq!(allowed(client, Action::CreateShelf), shelves);
        assert_eq!(allowed(client, Action::CreateBook), books);
        for action in [Action::CreateShelf, Action::CreateBook] {
            assert!(!allowed(reader, action));
            assert!(allowed(owner, action));
            assert!(allowed(Actor::Admin(f.admin), action));
        }
        assert!(!allowed(Actor::AdminKey(limited.id), Action::CreateShelf));
        assert!(allowed(Actor::AdminKey(limited.id), Action::CreateBook));
        for action in [
            Action::CreateEntry,
            Action::ReviseEntry,
            Action::AppendEntry,
            Action::ArchiveEntry,
            Action::RestoreEntry,
        ] {
            assert!(allowed(client, action));
            assert!(!allowed(reader, action));
        }
    }
}

#[test]
fn structure_rules_require_unrestricted_owner_and_successful_audit() {
    let mut f = fixture();
    let ws = f.workspace;
    let owner = Actor::Admin(f.owner);
    let client = Actor::Credential(enroll(&mut f, DataRole::ReadWrite).credential_id);
    let mut store = AccessStore::new(&mut f.connection).unwrap();
    let limited = store
        .issue_with_permissions(
            owner,
            &request(f.owner, AdminKeyScope::Workspace(ws)),
            Permissions::decode(Some(r#"["create_shelf","create_book"]"#.into())).unwrap(),
            NOW,
        )
        .unwrap();
    let update = change(0, false, false);
    for actor in [
        Actor::AdminKey(limited.id),
        Actor::Admin(f.admin),
        Actor::Admin(f.other_owner),
        Actor::Admin(f.global),
        client,
    ] {
        assert!(store.structure_policy(actor, ws, NOW).is_err());
        assert!(
            store
                .change_structure_policy(actor, ws, &update, NOW)
                .is_err()
        );
    }
    f.connection
        .execute_batch(
            "CREATE TRIGGER fail_policy_audit BEFORE INSERT ON ccp_access_audit
             WHEN NEW.action='configure_structure_policy'
             BEGIN SELECT RAISE(ABORT,'audit failure'); END;",
        )
        .unwrap();
    assert!(
        AccessStore::new(&mut f.connection)
            .unwrap()
            .change_structure_policy(owner, ws, &update, NOW)
            .is_err()
    );
    assert_eq!(rows(&f.connection, "ccp_structure_policy_versions"), 0);
    authorize(&f.connection, client, Action::CreateShelf, Some(ws), NOW).unwrap();
}

#[test]
fn existing_client_writes_obey_current_workspace_rules() {
    let mut f = fixture();
    let owner = Actor::Admin(f.owner);
    let ws = f.workspace;
    let client = Actor::Credential(enroll(&mut f, DataRole::ReadWrite).credential_id);
    let mut store = AccessStore::new(&mut f.connection).unwrap();
    let draft = NodeDraft {
        name: "first".into(),
        description: String::new(),
    };
    store
        .change_structure_policy(owner, ws, &change(0, false, true), NOW)
        .unwrap();
    assert_eq!(
        store
            .create_shelf(client, ws, &draft, NOW)
            .unwrap_err()
            .downcast_ref::<ContentError>(),
        Some(&ContentError::Forbidden)
    );
    let shelf = store.create_shelf(owner, ws, &draft, NOW).unwrap();
    store
        .create_book(client, ws, shelf.id, &draft, NOW)
        .unwrap();
    store
        .change_structure_policy(owner, ws, &change(1, true, false), NOW)
        .unwrap();
    let second = NodeDraft {
        name: "second".into(),
        ..draft
    };
    store.create_shelf(client, ws, &second, NOW).unwrap();
    assert_eq!(
        store
            .create_book(client, ws, shelf.id, &second, NOW)
            .unwrap_err()
            .downcast_ref::<ContentError>(),
        Some(&ContentError::Forbidden)
    );
    let other = store
        .structure_policy(Actor::Admin(f.other_owner), f.other_workspace, NOW)
        .unwrap();
    assert_eq!(other.revision, 0);
    assert!(other.clients_create_shelves && other.clients_create_books);
}
