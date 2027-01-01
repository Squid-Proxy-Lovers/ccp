// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
mod activity;
mod boundaries;
mod deletion;
mod discord;
mod guidance;
mod initial_window;
mod invitation_list;
mod lifecycle;
mod manager;
mod manager_history;
mod overview;
mod panel;
mod permissions;
mod recovery_list;
mod reported;
mod settings;
mod team;
mod templates;
mod transfer;

const LOGIN: &str = "/api/v1/admin/session/login";
const STATUS: &str = "/api/v1/admin/session";
const ACTIVITY: &str = "/api/v1/admin/session/activity";
const LOGOUT: &str = "/api/v1/admin/session/logout";
const RETENTION: &str = "/api/v1/admin/content/retention/get";

fn origin(f: &Fixture) -> String {
    format!("https://{}", f.startup.https_address)
}
fn direct_session_cookie(f: &Fixture, response: &reqwest::Response) -> String {
    let cookies = response.headers().get_all("set-cookie");
    let mut headers = cookies.iter();
    let header = headers.next().unwrap().to_str().unwrap();
    assert!(headers.next().is_none());
    assert!(header.starts_with(&format!("__Host-ccp_admin_{}=", f.trust.instance_id)));
    for flag in [
        "Path=/",
        "Secure",
        "HttpOnly",
        "SameSite=Strict",
        "Max-Age=86400",
    ] {
        assert!(header.split("; ").any(|part| part == flag));
    }
    assert!(!header.to_ascii_lowercase().contains("domain="));
    header.split(';').next().unwrap().to_string()
}
async fn login(f: &Fixture, key: &str, previous: Option<&str>) -> (String, Value) {
    let mut request = f
        .public_client()
        .post(f.url(LOGIN))
        .header("origin", origin(f))
        .header("x-ccp-csrf", "login")
        .json(&json!({"key":key}));
    if let Some(previous) = previous {
        request = request.header("cookie", previous);
    }
    let response = request.send().await.unwrap();
    let cookie = direct_session_cookie(f, &response);
    let result = json_reply(response, 200).await;
    assert!(!result.to_string().contains(key));
    assert!(
        !result
            .to_string()
            .contains(cookie.split_once('=').unwrap().1)
    );
    (cookie, result["data"].clone())
}
async fn status(f: &Fixture, cookie: &str, status: u16) -> Value {
    let response = f
        .public_client()
        .get(f.url(STATUS))
        .header("cookie", cookie)
        .send()
        .await
        .unwrap();
    assert!(!response.headers().contains_key("set-cookie"));
    assert!(
        !response
            .headers()
            .contains_key("access-control-allow-origin")
    );
    json_reply(response, status).await
}
async fn post(
    f: &Fixture,
    cookie: &str,
    csrf: &str,
    path: &str,
    body: &Value,
    status: u16,
) -> Value {
    json_reply(
        f.public_client()
            .post(f.url(path))
            .header("cookie", cookie)
            .header("origin", origin(f))
            .header("x-ccp-csrf", csrf)
            .json(body)
            .send()
            .await
            .unwrap(),
        status,
    )
    .await
}
fn target(f: &Fixture) -> Value {
    json!({"workspace_id":f.setup.workspace_id.to_string()})
}
fn code(value: &Value, wanted: &str) {
    assert_eq!(value["error"]["code"], wanted);
    assert_eq!(value.as_object().unwrap().len(), 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn browser_owner_login_status_cookie_metadata_and_existing_write_routes_work() {
    let f = Fixture::new().await;
    let before = now();
    let (cookie, session) = login(&f, f.setup.owner_key.secret(), None).await;
    assert_eq!(session["instance_id"], f.trust.instance_id);
    assert_eq!(
        session["identity"]["key_id"],
        f.setup.owner_key.id.to_string()
    );
    assert_eq!(
        session["identity"]["principal_id"],
        f.setup.owner_key.principal_id.to_string()
    );
    assert_eq!(session["identity"]["scope"]["kind"], "workspace");
    assert_eq!(session["identity"]["scope"]["role"], "owner");
    assert_eq!(
        session["identity"]["scope"]["workspace_id"],
        f.setup.workspace_id.to_string()
    );
    assert_eq!(session["csrf_token"].as_str().unwrap().len(), 64);
    assert!((before + 86_400..=now() + 86_400).contains(&session["expires_at"].as_i64().unwrap()));
    assert_eq!(status(&f, &cookie, 200).await["data"], session);
    let list = json_reply(
        f.public_client()
            .get(f.url("/api/v1/admin/workspaces"))
            .header("cookie", &cookie)
            .send()
            .await
            .unwrap(),
        200,
    )
    .await;
    assert_eq!(list["data"]["workspaces"].as_array().unwrap().len(), 1);
    let csrf = session["csrf_token"].as_str().unwrap();
    assert_eq!(
        post(&f, &cookie, csrf, RETENTION, &target(&f), 200).await["data"]["revision"],
        0
    );
    let shelf=post(&f,&cookie,csrf,"/api/v1/content/shelves/create",&json!({"workspace_id":f.setup.workspace_id.to_string(),"name":"browser shelf","description":"human context"}),200).await;
    assert_eq!(shelf["data"]["name"], "browser shelf");
    let admin=f.db().query_row("SELECT actor_kind FROM ccp_access_audit WHERE action='create_shelf' ORDER BY rowid DESC LIMIT 1",[],|r|r.get::<_,String>(0)).unwrap();
    assert_eq!(admin, "admin");
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn browser_global_read_never_borrows_workspace_write_or_guidance_scope() {
    let f = Fixture::new().await;
    let second = f.second();
    let (cookie, session) = login(&f, f.setup.instance_key.secret(), None).await;
    assert_eq!(session["identity"]["scope"]["kind"], "instance");
    let csrf = session["csrf_token"].as_str().unwrap();
    let list = json_reply(
        f.public_client()
            .get(f.url("/api/v1/admin/workspaces"))
            .header("cookie", &cookie)
            .send()
            .await
            .unwrap(),
        200,
    )
    .await;
    assert_eq!(list["data"]["workspaces"].as_array().unwrap().len(), 2);
    code(&post(&f,&cookie,csrf,"/api/v1/content/shelves/create",&json!({"workspace_id":f.setup.workspace_id.to_string(),"name":"denied","description":""}),403).await,"forbidden");
    let save = json!({"scope":{"kind":"workspace","workspace_id":f.setup.workspace_id.to_string()},"operation_id":Uuid::new_v4().to_string(),"expected_revision":0,"text":"denied"});
    code(
        &post(&f, &cookie, csrf, "/api/v1/admin/guidance/save", &save, 403).await,
        "forbidden",
    );
    let global = json!({"scope":{"kind":"global"},"operation_id":Uuid::new_v4().to_string(),"expected_revision":0,"text":"global live"});
    assert_eq!(
        post(
            &f,
            &cookie,
            csrf,
            "/api/v1/admin/guidance/save",
            &global,
            200
        )
        .await["data"]["revision"],
        1
    );
    let (scoped, session) = login(&f, f.setup.owner_key.secret(), None).await;
    code(
        &post(
            &f,
            &scoped,
            session["csrf_token"].as_str().unwrap(),
            RETENTION,
            &json!({"workspace_id":second.workspace_id.to_string()}),
            403,
        )
        .await,
        "forbidden",
    );
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invalid_creation_names_refuse_input_without_invalidating_browser_sessions() {
    let f = Fixture::new().await;
    let (cookie, session) = login(&f, f.setup.instance_key.secret(), None).await;
    let proof = session["csrf_token"].as_str().unwrap();
    let mut responses = Vec::new();
    for owner_bad in [false, true] {
        for value in [
            " ".to_string(),
            "x".repeat(257),
            "🦑".repeat(65),
            "bad\0name".to_string(),
        ] {
            let body = if owner_bad {
                json!({"name":"new workspace","owner":{"kind":"new_principal","name":value},"key_expires_at":null})
            } else {
                json!({"name":value,"owner":{"kind":"new_principal","name":"new owner"},"key_expires_at":null})
            };
            let response = f
                .public_client()
                .post(f.url("/api/v1/admin/workspaces/create"))
                .header("cookie", &cookie)
                .header("origin", origin(&f))
                .header("x-ccp-csrf", proof)
                .json(&body)
                .send()
                .await
                .unwrap();
            responses.push(response.status().as_u16());
            let current = status(&f, &cookie, 200).await;
            assert_eq!(current["data"]["csrf_token"], session["csrf_token"]);
        }
    }
    let count: i64 = f
        .db()
        .query_row("SELECT COUNT(*) FROM ccp_workspaces", [], |row| row.get(0))
        .unwrap();
    let boundary = post(
        &f,
        &cookie,
        proof,
        "/api/v1/admin/workspaces/create",
        &json!({"name":"a".repeat(256),"owner":{"kind":"new_principal","name":"owner"},"key_expires_at":null}),
        200,
    )
    .await;
    assert!(boundary["data"]["workspace_id"].is_string());
    let (scoped, scoped_session) = login(&f, f.setup.owner_key.secret(), None).await;
    post(
        &f,
        &scoped,
        scoped_session["csrf_token"].as_str().unwrap(),
        "/api/v1/admin/workspaces/create",
        &json!({"name":"forbidden","owner":{"kind":"new_principal","name":"owner"},"key_expires_at":null}),
        403,
    )
    .await;
    f.finish().await;
    assert_eq!(count, 1);
    assert_eq!(responses, vec![400; 8]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn server_updates_require_an_instance_session_and_post_proof() {
    let f = Fixture::new().await;
    let path = "/api/v1/admin/updates";
    let public = f.public_client();
    let (owner, scoped) = login(&f, f.setup.owner_key.secret(), None).await;
    let (cookie, session) = login(&f, f.setup.instance_key.secret(), None).await;
    let csrf = session["csrf_token"].as_str().unwrap();
    let get = || public.get(f.url(path));
    json_reply(get().send().await.unwrap(), 401).await;
    json_reply(get().header("cookie", &owner).send().await.unwrap(), 403).await;
    let result = json_reply(get().header("cookie", &cookie).send().await.unwrap(), 200).await;
    assert_eq!(result["data"]["current"], env!("CARGO_PKG_VERSION"));
    assert_eq!(result["data"]["state"], "idle");
    assert_eq!(result["data"]["mode"], "disabled");
    assert_eq!(result["data"]["mode_editable"], false);
    assert!(result["data"]["latest"].is_null());
    assert_eq!(result["data"]["available"], false);
    let check = json!({"action":"check"});
    post(
        &f,
        &owner,
        scoped["csrf_token"].as_str().unwrap(),
        path,
        &check,
        403,
    )
    .await;
    post(&f, &cookie, "wrong", path, &check, 403).await;
    post(
        &f,
        &cookie,
        csrf,
        path,
        &json!({"action":"install","version":"0.2.3"}),
        403,
    )
    .await;
    post(
        &f,
        &cookie,
        csrf,
        path,
        &json!({"action":"check","url":"https://example.invalid"}),
        400,
    )
    .await;
    post(&f, &cookie, csrf, path, &json!({"action":"install"}), 400).await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn server_update_mode_checks_scope_proof_expected_mode_and_host_support() {
    let f = Fixture::new().await;
    let path = "/api/v1/admin/updates";
    let (owner, scoped) = login(&f, f.setup.owner_key.secret(), None).await;
    let (cookie, session) = login(&f, f.setup.instance_key.secret(), None).await;
    let csrf = session["csrf_token"].as_str().unwrap();
    let set = |mode: &str, expected: &str| {
        json!({
            "action": "set_mode",
            "mode": mode,
            "expected_mode": expected
        })
    };
    // An idempotent setting change still requires an instance session and proof.
    let disabled = set("disabled", "disabled");
    post(
        &f,
        &owner,
        scoped["csrf_token"].as_str().unwrap(),
        path,
        &disabled,
        403,
    )
    .await;
    let without_proof = f
        .public_client()
        .post(f.url(path))
        .header("cookie", &cookie)
        .header("origin", origin(&f))
        .json(&disabled)
        .send()
        .await
        .unwrap();
    json_reply(without_proof, 403).await;
    for invalid in [
        json!({"action":"set_mode","mode":"disabled"}),
        json!({"action":"set_mode","expected_mode":"disabled"}),
        set("auto", "disabled"),
        set("disabled", "unknown"),
        json!({"action":"set_mode","mode":"disabled","expected_mode":"disabled","force":true}),
    ] {
        code(
            &post(&f, &cookie, csrf, path, &invalid, 400).await,
            "invalid_request",
        );
    }
    let stale = set("disabled", "manual");
    code(
        &post(&f, &cookie, csrf, path, &stale, 409).await,
        "content_conflict",
    );

    // The test executable only supports check-only mode.
    for mode in ["manual", "automatic"] {
        let body = set(mode, "disabled");
        code(
            &post(&f, &cookie, csrf, path, &body, 403).await,
            "forbidden",
        );
    }
    let result = post(&f, &cookie, csrf, path, &disabled, 200).await;
    assert_eq!(result["data"]["mode"], "disabled");
    assert_eq!(result["data"]["mode_editable"], false);
    assert_eq!(result["data"]["state"], "idle");
    let current = f
        .public_client()
        .get(f.url(path))
        .header("cookie", cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(json_reply(current, 200).await["data"], result["data"]);
    f.finish().await;
}
