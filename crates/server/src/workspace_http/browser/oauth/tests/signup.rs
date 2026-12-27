// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

async fn setup() -> (Fixture, Browser, Browser, Value) {
    let f = Fixture::new("discord").await;
    let admin = f.key(f.setup.instance_key.secret()).await;
    let owner = f.key(f.setup.owner_key.secret()).await;
    let target = f.enable(&admin).await;
    let settings = json!({"provider_id":target["id"],"tenant":"9988","workspace_id":f.setup.workspace_id.to_string()});
    (f, admin, owner, settings)
}
fn members(f: &Fixture) -> i64 {
    f.db()
        .query_row("SELECT count(*) FROM ccp_discord_members", [], |r| r.get(0))
        .unwrap()
}

#[tokio::test]
async fn owner_opens_registration_and_discord_login_reuses_one_read_only_member() {
    let (f, admin, owner, settings) = setup().await;
    f.denied().await;
    data(f.post(&admin, "signup", settings.clone()).await, 403).await;
    let mut wrong = settings.clone();
    wrong["workspace_id"] = json!(Uuid::new_v4().to_string());
    data(f.post(&owner, "signup", wrong).await, 409).await;
    data(f.post(&owner, "signup", settings.clone()).await, 200).await;
    data(f.post(&owner, "signup", settings.clone()).await, 409).await;
    assert_eq!(
        f.get(&Browser::guest(), "providers", 200).await["discord_signup"],
        true
    );
    *f.double.fault.lock().unwrap() = "portrait";
    let browser = f.login().await;
    let session = f.get(&browser, STATUS, 200).await;
    assert_eq!(
        session["discord"],
        json!({"avatar":true,"member":true,"name":"Squid"})
    );
    let identity = &session["identity"];
    assert_eq!(identity["scope"]["workspace_id"], settings["workspace_id"]);
    assert_eq!(identity["scope"]["role"], "admin");
    assert_eq!(identity["permissions"], json!([]));
    assert_eq!(identity["principal_name"], "Squid");
    let avatar = f
        .client
        .get(f.url("avatar"))
        .header("Cookie", &browser.cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(avatar.status(), 200);
    assert_eq!(avatar.headers()["content-type"], "image/png");
    assert!(
        avatar.headers()["cache-control"]
            .to_str()
            .unwrap()
            .contains("no-store")
    );
    assert_eq!(avatar.bytes().await.unwrap().as_ref(), b"\x89PNG\r\n\x1a\n");
    f.get(&owner, "avatar", 404).await;
    f.get(&Browser::guest(), "avatar", 401).await;
    data(f.post(&browser, "signup", settings.clone()).await, 403).await;
    let shelf =
        json!({"workspace_id":settings["workspace_id"],"name":"read-only","description":""});
    data(
        f.post(&browser, "/api/v1/content/shelves/create", shelf)
            .await,
        403,
    )
    .await;
    data(f.post(&browser, LOGOUT, json!({})).await, 200).await;
    *f.double.fault.lock().unwrap() = "broken";
    let returning = f.login().await;
    let again = f.get(&returning, STATUS, 200).await;
    assert_eq!(again["identity"]["principal_id"], identity["principal_id"]);
    assert_eq!(again["discord"]["name"], "Reef");
    assert_eq!(again["discord"]["avatar"], false);
    assert_eq!(members(&f), 1);
    let mut close = settings.clone();
    close["close"] =
        f.get(&owner, "account", 200).await["providers"][0]["signup"]["invitation"].clone();
    data(f.post(&owner, "signup", close).await, 200).await;
    f.login().await;
    data(f.post(&owner, "signup", settings).await, 200).await;
    f.db()
        .execute(
            "UPDATE ccp_admin_keys SET revoked_at=1 WHERE id=?1",
            [identity["key_id"].as_str().unwrap()],
        )
        .unwrap();
    f.get(&returning, STATUS, 401).await;
    let retry = f.verify(&Browser::guest(), "login").await;
    data(f.post(&retry, "finish", json!({})).await, 403).await;
    assert_eq!(members(&f), 1);
    f.shutdown().await;
}

#[tokio::test]
async fn callbacks_never_enroll_and_stale_or_concurrent_attempts_cannot_duplicate_members() {
    let (f, _admin, owner, settings) = setup().await;
    data(f.post(&owner, "signup", settings.clone()).await, 200).await;
    let stale = f.verify(&Browser::guest(), "login").await;
    assert_eq!(members(&f), 0);
    let mut close = settings.clone();
    close["close"] =
        f.get(&owner, "account", 200).await["providers"][0]["signup"]["invitation"].clone();
    data(f.post(&owner, "signup", close.clone()).await, 200).await;
    data(f.post(&owner, "signup", settings).await, 200).await;
    data(f.post(&owner, "signup", close).await, 409).await;
    data(f.post(&stale, "finish", json!({})).await, 403).await;
    assert_eq!(members(&f), 0);
    let one = f.verify(&Browser::guest(), "login").await;
    let two = f.verify(&Browser::guest(), "login").await;
    let (a, b) = tokio::join!(
        f.post(&one, "finish", json!({})),
        f.post(&two, "finish", json!({}))
    );
    let mut statuses = [a.status().as_u16(), b.status().as_u16()];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 403]);
    assert_eq!(members(&f), 1);
    assert_eq!(
        f.db()
            .query_row(
                "SELECT count(*) FROM ccp_access_audit WHERE action='join_discord'",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
    f.shutdown().await;
}

#[tokio::test]
async fn membership_and_role_checks_apply_before_signup_and_existing_links_take_priority() {
    let (f, admin, owner, settings) = setup().await;
    data(f.post(&owner, "signup", settings.clone()).await, 200).await;
    data(
        f.post(&admin, "roles", roles::settings(&settings["provider_id"]))
            .await,
        200,
    )
    .await;
    for fault in ["pending", "removed", "bad-role", "blocked", ""] {
        *f.double.fault.lock().unwrap() = fault;
        f.denied().await;
    }
    assert_eq!(members(&f), 0);
    *f.double.fault.lock().unwrap() = "reviewer";
    f.link(&owner, 200).await;
    let direct = f.login().await;
    let who = f.get(&direct, STATUS, 200).await;
    assert_eq!(who["identity"]["key_id"], f.setup.owner_key.id.to_string());
    assert_eq!(who["discord"]["member"], false);
    assert_eq!(members(&f), 0);
    f.shutdown().await;
}

#[tokio::test]
async fn owner_can_grant_member_actions_and_revoke_without_a_distributable_key() {
    let (f, _admin, owner, settings) = setup().await;
    data(f.post(&owner, "signup", settings.clone()).await, 200).await;
    let user = f.login().await;
    let identity = f.get(&user, STATUS, 200).await["identity"].clone();
    let workspace = &settings["workspace_id"];
    let principal = &identity["principal_id"];
    let keys = data(
        f.post(
            &owner,
            "/api/v1/admin/keys/list",
            json!({"workspace_id":workspace}),
        )
        .await,
        200,
    )
    .await;
    assert!(
        keys["keys"]
            .as_array()
            .unwrap()
            .iter()
            .all(|k| k["principal_id"] != *principal)
    );
    data(
        f.post(
            &owner,
            "/api/v1/admin/workspaces/transfer-owner",
            json!({"workspace_id":workspace,"new_owner_id":principal}),
        )
        .await,
        403,
    )
    .await;
    let target = json!({"workspace_id":workspace,"principal_id":principal});
    let mut grant = target.clone();
    grant["expected_permissions"] = json!([]);
    grant["permissions"] = json!(["create_shelf"]);
    data(
        f.post(&owner, "/api/v1/admin/team/permissions", grant)
            .await,
        200,
    )
    .await;
    let access = f.get(&user, STATUS, 200).await;
    assert_eq!(access["identity"]["permissions"], json!(["create_shelf"]));
    let shelf = json!({"workspace_id":workspace,"name":"Shared","description":""});
    data(
        f.post(&user, "/api/v1/content/shelves/create", shelf).await,
        200,
    )
    .await;
    data(
        f.post(&owner, "/api/v1/admin/team/revoke", target).await,
        200,
    )
    .await;
    f.get(&user, STATUS, 401).await;
    let retry = f.verify(&Browser::guest(), "login").await;
    data(f.post(&retry, "finish", json!({})).await, 403).await;
    assert_eq!(members(&f), 1);
    f.shutdown().await;
}

#[tokio::test]
async fn failed_signup_rolls_back_and_provider_removal_retires_browser_members() {
    let (f, admin, owner, settings) = setup().await;
    data(f.post(&owner, "signup", settings.clone()).await, 200).await;
    let db = f.db();
    let count = || {
        db.query_row("SELECT count(*) FROM ccp_admin_principals", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap()
    };
    let before = count();
    db.execute_batch(
        "CREATE TRIGGER reject_join BEFORE INSERT ON ccp_access_audit
        WHEN NEW.action='join_discord' BEGIN SELECT RAISE(ABORT,'rollback'); END;",
    )
    .unwrap();
    let pending = f.verify(&Browser::guest(), "login").await;
    data(f.post(&pending, "finish", json!({})).await, 403).await;
    assert_eq!(count(), before);
    assert_eq!(members(&f), 0);
    db.execute_batch("DROP TRIGGER reject_join;").unwrap();
    let member = f.login().await;
    let who = f.get(&member, STATUS, 200).await;
    data(
        f.post(&admin, "remove", json!({"id":settings["provider_id"]}))
            .await,
        200,
    )
    .await;
    f.get(&member, STATUS, 401).await;
    assert_eq!(members(&f), 0);
    assert!(
        db.query_row(
            "SELECT revoked_at IS NOT NULL FROM ccp_admin_keys WHERE id=?1",
            [who["identity"]["key_id"].as_str().unwrap()],
            |r| r.get::<_, bool>(0)
        )
        .unwrap()
    );
    assert_eq!(
        f.get(&Browser::guest(), "providers", 200).await,
        json!({"providers":[]})
    );
    f.get(&owner, STATUS, 200).await;
    f.shutdown().await;
}
