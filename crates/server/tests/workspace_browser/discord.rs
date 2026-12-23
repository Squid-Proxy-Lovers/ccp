// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

const PATH: &str = "/api/v1/admin/discord";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn discord_settings_require_current_owner_and_csrf_and_never_return_the_url() {
    let f = Fixture::new().await;
    let (cookie, session) = login(&f, f.setup.owner_key.secret(), None).await;
    let proof = session["csrf_token"].as_str().unwrap();
    let ws = f.setup.workspace_id.to_string();
    let list = json!({"workspace_id":ws,"command":{"action":"list"}});
    post(&f, &cookie, "wrong", PATH, &list, 403).await;
    let first = post(&f, &cookie, proof, PATH, &list, 200).await;
    assert_eq!(first["data"]["routes"], json!([]));
    let secret = "x".repeat(64);
    // No subscriptions or test action in the live server fixture. Transport
    // tests exercise those separately with a mock.
    let save = json!({"workspace_id":ws,"command":{"action":"save",
        "channel_id":"100000000000000001",
        "webhook_url":format!("https://discord.com/api/webhooks/100000000000000002/{secret}"),
        "include_panel":true,
        "events":{"enrollment":false,"work":false,"guidance":false,"update":false}}});
    let mut invalid = save.clone();
    invalid["command"]["thread_id"] = json!("100000000000000003");
    post(&f, &cookie, proof, PATH, &invalid, 400).await;
    let saved = post(&f, &cookie, proof, PATH, &save, 200).await;
    assert!(!saved.to_string().contains(&secret));
    let route = &saved["data"]["routes"][0];
    assert_eq!(route["status"], "ready");
    assert_eq!(route["pending"], 0);
    assert_eq!(post(&f, &cookie, proof, PATH, &list, 200).await, saved);
    post(&f, &cookie, proof, PATH, &save, 409).await;
    let disconnect =
        json!({"workspace_id":ws,"command":{"action":"disconnect","revision":route["revision"]}});
    let (global, instance) = login(&f, f.setup.instance_key.secret(), None).await;
    let global_proof = instance["csrf_token"].as_str().unwrap();
    for body in [&list, &save, &disconnect] {
        post(&f, &global, global_proof, PATH, body, 403).await;
    }
    assert_eq!(
        post(&f, &cookie, proof, PATH, &disconnect, 200).await,
        first
    );
    post(&f, &cookie, proof, PATH, &disconnect, 409).await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn discord_forbids_unrestricted_admin_and_restricted_owner_keys() {
    let f = Fixture::new().await;
    let owner = f.setup.owner_key.secret();
    let ws = f.setup.workspace_id.to_string();
    let admin = admin_action(
        &f,
        owner,
        "/api/v1/admin/team/appoint",
        &json!({
            "workspace_id":ws, "principal":{"kind":"new_principal","name":"channel admin"},
            "permissions":null
        }),
        200,
    )
    .await;
    let restricted = admin_action(
        &f,
        owner,
        "/api/v1/admin/keys/issue",
        &json!({
            "workspace_id":ws,"principal_id":f.setup.owner_key.principal_id.to_string(),
            "name":"limited","expires_at":null,"permissions":["publish_guidance"]
        }),
        200,
    )
    .await;
    for key in [admin, restricted] {
        let bearer = key["secret"].as_str().unwrap();
        for command in [
            json!({"action":"list"}),
            json!({"action":"test","request_id":Uuid::new_v4().to_string(),"revision":"unknown"}),
            json!({"action":"disconnect","revision":"unknown"}),
        ] {
            admin_action(
                &f,
                bearer,
                PATH,
                &json!({"workspace_id":ws,"command":command}),
                403,
            )
            .await;
        }
    }
    f.finish().await;
}
