// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use std::time::{Duration, Instant};

async fn changes(f: &Fixture, extra: &[&str]) -> Output {
    let workspace = f.setup.workspace_id.to_string();
    let mut args = vec![
        "workspace",
        "content",
        "--profile",
        f.profile.to_str().unwrap(),
    ];
    args.extend_from_slice(&["changes", "--workspace-id", &workspace]);
    args.extend_from_slice(extra);
    f.cli(&args).await
}

fn append(f: &Fixture, r: &Records, revision: u64) -> api::EntryMutation {
    api::EntryMutation {
        workspace_id: f.setup.workspace_id.to_string(),
        operation_id: Uuid::new_v4().to_string(),
        agent: None,
        change: api::EntryChange::Append {
            entry_id: r.entry.clone(),
            expected_revision: revision,
            text: "more".into(),
        },
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cli_lists_changes_and_waits_without_keeping_the_profile_from_others() {
    let f = Fixture::new().await;
    let info = enroll_profile(&f).await;
    let r = records(&f, &info);
    let start = value(changes(&f, &[]).await);
    assert!(start["items"].as_array().unwrap().is_empty());
    let end = start["next"].as_str().unwrap();
    let all = value(changes(&f, &["--after", "0"]).await);
    assert_eq!(all["next"], end);
    assert_eq!(all["items"][0]["entry_id"], r.entry);
    assert_eq!(all["items"][1]["revision"]["action"], "append");
    let first = value(changes(&f, &["--after", "0", "--limit", "1"]).await);
    assert_eq!(first["items"][0]["sequence"], 1);
    let rest = value(changes(&f, &["--after", first["next"].as_str().unwrap()]).await);
    assert_eq!(rest["items"][0]["sequence"], 2);

    let wait = ["--after", end, "--wait-seconds", "20"];
    let began = Instant::now();
    let write = async {
        tokio::time::sleep(Duration::from_secs(1)).await;
        // The same profile, which the waiting client must not hold.
        let mut p = WorkspaceProfile::open(&f.profile).unwrap();
        p.mutate_entry(append(&f, &r, 2)).await.unwrap();
    };
    let (answer, ()) = tokio::join!(changes(&f, &wait), write);
    assert_eq!(value(answer)["items"][0]["sequence"], 3);
    assert!(began.elapsed() < Duration::from_secs(10));
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn changes_refuse_numbers_and_waits_out_of_range() {
    let f = Fixture::new().await;
    let info = enroll_profile(&f).await;
    records(&f, &info);
    for extra in [
        ["--after", "18446744073709551616"],
        ["--after", ""],
        ["--after", "3"],
        ["--wait-seconds", "26"],
        ["--limit", "33"],
    ] {
        assert!(!changes(&f, &extra).await.status.success(), "{extra:?}");
    }
    f.finish().await;
}
