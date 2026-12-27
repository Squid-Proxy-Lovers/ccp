// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

pub(super) fn settings(id: &Value) -> Value {
    json!({"id":id,"tenant":"9988","revision":null,"policy":{
        "minutes":15,
        "login":{"mode":"any","require":["202","404"],"block":["303"]},
        "instance":{"mode":"all","require":["202","1234567891234567890"],"block":[]},
        "rules":[
            {"condition":{"mode":"all","require":["202","1234567891234567890"],"block":[]},
             "actions":["create_shelf","publish_guidance"]},
            {"condition":{"mode":"any","require":[],"block":["202"]},
             "actions":["publish_guidance"]}
        ]
    }})
}

#[tokio::test]
async fn discord_role_changes_retire_sessions_and_pending_logins_and_restrict_real_writes() {
    let f = Fixture::new("discord").await;
    let admin = f.key(f.setup.instance_key.secret()).await;
    let owner = f.key(f.setup.owner_key.secret()).await;
    let target = f.enable(&admin).await;
    f.link(&owner, 200).await;
    let old = f.login().await;
    let pending = f.verify(&Browser::guest(), "login").await;
    let mut rules = settings(&target["id"]);
    data(f.post(&owner, "roles", rules.clone()).await, 403).await;
    data(f.post(&admin, "roles", rules.clone()).await, 200).await;
    data(f.post(&admin, "roles", rules.clone()).await, 409).await;
    f.get(&old, STATUS, 401).await;
    data(f.post(&pending, "finish", json!({})).await, 403).await;

    for fault in ["", "bad-role", "blocked"] {
        *f.double.fault.lock().unwrap() = fault;
        f.denied().await;
    }
    *f.double.fault.lock().unwrap() = "reviewer";
    let reviewer = f.login().await;
    let identity = f.get(&reviewer, STATUS, 200).await;
    assert_eq!(identity["identity"]["key_restricted"], true);
    let actions = identity["identity"]["permissions"].as_array().unwrap();
    assert!(!actions.contains(&json!("create_shelf")));
    assert!(actions.contains(&json!("create_book")));
    let shelf = json!({"workspace_id":f.setup.workspace_id.to_string(),"name":"role test","description":""});
    let path = "/api/v1/content/shelves/create";
    data(f.post(&reviewer, path, shelf.clone()).await, 403).await;
    *f.double.fault.lock().unwrap() = "editor";
    let editor = f.login().await;
    let identity = f.get(&editor, STATUS, 200).await;
    let actions = identity["identity"]["permissions"].as_array().unwrap();
    assert!(actions.contains(&json!("create_shelf")));
    assert!(!actions.contains(&json!("publish_guidance")));
    data(f.post(&editor, path, shelf).await, 200).await;
    let direct = f.get(&owner, STATUS, 200).await;
    assert_eq!(direct["identity"]["key_restricted"], false);
    let saved = f.get(&admin, "account", 200).await;
    let config = &saved["providers"][0]["configuration"]["roles"];
    assert_eq!(config["policy"], rules["policy"]);
    rules["revision"] = config["revision"].clone();
    rules["policy"]["minutes"] = json!(2);
    data(f.post(&admin, "roles", rules).await, 200).await;
    f.get(&editor, STATUS, 401).await;
    let guest = f.verify(&Browser::guest(), "login").await;
    let reply = f.post(&guest, "finish", json!({})).await;
    assert!(
        reply.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .contains("Max-Age=120;")
            || reply.headers()["set-cookie"]
                .to_str()
                .unwrap()
                .ends_with("Max-Age=120")
    );
    f.shutdown().await;
}

