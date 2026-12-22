// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use protocol::enrollment_link::EnrollmentLink;
use server::foundation::NodeDraft;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::process::Stdio;
use tokio::io::AsyncWriteExt;

fn clean(output: &Output) {
    for bytes in [&output.stdout, &output.stderr] {
        let text = String::from_utf8_lossy(bytes);
        for marker in ["ccp_admin_", "ccp_join_", "/join#", "enrollment_link"] {
            assert!(!text.contains(marker), "private data in CLI output");
        }
    }
}

fn failure(output: Output, code: &str) {
    clean(&output);
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let error: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(error["error"], code);
}

fn data(output: Output) -> Value {
    clean(&output);
    let envelope = value(output);
    assert_eq!(envelope["api_version"], 1);
    envelope["data"].clone()
}

impl Fixture {
    fn admin_args(&self) -> Vec<&str> {
        vec![
            "admin",
            "--https-origin",
            &self.https,
            "--instance-id",
            &self.trust.instance_id,
        ]
    }

    async fn admin(&self, args: &[&str]) -> Output {
        let ca = self.root.join("ca.pem");
        let key = self.root.join("invitation.txt");
        let mut command = self.admin_args();
        command.extend([
            "--ca-file",
            ca.to_str().unwrap(),
            "--key-file",
            key.to_str().unwrap(),
        ]);
        command.extend(args);
        self.cli(&command).await
    }

    async fn piped(&self, key: &str, args: &[&str]) -> Output {
        let mut child = tokio::process::Command::new(env!("CARGO_BIN_EXE_client"))
            .args(self.admin_args())
            .arg("--ca-file")
            .arg(self.root.join("ca.pem"))
            .arg("--key-stdin")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(key.as_bytes())
            .await
            .unwrap();
        child.wait_with_output().await.unwrap()
    }
}

