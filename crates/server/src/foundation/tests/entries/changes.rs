// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

fn page(f: &mut Fixture, after: Option<u64>, limit: usize) -> anyhow::Result<EntryChangePage> {
    let after = after.map(|sequence| ChangeCursor {
        sequence,
        mark: None,
    });
    page_from(f, after, limit)
}

fn page_from(
    f: &mut Fixture,
    after: Option<ChangeCursor>,
    limit: usize,
) -> anyhow::Result<EntryChangePage> {
    AccessStore::new(&mut f.connection)?.entry_changes(
        Actor::Admin(f.owner),
        f.workspace,
        &EntryChangePageRequest { after, limit },
        NOW,
    )
}

fn append(id: Uuid, revision: u64) -> EntryMutation {
    command(EntryChange::Append {
        id,
        expected_revision: revision,
        text: "more".into(),
    })
}

#[test]
fn every_committed_revision_has_the_next_number() {
    let mut f = fixture();
    let owner = Actor::Admin(f.owner);
    let book = book(&mut f);
    let start = page(&mut f, None, 32).unwrap();
    assert_eq!((start.items.len(), start.next.to_string()), (0, "0".into()));

    let first = create(book, "first", "one");
    let id = apply(&mut f, owner, &first).entry_id;
    let other = apply(&mut f, owner, &create(book, "second", "two")).entry_id;
    apply(&mut f, owner, &append(id, 1));
    apply(&mut f, owner, &first); // a retry commits nothing
    apply(
        &mut f,
        owner,
        &command(EntryChange::Archive {
            id: other,
            expected_revision: 1,
        }),
    );

    let all = page(&mut f, Some(0), 32).unwrap();
    let seen = all
        .items
        .iter()
        .map(|c| {
            (
                c.sequence,
                c.entry_id,
                c.revision.revision,
                c.revision.action.as_str(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        seen,
        [
            (1, id, 1, "create"),
            (2, other, 1, "create"),
            (3, id, 2, "append"),
            (4, other, 2, "archive"),
        ]
    );
    assert_eq!(all.next.sequence, 4);
    assert_eq!(
        (all.items[0].name.as_str(), all.items[0].book_id),
        ("first", book)
    );

    // Pages join without a gap or an overlap, also when one is exactly full.
    let part = page(&mut f, Some(0), 3).unwrap();
    assert_eq!((part.items.len(), part.next.sequence), (3, 3));
    let rest = page_from(&mut f, Some(part.next), 1).unwrap();
    assert_eq!((rest.items[0].sequence, rest.next.sequence), (4, 4));
    assert!(
        page_from(&mut f, Some(rest.next.clone()), 1)
            .unwrap()
            .items
            .is_empty()
    );
    assert_eq!(page(&mut f, None, 1).unwrap().next, rest.next);
    error(page(&mut f, Some(5), 1), ContentError::Conflict);
    error(page(&mut f, Some(0), 0), ContentError::InvalidInput);
}

#[test]
fn a_refused_write_uses_no_number() {
    let mut f = fixture();
    let owner = Actor::Admin(f.owner);
    let book = book(&mut f);
    let id = apply(&mut f, owner, &create(book, "entry", "x")).entry_id;
    let workspace = f.workspace;
    for request in [append(id, 7), create(book, "entry", "same name")] {
        assert!(
            AccessStore::new(&mut f.connection)
                .unwrap()
                .mutate_entry(owner, workspace, &request, NOW)
                .is_err()
        );
    }
    apply(&mut f, owner, &append(id, 1));
    assert_eq!(page(&mut f, Some(0), 32).unwrap().next.sequence, 2);
}

#[test]
fn archived_shelves_are_passed_over_and_purged_numbers_are_not_reused() {
    let mut f = fixture();
    let owner = Actor::Admin(f.owner);
    let hidden = book(&mut f);
    let entry = apply(&mut f, owner, &create(hidden, "entry", "x")).entry_id;
    f.connection
        .execute("UPDATE ccp_content_shelves SET archived=1", [])
        .unwrap();
    let nothing = page(&mut f, Some(0), 32).unwrap();
    assert_eq!((nothing.items.len(), nothing.next.sequence), (0, 1));
    f.connection
        .execute("UPDATE ccp_content_shelves SET archived=0", [])
        .unwrap();

    apply(
        &mut f,
        owner,
        &command(EntryChange::Archive {
            id: entry,
            expected_revision: 1,
        }),
    );
    let workspace = f.workspace;
    AccessStore::new(&mut f.connection)
        .unwrap()
        .purge_entry(
            owner,
            workspace,
            &EntryPurge {
                operation_id: Uuid::new_v4(),
                entry_id: entry,
                expected_revision: 2,
                confirm_purge: true,
            },
            NOW,
        )
        .unwrap();
    let left: i64 = f
        .connection
        .query_row("SELECT COUNT(*) FROM ccp_content_changes", [], |r| r.get(0))
        .unwrap();
    assert_eq!(left, 0);
    // The opaque position survives even though the entry metadata is gone.
    let end = page(&mut f, None, 32).unwrap().next;
    assert_eq!(end.sequence, 2);
    assert!(end.mark.is_some());
    apply(&mut f, owner, &create(hidden, "entry", "again"));
    assert_eq!(
        page_from(&mut f, Some(end), 32).unwrap().items[0].sequence,
        3
    );
}

#[test]
fn numbers_cannot_be_changed_or_set_back() {
    let mut f = fixture();
    let owner = Actor::Admin(f.owner);
    let book = book(&mut f);
    apply(&mut f, owner, &create(book, "entry", "x"));
    for sql in [
        "UPDATE ccp_content_changes SET sequence=9",
        "UPDATE ccp_content_change_heads SET sequence=9",
        "UPDATE ccp_content_change_heads SET sequence=sequence",
    ] {
        assert!(f.connection.execute(sql, []).is_err(), "{sql}");
    }
}

#[test]
fn a_position_from_before_an_older_copy_was_restored_is_refused() {
    let mut f = fixture();
    let owner = Actor::Admin(f.owner);
    let book = book(&mut f);
    apply(&mut f, owner, &create(book, "kept", "x"));
    let kept = page(&mut f, None, 1).unwrap().next;
    let path = std::env::temp_dir().join(format!("ccp-changes-{}.sqlite3", Uuid::new_v4()));
    f.connection
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()])
        .unwrap();
    apply(&mut f, owner, &create(book, "lost", "x"));
    let lost = page(&mut f, None, 1).unwrap().next;

    f.connection = Connection::open(&path).unwrap();
    error(
        page_from(&mut f, Some(lost.clone()), 1),
        ContentError::Conflict,
    );
    // Others write until the same number is in use again.
    apply(&mut f, owner, &create(book, "other", "x"));
    apply(&mut f, owner, &create(book, "another", "x"));
    error(page_from(&mut f, Some(lost), 1), ContentError::Conflict);
    assert_eq!(page_from(&mut f, Some(kept), 32).unwrap().items.len(), 2);
    drop(f.connection);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn positions_are_read_back_as_they_were_written() {
    for good in ["0", "42", "42-0123456789abcdef"] {
        assert_eq!(good.parse::<ChangeCursor>().unwrap().to_string(), good);
    }
    let long = "42-0123456789abcdef0";
    for bad in [
        "",
        "-",
        "+1",
        "-1",
        "1-",
        "x",
        "1-0123456789ABCDEF",
        "18446744073709551616",
        long,
    ] {
        assert!(bad.parse::<ChangeCursor>().is_err(), "{bad}");
    }
}

#[test]
fn revisions_from_before_the_upgrade_have_no_number() {
    let mut f = fixture();
    let owner = Actor::Admin(f.owner);
    let book = book(&mut f);
    f.connection
        .execute_batch(
            "DROP TRIGGER ccp_number_content_change;
             DROP TABLE ccp_content_changes;
             DROP TABLE ccp_content_change_heads;",
        )
        .unwrap();
    let id = apply(&mut f, owner, &create(book, "entry", "x")).entry_id;
    let tx = f.connection.transaction().unwrap();
    migrate(&tx).unwrap();
    tx.commit().unwrap();
    assert!(page(&mut f, Some(0), 32).unwrap().items.is_empty());
    apply(&mut f, owner, &append(id, 1));
    let items = page(&mut f, Some(0), 32).unwrap().items;
    assert_eq!(items.len(), 1);
    assert_eq!((items[0].sequence, items[0].revision.revision), (1, 2));
}

#[test]
fn restore_after_purged_head_must_force_a_resync() {
    let mut f = fixture();
    let owner = Actor::Admin(f.owner);
    let book = book(&mut f);
    let path = std::env::temp_dir().join(format!("ccp-restore-{}.sqlite3", Uuid::new_v4()));
    f.connection
        .execute("VACUUM INTO ?1", [path.to_str().unwrap()])
        .unwrap();
    let entry = apply(&mut f, owner, &create(book, "lost", "one")).entry_id;
    apply(
        &mut f,
        owner,
        &command(EntryChange::Archive {
            id: entry,
            expected_revision: 1,
        }),
    );
    let workspace = f.workspace;
    AccessStore::new(&mut f.connection)
        .unwrap()
        .purge_entry(
            owner,
            workspace,
            &EntryPurge {
                operation_id: Uuid::new_v4(),
                entry_id: entry,
                expected_revision: 2,
                confirm_purge: true,
            },
            NOW,
        )
        .unwrap();
    let cursor = page(&mut f, None, 32).unwrap().next;
    assert_eq!(cursor.sequence, 2);
    assert!(cursor.mark.is_some());
    f.connection = Connection::open(&path).unwrap();
    apply(&mut f, owner, &create(book, "new-one", "one"));
    apply(&mut f, owner, &create(book, "new-two", "two"));
    let all = page(&mut f, Some(0), 32).unwrap().items.len();
    let resumed = page_from(&mut f, Some(cursor), 32);
    drop(f.connection);
    std::fs::remove_file(path).unwrap();
    assert_eq!(all, 2);
    if let Ok(page) = &resumed {
        panic!(
            "old cursor accepted after restore, full feed has {all} revisions, resumed feed returned {}",
            page.items.len()
        );
    }
    error(resumed, ContentError::Conflict);
}