#[tokio::test]
async fn instance_role_gate_requires_all_roles_and_direct_sign_in_to_edit() {
    let f = Fixture::new("discord").await;
    let admin = f.key(f.setup.instance_key.secret()).await;
    let target = f.enable(&admin).await;
    f.link(&admin, 200).await;
    let rules = settings(&target["id"]);
    data(f.post(&admin, "roles", rules.clone()).await, 200).await;
    *f.double.fault.lock().unwrap() = "reviewer";
    let guest = f.verify(&Browser::guest(), "login").await;
    data(f.post(&guest, "finish", json!({})).await, 403).await;
    *f.double.fault.lock().unwrap() = "editor";
    let session = f.login().await;
    data(f.post(&session, "roles", rules).await, 403).await;
    assert!(
        f.get(&session, "account", 200).await["providers"][0]["configuration"]["roles"].is_null()
    );
    data(f.post(&admin, "remove", target).await, 200).await;
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM ccp_discord_role_policies", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap(),
        0
    );
    f.shutdown().await;
}

#[tokio::test]
async fn invalid_role_rules_are_rejected_without_changing_access() {
    let f = Fixture::new("discord").await;
    let admin = f.key(f.setup.instance_key.secret()).await;
    let target = f.enable(&admin).await;
    for (field, value) in [
        ("/minutes", json!(0)),
        ("/minutes", json!(16)),
        ("/login/mode", json!("some")),
        ("/login/require", json!(["9988"])),
        ("/login/require", json!(["01"])),
        ("/login/require", json!(["303"])),
        ("/login/require", json!(["18446744073709551616"])),
        ("/login/require", json!(["202", "202"])),
        ("/login/require", json!([202])),
        ("/rules/0/actions", json!(["transfer_owner"])),
        ("/rules/0/actions", json!([])),
        ("/rules/0/condition/require", json!([])),
    ] {
        let mut rules = settings(&target["id"]);
        *rules["policy"].pointer_mut(field).unwrap() = value;
        data(f.post(&admin, "roles", rules).await, 400).await;
    }
    let saved = f.get(&admin, "account", 200).await;
    assert!(saved["providers"][0]["configuration"]["roles"]["revision"].is_null());
    f.shutdown().await;
}

#[tokio::test]
async fn adding_a_guild_preserves_links_and_never_retargets_a_bound_registration() {
    let f = Fixture::new("discord").await;
    let admin = f.key(f.setup.instance_key.secret()).await;
    data(
        f.post(
            &admin,
            "configure",
            json!({
                "provider":"discord","client_id":"123","client_secret":"local-secret","tenant":""
            }),
        )
        .await,
        200,
    )
    .await;
    let account = f.get(&admin, "account", 200).await;
    let config = &account["providers"][0]["configuration"];
    let id = dispatch::id(config["id"].as_str().unwrap()).unwrap();
    data(
        f.post(&admin, "enable", json!({"id":config["id"]})).await,
        200,
    )
    .await;
    let now = crate::instance_tls::now().unwrap();
    let mut db = f.db();
    let mut store = AccessStore::new(&mut db).unwrap();
    assert!(
        store
            .oauth_link(f.setup.owner_key.id, id, "112233", now)
            .unwrap()
    );
    let mut rules = settings(&config["id"]);
    data(f.post(&admin, "roles", rules.clone()).await, 200).await;
    let saved = f.get(&admin, "account", 200).await;
    assert_eq!(saved["providers"][0]["tenant"], "9988");
    rules["revision"] = saved["providers"][0]["configuration"]["roles"]["revision"].clone();
    rules["tenant"] = json!("5555");
    data(f.post(&admin, "roles", rules).await, 400).await;
    *f.double.fault.lock().unwrap() = "reviewer";
    let attempt = f.verify(&admin, "test").await;
    let info = data(f.post(&attempt, "finish", json!({})).await, 200).await;
    assert_eq!(info["workspace_access"], true);
    assert_eq!(info["instance_access"], false);
    let member = f.login().await;
    assert_eq!(
        f.get(&member, STATUS, 200).await["identity"]["key_id"],
        f.setup.owner_key.id.to_string()
    );
    f.shutdown().await;
}
