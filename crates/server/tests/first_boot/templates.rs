// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

const PREVIEW: &str = "/api/v1/setup/preview";
const CLAIM: &str = "/api/v1/setup/claim";

fn claim(template: &Value) -> Value {
    json!({"operator":"Sam", "workspace":"Atlas", "template":template})
}

fn assert_empty(f: &Fixture) {
    let db = rusqlite::Connection::open(f.root.join("ccp.sqlite3")).unwrap();
    for table in [
        "ccp_admin_principals",
        "ccp_admin_keys",
        "ccp_workspaces",
        "ccp_content_shelves",
        "ccp_content_books",
        "ccp_content_entries",
        "ccp_content_versions",
        "ccp_guidance_versions",
    ] {
        let count: u64 = db
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0, "{table}");
    }
}

async fn preview(f: &Fixture, template: &Value) -> Value {
    let response = f.post(PREVIEW, template).await;
    assert_eq!(response.status(), 200);
    assert_eq!(response.headers()["cache-control"], "no-store");
    assert!(!response.headers().contains_key("set-cookie"));
    let value = response.json::<Value>().await.unwrap();
    assert_eq!(value["api_version"], 1);
    assert_eq!(value["data"]["name"], template["name"]);
    assert!(value["data"].get("workspace_owner_key").is_none());
    assert!(value["data"].get("instance_admin_key").is_none());
    value["data"].clone()
}

async fn read(f: &Fixture, keys: &Value, path: &str, mut body: Value) -> Value {
    body["workspace_id"] = keys["workspace_id"].clone();
    let response = f
        .client
        .post(format!("{}/api/v1/{path}", f.base))
        .bearer_auth(keys["workspace_owner_key"]["secret"].as_str().unwrap())
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200, "{path}");
    response.json::<Value>().await.unwrap()["data"].clone()
}

// API pages are ordered by UUID, independent of manifest order.
fn named<'a>(page: &'a Value, expected: &Value) -> &'a Value {
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["name"] == expected["name"])
        .unwrap()
}

async fn assert_matches_preview(f: &Fixture, keys: &Value, plan: &Value) {
    let shelves = read(f, keys, "content/shelves/list", json!({})).await;
    let expected = &plan["shelves"][0];
    assert_eq!(shelves["items"].as_array().unwrap().len(), 1);
    let shelf = named(&shelves, expected);
    assert_eq!(shelf["description"], expected["description"]);
    assert_eq!(shelf["created_by"]["id"], keys["principal_id"]);
    let books = read(
        f,
        keys,
        "content/books/list",
        json!({"shelf_id":shelf["id"]}),
    )
    .await;
    let expected_books = expected["books"].as_array().unwrap();
    assert_eq!(
        books["items"].as_array().unwrap().len(),
        expected_books.len()
    );
    for planned in expected_books {
        let book = named(&books, planned);
        assert_eq!(book["description"], planned["description"]);
        assert_eq!(book["created_by"]["id"], keys["principal_id"]);
        let entries = read(
            f,
            keys,
            "content/entries/list",
            json!({"book_id":book["id"],"archived":false}),
        )
        .await;
        let seeds = planned["seed_entries"].as_array().unwrap();
        assert_eq!(entries["items"].as_array().unwrap().len(), seeds.len());
        for seed in seeds {
            let entry = named(&entries, seed);
            let snapshot = read(
                f,
                keys,
                "content/entries/get",
                json!({"entry_id":entry["id"]}),
            )
            .await;
            assert_eq!(snapshot["revision"]["revision"], 1);
            for field in ["text", "description", "labels"] {
                assert_eq!(snapshot["content"][field], seed[field]);
            }
        }
    }
    let guidance = read(f, keys, "guidance/get", json!({})).await;
    for scope in ["global", "workspace"] {
        assert_eq!(guidance[scope]["revision"], 0);
        assert_eq!(guidance[scope]["text"], "");
    }
}

#[tokio::test]
async fn previews_are_read_only_and_only_the_claimed_plan_survives_restart() {
    let f = Fixture::start(root(), Vec::new()).await;
    let review = preview(&f, &json!({"name":"code-review"})).await;
    assert_eq!(review["shelves"][0]["name"], "code-review: current changes");
    let climb = preview(
        &f,
        &json!({"name":"hill-climbing","variables":{"objective":"latency"}}),
    )
    .await;
    assert_eq!(climb["shelves"][0]["name"], "hill-climb: latency");
    let template = json!({"name":"research-handoff","variables":{"topic":"Squid biology"}});
    let plan = preview(&f, &template).await;
    assert_eq!(plan["shelves"].as_array().unwrap().len(), 1);
    let shelf = &plan["shelves"][0];
    assert_eq!(shelf["name"], "research: Squid biology");
    assert_eq!(shelf["books"].as_array().unwrap().len(), 6);
    let notes = &shelf["books"][0]["seed_entries"];
    assert_eq!(notes[0]["labels"], json!(["state:open"]));
    assert!(notes[0]["text"].as_str().unwrap().contains("Squid biology"));
    assert_eq!(notes[1]["name"], "Guidance draft");
    assert!(notes[1]["text"].as_str().unwrap().contains("Squid biology"));
    f.assert_pending().await;
    assert_empty(&f);

    let body = claim(&template);
    let response = f.post(CLAIM, &body).await;
    assert_eq!(response.status(), 200);
    let keys = response.json::<Value>().await.unwrap()["data"].clone();
    assert_eq!(f.post(PREVIEW, &template).await.status(), 409);
    assert_eq!(f.post(CLAIM, &body).await.status(), 409);
    let (directory, _) = f.stop().await;
    let f = Fixture::start(directory, Vec::new()).await;
    f.assert_complete().await;
    assert_eq!(f.post(PREVIEW, &template).await.status(), 409);
    assert_matches_preview(&f, &keys, &plan).await;
    let (directory, _) = f.stop().await;
    std::fs::remove_dir_all(directory).unwrap();
}

#[tokio::test]
async fn rejected_templates_leave_setup_available_for_a_blank_workspace() {
    let f = Fixture::start(root(), Vec::new()).await;
    for template in [
        json!(null),
        json!(["code-review", {}]),
        json!({"name":"unknown"}),
        json!({"name":"code-review","manifest":{}}),
        json!({"name":"hill-climbing"}),
        json!({"name":"hill-climbing","variables":{"objective":"   "}}),
        json!({"name":"research-handoff","variables":{"topic":"é".repeat(128)}}),
        json!({"name":"code-review","variables":{"scope":42}}),
        json!({"name":"code-review","variables":{"unknown":"value"}}),
    ] {
        for (path, body) in [(PREVIEW, template.clone()), (CLAIM, claim(&template))] {
            let response = f.post(path, &body).await;
            assert_eq!(response.status(), 400, "{path} {template}");
            assert_eq!(
                response.json::<Value>().await.unwrap()["error"]["code"],
                "invalid_request"
            );
        }
    }
    // Looking at a valid template must not implicitly select it for a later blank claim.
    preview(&f, &json!({"name":"code-review"})).await;
    f.assert_pending().await;
    assert_empty(&f);
    let body = json!({"operator":"Sam","workspace":"Atlas"});
    let response = f.post(CLAIM, &body).await;
    assert_eq!(response.status(), 200);
    let keys = response.json::<Value>().await.unwrap()["data"].clone();
    let shelves = read(&f, &keys, "content/shelves/list", json!({})).await;
    assert_eq!(shelves["items"], json!([]));
    let (directory, _) = f.stop().await;
    std::fs::remove_dir_all(directory).unwrap();
}
