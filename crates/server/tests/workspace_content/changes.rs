// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use std::time::Instant;

fn page(f: &Fixture, after: impl Into<Option<u64>>, wait: u16) -> Value {
    json!({"workspace_id":f.setup.workspace_id.to_string(),"after":after.into().map(|n| n.to_string()),"limit":null,"wait_seconds":wait})
}

fn append(f: &Fixture, entry: &Value, revision: u64) -> Value {
    mutation(
        f,
        json!({"action":"append","entry_id":entry,"expected_revision":revision,"text":"PRIVATE_BODY"}),
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_held_request_answers_as_soon_as_another_client_writes() {
    let f = Fixture::new().await;
    let writer = enrolled(&f, "read_write").await;
    let reader = enrolled(&f, "read").await;
    let (_, book) = hierarchy(&f, &writer).await;
    let start = call(&f, &reader, "changes", &page(&f, None, 4), 200).await;
    assert_eq!(start["data"], json!({"items":[],"next":"0"}));

    let write = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let create = create_entry(&f, &book["id"], "entry", "PRIVATE_BODY");
        let made = call(&f, &writer, "entries/mutate", &create, 200).await;
        (made, Instant::now())
    };
    let wait = page(&f, 0, 4);
    let read = async {
        let answer = call(&f, &reader, "changes", &wait, 200).await;
        (answer, Instant::now())
    };
    let ((made, written), (answer, received)) = tokio::join!(write, read);
    assert!(received.saturating_duration_since(written) < Duration::from_secs(1));
    let next = answer["data"]["next"].as_str().unwrap();
    assert!(next.starts_with("1-"));
    let item = &answer["data"]["items"][0];
    assert_eq!(item["entry_id"], made["data"]["entry_id"]);
    assert_eq!(item["book_id"], book["id"]);
    assert_eq!(
        (&item["sequence"], &item["name"]),
        (&json!(1), &json!("entry"))
    );
    assert_eq!(item["revision"]["client_id"], writer.identity["client_id"]);
    assert!(!answer.to_string().contains("PRIVATE_BODY"));

    // An administrator reads the same list with a key.
    let key = f.setup.owner_key.secret();
    assert_eq!(admin(&f, key, "changes", &wait, 200).await, answer);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_held_request_ends_empty_and_ignores_other_workspaces() {
    let f = Fixture::new().await;
    let writer = enrolled(&f, "read_write").await;
    let (_, book) = hierarchy(&f, &writer).await;
    let second = f.second();
    let elsewhere = async {
        let key = second.owner_key.secret();
        let id = second.workspace_id.to_string();
        let shelf = admin(
            &f,
            key,
            "shelves/create",
            &json!({"workspace_id":id,"name":"s","description":""}),
            200,
        )
        .await;
        let book = admin(
            &f,
            key,
            "books/create",
            &json!({"workspace_id":id,"shelf_id":shelf["data"]["id"],"name":"b","description":""}),
            200,
        )
        .await;
        let mut create = create_entry(&f, &book["data"]["id"], "entry", "x");
        create["workspace_id"] = json!(id);
        admin(&f, key, "entries/mutate", &create, 200).await;
    };
    let began = Instant::now();
    let wait = page(&f, 0, 2);
    let (answer, ()) = tokio::join!(call(&f, &writer, "changes", &wait, 200), elsewhere);
    assert!(began.elapsed() >= Duration::from_secs(2));
    assert_eq!(answer["data"], json!({"items":[],"next":"0"}));

    // Without a wait, and when there is something to tell, it answers at once.
    let create = create_entry(&f, &book["id"], "entry", "x");
    call(&f, &writer, "entries/mutate", &create, 200).await;
    let began = Instant::now();
    call(&f, &writer, "changes", &page(&f, 1, 0), 200).await;
    call(&f, &writer, "changes", &page(&f, 0, 4), 200).await;
    assert!(began.elapsed() < Duration::from_secs(1));
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn access_is_checked_again_after_the_wait() {
    let f = Fixture::new().await;
    let writer = enrolled(&f, "read_write").await;
    let reader = enrolled(&f, "read").await;
    let (_, book) = hierarchy(&f, &writer).await;
    let revoke_and_write = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        f.db()
            .execute(
                "UPDATE ccp_grants SET revoked_at=?1 WHERE client_id=?2",
                rusqlite::params![now(), reader.identity["client_id"].as_str().unwrap()],
            )
            .unwrap();
        let create = create_entry(&f, &book["id"], "entry", "x");
        call(&f, &writer, "entries/mutate", &create, 200).await;
    };
    let wait = page(&f, 0, 4);
    let (answer, ()) = tokio::join!(call(&f, &reader, "changes", &wait, 403), revoke_and_write);
    code(&answer, "forbidden");
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn requests_for_changes_are_checked() {
    let f = Fixture::new().await;
    let user = enrolled(&f, "read_write").await;
    let (_, book) = hierarchy(&f, &user).await;
    let create = create_entry(&f, &book["id"], "entry", "x");
    let made = call(&f, &user, "entries/mutate", &create, 200).await;
    call(
        &f,
        &user,
        "entries/mutate",
        &append(&f, &made["data"]["entry_id"], 1),
        200,
    )
    .await;
    let mut unknown = page(&f, 0, 0);
    unknown["cursor"] = json!(1);
    let mut limit = page(&f, 0, 0);
    limit["limit"] = json!(33);
    let mut position = page(&f, 0, 0);
    position["after"] = json!("1-x");
    for bad in [unknown, limit, position, page(&f, 0, 26)] {
        call(&f, &user, "changes", &bad, 400).await;
    }
    // Positions that were never given out: the list is not the one read before.
    let mut replaced = page(&f, 0, 4);
    replaced["after"] = json!("1-0123456789abcdef");
    for unknown in [page(&f, 3, 4), replaced] {
        let answer = call(&f, &user, "changes", &unknown, 409).await;
        code(&answer, "content_conflict");
    }
    let mut other = page(&f, 0, 0);
    other["workspace_id"] = json!(Uuid::new_v4().to_string());
    code(&call(&f, &user, "changes", &other, 403).await, "forbidden");

    let mut part = page(&f, 0, 4);
    part["limit"] = json!(1);
    let first = call(&f, &user, "changes", &part, 200).await;
    assert_eq!(first["data"]["items"].as_array().unwrap().len(), 1);
    part["after"] = first["data"]["next"].clone();
    let rest = call(&f, &user, "changes", &part, 200).await;
    assert_eq!(rest["data"]["items"][0]["revision"]["action"], "append");
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn waiting_requests_leave_room_for_others_and_end_with_their_client_or_the_server() {
    let f = Fixture::new().await;
    let user = enrolled(&f, "read").await;
    let wait = page(&f, 0, 4);
    let url = f.mtls("/api/v1/content/changes");
    let held = || {
        let request = user.client.post(&url).json(&wait).send();
        tokio::spawn(async move { drop(request.await) })
    };
    let quick = async || {
        let began = Instant::now();
        call(&f, &user, "changes", &page(&f, 0, 1), 200).await;
        began.elapsed() < Duration::from_millis(900)
    };
    // Half of the 64 slots may wait. One more is answered at once.
    let waiting = (0..32).map(|_| held()).collect::<Vec<_>>();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(quick().await);
    for task in &waiting {
        task.abort();
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!quick().await, "clients that left still take a place");

    drop(held());
    tokio::time::sleep(Duration::from_millis(300)).await;
    let began = Instant::now();
    f.finish().await;
    assert!(
        began.elapsed() < Duration::from_secs(2),
        "a wait held up the shutdown"
    );
}