#[tokio::test]
async fn access_and_one_time_link_export_follow_workspace_authority() {
    let f = Fixture::new().await;
    let w = &f.setup.workspace_id.to_string();
    f.token_file(f.setup.owner_key.secret());
    let workspaces = data(f.admin(&["workspaces", "--limit", "1"]).await);
    assert_eq!(workspaces["workspaces"][0]["id"], *w);
    let info = data(f.admin(&["inspect", "--workspace-id", w]).await);
    assert_eq!(info["workspace"]["id"], *w);
    assert_eq!(info["workspace"]["archived"], false);
    assert_eq!(
        data(f.admin(&["grants", "--workspace-id", w]).await)["grants"],
        json!([])
    );
    let enrollment = ["invitations", "enrollment", "--workspace-id", w];
    assert_eq!(data(f.admin(&enrollment).await)["phase"], "unused");

    let export = f.root.join("link");
    let mut args = vec![
        "invitations",
        "link",
        "--workspace-id",
        w,
        "--role",
        "read",
        "--confirm",
    ];
    let default = data(f.admin(&args).await);
    assert_eq!(default["max_uses"], 1);
    assert_eq!(data(f.admin(&enrollment).await)["phase"], "closed");
    args.extend([
        "--link-out",
        export.to_str().unwrap(),
        "--mtls-origin",
        &f.mtls,
    ]);
    let issued = data(f.admin(&args).await);
    assert_eq!(issued["workspace_id"], *w);
    assert_eq!(
        fs::metadata(&export).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let uri = fs::read_to_string(&export).unwrap();
    let parsed = EnrollmentLink::parse(uri.trim_end()).unwrap();
    assert_eq!(parsed.target().workspace_id, f.setup.workspace_id);
    assert_eq!(parsed.target().instance_id.to_string(), f.trust.instance_id);
    failure(f.admin(&args).await, "cannot_create_private_link_file");
    assert_eq!(f.count("ccp_invitations"), 2);
    assert!(uri == fs::read_to_string(&export).unwrap());

    let list = ["invitations", "list", "--workspace-id", w, "--limit", "1"];
    let first = data(f.admin(&list).await);
    let mut next = list.to_vec();
    next.extend(["--after", first["next_cursor"].as_str().unwrap()]);
    let last = data(f.admin(&next).await);
    assert!(last["next_cursor"].is_null());
    assert_ne!(first["invitations"], last["invitations"]);
    let id = issued["invitation_id"].as_str().unwrap();
    let revoke = [
        "invitations",
        "revoke",
        "--workspace-id",
        w,
        "--invitation-id",
        id,
        "--confirm",
    ];
    assert_eq!(data(f.admin(&revoke).await), json!({"completed":true}));
    let result = data(f.admin(&list[..4]).await);
    let invitation = result["invitations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["status"]["invitation_id"] == id)
        .unwrap();
    assert_eq!(invitation["role"], "read");
    assert_eq!(invitation["status"]["uses"], 0);
    assert_eq!(invitation["status"]["revoked"], true);
    assert!(!f.profile.exists());
    f.finish().await;
}

#[tokio::test]
async fn guidance_requires_scope_current_revision_and_correct_key() {
    let f = Fixture::new().await;
    let w = &f.setup.workspace_id.to_string();
    let key = f.token_file(f.setup.owner_key.secret());
    let board = f.root.join("board");
    let body = "private draft\n";
    fs::write(&board, body).unwrap();
    let get = ["guidance", "get", "--workspace-id", w];
    let bundle = data(f.admin(&get).await);
    assert_eq!(bundle["workspace"]["revision"], 0);
    let op = Uuid::new_v4().to_string();
    let save = [
        "guidance",
        "save",
        "--text-file",
        board.to_str().unwrap(),
        "--expected-revision",
        "0",
        "--operation-id",
        &op,
        "--confirm",
    ];
    let mut scoped = save.to_vec();
    scoped.extend(["--workspace-id", w]);
    let receipt = data(f.admin(&scoped).await);
    assert_eq!(
        receipt,
        json!({"scope":{"kind":"workspace","workspace_id":w},"operation_id":op,"revision":1})
    );
    assert_eq!(data(f.admin(&scoped).await), receipt);
    let current = data(f.admin(&get).await);
    assert_eq!(current["workspace"]["text"], body);
    assert_eq!(current["global"]["revision"], 0);
    let other = Uuid::new_v4().to_string();
    scoped[7] = &other;
    failure(f.admin(&scoped).await, "content_conflict_reload_state");
    let mut global = save.to_vec();
    global.push("--global");
    failure(f.admin(&global).await, "forbidden");
    let instance = f.setup.instance_key.secret();
    let saved = data(f.piped(instance, &global).await);
    assert_eq!(saved["scope"]["kind"], "global");
    assert_eq!(saved["revision"], 1);
    let global = data(f.piped(instance, &["guidance", "get", "--global"]).await);
    assert_eq!(global["global"]["text"], body);
    assert!(global["workspace"].is_null());
    fs::write(&board, "x".repeat(8193)).unwrap();
    failure(f.admin(&scoped).await, "invalid_text_file");
    scoped[3] = key.to_str().unwrap();
    failure(f.admin(&scoped).await, "sensitive_guidance_refused");
    f.finish().await;
}

#[tokio::test]
async fn shelves_reject_stale_writes_and_verify_live_state_after_replay() {
    let f = Fixture::new().await;
    let w = &f.setup.workspace_id.to_string();
    f.token_file(f.setup.owner_key.secret());
    let shelf = {
        let mut db = f.db();
        let mut store = AccessStore::new(&mut db).unwrap();
        let now = i64::try_from(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        )
        .unwrap();
        let actor = store
            .authenticate_admin_key(f.setup.owner_key.secret(), now)
            .unwrap();
        let draft = NodeDraft {
            name: "test".into(),
            description: "fixture".into(),
        };
        store
            .create_shelf(actor, f.setup.workspace_id, &draft, now)
            .unwrap()
            .id
            .to_string()
    };
    let state = [
        "shelves",
        "state",
        "--workspace-id",
        w,
        "--shelf-id",
        &shelf,
    ];
    let current = data(f.admin(&state).await);
    assert_eq!(current["archived"], false);
    assert_eq!(current["revision"], 1);
    let op = Uuid::new_v4().to_string();
    let archive = [
        "shelves",
        "archive",
        "--workspace-id",
        w,
        "--shelf-id",
        &shelf,
        "--expected-revision",
        "1",
        "--operation-id",
        &op,
        "--confirm",
    ];
    let receipt = data(f.admin(&archive).await);
    assert_eq!(receipt["result"]["archived"], true);
    assert_eq!(receipt["result"]["revision"], 2);
    assert_eq!(data(f.admin(&state).await), receipt["result"]);
    let restore_op = Uuid::new_v4().to_string();
    let mut restore = archive;
    restore[1] = "restore";
    restore[9] = &restore_op;
    failure(f.admin(&restore).await, "content_conflict_reload_state");
    restore[7] = "2";
    let restored = data(f.admin(&restore).await);
    assert_eq!(restored["result"]["archived"], false);
    assert_eq!(restored["result"]["revision"], 3);
    assert_eq!(data(f.admin(&archive).await), receipt);
    assert_eq!(data(f.admin(&state).await), restored["result"]);
    f.finish().await;
}

#[tokio::test]
async fn private_input_and_trust_fail_closed_without_issuing() {
    let f = Fixture::new().await;
    let w = &f.setup.workspace_id.to_string();
    let key = f.token_file(f.setup.owner_key.secret());
    let args = [
        "invitations",
        "link",
        "--workspace-id",
        w,
        "--role",
        "read-write",
        "--confirm",
    ];
    let bad_key = format!("ccp_admin_{}", "a".repeat(64));
    failure(f.piped(&bad_key, &args).await, "unauthorized");
    failure(
        f.piped(&format!("{bad_key}\nextra"), &args).await,
        "invalid_admin_key",
    );
    failure(f.piped(&bad_key.repeat(2), &args).await, "cannot_read_key");
    fs::set_permissions(&key, fs::Permissions::from_mode(0o644)).unwrap();
    failure(f.admin(&args).await, "expected_private_key_file");
    fs::set_permissions(&key, fs::Permissions::from_mode(0o600)).unwrap();
    let moved = f.root.join("protected");
    fs::rename(&key, &moved).unwrap();
    symlink(&moved, &key).unwrap();
    failure(f.admin(&args).await, "expected_private_key_file");
    let other = Fixture::new().await;
    let ca = f.root.join("ca.pem");
    let mut target = f.admin_args();
    target.extend([
        "--ca-file",
        ca.to_str().unwrap(),
        "--key-file",
        moved.to_str().unwrap(),
    ]);
    target.extend(args);
    target[4] = &other.trust.instance_id;
    failure(f.cli(&target).await, "check_connection_ca_and_instance");
    target[2] = &other.https;
    failure(f.cli(&target).await, "check_connection_ca_and_instance");
    for bad in [
        "http://localhost",
        "https://example.org/path",
        "https://user@localhost",
        "https://localhost?query",
    ] {
        target[2] = bad;
        failure(f.cli(&target).await, "invalid_origin_or_ca");
    }
    assert_eq!(f.count("ccp_invitations"), 0);
    assert_eq!(other.count("ccp_invitations"), 0);
    other.finish().await;
    f.finish().await;
}

#[tokio::test]
async fn parser_never_echoes_arguments_or_defaults_to_global() {
    let f = Fixture::new().await;
    let w = &f.setup.workspace_id.to_string();
    for args in [
        vec!["guidance", "get"],
        vec!["guidance", "get", "--workspace-id", w, "--global"],
        vec![
            "guidance",
            "save",
            "--global",
            "--text-file",
            "private",
            "--operation-id",
            w,
            "--confirm",
        ],
        vec![
            "shelves",
            "archive",
            "--workspace-id",
            w,
            "--shelf-id",
            w,
            "--expected-revision",
            "1",
            "--operation-id",
            w,
        ],
        vec![
            "invitations",
            "revoke",
            "--workspace-id",
            w,
            "--invitation-id",
            w,
        ],
        vec!["invitations", "link", "--workspace-id", w, "--role", "read"],
        vec!["invitations", "list", "--workspace-id", w, "--limit", "501"],
        vec!["--key-stdin", "workspaces"],
        vec!["--key", "never-log-this"],
        vec!["inspect", "--workspace-id", "never-log-this"],
    ] {
        let output = f.admin(&args).await;
        assert_eq!(output.status.code(), Some(2));
        assert!(!String::from_utf8_lossy(&output.stderr).contains("never-log-this"));
        failure(output, "invalid_arguments");
    }
    f.finish().await;
}

#[tokio::test]
async fn uncertain_issuance_is_reported_without_disclosing_or_retrying() {
    let f = Fixture::new().await;
    f.token_file(f.setup.owner_key.secret());
    let w = &f.setup.workspace_id.to_string();
    let file = f.root.join("delivery");
    let args = [
        "invitations",
        "link",
        "--workspace-id",
        w,
        "--role",
        "read-write",
        "--link-out",
        file.to_str().unwrap(),
        "--confirm",
    ];
    f.db()
        .execute_batch(
            "CREATE TRIGGER fail_issue BEFORE INSERT ON ccp_invitations
         BEGIN SELECT RAISE(ABORT,'private database error'); END;",
        )
        .unwrap();
    let output = f.admin(&args).await;
    assert!(!String::from_utf8_lossy(&output.stderr).contains("private database error"));
    failure(output, "write_outcome_unknown_verify_before_retry");
    assert_eq!(fs::metadata(&file).unwrap().len(), 0);
    let page = data(f.admin(&["invitations", "list", "--workspace-id", w]).await);
    assert_eq!(page["invitations"], json!([]));
    f.finish().await;
}
