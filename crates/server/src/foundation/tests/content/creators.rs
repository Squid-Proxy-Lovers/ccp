// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use protocol::workspace::content::CreatorKind;

#[test]
fn creator_follows_registered_identity_after_credential_and_membership_revocation()
-> anyhow::Result<()> {
    let mut f = fixture();
    let writer = enroll(&mut f, DataRole::ReadWrite);
    let owner = Actor::Admin(f.owner);
    let client = Actor::Credential(writer.credential_id);
    let workspace = f.workspace;
    let mut store = AccessStore::new(&mut f.connection)?;
    let shelf =
        store.create_shelf_attributed(client, workspace, &draft("work"), Some("research"), NOW)?;
    let book = store.create_book(
        Actor::Admin(f.admin),
        workspace,
        shelf.node.id,
        &draft("items"),
        NOW,
    )?;
    store.revoke_workspace_admin(owner, workspace, f.admin, NOW)?;
    store.revoke_grant(owner, writer.grant_id, NOW)?;
    f.connection.execute(
        "UPDATE ccp_credentials SET revoked_at=?1 WHERE id=?2",
        params![NOW, writer.credential_id.to_string()],
    )?;
    let mut store = AccessStore::new(&mut f.connection)?;
    let creator = store
        .get_shelf_attributed(owner, workspace, shelf.node.id, NOW)?
        .created_by
        .unwrap();
    assert_eq!(creator.kind, CreatorKind::Client);
    assert_eq!(creator.id, writer.client_id.to_string());
    assert_eq!(creator.agent.as_deref(), Some("research"));
    assert_eq!(Some(creator), shelf.created_by);
    let author = store
        .get_book_attributed(owner, workspace, book.id, NOW)?
        .created_by
        .unwrap();
    assert_eq!(author.kind, CreatorKind::Admin);
    assert_eq!(author.id, f.admin.to_string());
    assert_eq!(author.agent, None);
    assert!(
        store
            .get_shelf_attributed(client, workspace, shelf.node.id, NOW)
            .is_err()
    );
    Ok(())
}

#[test]
fn page_skips_ambiguous_or_missing_history_and_ignores_foreign_actors() -> anyhow::Result<()> {
    let mut f = fixture();
    let workspace = f.workspace;
    let actor = Actor::Admin(f.owner);
    let mut store = AccessStore::new(&mut f.connection)?;
    let missing = store.create_shelf(actor, workspace, &draft("import"), NOW)?;
    let duplicate = store.create_shelf(actor, workspace, &draft("ambiguous"), NOW)?;
    let known = store.create_shelf(actor, workspace, &draft("original"), NOW)?;
    let db = &mut f.connection;
    db.execute(
        "DELETE FROM ccp_access_audit WHERE target_id=?1",
        [missing.id.to_string()],
    )?;
    for (scope, id) in [(workspace, duplicate.id), (f.other_workspace, known.id)] {
        db.execute("INSERT INTO ccp_access_audit(actor_kind,actor_id,action,workspace_id,target_id,recorded_at)
            VALUES('admin',?1,'create_shelf',?2,?3,?4)",
            params![f.other_owner.to_string(),scope.to_string(),id.to_string(),NOW])?;
    }
    let mut store = AccessStore::new(db)?;
    let page = store.shelves_attributed(actor, workspace, None, 3, NOW)?;
    assert_eq!(page.items.len(), 3);
    for item in page.items {
        if item.node.id == known.id {
            assert_eq!(item.created_by.unwrap().id, f.owner.to_string());
        } else {
            assert!(item.created_by.is_none());
        }
    }
    Ok(())
}

#[test]
fn upgrading_unlabeled_audit_history_is_repeatable() -> anyhow::Result<()> {
    let mut f = fixture();
    let actor = Actor::Admin(f.owner);
    let shelf = AccessStore::new(&mut f.connection)?.create_shelf(
        actor,
        f.workspace,
        &draft("from schema 27"),
        NOW,
    )?;
    f.connection.execute_batch(
        "DROP INDEX ccp_content_creators;
        ALTER TABLE ccp_access_audit DROP COLUMN creator_agent;",
    )?;
    for _ in 0..2 {
        let tx = f.connection.transaction()?;
        migrate(&tx)?;
        tx.commit()?;
    }
    let author = AccessStore::new(&mut f.connection)?
        .get_shelf_attributed(actor, f.workspace, shelf.id, NOW)?
        .created_by
        .unwrap();
    assert_eq!(author.id, f.owner.to_string());
    assert_eq!(author.agent, None);
    Ok(())
}
