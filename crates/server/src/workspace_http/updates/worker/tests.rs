// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Default)]
struct Fake {
    checks: AtomicUsize,
    installs: AtomicUsize,
    refuse_check: bool,
    refuse_install: bool,
    incompatible: bool,
}

impl Source for Fake {
    type Package = ();

    async fn check(&self) -> anyhow::Result<Offer<()>> {
        self.checks.fetch_add(1, Ordering::SeqCst);
        anyhow::ensure!(!self.refuse_check, "offline");
        Ok(Offer {
            version: "1.2.3".to_owned(),
            newer: true,
            patch: true,
            package: (!self.incompatible).then_some(()),
        })
    }

    async fn install(&self, (): ()) -> anyhow::Result<()> {
        self.installs.fetch_add(1, Ordering::SeqCst);
        anyhow::ensure!(!self.refuse_install, "read-only");
        Ok(())
    }
}

fn worker(mode: Mode) -> Updates {
    Updates {
        status: Mutex::new(Status::new(mode, true)),
        target: None,
        settings: Settings::new(Path::new("."), "fake"),
        wake: Notify::new(),
    }
}

#[test]
fn only_known_modes_enable_installation() {
    for bad in ["auto", "Automatic", "", "other"] {
        assert!(serde_json::from_value::<Mode>(serde_json::json!(bad)).is_err());
    }
    for mode in [Mode::Disabled, Mode::Manual, Mode::Automatic] {
        let value = serde_json::to_value(mode).unwrap();
        assert_eq!(serde_json::from_value::<Mode>(value).unwrap(), mode);
    }
}

#[tokio::test]
async fn manual_install_rechecks_and_logs_the_requesting_key_id() {
    let updates = worker(Mode::Manual);
    let key = Uuid::new_v4();
    let source = Fake::default();
    updates.lock().unwrap().check().unwrap();
    updates.execute(&source, false).await;
    assert_eq!(source.installs.load(Ordering::SeqCst), 0);
    {
        let mut status = updates.lock().unwrap();
        status.install("1.2.3").unwrap();
        status.requester = Some(key);
        assert!(
            !serde_json::to_string(&*status)
                .unwrap()
                .contains(&key.to_string())
        );
    }
    updates.execute(&source, false).await;
    assert_eq!(source.checks.load(Ordering::SeqCst), 2);
    assert_eq!(source.installs.load(Ordering::SeqCst), 1);
    assert_eq!(updates.lock().unwrap().state, Phase::RestartRequired);
}

#[tokio::test]
async fn check_install_and_contract_failures_have_distinct_outcomes() {
    let updates = worker(Mode::Automatic);
    for (source, expected, phase) in [
        (
            Fake {
                refuse_check: true,
                ..Fake::default()
            },
            CHECK_ERROR,
            Phase::Failed,
        ),
        (
            Fake {
                refuse_install: true,
                ..Fake::default()
            },
            INSTALL_ERROR,
            Phase::Failed,
        ),
        (
            Fake {
                incompatible: true,
                ..Fake::default()
            },
            MANUAL,
            Phase::Idle,
        ),
    ] {
        assert!(updates.schedule());
        updates.execute(&source, true).await;
        let status = updates.lock().unwrap();
        assert_eq!(status.state, phase);
        assert_eq!(status.error, Some(expected));
        assert!(!status.available);
    }
}

#[tokio::test(start_paused = true)]
async fn daily_tick_and_admin_check_both_run_then_stop_for_restart() {
    let updates = worker(Mode::Automatic);
    let source = Fake::default();
    updates.lock().unwrap().check().unwrap();
    updates.wake.notify_one();
    let serving = updates.serve(&source);
    tokio::pin!(serving);
    tokio::select! {
        _ = &mut serving => panic!("worker ended"),
        _ = tokio::time::sleep(DAY*2) => {}
    }
    assert_eq!(source.checks.load(Ordering::SeqCst), 2);
    assert_eq!(source.installs.load(Ordering::SeqCst), 1);
    assert_eq!(updates.lock().unwrap().state, Phase::RestartRequired);
}

#[tokio::test(start_paused = true)]
async fn automatic_install_failure_retries_only_when_the_next_day_is_due() {
    let updates = worker(Mode::Automatic);
    let source = Fake {
        refuse_install: true,
        ..Fake::default()
    };
    let serving = updates.serve(&source);
    tokio::pin!(serving);
    for (delay, count) in [
        (DAY - Duration::from_secs(1), 1),
        (Duration::from_secs(2), 2),
    ] {
        tokio::select! {
            _ = &mut serving => panic!("worker ended"),
            _ = tokio::time::sleep(delay) => {}
        }
        assert_eq!(source.checks.load(Ordering::SeqCst), count);
        assert_eq!(source.installs.load(Ordering::SeqCst), count);
        assert_eq!(updates.lock().unwrap().state, Phase::Failed);
    }
}
