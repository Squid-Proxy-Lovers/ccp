// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

async fn apply(f: &Fixture, options: &[&str]) -> Output {
    let ws = f.setup.workspace_id.to_string();
    let mut args = vec![
        "workspace",
        "template",
        "apply",
        "--profile",
        f.profile.to_str().unwrap(),
        "--workspace",
        &ws,
    ];
    args.extend_from_slice(options);
    f.cli(&args).await
}

fn pending(f: &Fixture) -> Option<String> {
    WorkspaceProfile::open(&f.profile)
        .unwrap()
        .pending_entry_operation()
        .map(|p| p.operation_id)
}

fn profile_sql(f: &Fixture, sql: &str) {
    Connection::open(f.profile.join("workspace-profile.sqlite3"))
        .unwrap()
        .execute_batch(sql)
        .unwrap();
}

fn counts(f: &Fixture, expected: [i64; 3]) {
    assert_eq!(
        [
            "ccp_content_shelves",
            "ccp_content_books",
            "ccp_content_entries"
        ]
        .map(|t| f.count(t)),
        expected
    );
    assert_eq!(f.count("ccp_guidance_operations"), 0);
    assert_eq!(f.count("ccp_guidance_versions"), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn catalog_and_dry_run_are_offline_with_a_full_draft_and_no_profile() {
    let f = Fixture::new().await;
    let catalog = value(f.cli(&["workspace", "template", "list"]).await);
    assert_eq!(catalog["templates"].as_array().unwrap().len(), 3);
    let manifest = value(
        f.cli(&["workspace", "template", "show", "hill-climbing"])
            .await,
    );
    assert_eq!(manifest["version"], 1);
    assert_eq!(manifest["shelves"][0]["name"], "hill-climb: {{objective}}");
    let path = f.root.join("custom.json");
    fs::write(&path, manifest.to_string()).unwrap();
    let preview = value(
        apply(
            &f,
            &[
                "--file",
                path.to_str().unwrap(),
                "--dry-run",
                "--var",
                "objective=latency",
                "--var",
                "noise_floor=5 ms",
                "--var",
                "eval_command=bench --mode=x",
                "--shelf-name",
                "measurements",
            ],
        )
        .await,
    );
    assert_eq!(preview["workspace_id"], f.setup.workspace_id.to_string());
    assert_eq!(preview["dry_run"], true);
    let shelf = &preview["plan"]["shelves"][0];
    assert_eq!(shelf["name"], "measurements");
    assert_eq!(shelf["books"].as_array().unwrap().len(), 7);
    let seeds = &shelf["books"][0]["seed_entries"];
    let objective = seeds[0]["text"].as_str().unwrap();
    assert!(objective.contains("bench --mode=x") && objective.contains("5 ms"));
    assert_eq!(seeds[1]["name"], "Guidance draft");
    assert!(seeds[1]["text"].as_str().unwrap().contains("latency"));
    for args in [
        vec!["hill-climbing", "--dry-run"],
        vec![
            "code-review",
            "--var",
            "scope=x",
            "--var",
            "scope=y",
            "--dry-run",
        ],
        vec!["--file", path.to_str().unwrap(), "code-review", "--dry-run"],
    ] {
        assert!(!apply(&f, &args).await.status.success());
    }
    assert!(!f.profile.exists());
    counts(&f, [0, 0, 0]);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn resume_after_commit_finishes_visible_pending_seed_and_only_fills_missing_books() {
    let f = Fixture::new().await;
    let info = enroll_profile(&f).await;
    profile_sql(
        &f,
        "CREATE TRIGGER interrupt BEFORE UPDATE ON content_state WHEN NEW.pending IS NULL AND OLD.last IS NOT NULL BEGIN SELECT RAISE(ABORT,'fixture'); END;",
    );
    let args = ["hill-climbing", "--var", "objective=latency"];
    let failure = apply(&f, &args).await;
    assert!(!failure.status.success());
    assert!(String::from_utf8_lossy(&failure.stderr).contains("3 completed steps"));
    counts(&f, [1, 1, 2]);
    let original = pending(&f).unwrap();
    profile_sql(&f, "DROP TRIGGER interrupt");
    // The pending draft itself is identical. A change elsewhere in the
    // rendered plan must still refuse it, including when already visible.
    let changed = apply(
        &f,
        &[
            "hill-climbing",
            "--var",
            "objective=latency",
            "--var",
            "noise_floor=10",
        ],
    )
    .await;
    assert!(!changed.status.success());
    assert_eq!(pending(&f).as_ref(), Some(&original));
    counts(&f, [1, 1, 2]);
    let report = value(apply(&f, &args).await);
    assert!(pending(&f).is_none());
    assert!(report["guidance"].as_str().unwrap().contains("owner"));
    let steps = report["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 16);
    assert!(steps[..3].iter().all(|s| s["outcome"] == "reused"));
    assert_eq!(steps[3]["outcome"], "resumed");
    assert_eq!(steps[3]["name"], "Guidance draft");
    assert!(steps[4..].iter().all(|s| s["outcome"] == "created"));
    let draft_id = steps[3]["id"].as_str().unwrap();
    let draft = WorkspaceProfile::open(&f.profile)
        .unwrap()
        .content_entry(&api::EntryTarget {
            workspace_id: f.setup.workspace_id.to_string(),
            entry_id: draft_id.into(),
            revision: None,
        })
        .await
        .unwrap();
    assert!(draft.content.text.contains("dead-ends"));
    assert_eq!(draft.entry.owner_client_id, info.client_id);
    assert_eq!(draft.entry.book_id, steps[1]["id"]);
    let again = value(apply(&f, &args).await);
    for (old, new) in steps.iter().zip(again["steps"].as_array().unwrap()) {
        assert_eq!(old["id"], new["id"]);
        assert_eq!(new["outcome"], "reused");
    }
    counts(&f, [1, 7, 8]);
    assert_eq!(f.count("ccp_content_operations"), 8);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn lost_precommit_request_replays_the_original_uuid_and_cancellation_allows_new_attempt() {
    let f = Fixture::new().await;
    enroll_profile(&f).await;
    let trigger = "CREATE TRIGGER fail_seed BEFORE INSERT ON ccp_content_entries BEGIN SELECT RAISE(ABORT,'unavailable'); END;";
    f.db().execute_batch(trigger).unwrap();
    f.db().execute_batch("CREATE TRIGGER fail_cancel BEFORE INSERT ON ccp_content_cancellations BEGIN SELECT RAISE(ABORT,'unavailable'); END;").unwrap();
    let args = ["code-review"];
    assert!(!apply(&f, &args).await.status.success());
    let original = pending(&f).unwrap();
    counts(&f, [1, 1, 0]);
    f.db()
        .execute_batch("DROP TRIGGER fail_cancel; DROP TRIGGER fail_seed;")
        .unwrap();
    let report = value(apply(&f, &args).await);
    assert_eq!(report["steps"][2]["outcome"], "resumed");
    let operation: String = f
        .db()
        .query_row(
            "SELECT operation_id FROM ccp_content_operations WHERE entry_id=?1",
            [report["steps"][2]["id"].as_str().unwrap()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(operation, original);
    counts(&f, [1, 6, 7]);
    assert_eq!(f.count("ccp_content_operations"), 7);

    let other = ["code-review", "--shelf-name", "another"];
    f.db().execute_batch(trigger).unwrap();
    assert!(!apply(&f, &other).await.status.success());
    assert!(pending(&f).is_none());
    assert_eq!(f.count("ccp_content_cancellations"), 1);
    f.db().execute_batch("DROP TRIGGER fail_seed").unwrap();
    let report = value(apply(&f, &other).await);
    assert_eq!(report["steps"][2]["outcome"], "created");
    counts(&f, [2, 12, 14]);
    assert_eq!(f.count("ccp_content_operations"), 14);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn same_names_are_parent_scoped_and_changed_entries_are_preserved_without_append_or_revision()
{
    let f = Fixture::new().await;
    let info = enroll_profile(&f).await;
    let original = records(&f, &info);
    let book = json!({"name":"notes","seed_entries":[{"name":"entry","text":"new"}]});
    let layout = json!({"name":"notes","version":1,"description":"test","shelves":[
        {"name":"notes","books":[book,{"name":"Notes","seed_entries":[{"name":"entry","text":"other"}]}]},
        {"name":"Notes","books":[book]}
    ]});
    let file = private_invitation(&f, "notes.json", &layout.to_string());
    let args = ["--file", file.to_str().unwrap()];
    let report = value(apply(&f, &args).await);
    let steps = &report["steps"];
    for (index, id) in [&original.shelf, &original.book, &original.entry]
        .iter()
        .enumerate()
    {
        assert_eq!(steps[index]["id"].as_str().unwrap(), id.as_str());
        assert_eq!(steps[index]["outcome"], "preserved");
    }
    assert_eq!(steps[4]["parent_id"], steps[3]["id"]);
    assert_eq!(steps[7]["parent_id"], steps[6]["id"]);
    assert_ne!(steps[4]["id"], steps[7]["id"]);
    let snapshot = WorkspaceProfile::open(&f.profile)
        .unwrap()
        .content_entry(&entry_request(&f, &original))
        .await
        .unwrap();
    assert_eq!(snapshot.entry.revision, 2);
    assert_eq!(snapshot.content.text, "original+contribution");
    let again = value(apply(&f, &args).await);
    assert!(
        again["steps"].as_array().unwrap()[3..]
            .iter()
            .all(|s| s["outcome"] == "reused")
    );
    counts(&f, [2, 3, 3]);
    assert_eq!(f.count("ccp_content_operations"), 4);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn exact_active_names_on_later_pages_are_found_at_every_level() {
    let f = Fixture::new().await;
    let info = enroll_profile(&f).await;
    let actor = Actor::Credential(Uuid::parse_str(info.credential_id.as_ref().unwrap()).unwrap());
    let ws = f.setup.workspace_id;
    let mut db = f.db();
    let mut store = AccessStore::new(&mut db).unwrap();
    let draft = |i: i32| NodeDraft {
        name: format!("record-{i}"),
        description: String::new(),
    };
    // IDs are assigned randomly. Pick the last sibling by UUID so every
    // exact match is guaranteed to fall beyond the first 32-row page.
    let shelf = (0..33)
        .map(|i| store.create_shelf(actor, ws, &draft(i), clock()).unwrap())
        .max_by_key(|s| s.id)
        .unwrap();
    let book = (0..33)
        .map(|i| {
            store
                .create_book(actor, ws, shelf.id, &draft(i), clock())
                .unwrap()
        })
        .max_by_key(|b| b.id)
        .unwrap();
    let (entry, name) = (0..33)
        .map(|i| {
            let name = draft(i).name;
            let change = EntryChange::Create {
                book_id: book.id,
                name: name.clone(),
                content: EntryContent {
                    text: "sample".into(),
                    description: String::new(),
                    labels: vec!["a".into(), "b".into()],
                },
            };
            let receipt = store
                .mutate_entry(
                    actor,
                    ws,
                    &EntryMutation {
                        operation_id: Uuid::new_v4(),
                        agent: None,
                        change,
                    },
                    clock(),
                )
                .unwrap();
            (receipt.entry_id, name)
        })
        .max()
        .unwrap();
    let layout = json!({"version":1,"name":"pages","description":"test","shelves":[
        {"name":shelf.name,"books":[{"name":book.name,"seed_entries":[
            {"name":name,"text":"sample","labels":["b","a"]}
        ]}]}
    ]});
    let path = private_invitation(&f, "pages.json", &layout.to_string());
    let args = ["--file", path.to_str().unwrap()];
    let report = value(apply(&f, &args).await);
    for (i, id) in [shelf.id, book.id, entry].iter().enumerate() {
        assert_eq!(report["steps"][i]["id"], id.to_string());
    }
    assert_eq!(report["steps"][2]["outcome"], "preserved");
    counts(&f, [33, 33, 33]);
    store
        .mutate_entry(
            actor,
            ws,
            &EntryMutation {
                operation_id: Uuid::new_v4(),
                agent: None,
                change: EntryChange::Archive {
                    id: entry,
                    expected_revision: 1,
                },
            },
            clock(),
        )
        .unwrap();
    let fresh = value(apply(&f, &args).await);
    assert_eq!(fresh["steps"][2]["outcome"], "created");
    assert_ne!(fresh["steps"][2]["id"], entry.to_string());
    counts(&f, [33, 33, 34]);
    drop(db);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn full_validation_precedes_writes_and_read_only_grants_cannot_create_layouts() {
    let f = Fixture::new().await;
    enroll_profile(&f).await;
    let invalid = json!({"name":"custom","version":1,"description":"test","shelves":[
        {"name":"first","books":[{"name":"notes"}]},
        {"name":"second","books":[{"name":"notes","seed_entries":[
            {"name":"one","text":"PRIVATE_BODY"},
            {"name":" one ","text":"collision"}
        ]}]}
    ]});
    let path = private_invitation(&f, "invalid.json", &invalid.to_string());
    let result = apply(&f, &["--file", path.to_str().unwrap()]).await;
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    let error = String::from_utf8_lossy(&result.stderr);
    assert!(error.contains("duplicate") && !error.contains("PRIVATE_BODY"));
    counts(&f, [0, 0, 0]);
    f.db()
        .execute_batch("UPDATE ccp_grants SET role='read'")
        .unwrap();
    assert!(!apply(&f, &["research-handoff"]).await.status.success());
    assert!(pending(&f).is_none());
    counts(&f, [0, 0, 0]);
    f.finish().await;
}
