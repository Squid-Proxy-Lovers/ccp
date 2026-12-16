// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

fn install(version: &str) -> Action {
    Action::Install {
        version: version.into(),
    }
}

#[test]
fn only_configured_matching_installs_can_proceed() {
    let mut status = Status::new(Mode::Disabled);
    status.start(Action::Check {}).unwrap();
    assert!(status.start(Action::Check {}).is_err());
    assert!(!status.found("1.2.3".into(), true, true));
    assert!(matches!(
        status.start(install("1.2.3")),
        Err(Error::Forbidden)
    ));
    status.mode = Mode::Manual;
    assert!(status.start(install("1.2.4")).is_err());
    status.start(install("1.2.3")).unwrap();
    assert!(!status.found("1.2.4".into(), true, false));
    assert_eq!(status.state, Phase::Failed);
    assert!(status.error.is_some());
    assert!(!status.available);
    status.start(Action::Check {}).unwrap();
    assert!(status.error.is_none());
    assert!(!status.found("1.2.4".into(), true, false));
    status.start(install("1.2.4")).unwrap();
    assert!(status.found("1.2.4".into(), true, false));
    assert_eq!(status.state, Phase::Installing);
    assert!(status.start(install("1.2.4")).is_err());
}

#[test]
fn automatic_selection_requires_a_newer_patch_on_a_scheduled_check() {
    let mut status = Status::new(Mode::Automatic);
    for (available, patch, expected) in [
        (false, false, false),
        (true, false, false),
        (true, true, true),
    ] {
        status.start(Action::Check {}).unwrap();
        assert_eq!(status.found("1.2.3".into(), available, patch), expected);
    }
    status.state = Phase::RestartRequired;
    assert!(status.start(Action::Check {}).is_err());
    assert!(status.start(install("1.2.3")).is_err());
}

#[test]
fn standalone_update_matches_server_contracts() {
    assert_eq!(ccp_update::CURRENT, env!("CARGO_PKG_VERSION"));
    assert_eq!(ccp_update::SERVER_SCHEMA, crate::init::SCHEMA_VERSION);
}

#[tokio::test]
async fn check_request_queues_one_job_and_exposes_busy_state() {
    let updates = Updates::new();
    let input = Input {
        method: Method::POST,
        path: "/api/v1/admin/updates".into(),
        query: None,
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
