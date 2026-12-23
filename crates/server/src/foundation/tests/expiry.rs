// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

#[test]
fn temporary_workspace_schedule_is_atomic_scoped_and_restorable() {
    let mut f = fixture();
    let global = Actor::Admin(f.global);
    let owner = Actor::Admin(f.owner);
    let mut store = AccessStore::new(&mut f.connection).unwrap();
    let request = OwnerProvisioning {
        owner: InitialOwner::Existing(f.owner),
        key_expires_at: None,
    };
    assert!(
        store
            .create_scheduled_workspace(global, "trial", &request, Some(NOW), NOW)
            .is_err()
    );
    let id = store
        .create_scheduled_workspace(global, "trial", &request, Some(NOW + 10), NOW)
        .unwrap()
        .workspace_id;
    assert_eq!(
        store
            .workspace_administration(owner, id, NOW)
            .unwrap()
            .workspace
            .archive_at,
        Some(NOW + 10)
    );
    assert!(
        store
            .schedule_archive(Actor::Admin(f.other_owner), id, Some(NOW + 10), None, NOW)
            .is_err()
    );
    store
        .schedule_archive(owner, id, Some(NOW + 10), Some(NOW + 20), NOW)
        .unwrap();
    assert!(
        store
            .schedule_archive(global, id, Some(NOW + 10), None, NOW)
            .is_err()
    );
    assert_eq!(store.archive_due(NOW + 10, 16).unwrap(), 0);
    assert!(
        store
            .schedule_archive(owner, id, Some(NOW + 20), Some(NOW + 30), NOW + 20)
            .is_err()
    );
    assert_eq!(store.archive_due(NOW + 20, 16).unwrap(), 1);
    let info = store.workspace_administration(owner, id, NOW + 21).unwrap();
    assert!(info.workspace.archived);
    assert_eq!(info.workspace.archive_at, None);
    store.set_archived(global, id, false, NOW + 22).unwrap();
    assert_eq!(store.archive_due(NOW + 23, 16).unwrap(), 0);
    store
        .schedule_archive(owner, id, None, Some(NOW + 50), NOW + 24)
        .unwrap();
    store.set_archived(owner, id, true, NOW + 25).unwrap();
    store.set_archived(owner, id, false, NOW + 26).unwrap();
    assert_eq!(store.archive_due(NOW + 51, 16).unwrap(), 0);
    store
        .schedule_archive(global, id, None, Some(NOW + 80), NOW + 52)
        .unwrap();
    store
        .schedule_archive(global, id, Some(NOW + 80), None, NOW + 53)
        .unwrap();
    assert_eq!(store.archive_due(NOW + 90, 16).unwrap(), 0);
}
