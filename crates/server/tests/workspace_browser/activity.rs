// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

fn activity(f: &Fixture, cookie: &str, csrf: &str) -> reqwest::RequestBuilder {
    f.public_client()
        .post(f.url(ACTIVITY))
        .header("cookie", cookie)
        .header("origin", origin(f))
        .header("x-ccp-csrf", csrf)
        .json(&json!({}))
}

async fn rejected(request: reqwest::RequestBuilder, status: u16, error: &str) {
    let response = request.send().await.unwrap();
    assert!(!response.headers().contains_key("set-cookie"));
    code(&json_reply(response, status).await, error);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn activity_refreshes_only_the_interacting_session_for_another_day() {
    let f = Fixture::new().await;
    let key = f.setup.owner_key.secret();
    let (cookie, mut session) = login(&f, key, None).await;
    assert_eq!(session["idle_timeout_seconds"], 86_400);
    let (other, idle) = login(&f, key, None).await;
    let csrf = session["csrf_token"].as_str().unwrap();

    // Deadlines have whole-second precision. Make an unintended refresh observable.
    tokio::time::sleep(Duration::from_secs(1)).await;
    post(&f, &cookie, csrf, RETENTION, &target(&f), 200).await;
    assert_eq!(status(&f, &cookie, 200).await["data"], session);

    let before = now();
    let response = activity(&f, &cookie, csrf).send().await.unwrap();
    assert_eq!(direct_session_cookie(&f, &response), cookie);
    let reply = json_reply(response, 200).await;
    let expires_at = reply["data"]["expires_at"].as_i64().unwrap();
    assert_eq!(reply["data"], json!({"expires_at": expires_at}));
    assert!((before + 86_400..=now() + 86_400).contains(&expires_at));
    assert!(expires_at > session["expires_at"].as_i64().unwrap());
    session["expires_at"] = json!(expires_at);
    assert_eq!(status(&f, &cookie, 200).await["data"], session);
    assert_eq!(status(&f, &other, 200).await["data"], idle);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn activity_requires_an_empty_object_and_matching_cookie_origin_and_csrf() {
    let f = Fixture::new().await;
    let key = f.setup.instance_key.secret();
    let (cookie, session) = login(&f, key, None).await;
    let (_, other) = login(&f, key, None).await;
    let csrf = session["csrf_token"].as_str().unwrap();
    for invalid in [json!(null), json!([]), json!([{}]), json!(true)] {
        rejected(
            activity(&f, &cookie, csrf).json(&invalid),
            400,
            "invalid_request",
        )
        .await;
    }
    let public = f.public_client();
    let request = || {
        public
            .post(f.url(ACTIVITY))
            .header("cookie", &cookie)
            .json(&json!({}))
    };
    tokio::time::sleep(Duration::from_secs(1)).await;
    for invalid in [
        request().header("x-ccp-csrf", csrf),
        request()
            .header("origin", "https://foreign.invalid")
            .header("x-ccp-csrf", csrf),
        request().header("origin", origin(&f)),
        activity(&f, &cookie, other["csrf_token"].as_str().unwrap()),
    ] {
        rejected(invalid, 403, "forbidden").await;
    }
    rejected(activity(&f, "unrelated=1", csrf), 401, "unauthorized").await;
    rejected(
        public.get(f.url(ACTIVITY)).header("cookie", &cookie),
        405,
        "method_not_allowed",
    )
    .await;
    rejected(
        activity(&f, &cookie, csrf).bearer_auth(key),
        400,
        "invalid_request",
    )
    .await;
    rejected(
        public
            .post(f.url(ACTIVITY))
            .header("cookie", &cookie)
            .header("origin", origin(&f))
            .header("x-ccp-csrf", csrf)
            .json(&json!({"expires_at": now()})),
        400,
        "invalid_request",
    )
    .await;
    assert_eq!(status(&f, &cookie, 200).await["data"], session);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn activity_cannot_revive_replaced_logged_out_or_revoked_sessions() {
    let f = Fixture::new().await;
    let key = f.setup.owner_key.secret();
    let (old, first) = login(&f, key, None).await;
    let (cookie, session) = login(&f, key, Some(&old)).await;
    rejected(
        activity(&f, &old, first["csrf_token"].as_str().unwrap()),
        401,
        "unauthorized",
    )
    .await;
    let csrf = session["csrf_token"].as_str().unwrap();
    post(&f, &cookie, csrf, LOGOUT, &json!({}), 200).await;
    rejected(activity(&f, &cookie, csrf), 401, "unauthorized").await;

    let (cookie, session) = login(&f, key, None).await;
    f.db()
        .execute(
            "UPDATE ccp_admin_keys SET revoked_at=?1 WHERE id=?2",
            rusqlite::params![now(), f.setup.owner_key.id.to_string()],
        )
        .unwrap();
    rejected(
        activity(&f, &cookie, session["csrf_token"].as_str().unwrap()),
        401,
        "unauthorized",
    )
    .await;
    f.finish().await;
}
