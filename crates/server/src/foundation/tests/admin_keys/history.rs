// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::foundation::manager_history::{Change, Message, Operation, Outcome, Role};

fn append(id: Uuid, revision: u64, count: usize, size: usize) -> Operation {
    Operation::Edit {
        id,
        expected_revision: revision,
        change: Change::Append {
            title: (revision == 0).then(|| "Personal".into()),
            messages: (0..count)
                .map(|_| Message {
                    role: Role::User,
                    content: "z".repeat(size),
                })
                .collect(),
        },
    }
}

#[test]
fn existing_schema_28_rebuilds_completion_guard_once_and_preserves_history_on_reopen() {
    let mut f = fixture();
    let admin = f.admin;
    let actor = Actor::AdminKey(workspace_key(&mut f, admin).id);
    f.connection
        .execute_batch(
            "DROP TRIGGER ccp_no_incomplete_workspace_deletion;
         DROP TABLE ccp_manager_chats;
         CREATE TRIGGER ccp_no_incomplete_workspace_deletion
         BEFORE UPDATE OF completed_at ON ccp_workspace_deletions
         WHEN EXISTS (SELECT 1 FROM ccp_permission_audit WHERE workspace_id = NEW.workspace_id)
         BEGIN SELECT RAISE(ABORT, 'old guard'); END;
         INSERT INTO schema_version(version) VALUES (28);",
        )
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite3");
    f.connection
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()])
        .unwrap();
    crate::init::init_sqlite(&path).unwrap();
    let mut db = Connection::open(&path).unwrap();
    let guard: String = db
        .query_row(
            "SELECT sql FROM sqlite_schema WHERE name='ccp_no_incomplete_workspace_deletion'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(guard.contains("ccp_manager_chats"));
    let id = Uuid::new_v4();
    let workspace = Some(f.workspace);
    let result = AccessStore::new(&mut db)
        .unwrap()
        .manager_history(actor, workspace, append(id, 0, 1, 4), NOW)
        .unwrap();
    assert!(matches!(result, Outcome::Saved(_)));
    let version: i64 = db
        .pragma_query_value(None, "schema_version", |r| r.get(0))
        .unwrap();
    drop(db);
    crate::init::init_sqlite(&path).unwrap();
    let mut db = Connection::open(&path).unwrap();
    assert_eq!(
        db.pragma_query_value(None, "schema_version", |r| r.get::<_, i64>(0))
            .unwrap(),
        version
    );
    let result = AccessStore::new(&mut db)
        .unwrap()
        .manager_history(actor, workspace, Operation::Get(id), NOW)
        .unwrap();
    assert!(
        matches!(result, Outcome::Get(_, messages) if messages.len() == 1 && messages[0].content == "zzzz")
    );
}

#[test]
fn effective_permissions_and_links_isolate_threads_even_when_ids_match() {
    let mut f = fixture();
    let admin = f.admin;
    let key = workspace_key(&mut f, admin).id;
    let direct = Actor::AdminKey(key);
    let workspace = Some(f.workspace);
    let id = Uuid::new_v4();
    let registration = Uuid::new_v4();
    f.connection
        .execute(
            "INSERT INTO ccp_oauth_providers (id,provider,origin,client_id,tenant,enabled)
         VALUES (?1,'discord','https://localhost','test','',1)",
            [registration.to_string()],
        )
        .unwrap();
    let mut store = AccessStore::new(&mut f.connection).unwrap();
    assert!(matches!(
        store
            .manager_history(direct, workspace, append(id, 0, 1, 9), NOW)
            .unwrap(),
        Outcome::Saved(_)
    ));
    for _ in 0..2 {
        assert!(store.oauth_link(key, registration, "person", NOW).unwrap());
        let link = store.oauth_login(registration, "person").unwrap().unwrap();
        let access = oauth::Policy::default().scope(link.id, None, &[], false);
        let linked = Actor::LinkedKey(key, access);
        assert!(matches!(
            store
                .manager_history(linked, workspace, Operation::Get(id), NOW)
                .unwrap(),
            Outcome::Missing
        ));
        assert!(matches!(
            store
                .manager_history(linked, workspace, append(id, 0, 1, 3), NOW)
                .unwrap(),
            Outcome::Saved(_)
        ));
        store.oauth_unlink(key, link.id, NOW).unwrap();
        assert!(
            store
                .manager_history(linked, workspace, Operation::Get(id), NOW)
                .is_err()
        );
    }
    assert!(
        store
            .change_permissions(
                Actor::Admin(f.owner),
                f.workspace,
                PermissionTarget::Admin(admin),
                None,
                Some(Permissions::read_only()),
                NOW,
            )
            .unwrap()
    );
    assert!(matches!(
        store
            .manager_history(direct, workspace, Operation::Get(id), NOW)
            .unwrap(),
        Outcome::Missing
    ));
    assert!(matches!(
        store
            .manager_history(direct, workspace, append(id, 1, 1, 5), NOW)
            .unwrap(),
        Outcome::Missing
    ));
    assert!(
        store
            .change_permissions(
                Actor::Admin(f.owner),
                f.workspace,
                PermissionTarget::Admin(admin),
                Some(Permissions::read_only()),
                None,
                NOW,
            )
            .unwrap()
    );
    assert!(matches!(
        store.manager_history(direct, workspace, Operation::Get(id), NOW).unwrap(),
        Outcome::Get(_, messages) if messages.len() == 1 && messages[0].content == "zzzzzzzzz"
    ));
}

