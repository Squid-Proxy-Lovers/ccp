// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

const PREVIEW: &str = "/api/v1/admin/workspaces/template-preview";
const APPLY: &str = "/api/v1/admin/workspaces/template-apply";

fn counts(f: &Fixture) -> Vec<i64> {
    let db = f.db();
    let mut rows = management_counts(f);
    for table in [
        "ccp_content_shelves",
        "ccp_shelf_lifecycle",
        "ccp_content_books",
        "ccp_content_entries",
        "ccp_content_versions",
        "ccp_content_operations",
        "ccp_guidance_versions",
    ] {
        rows.push(
            db.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .unwrap(),
        );
    }
    rows
}

fn check_written(f: &Fixture, result: &Value, shelf: &Value) {
    assert_eq!(result["workspace_id"], f.setup.workspace_id.to_string());
    let db = f.db();
    let mut query = db
        .prepare(
            "SELECT v.content_json FROM ccp_content_shelves s
         JOIN ccp_content_books b ON b.shelf_id=s.id
         JOIN ccp_content_entries e ON e.book_id=b.id
         JOIN ccp_content_versions v ON v.entry_id=e.id AND v.revision=1
         WHERE s.id=?1 AND s.workspace_id=?2 AND s.name=?3 AND b.name=?4 AND e.name=?5
         AND v.admin_principal_id=?6 AND e.owner_client_id IS NULL",
        )
        .unwrap();
    for book in shelf["books"].as_array().unwrap() {
        for seed in book["seed_entries"].as_array().unwrap() {
            let content: String = query
                .query_row(
                    rusqlite::params![
                        result["shelf_id"].as_str().unwrap(),
                        result["workspace_id"].as_str().unwrap(),
                        shelf["name"].as_str().unwrap(),
                        book["name"].as_str().unwrap(),
                        seed["name"].as_str().unwrap(),
                        f.setup.owner_key.principal_id.to_string()
                    ],
                    |r| r.get(0),
                )
                .unwrap();
            let saved: Value = serde_json::from_str(&content).unwrap();
            for field in ["text", "description", "labels"] {
                assert_eq!(saved[field], seed[field]);
            }
        }
    }
}

