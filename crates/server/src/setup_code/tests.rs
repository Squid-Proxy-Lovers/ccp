// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use std::sync::{
    Arc, Barrier,
    atomic::{AtomicUsize, Ordering},
};

fn reserved() -> Connection {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!("../foundation/schema.sql"))
        .unwrap();
    db.execute_batch(
        "INSERT INTO ccp_instance VALUES(1,'first');
         INSERT INTO ccp_setup_reservation VALUES(1,'first',0,NULL);",
    )
    .unwrap();
    db
}

#[test]
fn status_does_not_claim_and_only_one_operation_can_succeed() {
    let db = reserved();
    let setup = FirstBoot::default();
    assert!(setup.status(&db).is_ok());
    let calls = AtomicUsize::new(0);
    assert_eq!(
        setup
            .claim(|| {
                calls.fetch_add(1, Ordering::SeqCst);
                Ok(42)
            })
            .unwrap(),
        42
    );
    assert!(matches!(setup.status(&db), Err(Error::SetupComplete)));
    assert!(matches!(
        setup.claim(|| {
            calls.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }),
        Err(Error::SetupComplete)
    ));
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn a_claim_requires_a_named_workspace_and_operator() {
    let request = object::<Claim>(br#" {"workspace":"one","operator":"owner"} "#).unwrap();
    assert_eq!(request.operator, "owner");
    assert_eq!(request.workspace, "one");
    for body in [
        r#"["owner","one"]"#,
        r#"{"operator":"owner"}"#,
        r#"{"workspace":"one"}"#,
        r#"{"workspace":"one","operator":null}"#,
        r#"{"workspace":"one","operator":"owner","code":"legacy"}"#,
        r#"{"workspace":"one","operator":"owner","operator":"other"}"#,
    ] {
        assert!(matches!(
            object::<Claim>(body.as_bytes()),
            Err(Error::BadRequest)
        ));
    }
    assert!(object::<Status>(b"{}").is_ok());
    assert!(object::<Status>(b"[]").is_err());
    assert!(object::<Status>(br#"{"pending":true}"#).is_err());
}

#[test]
fn pending_reservation_survives_repeated_checks_and_restarts() {
    let db = reserved();
    let setup = FirstBoot::default();
    assert!(!owned(&db).unwrap());
    assert!(setup.status(&db).is_ok());
    assert!(setup.status(&db).is_ok());
    assert!(!owned(&db).unwrap());
    assert!(FirstBoot::default().status(&db).is_ok());
}

#[test]
fn retryable_failure_leaves_setup_open_until_commit() {
    let db = reserved();
    let setup = FirstBoot::default();
    assert!(matches!(
        setup.claim::<()>(|| Err(Error::Unavailable)),
        Err(Error::Unavailable)
    ));
    assert!(setup.status(&db).is_ok());
    assert!(!owned(&db).unwrap());
    assert!(setup.claim(|| Ok(())).is_ok());
    assert!(matches!(setup.status(&db), Err(Error::SetupComplete)));
}

#[test]
fn concurrent_claims_execute_exactly_one_successful_owner_operation() {
    let setup = Arc::new(FirstBoot::default());
    let barrier = Arc::new(Barrier::new(8));
    let calls = Arc::new(AtomicUsize::new(0));
    let tasks: Vec<_> = (0..8)
        .map(|_| {
            let (setup, barrier, calls) = (setup.clone(), barrier.clone(), calls.clone());
            std::thread::spawn(move || {
                barrier.wait();
                setup.claim(|| {
                    calls.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                })
            })
        })
        .collect();
    let mut successes = 0;
    for task in tasks {
        match task.join().unwrap() {
            Ok(()) => successes += 1,
            Err(Error::SetupComplete) => {}
            other => panic!("unexpected losing claim: {other:?}"),
        }
    }
    assert_eq!(successes, 1);
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn lost_response_does_not_reopen_setup_after_restart() {
    let db = reserved();
    let setup = FirstBoot::default();
    assert!(setup.status(&db).is_ok());
    db.execute("UPDATE ccp_setup_reservation SET claimed_at=1", [])
        .unwrap();
    assert!(owned(&db).unwrap());
    assert!(matches!(setup.status(&db), Err(Error::SetupComplete)));
    let restarted = FirstBoot::default();
    assert!(matches!(restarted.status(&db), Err(Error::SetupComplete)));
    assert!(matches!(
        restarted.claim(|| Ok(())),
        Err(Error::SetupComplete)
    ));
    assert_eq!(
        db.query_row("SELECT COUNT(*) FROM ccp_server_admins", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn missing_or_foreign_reservations_do_not_offer_setup() {
    let db = reserved();
    assert!(!owned(&db).unwrap());
    db.execute("DELETE FROM ccp_setup_reservation", []).unwrap();
    assert!(matches!(owned(&db), Err(Error::Unavailable)));
    db.pragma_update(None, "foreign_keys", false).unwrap();
    db.execute(
        "INSERT INTO ccp_setup_reservation VALUES(1,'other',0,NULL)",
        [],
    )
    .unwrap();
    assert!(matches!(owned(&db), Err(Error::Unavailable)));
    assert!(matches!(
        FirstBoot::default().status(&db),
        Err(Error::Unavailable)
    ));
}

#[test]
fn local_initialization_takes_precedence_over_a_pending_reservation() {
    let db = reserved();
    let setup = FirstBoot::default();
    assert!(setup.status(&db).is_ok());
    db.execute_batch(
        "INSERT INTO ccp_admin_principals(id,name) VALUES('local','owner');
         INSERT INTO ccp_server_admins VALUES('local');",
    )
    .unwrap();
    assert!(owned(&db).unwrap());
    assert!(matches!(
        setup.claim::<()>(|| Err(Error::SetupComplete)),
        Err(Error::SetupComplete)
    ));
    assert!(matches!(setup.status(&db), Err(Error::SetupComplete)));
    db.execute("DELETE FROM ccp_setup_reservation", []).unwrap();
    assert!(owned(&db).unwrap());
    assert!(matches!(
        FirstBoot::default().status(&db),
        Err(Error::SetupComplete)
    ));
}

#[test]
fn status_does_not_wait_for_a_claim_and_failed_first_claim_can_be_retried() {
    let setup = Arc::new(FirstBoot::default());
    let (entered, wait) = std::sync::mpsc::channel();
    let (release, released) = std::sync::mpsc::channel();
    let worker = {
        let setup = setup.clone();
        std::thread::spawn(move || {
            setup.claim::<()>(|| {
                entered.send(()).unwrap();
                released.recv().unwrap();
                Err(Error::Unavailable)
            })
        })
    };
    wait.recv().unwrap();
    let (checked, result) = std::sync::mpsc::channel();
    let reader = {
        let setup = setup.clone();
        let db = reserved();
        std::thread::spawn(move || checked.send(setup.status(&db)).unwrap())
    };
    let observed = result.recv_timeout(Duration::from_secs(1));
    // Release the worker even if a blocking status check timed out.
    release.send(()).unwrap();
    reader.join().unwrap();
    assert!(matches!(observed.unwrap(), Err(Error::Unavailable)));
    assert!(matches!(worker.join().unwrap(), Err(Error::Unavailable)));
    let db = reserved();
    assert!(setup.status(&db).is_ok());
    assert!(setup.claim(|| Ok(())).is_ok());
    assert!(matches!(setup.status(&db), Err(Error::SetupComplete)));
}

#[test]
fn panic_poisoning_requires_restart_and_never_executes_a_later_operation() {
    let setup = FirstBoot::default();
    let result =
        std::panic::catch_unwind(|| setup.claim::<()>(|| panic!("fixture transaction panic")));
    assert!(result.is_err());
    assert!(matches!(setup.status(&reserved()), Err(Error::Unavailable)));
    assert!(matches!(setup.claim(|| Ok(())), Err(Error::Unavailable)));
}

#[test]
fn setup_template_input_requires_an_unambiguous_selection() {
    for selection in [
        r#"null"#,
        r#"["code-review",{}]"#,
        r#"{"name":"code-review","name":"research-handoff"}"#,
        r#"{"name":"code-review","manifest":{}}"#,
        r#"{"name":"code-review","variables":null}"#,
        r#"{"name":"code-review","variables":{"scope":42}}"#,
        r#"{"name":"code-review","variables":{"scope":"one","scope":"two"}}"#,
    ] {
        let body = format!(r#"{{"workspace":"first","operator":"owner","template":{selection}}}"#);
        assert!(matches!(
            object::<Claim>(body.as_bytes()),
            Err(Error::BadRequest)
        ));
        assert!(matches!(
            object::<Template>(selection.as_bytes()),
            Err(Error::BadRequest)
        ));
    }
    for selection in [
        r#"{"name":"unknown"}"#,
        r#"{"name":"hill-climbing"}"#,
        r#"{"name":"code-review","variables":{"unknown":"foo"}}"#,
    ] {
        let request = object::<Template>(selection.as_bytes()).unwrap();
        assert!(matches!(request.render(), Err(Error::BadRequest)));
    }
}
