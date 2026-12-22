// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

#[test]
fn only_configured_matching_installs_can_proceed() {
    let mut status = Status::new(Mode::Disabled, true);
    status.check().unwrap();
    assert!(status.check().is_err());
    assert!(!status.found("1.2.3".into(), true, true));
    assert!(matches!(status.install("1.2.3"), Err(Error::Forbidden)));
    status.mode = Mode::Manual;
    assert!(status.install("1.2.4").is_err());
    status.install("1.2.3").unwrap();
    assert!(!status.found("1.2.4".into(), true, false));
    assert_eq!(status.state, Phase::Failed);
    assert!(status.error.is_some());
    assert!(!status.available);
    status.check().unwrap();
    assert!(status.error.is_none());
    assert!(!status.found("1.2.4".into(), true, false));
    status.install("1.2.4").unwrap();
    assert!(status.found("1.2.4".into(), true, false));
    assert_eq!(status.state, Phase::Installing);
    assert!(status.install("1.2.4").is_err());
}

#[test]
fn automatic_selection_requires_a_newer_patch_on_a_scheduled_check() {
    let mut status = Status::new(Mode::Automatic, true);
    for (available, patch, expected) in [
        (false, false, false),
        (true, false, false),
        (true, true, true),
    ] {
        status.check().unwrap();
        assert_eq!(status.found("1.2.3".into(), available, patch), expected);
    }
    status.state = Phase::RestartRequired;
    assert!(status.check().is_err());
    assert!(status.install("1.2.3").is_err());
}

#[test]
fn standalone_update_matches_server_contracts() {
    assert_eq!(ccp_update::CURRENT, env!("CARGO_PKG_VERSION"));
    assert_eq!(ccp_update::SERVER_SCHEMA, crate::init::SCHEMA_VERSION);
}

#[tokio::test]
async fn check_request_queues_one_job_and_exposes_busy_state() {
    let dir = tempfile::tempdir().unwrap();
    let updates = Updates::new(dir.path(), "test");
    let input = Input {
        method: Method::POST,
        path: "/api/v1/admin/updates".into(),
        query: None,
        accepts_gzip: false,
        authorization: None,
        body: br#"{"action":"check"}"#.to_vec(),
        target_origin: "https://localhost".into(),
        origin_present: true,
        cookie: None,
        csrf: None,
    };
    let reply = updates.request(&input, Uuid::new_v4()).unwrap();
    assert!(reply.status().is_success());
    assert_eq!(updates.lock().unwrap().state, Phase::Checking);
    assert!(matches!(
        updates.request(&input, Uuid::new_v4()),
        Err(Error::Conflict)
    ));
    tokio::time::timeout(Duration::from_secs(1), updates.wake.notified())
        .await
        .unwrap();
}

fn mode_request(mode: Mode, expected: Mode) -> Input {
    Input {
        method: Method::POST,
        path: "/api/v1/admin/updates".into(),
        query: None,
        accepts_gzip: false,
        authorization: None,
        body: serde_json::to_vec(&serde_json::json!({
            "action": "set_mode", "mode": mode, "expected_mode": expected,
        }))
        .unwrap(),
        target_origin: "https://localhost".into(),
        origin_present: true,
        cookie: None,
        csrf: None,
    }
}

#[tokio::test(start_paused = true)]
async fn mode_edits_persist_without_starting_a_job_or_losing_the_offer() {
    let dir = tempfile::tempdir().unwrap();
    let updates = Updates::new(dir.path(), "one");
    let requester = Uuid::new_v4();
    {
        let mut status = updates.lock().unwrap();
        // The test runner isn't a standalone installation. No real worker runs.
        status.mode_editable = true;
        status.found("1.2.3".into(), true, false);
    }
    let mut old = Mode::Disabled;
    for mode in [Mode::Manual, Mode::Automatic, Mode::Disabled] {
        let input = mode_request(mode, old);
        assert!(
            updates
                .request(&input, requester)
                .unwrap()
                .status()
                .is_success()
        );
        assert!(matches!(
            updates.request(&input, requester),
            Err(Error::Conflict)
        ));
        assert_eq!(Settings::new(dir.path(), "one").load().unwrap(), mode);
        let status = updates.lock().unwrap();
        assert_eq!(status.mode, mode);
        assert_eq!(status.state, Phase::Idle);
        assert!(status.available);
        assert_eq!(status.latest.as_deref(), Some("1.2.3"));
        old = mode;
    }
    assert!(
        tokio::time::timeout(Duration::from_secs(1), updates.wake.notified())
            .await
            .is_err()
    );
}

#[test]
fn busy_and_failed_writes_do_not_publish_a_new_mode() {
    let dir = tempfile::tempdir().unwrap();
    let updates = Updates::new(&dir.path().join("missing"), "test");
    let requester = Uuid::new_v4();
    let input = mode_request(Mode::Automatic, Mode::Disabled);
    updates.lock().unwrap().mode_editable = true;
    for phase in [Phase::Checking, Phase::Installing, Phase::RestartRequired] {
        updates.lock().unwrap().state = phase;
        assert!(matches!(
            updates.request(&input, requester),
            Err(Error::Conflict)
        ));
        assert_eq!(updates.lock().unwrap().mode, Mode::Disabled);
    }
    updates.lock().unwrap().state = Phase::Idle;
    assert!(matches!(
        updates.request(&input, requester),
        Err(Error::Unavailable)
    ));
    assert_eq!(updates.lock().unwrap().mode, Mode::Disabled);
}
