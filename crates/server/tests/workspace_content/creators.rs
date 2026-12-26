// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn node_creators_are_visible_to_other_readers_only_within_workspace() {
    let f = Fixture::new().await;
    let writer = enrolled(&f, "read_write").await;
    let reader = enrolled(&f, "read").await;
    let key = f.setup.owner_key.secret();
    let workspace = f.setup.workspace_id.to_string();
    let label = "é".repeat(128);
    let client = writer.identity["client_id"].as_str().unwrap();
    let author = json!({
        "kind":"client", "id":client, "name":format!("client-{}", client.replace('-', "")),
        "agent":label
    });
    let operator = json!({
        "kind":"admin", "id":f.setup.owner_key.principal_id.to_string(),
        "name":"operator", "agent":label
    });
    let shelf = call(
        &f,
        &writer,
        "shelves/create",
        &json!({
            "workspace_id":workspace, "name":"notes", "description":"", "agent":label
        }),
        200,
    )
    .await;
    let shelf_id = &shelf["data"]["id"];
    let book = admin(&f, key, "books/create", &json!({
        "workspace_id":workspace, "shelf_id":shelf_id, "name":"book", "description":"", "agent":label
    }), 200).await;
    let other = f.second();
    let shelves = json!({"workspace_id":workspace});
    let books = json!({"workspace_id":workspace, "shelf_id":shelf_id});
    for (kind, created, list, expected) in [
        ("shelves", &shelf, &shelves, &author),
        ("books", &book, &books, &operator),
    ] {
        assert_eq!(&created["data"]["created_by"], expected);
        let target = json!({"workspace_id":workspace,"node_id":created["data"]["id"]});
        let path = format!("{kind}/get");
        let fetched = call(&f, &reader, &path, &target, 200).await;
        assert_eq!(&fetched["data"]["created_by"], expected);
        let page = call(&f, &reader, &format!("{kind}/list"), list, 200).await;
        assert_eq!(&page["data"]["items"][0]["created_by"], expected);
        code(
            &admin(&f, other.owner_key.secret(), &path, &target, 403).await,
            "forbidden",
        );
    }
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn node_create_accepts_legacy_inputs_but_rejects_creator_claims_and_long_agents() {
    let f = Fixture::new().await;
    let writer = enrolled(&f, "read_write").await;
    let (shelf, book) = hierarchy(&f, &writer).await;
    let body =
        json!({"workspace_id":f.setup.workspace_id.to_string(),"name":"new","description":""});
    for (path, node) in [("shelves/create", &shelf), ("books/create", &book)] {
        assert_eq!(node["created_by"]["id"], writer.identity["client_id"]);
        assert!(node["created_by"]["agent"].is_null());
        let mut request = body.clone();
        if path == "books/create" {
            request["shelf_id"] = shelf["id"].clone();
        }
        for (field, value) in [
            (
                "created_by",
                json!({"kind":"admin","id":f.setup.owner_key.principal_id.to_string(),"name":"operator"}),
            ),
            ("agent", json!(format!("{}x", "é".repeat(128)))),
            ("agent", json!(42)),
        ] {
            let mut invalid = request.clone();
            invalid[field] = value;
            code(
                &call(&f, &writer, path, &invalid, 400).await,
                "invalid_request",
            );
        }
    }
    f.finish().await;
}
