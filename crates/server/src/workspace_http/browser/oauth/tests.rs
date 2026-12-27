// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::super::{LOGIN, LOGOUT, STATUS};
use super::*;
use crate::foundation::{AdminAppointment, AdminKeyRequest, InitialOwner, PermissionTarget};
use harness::{Browser, Fixture, data};
use serde_json::Value;
mod doubles;
mod harness;
mod roles;
mod signup;

#[tokio::test]
async fn discord_disabled_setup_test_explicit_link_login_logout_and_removal() {
    let f = Fixture::new("discord").await;
    let guest = Browser::guest();
    let admin = f.key(f.setup.instance_key.secret()).await;
    let owner = f.key(f.setup.owner_key.secret()).await;
    assert_eq!(
        f.get(&guest, "providers", 200).await,
        json!({"providers":[]})
    );
    data(f.post(&owner, "configure", json!({})).await, 403).await;
    let target = f.configure(&admin).await;
    let login = json!({"provider":"discord","intent":"login"});
    data(f.post(&guest, "start", login).await, 404).await;
    assert_eq!(
        f.get(&guest, "providers", 200).await,
        json!({"providers":[]})
    );
    let pending = f.verify(&admin, "test").await;
    let tested = data(f.post(&pending, "finish", json!({})).await, 200).await;
    assert_eq!(tested, json!({"intent":"test","provider":"discord"}));
    data(f.post(&admin, "enable", target.clone()).await, 200).await;
    assert_eq!(
        f.get(&guest, "providers", 200).await,
        json!({"providers":["discord"]})
    );
    f.denied().await;
    f.link(&owner, 200).await;
    f.link(&admin, 409).await;
    let oauth = f.login().await;
    let session = f.get(&oauth, STATUS, 200).await;
    assert_eq!(
        session["identity"]["key_id"],
        f.setup.owner_key.id.to_string()
    );
    assert_eq!(f.get(&oauth, "account", 200).await["direct"], false);
    data(
        f.post(
            &oauth,
            "start",
            json!({"intent":"link","provider":"discord"}),
        )
        .await,
        403,
    )
    .await;
    data(f.post(&oauth, LOGOUT, json!({})).await, 200).await;
    f.get(&oauth, STATUS, 401).await;
    let reopened = f.login().await;
    let account = f.get(&owner, "account", 200).await;
    assert!(account["providers"][0]["configuration"].is_null());
    let link = json!({"id":account["providers"][0]["link"]["id"]});
    data(f.post(&admin, "unlink", link.clone()).await, 409).await;
    data(f.post(&owner, "unlink", link).await, 200).await;
    f.get(&reopened, STATUS, 401).await;
    f.get(&owner, STATUS, 200).await;
    f.link(&owner, 200).await;
    f.get(&reopened, STATUS, 401).await;
    let session = f.login().await;
    for fault in ["pending", "removed", "outage", "oversized"] {
        *f.double.fault.lock().unwrap() = fault;
        f.denied().await;
    }
    let (cookie, url) = f.begin(&guest, "login").await;
    data(f.post(&admin, "remove", target.clone()).await, 200).await;
    f.get(&session, STATUS, 401).await;
    f.get(&admin, STATUS, 200).await;
    assert!(
        !f.dir
            .path()
            .join(format!(
                "ccp-oauth-{}.secret",
                target["id"].as_str().unwrap()
            ))
            .exists()
    );
    *f.double.fault.lock().unwrap() = "";
    f.enable(&admin).await;
    f.callback(&cookie, &url, "denied").await;
    f.denied().await;
    f.shutdown().await;
}

