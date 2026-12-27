// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

#[test]
fn missing_defaults_to_check_only_and_each_mode_survives_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let settings = Settings::new(dir.path(), "first");
    assert_eq!(settings.load().unwrap(), Mode::Disabled);
    assert!(!dir.path().join(FILE_NAME).exists());
    for mode in [Mode::Manual, Mode::Automatic, Mode::Disabled] {
        assert_eq!(settings.save(mode).unwrap(), Publication::Complete);
        assert_eq!(Settings::new(dir.path(), "first").load().unwrap(), mode);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }
}

#[cfg(unix)]
#[test]
fn failed_directory_sync_publishes_the_visible_mode_and_allows_an_explicit_resave() {
    use super::super::{Updates, tests::mode_request};
    let dir = tempfile::tempdir().unwrap();
    let mut updates = Updates::new(dir.path(), "one");
    updates.lock().unwrap().mode_editable = true;
    updates.settings.sync_parent = |_| Err(std::io::Error::other("injected sync failure"));
    let requester = uuid::Uuid::new_v4();
    let input = mode_request(Mode::Automatic, Mode::Disabled);
    assert!(
        updates
            .request(&input, requester)
            .unwrap()
            .status()
            .is_success()
    );
    assert_eq!(updates.settings.load().unwrap(), Mode::Automatic);
    assert_eq!(updates.lock().unwrap().mode, Mode::Automatic);
    assert!(updates.lock().unwrap().mode_sync_pending);
    updates.settings.sync_parent = fs::File::sync_all;
    let retry = mode_request(Mode::Automatic, Mode::Automatic);
    assert!(
        updates
            .request(&retry, requester)
            .unwrap()
            .status()
            .is_success()
    );
    assert!(!updates.lock().unwrap().mode_sync_pending);
    assert_eq!(updates.settings.load().unwrap(), Mode::Automatic);
}

#[test]
fn foreign_or_invalid_settings_are_rejected_until_explicitly_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let settings = Settings::new(dir.path(), "first");
    settings.save(Mode::Automatic).unwrap();
    assert!(Settings::new(dir.path(), "second").load().is_err());
    assert_eq!(settings.load().unwrap(), Mode::Automatic);
    let path = dir.path().join(FILE_NAME);
    for invalid in [
        r#"{"instance_id":"first","mode":"automatic""#,
        r#"{"instance_id":"first","mode":"unknown"}"#,
        r#"{"instance_id":"first","mode":"automatic","extra":true}"#,
        r#"{"instance_id":"first","mode":"automatic"} false"#,
    ] {
        fs::write(&path, invalid).unwrap();
        assert!(settings.load().is_err());
    }
    let oversized = format!(r#"{{"instance_id":"first","mode":"automatic"}}{:1024}"#, "");
    fs::write(&path, oversized).unwrap();
    assert!(settings.load().is_err());
    settings.save(Mode::Manual).unwrap();
    assert_eq!(settings.load().unwrap(), Mode::Manual);
}

#[test]
fn failed_save_preserves_the_last_complete_settings() {
    let dir = tempfile::tempdir().unwrap();
    let settings = Settings::new(dir.path(), "first");
    settings.save(Mode::Manual).unwrap();
    let invalid = Settings::new(dir.path(), &"a".repeat(1024));
    assert!(invalid.save(Mode::Automatic).is_err());
    assert_eq!(settings.load().unwrap(), Mode::Manual);
    assert!(
        Settings::new(&dir.path().join("missing"), "first")
            .save(Mode::Manual)
            .is_err()
    );
}

#[cfg(unix)]
#[test]
fn a_link_cannot_supply_or_redirect_settings() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let settings = Settings::new(dir.path(), "first");
    let path = dir.path().join(FILE_NAME);
    let target = dir.path().join("original");
    settings.save(Mode::Manual).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
    fs::rename(&path, &target).unwrap();
    let original = fs::read(&target).unwrap();
    std::os::unix::fs::symlink(&target, &path).unwrap();
    assert!(settings.load().is_err());
    assert!(settings.save(Mode::Automatic).is_err());
    assert_eq!(fs::read_link(&path).unwrap(), target);
    assert_eq!(fs::read(&target).unwrap(), original);
}