#[tokio::test]
async fn all_builtins_match_the_read_only_preview_and_preserve_grants_and_guidance() {
    let f = Fixture::new().await;
    let _client = f.enroll().await;
    let owner = f.setup.owner_key.secret();
    let workspace = f.setup.workspace_id;
    let grants = grant_page(&f, owner, workspace, None, 10, 200).await;
    let (cookie, session) = login(&f, owner, None).await;
    let csrf = session["csrf_token"].as_str().unwrap();
    for (name, variables, rendered) in [
        ("code-review", json!({}), "code-review: current changes"),
        (
            "hill-climbing",
            json!({"objective":"latency", "runs":"5"}),
            "hill-climb: latency",
        ),
        (
            "research-handoff",
            json!({"topic":"Atlas"}),
            "research: Atlas",
        ),
    ] {
        let mut body =
            json!({"workspace_id": workspace.to_string(), "name": name, "variables":variables});
        let before = counts(&f);
        let reply = post(&f, &cookie, csrf, PREVIEW, &body, 200).await;
        let plan = &reply["data"];
        assert_eq!(counts(&f), before);
        assert_eq!(plan["workspace_id"], body["workspace_id"]);
        assert_eq!(plan["name"], name);
        assert_eq!(plan["version"], 1);
        let shelf = &plan["shelves"][0];
        assert_eq!(shelf["name"], rendered);
        assert_eq!(
            shelf["books"][0]["seed_entries"][1]["name"],
            "Guidance draft"
        );
        body["expected_preview"] = plan["expected_preview"].clone();
        let saved = post(&f, &cookie, csrf, APPLY, &body, 200).await;
        check_written(&f, &saved["data"], shelf);
    }
    assert_eq!(
        grants,
        grant_page(&f, owner, workspace, None, 10, 200).await
    );
    let authored: i64 = f
        .db()
        .query_row(
            "SELECT COUNT(*) FROM ccp_access_audit WHERE actor_kind='admin'
         AND actor_id=?1 AND admin_key_id=?2 AND workspace_id=?3
         AND action IN ('create_shelf','create_book','create_entry')",
            [
                f.setup.owner_key.principal_id.to_string(),
                f.setup.owner_key.id.to_string(),
                workspace.to_string(),
            ],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(authored, 3 + 19 + 22);
    assert_eq!(counts(&f).last(), Some(&0));
    f.finish().await;
}

#[tokio::test]
async fn apply_rechecks_permissions_scope_and_the_reviewed_rendering() {
    let f = Fixture::new().await;
    let workspace = f.setup.workspace_id.to_string();
    let owner = f.setup.owner_key.secret();
    let member = team_member(&f, "reviewer").await;
    let (cookie, session) = login(&f, member["secret"].as_str().unwrap(), None).await;
    let csrf = session["csrf_token"].as_str().unwrap();
    let body = json!({"workspace_id":workspace, "name":"hill-climbing", "variables":{"objective":"speed"}});
    let plan = post(&f, &cookie, csrf, PREVIEW, &body, 200).await;
    let mut apply = body.clone();
    apply["expected_preview"] = plan["data"]["expected_preview"].clone();
    let other = f.second();
    let before = counts(&f);
    for (path, request) in [(PREVIEW, &body), (APPLY, &apply)] {
        public_action(&f, path, request, 401).await;
        post(&f, &cookie, "wrong", path, request, 403).await;
        admin_action(&f, f.setup.instance_key.secret(), path, request, 403).await;
        let mut changed = request.clone();
        changed["workspace_id"] = json!(other.workspace_id.to_string());
        post(&f, &cookie, csrf, path, &changed, 403).await;
        changed = request.clone();
        changed["shelves"] = plan["data"]["shelves"].clone();
        post(&f, &cookie, csrf, path, &changed, 400).await;
        changed = request.clone();
        changed["name"] = json!("custom.json");
        post(&f, &cookie, csrf, path, &changed, 400).await;
    }
    post(&f, &cookie, csrf, APPLY, &body, 400).await;
    admin_action(&f, owner, APPLY, &apply, 409).await;
    let mut changed = apply.clone();
    changed["variables"]["runs"] = json!("10");
    post(&f, &cookie, csrf, APPLY, &changed, 409).await;
    assert_eq!(counts(&f), before);

    admin_action(
        &f,
        owner,
        "/api/v1/admin/team/permissions",
        &json!({
            "workspace_id":workspace, "principal_id":member["principal_id"],
            "expected_permissions":null, "permissions":["create_shelf","create_book"]
        }),
        200,
    )
    .await;
    let before = counts(&f);
    post(&f, &cookie, csrf, PREVIEW, &body, 403).await;
    post(&f, &cookie, csrf, APPLY, &apply, 403).await;
    assert_eq!(counts(&f), before);
    f.finish().await;
}

#[tokio::test]
async fn a_late_write_failure_rolls_back_and_delayed_duplicates_never_recreate_archived_shelves() {
    let f = Fixture::new().await;
    let owner = f.setup.owner_key.secret();
    let body = json!({"workspace_id":f.setup.workspace_id.to_string(), "name":"code-review"});
    let plan = admin_action(&f, owner, PREVIEW, &body, 200).await;
    let mut apply = body.clone();
    apply["expected_preview"] = plan["expected_preview"].clone();
    let before = counts(&f);
    f.db()
        .execute_batch(
            "CREATE TRIGGER fail_late_seed BEFORE INSERT ON ccp_content_versions
         WHEN (SELECT COUNT(*) FROM ccp_content_versions) = 5
         BEGIN SELECT RAISE(ABORT, 'seed failure'); END;",
        )
        .unwrap();
    admin_action(&f, owner, APPLY, &apply, 503).await;
    assert_eq!(before, counts(&f));
    f.db().execute_batch("DROP TRIGGER fail_late_seed").unwrap();

    let created = admin_action(&f, owner, APPLY, &apply, 200).await;
    let before = counts(&f);
    admin_action(&f, owner, APPLY, &apply, 409).await;
    admin_action(&f, owner, PREVIEW, &body, 409).await;
    assert_eq!(before, counts(&f));
    admin_action(
        &f,
        owner,
        "/api/v1/admin/content/shelves/transition",
        &json!({
            "workspace_id":body["workspace_id"], "shelf_id":created["shelf_id"],
            "operation_id":Uuid::new_v4().to_string(), "expected_revision":1, "archived":true
        }),
        200,
    )
    .await;
    let before = counts(&f);
    admin_action(&f, owner, APPLY, &apply, 409).await;
    let fresh = admin_action(&f, owner, PREVIEW, &body, 200).await;
    assert_ne!(fresh["expected_preview"], plan["expected_preview"]);
    assert_eq!(before, counts(&f));
    f.finish().await;
}