#[tokio::test]
async fn slack_requires_verified_workspace_and_nonce_and_preserves_live_key_cap() {
    let f = Fixture::new("slack").await;
    let admin = f.key(f.setup.instance_key.secret()).await;
    f.enable(&admin).await;
    let now = crate::instance_tls::now().unwrap();
    let owner = Actor::AdminKey(f.setup.owner_key.id);
    let workspace = f.setup.workspace_id;
    let mut conn = f.db();
    let mut store = AccessStore::new(&mut conn).unwrap();
    let member = store
        .appoint_workspace_admin_with_key(
            owner,
            workspace,
            &AdminAppointment {
                principal: InitialOwner::NewPrincipal("member".into()),
                key_expires_at: None,
            },
            now,
        )
        .unwrap();
    let cap = serde_json::from_str(r#"["invite_read"]"#).unwrap();
    let limited = store
        .issue_with_permissions(
            owner,
            &AdminKeyRequest {
                principal_id: member.principal_id,
                scope: AdminKeyScope::Workspace(workspace),
                name: "restricted".into(),
                expires_at: None,
            },
            Some(cap),
            now,
        )
        .unwrap();
    let direct = f.key(limited.secret()).await;
    f.link(&direct, 200).await;
    let session = f.login().await;
    let data = f.get(&session, STATUS, 200).await;
    assert_eq!(data["identity"]["key_id"], limited.id.to_string());
    assert_eq!(data["identity"]["key_restricted"], true);
    assert_eq!(data["identity"]["permissions"], json!(["invite_read"]));
    let write = json!({"workspace_id":workspace.to_string(),"name":"blocked","description":""});
    let refused = f
        .post(&session, "/api/v1/content/shelves/create", write)
        .await;
    assert_eq!(refused.status().as_u16(), 403);
    assert!(
        store
            .change_permissions(
                owner,
                workspace,
                PermissionTarget::Key(limited.id),
                Some(serde_json::from_str(r#"["invite_read"]"#).unwrap()),
                Some(serde_json::from_str("[]").unwrap()),
                now
            )
            .unwrap()
    );
    assert_eq!(
        f.get(&session, STATUS, 200).await["identity"]["permissions"],
        json!([])
    );
    for fault in [
        "deactivated",
        "different",
        "moved",
        "algorithm",
        "signature",
        "issuer",
        "audience",
        "expired",
        "team",
        "nonce",
        "subject",
        "hash",
        "outage",
    ] {
        *f.double.fault.lock().unwrap() = fault;
        f.denied().await;
    }
    *f.double.fault.lock().unwrap() = "";
    store
        .revoke_workspace_admin(owner, workspace, member.principal_id, now)
        .unwrap();
    f.get(&session, STATUS, 401).await;
    f.get(&session, "/api/v1/admin/workspaces", 401).await;
    f.denied().await;
    f.get(&admin, STATUS, 200).await;
    f.shutdown().await;
}

#[tokio::test]
async fn callback_requires_browser_state_origin_provider_and_unchanged_direct_session() {
    let f = Fixture::new("discord").await;
    let admin = f.key(f.setup.instance_key.secret()).await;
    f.enable(&admin).await;
    let guest = Browser::guest();
    let start = json!({"intent":"login","provider":"discord"});
    let response = f
        .client
        .post(f.url("start"))
        .json(&start)
        .header("X-CCP-CSRF", "login")
        .send()
        .await
        .unwrap();
    data(response, 403).await;
    let response = f
        .client
        .post(f.url("start"))
        .json(&start)
        .header("X-CCP-CSRF", "login")
        .header("Origin", "https://other.invalid")
        .send()
        .await
        .unwrap();
    data(response, 403).await;
    data(
        f.post(
            &guest,
            "start",
            json!({"intent":"login","provider":"discord","return_to":"https://other.invalid"}),
        )
        .await,
        400,
    )
    .await;
    data(
        f.post(
            &guest,
            "start",
            json!({"intent":"link","provider":"discord"}),
        )
        .await,
        401,
    )
    .await;
    for bad in [
        "&state=bad",
        "&iss=https://other.invalid",
        "&code=more",
        "&error=access_denied",
    ] {
        let (cookie, url) = f.begin(&admin, "link").await;
        f.callback(&cookie, &format!("{url}{bad}"), "denied").await;
        f.callback(&cookie, &url, "denied").await;
    }
    let (cookie, url) = f.begin(&admin, "link").await;
    f.callback(
        &cookie,
        &url.replace("callback/discord", "callback/slack"),
        "denied",
    )
    .await;
    let (cookie, url) = f.begin(&admin, "link").await;
    f.callback("", &url, "denied").await;
    f.callback(&cookie, &url.replace("state=", "state=x"), "denied")
        .await;
    let mut pending = f.verify(&admin, "link").await;
    let other = f.key(f.setup.instance_key.secret()).await;
    pending.cookie = pending.cookie.replace(&admin.cookie, &other.cookie);
    pending.proof = other.proof;
    data(f.post(&pending, "finish", json!({})).await, 403).await;
    let pending = f.verify(&admin, "link").await;
    let preview = data(f.post(&pending, "finish", json!({})).await, 200).await;
    assert!(preview["ticket"].is_string());
    f.denied().await;
    data(
        f.post(&pending, "link", json!({"ticket":"different"}))
            .await,
        403,
    )
    .await;
    f.denied().await;
    f.shutdown().await;
}

#[test]
fn credentials_must_be_private_regular_files() {
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};
    let dir = tempfile::tempdir().unwrap();
    let id = Uuid::new_v4();
    secrets::save(dir.path(), id, "local-secret").unwrap();
    let path = dir.path().join(format!("ccp-oauth-{id}.secret"));
    assert_eq!(
        fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert!(secrets::save(dir.path(), id, "replacement").is_err());
    assert!(secrets::read(dir.path(), id).unwrap() == "local-secret");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(secrets::read(dir.path(), id).is_err());
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let alias = Uuid::new_v4();
    symlink(path, dir.path().join(format!("ccp-oauth-{alias}.secret"))).unwrap();
    assert!(secrets::read(dir.path(), alias).is_err());
}

#[tokio::test]
async fn offline_instance_recovery_drops_old_links_and_preserves_direct_access() {
    let f = Fixture::new("slack").await;
    let principal = f.setup.instance_key.principal_id;
    let admin = f.key(f.setup.instance_key.secret()).await;
    let target = f.enable(&admin).await;
    f.link(&admin, 200).await;
    let external = f.login().await;
    data(f.post(&external, "remove", target.clone()).await, 403).await;
    let registration = Uuid::parse_str(target["id"].as_str().unwrap()).unwrap();
    let dir = f.stop_server().await;
    let replacement = crate::local_admin::reset_key(
        dir.path(),
        crate::foundation::LocalKeyTarget::InstancePrincipal(principal),
        None,
    )
    .unwrap();
    let mut db = rusqlite::Connection::open(dir.path().join("ccp.sqlite3")).unwrap();
    let mut store = AccessStore::new(&mut db).unwrap();
    let now = crate::instance_tls::now().unwrap();
    assert!(store.oauth_login(registration, "U123").unwrap().is_none());
    let actor = store
        .authenticate_admin_key(replacement.key.secret(), now)
        .unwrap();
    assert_eq!(actor, Actor::AdminKey(replacement.key.id));
    store
        .oauth_change(replacement.key.id, registration, true, now)
        .unwrap();
}

#[test]
fn minimal_discord_scope_and_expired_flow() {
    let reg = Registration {
        id: Uuid::new_v4(),
        provider: Provider::Discord,
        origin: "https://ccp.example".into(),
        client_id: "123".into(),
        tenant: String::new(),
        revision: None,
        policy: Default::default(),
        enabled: true,
    };
    let url = url::Url::parse(&providers::authorize(&reg, "state", "proof").unwrap()).unwrap();
    let params = url.query_pairs().collect::<HashMap<_, _>>();
    assert_eq!(params["scope"], "identify");
    assert!(!params.contains_key("code_verifier"));
    assert!(!providers::valid_config(
        Provider::Discord,
        "123",
        "1/member"
    ));
    assert!(!providers::valid_config(Provider::Slack, "123.456", ""));
    let flows = Flows::default();
    let flow = Flow {
        registration: reg.id,
        revision: None,
        provider: reg.provider,
        origin: reg.origin.clone(),
        intent: Intent::Login,
        browser: None,
        deadline: Instant::now(),
        phase: Phase::Started {
            signup: None,
            state: "state".into(),
            proof: "proof".into(),
        },
    };
    flows.pending.lock().unwrap().insert("expired".into(), flow);
    assert!(flows.take("expired", &reg.origin).is_err());
}

#[test]
fn a_full_set_of_provider_sessions_leaves_room_for_direct_recovery() {
    let sessions = Sessions::new().unwrap();
    let now = crate::instance_tls::now().unwrap();
    let key = Uuid::new_v4();
    let link =
        Some(crate::foundation::oauth::Policy::default().scope(Uuid::new_v4(), None, &[], false));
    let origin = "https://panel.example";
    let mut issued = 0;
    while sessions
        .issue_bound(key, None, origin, None, now, link.map(|l| (l, None)))
        .is_ok()
    {
        issued += 1;
    }
    assert!(issued > 0);
    let direct = sessions.issue(key, None, origin, None, now).unwrap();
    assert!(direct.session.link.is_none());
}