fn chats_at_message_and_byte_limits(run: &mut impl FnMut(Operation) -> Outcome) -> (Uuid, Uuid) {
    let first = Uuid::new_v4();
    assert!(matches!(run(append(first, 0, 200, 1)), Outcome::Saved(_)));
    assert!(matches!(run(append(first, 1, 1, 1)), Outcome::Full));
    let second = Uuid::new_v4();
    assert!(matches!(
        run(append(second, 0, 31, 8192)),
        Outcome::Saved(_)
    ));
    assert!(matches!(run(append(second, 1, 1, 8192)), Outcome::Full));
    (first, second)
}

#[test]
fn thread_limits_and_scope_quota_refuse_writes_without_pruning() {
    let mut f = fixture();
    let admin = f.admin;
    let actor = Actor::AdminKey(workspace_key(&mut f, admin).id);
    let workspace = Some(f.workspace);
    let mut store = AccessStore::new(&mut f.connection).unwrap();
    let mut run = |operation| {
        store
            .manager_history(actor, workspace, operation, NOW)
            .unwrap()
    };
    let (first, second) = chats_at_message_and_byte_limits(&mut run);
    for _ in 2..100 {
        assert!(matches!(
            run(append(Uuid::new_v4(), 0, 1, 1)),
            Outcome::Saved(_)
        ));
    }
    let next = Uuid::new_v4();
    assert!(matches!(run(append(next, 0, 1, 1)), Outcome::Full));
    assert!(matches!(run(Operation::Get(first)), Outcome::Get(_, messages) if messages.len()==200));
    assert!(matches!(run(Operation::Get(second)), Outcome::Get(_, messages) if messages.len()==31));
    assert!(matches!(run(Operation::List(None)), Outcome::List(chats) if chats.len()==100));
    assert!(matches!(
        run(Operation::Edit {
            id: first,
            expected_revision: 1,
            change: Change::Delete,
        }),
        Outcome::Deleted(_)
    ));
    assert!(matches!(run(append(next, 0, 1, 1)), Outcome::Saved(_)));
}

#[test]
fn concurrent_appends_have_one_winner_and_preserve_both_accepted_messages() {
    let mut f = fixture();
    let admin = f.admin;
    let actor = Actor::AdminKey(workspace_key(&mut f, admin).id);
    let workspace = Some(f.workspace);
    let id = Uuid::new_v4();
    let created = AccessStore::new(&mut f.connection)
        .unwrap()
        .manager_history(actor, workspace, append(id, 0, 1, 1), NOW)
        .unwrap();
    assert!(matches!(created, Outcome::Saved(_)));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("concurrent.sqlite3");
    f.connection
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()])
        .unwrap();
    let barrier = std::sync::Barrier::new(2);
    let results = std::thread::scope(|scope| {
        let threads = [2, 3].map(|size| {
            let path = &path;
            let barrier = &barrier;
            scope.spawn(move || {
                let mut db = Connection::open(path).unwrap();
                db.busy_timeout(std::time::Duration::from_secs(5)).unwrap();
                let mut store = AccessStore::new(&mut db).unwrap();
                barrier.wait();
                store
                    .manager_history(actor, workspace, append(id, 1, 1, size), NOW)
                    .unwrap()
            })
        });
        threads.map(|thread| thread.join().unwrap())
    });
    let size = match results {
        [Outcome::Saved(_), Outcome::Conflict] => 2,
        [Outcome::Conflict, Outcome::Saved(_)] => 3,
        _ => panic!("expected one committed append and one revision conflict"),
    };
    let mut db = Connection::open(path).unwrap();
    let result = AccessStore::new(&mut db)
        .unwrap()
        .manager_history(actor, workspace, Operation::Get(id), NOW)
        .unwrap();
    assert!(
        matches!(result, Outcome::Get(_, messages) if messages.len() == 2
        && messages[0].content == "z" && messages[1].content == "z".repeat(size))
    );
}
