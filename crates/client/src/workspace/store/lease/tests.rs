// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use std::{
    cell::Cell,
    fs,
    sync::{
        Arc, Barrier,
        atomic::{AtomicBool, Ordering},
    },
};

fn valid(db: &Connection) -> anyhow::Result<()> {
    let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if version != 1 {
        anyhow::bail!("unsupported fixture format");
    }
    Ok(())
}
fn database() -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!(
        "ccp-private-lease-{}.sqlite3",
        uuid::Uuid::new_v4()
    ));
    let db = Connection::open(&path).unwrap();
    db.execute_batch(
        "PRAGMA user_version=1; CREATE TABLE counter(value INTEGER); INSERT INTO counter VALUES(0)",
    )
    .unwrap();
    path
}

#[test]
fn concurrent_validated_openers_release_readers_before_exclusive_acquisition() {
    let path = database();
    let barrier = Arc::new(Barrier::new(2));
    let threads: Vec<_> = (0..2)
        .map(|_| {
            let p = path.clone();
            let gate = barrier.clone();
            std::thread::spawn(move || {
                let first = Cell::new(true);
                let db = exclusive_connection(&p, "busy fixture", |db| {
                    valid(db)?;
                    if first.replace(false) {
                        gate.wait();
                    }
                    Ok(())
                })
                .unwrap();
                db.execute("UPDATE counter SET value=value+1", []).unwrap();
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    let db = Connection::open(&path).unwrap();
    assert_eq!(
        db.query_row("SELECT value FROM counter", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    drop(db);
    fs::remove_file(path).unwrap();
}

#[test]
fn empty_foreign_and_concurrently_changed_formats_are_never_initialized_or_used() {
    let path = database();
    fs::write(&path, b"").unwrap();
    assert!(exclusive_connection(&path, "busy fixture", valid).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"");
    fs::remove_file(&path).unwrap();
    let path = database();
    let changed = Cell::new(false);
    assert!(
        exclusive_connection(&path, "busy fixture", |db| {
            valid(db)?;
            if !changed.replace(true) {
                let foreign = Connection::open(&path)?;
                foreign.pragma_update(None, "user_version", 99)?;
            }
            Ok(())
        })
        .is_err()
    );
    let before = fs::read(&path).unwrap();
    assert!(exclusive_connection(&path, "busy fixture", valid).is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
    let db = Connection::open(&path).unwrap();
    assert_eq!(
        db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
            .unwrap(),
        99
    );
    assert_eq!(
        db.query_row("SELECT value FROM counter", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
    drop(db);
    fs::remove_file(path).unwrap();
}

#[test]
fn validation_restarts_when_writers_intervene_between_reads() {
    let path = database();
    let attempts = Cell::new(0);
    let db = exclusive_connection_within(&path, "busy fixture", Duration::from_secs(1), |db| {
        valid(db)?;
        attempts.set(attempts.get() + 1);
        // A new writer takes the lease between validation statements. It can
        // only release it once the second read returns BUSY to this callback.
        let _holder = (attempts.get() <= 2).then(|| acquire(&path, Instant::now()).unwrap());
        valid(db).context("second validation read")
    })
    .unwrap();
    // Two interrupted attempts, one successful pass and the exclusive recheck.
    assert_eq!(attempts.get(), 4);
    drop(db);
    fs::remove_file(path).unwrap();
}

#[test]
fn opener_retries_through_busy_while_another_connection_holds_the_lease() {
    let path = database();
    let holder = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
    holder
        .pragma_update(None, "locking_mode", "EXCLUSIVE")
        .unwrap();
    holder.execute_batch("BEGIN EXCLUSIVE; COMMIT;").unwrap();
    let mut holder = Some(holder);
    let mut retries = 0;
    let result = acquire_with_retry(
        &path,
        || {
            // Reached only after an attempt returned BUSY. Permit one retry.
            retries += 1;
            retries == 1
        },
        // Runs after the BUSY attempt is dropped: release the lease only now.
        || drop(holder.take()),
    );
    assert!(
        result.is_ok(),
        "opener must retry through contention instead of failing on the first attempt: {:?}",
        result.as_ref().err()
    );
    assert_eq!(
        retries, 1,
        "opener must encounter contention and retry after the held lease is released"
    );
    drop(result);
    fs::remove_file(path).unwrap();
}

#[test]
fn opener_keeps_retrying_a_held_lease_until_its_policy_stops_then_returns_busy() {
    let path = database();
    let holder = acquire(&path, Instant::now()).unwrap();
    let mut asked = 0;
    let mut waits = 0;
    let error = acquire_with_retry(
        &path,
        || {
            asked += 1;
            asked <= 3
        },
        || waits += 1,
    )
    .unwrap_err();
    assert_eq!(error.sqlite_error_code(), Some(ErrorCode::DatabaseBusy));
    // Every attempt reached the BUSY handling: three retries, then the stop.
    assert_eq!((asked, waits), (4, 3));
    drop(holder);
    fs::remove_file(path).unwrap();
}

#[test]
fn opener_returns_busy_when_the_lease_stays_held_until_the_deadline() {
    let path = database();
    let holder = acquire(&path, Instant::now()).unwrap();
    let error = acquire(&path, Instant::now() + Duration::from_millis(50)).unwrap_err();
    assert_eq!(error.sqlite_error_code(), Some(ErrorCode::DatabaseBusy));
    drop(holder);
    fs::remove_file(path).unwrap();
}

#[test]
fn concurrent_same_profile_openers_queue_beyond_the_former_two_second_budget() {
    // Regression for issue #50: each holder keeps the lease for a simulated
    // network round trip. Eight queued openers need well over two seconds in
    // total; every one must eventually get exclusive use instead of failing.
    let path = database();
    let callers = 8;
    let barrier = Arc::new(Barrier::new(callers));
    let inside = Arc::new(AtomicBool::new(false));
    let started = Instant::now();
    let threads: Vec<_> = (0..callers)
        .map(|_| {
            let p = path.clone();
            let gate = barrier.clone();
            let inside = inside.clone();
            std::thread::spawn(move || {
                gate.wait();
                let db = exclusive_connection(&p, "busy fixture", valid)?;
                assert!(!inside.swap(true, Ordering::SeqCst), "lease was shared");
                std::thread::sleep(Duration::from_millis(350));
                db.execute("UPDATE counter SET value=value+1", [])?;
                inside.store(false, Ordering::SeqCst);
                anyhow::Ok(())
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap().unwrap();
    }
    assert!(started.elapsed() > Duration::from_secs(2));
    let db = Connection::open(&path).unwrap();
    assert_eq!(
        db.query_row("SELECT value FROM counter", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        8
    );
    drop(db);
    fs::remove_file(path).unwrap();
}

#[test]
fn a_short_configured_wait_still_refuses_a_held_lease_without_touching_state() {
    let path = database();
    let holder = acquire(&path, Instant::now()).unwrap();
    let started = Instant::now();
    let refused =
        exclusive_connection_within(&path, "busy fixture", Duration::from_millis(100), valid);
    assert_eq!(refused.unwrap_err().to_string(), "busy fixture");
    assert!(started.elapsed() < Duration::from_secs(2));
    drop(holder);
    let db = exclusive_connection_within(&path, "busy fixture", Duration::ZERO, valid).unwrap();
    assert_eq!(
        db.query_row("SELECT value FROM counter", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
    drop(db);
    fs::remove_file(path).unwrap();
}

#[test]
fn lease_wait_defaults_to_thirty_seconds_and_rejects_malformed_overrides() {
    assert_eq!(lease_wait(None).unwrap(), Duration::from_secs(30));
    assert_eq!(lease_wait(Some(OsStr::new("0"))).unwrap(), Duration::ZERO);
    assert_eq!(
        lease_wait(Some(OsStr::new("1500"))).unwrap(),
        Duration::from_millis(1500)
    );
    assert_eq!(
        lease_wait(Some(OsStr::new("600000"))).unwrap(),
        Duration::from_secs(600)
    );
    for bad in ["", " 5", "-1", "1.5", "600001", "abc"] {
        let error = lease_wait(Some(OsStr::new(bad))).unwrap_err();
        assert!(error.to_string().contains(LEASE_WAIT_ENV), "{bad:?}");
    }
}

#[test]
fn a_crash_left_hot_journal_is_recovered_before_validation_and_exclusive_use() {
    let directory = std::env::temp_dir().join(format!("ccp-hot-lease-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&directory).unwrap();
    struct Cleanup(std::path::PathBuf);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }
    let _cleanup = Cleanup(directory.clone());
    let original = directory.join("original.sqlite3");
    let copy = directory.join("interrupted.sqlite3");
    let journal = directory.join("interrupted.sqlite3-journal");
    {
        let db = Connection::open(&original).unwrap();
        db.execute_batch(
            "PRAGMA journal_mode=DELETE; PRAGMA user_version=1;
            CREATE TABLE payload(value BLOB);
            WITH RECURSIVE n(i) AS(SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<4000)
            INSERT INTO payload SELECT zeroblob(500) FROM n;",
        )
        .unwrap();
    }
    {
        let db = Connection::open_with_flags(&original, OpenFlags::SQLITE_OPEN_READ_WRITE).unwrap();
        db.pragma_update(None, "synchronous", "FULL").unwrap();
        db.pragma_update(None, "locking_mode", "EXCLUSIVE").unwrap();
        db.execute_batch(
            "PRAGMA cache_size=2; BEGIN IMMEDIATE;
            UPDATE payload SET value=zeroblob(600); PRAGMA user_version=99;",
        )
        .unwrap();
        // The bundled SQLite pager has spilled dirty pages. Copy both files at
        // this quiescent point while the transaction still holds exclusion:
        // the copy represents process loss without invoking an exit in the test.
        fs::copy(&original, &copy).unwrap();
        fs::copy(directory.join("original.sqlite3-journal"), &journal).unwrap();
    }
    let read_only = Connection::open_with_flags(&copy, OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let failure = read_only
        .pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
        .unwrap_err();
    assert_eq!(failure.sqlite_error().unwrap().extended_code, 776); // SQLITE_READONLY_ROLLBACK
    drop(read_only);
    let db = exclusive_connection(&copy, "busy fixture", valid).unwrap();
    assert_eq!(
        db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        db.query_row("SELECT count(*),sum(length(value)) FROM payload", [], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
        })
        .unwrap(),
        (4000, 2_000_000)
    );
    assert_eq!(
        db.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "ok"
    );
    assert!(!journal.exists());
}

#[test]
fn retry_delays_spread_out_but_never_exceed_the_remaining_budget() {
    let ms = Duration::from_millis;
    for (attempt, base) in [(0, 2), (1, 4), (2, 8), (3, 16), (u32::MAX, 16)] {
        assert_eq!(retry_delay(attempt, 0, ms(100)), ms(base));
        assert_eq!(retry_delay(attempt, u64::MAX, ms(100)), ms(2 * base - 1));
        assert_eq!(retry_delay(attempt, u64::MAX, ms(1)), ms(1));
        assert_eq!(retry_delay(attempt, 0, Duration::ZERO), Duration::ZERO);
    }
}
