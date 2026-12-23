// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::workspace::{store, tests as fixture};
use std::{fs, time::Duration};

// A trusted profile holding a correctly signed credential issued a minute ago.
fn enrolled(lifetime_days: u64) -> PathBuf {
    enrolled_at(lifetime_days, None)
}

fn enrolled_at(lifetime_days: u64, address: Option<std::net::SocketAddr>) -> PathBuf {
    let (ca, key) = fixture::authority();
    let mut trust = fixture::trust(&ca);
    if let Some(address) = address {
        trust.mtls_origin = format!("https://{address}/");
    }
    let dir = fixture::directory();
    store::create(&dir, &trust).unwrap();
    let credential = fixture::material(&trust, &ca, &key, |p| {
        let elapsed = crypto::now().unwrap() - p.not_before.unix_timestamp() - 60;
        p.not_before += Duration::from_secs(u64::try_from(elapsed).unwrap());
        p.not_after = p.not_before + Duration::from_secs(lifetime_days * 24 * 60 * 60);
    });
    save_credential(&dir, &credential);
    dir
}

fn save_credential(dir: &Path, credential: &Credential) {
    rusqlite::Connection::open(dir.join("workspace-profile.sqlite3"))
        .unwrap()
        .execute(
            "UPDATE profile SET credential=?1",
            [serde_json::to_string(credential).unwrap()],
        )
        .unwrap();
}

// Whether another exclusive opener gets the lease within a short budget.
fn lease_is_free(dir: &Path) -> bool {
    store::TEST_LEASE_WAIT.set(Some(Duration::from_millis(200)));
    let opened = WorkspaceProfile::open(dir);
    store::TEST_LEASE_WAIT.set(None);
    opened.is_ok()
}

#[test]
fn same_profile_readers_release_the_lease_and_cannot_write_through_it() {
    let dir = enrolled(30);
    let mut first = ReadOnlyProfile::open(&dir).unwrap();
    let second = ReadOnlyProfile::open(&dir).unwrap();
    assert!(!first.holds_lease());
    assert!(!second.holds_lease());
    assert!(lease_is_free(&dir));
    // The released handle has no path to the profile file: an attempted
    // intent fails before any request and leaves memory and disk unchanged.
    assert!(
        first
            .profile
            .prepare_operation(Operation::Renewal, None)
            .is_err()
    );
    assert!(first.profile.pending.is_none());
    // A writer still takes the exclusive lease while released readers exist,
    // and its durable intent is the only one saved.
    let mut writer = WorkspaceProfile::open(&dir).unwrap();
    assert!(writer.pending.is_none());
    writer.prepare_operation(Operation::Renewal, None).unwrap();
    assert!(!lease_is_free(&dir));
    drop(writer);
    // The pending intent now keeps later readers on the leased path.
    let leased = ReadOnlyProfile::open(&dir).unwrap();
    assert!(leased.holds_lease());
    assert!(!lease_is_free(&dir));
    drop(leased);
    let reopened = WorkspaceProfile::open(&dir).unwrap();
    assert_eq!(
        reopened.pending.as_ref().map(|p| p.operation),
        Some(Operation::Renewal)
    );
    drop(reopened);
    drop(second);
    drop(first);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn renewal_due_expired_or_missing_credentials_keep_reads_on_the_lease() {
    let due = enrolled(3);
    let reader = ReadOnlyProfile::open(&due).unwrap();
    assert!(reader.holds_lease());
    assert!(!lease_is_free(&due));
    drop(reader);
    fs::remove_dir_all(due).unwrap();

    let (ca, key) = fixture::authority();
    let trust = fixture::trust(&ca);
    let expired = fixture::directory();
    store::create(&expired, &trust).unwrap();
    let reader = ReadOnlyProfile::open(&expired).unwrap();
    assert!(reader.holds_lease());
    drop(reader);
    save_credential(&expired, &fixture::material(&trust, &ca, &key, |_| {}));
    let reader = ReadOnlyProfile::open(&expired).unwrap();
    assert!(reader.holds_lease());
    assert!(!lease_is_free(&expired));
    drop(reader);
    fs::remove_dir_all(expired).unwrap();
}

#[test]
fn a_busy_profile_still_refuses_a_reader_within_its_wait() {
    let dir = enrolled(30);
    let holder = WorkspaceProfile::open(&dir).unwrap();
    store::TEST_LEASE_WAIT.set(Some(Duration::from_millis(200)));
    assert!(ReadOnlyProfile::open(&dir).is_err());
    store::TEST_LEASE_WAIT.set(None);
    drop(holder);
    assert!(!ReadOnlyProfile::open(&dir).unwrap().holds_lease());
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn a_failed_read_never_follows_a_replaced_profile_directory() {
    let dir = enrolled(30);
    let replacement = enrolled(30);
    let mut reader = ReadOnlyProfile::open(&dir).unwrap();
    fs::remove_dir_all(&dir).unwrap();
    fs::rename(replacement, &dir).unwrap();
    let attempts = std::cell::Cell::new(0);
    let result: anyhow::Result<()> = reader
        .read(async |_: &mut WorkspaceProfile| {
            attempts.set(attempts.get() + 1);
            anyhow::bail!("original request failed")
        })
        .await;
    assert_eq!(result.unwrap_err().to_string(), "original request failed");
    assert_eq!(attempts.get(), 1);
    fs::remove_dir_all(dir).unwrap();
}

#[tokio::test]
async fn mail_poll_drops_the_lease_before_tls_and_heartbeat_keeps_it() {
    use clap::Parser;
    use std::io::Write;
    use tokio::net::TcpListener;

    // Accept TCP but deliberately never answer the TLS handshake. Check
    // the lease while the actual CLI request is waiting for the network.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dir = enrolled_at(30, Some(listener.local_addr().unwrap()));
    let file = dir.join("mail.json");
    for (command, free) in [
        (api::mail::Command::Poll { limit: 1 }, true),
        (
            api::mail::Command::Heartbeat {
                state: api::mail::Activity::Online,
            },
            false,
        ),
    ] {
        let request = api::mail::Request {
            workspace_id: Uuid::new_v4().to_string(),
            agent: "reader".to_owned(),
            command,
        };
        let mut opts = fs::OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        opts.create(true)
            .truncate(true)
            .write(true)
            .open(&file)
            .unwrap()
            .write_all(&serde_json::to_vec(&request).unwrap())
            .unwrap();
        let args = cli::WorkspaceArgs::try_parse_from([
            "workspace",
            "mail",
            "--profile",
            dir.to_str().unwrap(),
            "--request-file",
            file.to_str().unwrap(),
        ])
        .unwrap();
        // Keep the future alive after select drops the losing branch.
        let mut request = std::pin::pin!(cli::run(args));
        tokio::select! {
            result = &mut request => Err(anyhow::anyhow!("request ended before handshake: {result:?}")),
            accepted = tokio::time::timeout(Duration::from_secs(5), listener.accept()) => {
                let _socket = accepted.unwrap().unwrap();
                assert_eq!(lease_is_free(&dir), free);
                Ok(())
            }
        }.unwrap();
    }
    fs::remove_dir_all(dir).unwrap();
}
