// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

const APPOINT: &str = "/api/v1/admin/team/appoint";
const ISSUE: &str = "/api/v1/admin/keys/issue";
const ACCOUNT: &str = "/api/v1/admin/team/permissions";
const KEY: &str = "/api/v1/admin/keys/permissions";
const ARCHIVE: &str = "/api/v1/admin/workspaces/archive";
const SHELF: &str = "/api/v1/content/shelves/create";
const BOOK: &str = "/api/v1/content/books/create";
const INVITE: &str = "/api/v1/admin/invitations/individual";

const ALL: &[&str] = &[
    "create_shelf",
    "create_book",
    "create_entry",
    "append_entry",
    "revise_entry",
    "archive_entry",
    "restore_entry",
    "archive_shelf",
    "restore_shelf",
    "purge_entry",
    "manage_retention",
    "publish_guidance",
    "clear_status",
    "invite_read",
    "invite_write",
    "readmit_client",
    "open_enrollment",
    "close_enrollment",
    "revoke_invitation",
    "revoke_grant",
    "recover_client",
    "revoke_recovery",
];

fn assert_actions(actual: &Value, expected: &[&str]) {
    let actions = actual.as_array().unwrap();
    assert_eq!(actions.len(), expected.len(), "{actions:?}");
    for action in expected {
        assert!(
            actions.contains(&json!(action)),
            "missing {action} in {actions:?}"
        );
    }
}

fn identity(session: &Value, role: &str, restricted: bool, actions: &[&str]) {
    let who = &session["identity"];
    assert_eq!(who["scope"]["role"], role);
    assert_eq!(who["key_restricted"], restricted);
    assert_actions(&who["permissions"], actions);
}

fn stored(rows: &[Value], id: &Value, expected: Option<&[&str]>) {
    let row = rows.iter().find(|row| &row["id"] == id).unwrap();
    let permissions = row.get("permissions").unwrap();
    match expected {
        Some(actions) => assert_actions(permissions, actions),
        None => assert!(permissions.is_null()),
    }
}

fn appointment(f: &Fixture, permissions: Value) -> Value {
    json!({
        "workspace_id": f.setup.workspace_id.to_string(),
        "principal": {"kind":"new_principal","name":"workspace operator"},
        "permissions": permissions
    })
}

fn issue(f: &Fixture, principal: &Value, permissions: Value) -> Value {
    json!({
        "workspace_id": f.setup.workspace_id.to_string(),
        "principal_id": principal, "name":"additional key", "expires_at":null,
        "permissions": permissions
    })
}

fn account_change(f: &Fixture, principal: &Value, before: Value, after: Value) -> Value {
    json!({
        "workspace_id": f.setup.workspace_id.to_string(), "principal_id": principal,
        "expected_permissions": before, "permissions": after
    })
}

fn key_change(f: &Fixture, key: &Value, before: Value, after: Value) -> Value {
    json!({
        "workspace_id": f.setup.workspace_id.to_string(), "key_id": key,
        "expected_permissions": before, "permissions": after
    })
}

fn shelf(f: &Fixture, name: &str) -> Value {
    json!({"workspace_id":f.setup.workspace_id.to_string(),"name":name,"description":""})
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_account_and_key_intersection_controls_bearer_and_cookie_writes() {
    let f = Fixture::new().await;
    let owner = f.setup.owner_key.secret();
    let grant = json!(["create_shelf", "create_book"]);
    let cap = json!(["create_shelf"]);
    let member = admin_action(&f, owner, APPOINT, &appointment(&f, grant.clone()), 200).await;
    let principal = &member["principal_id"];
    let extra = admin_action(&f, owner, ISSUE, &issue(&f, principal, cap.clone()), 200).await;
    let bearer = extra["secret"].as_str().unwrap();
    let (cookie, session) = login(&f, bearer, None).await;
    let proof = session["csrf_token"].as_str().unwrap();
    identity(&session, "admin", true, &["create_shelf"]);
    let (inherited, first) = login(&f, member["secret"].as_str().unwrap(), None).await;
    identity(&first, "admin", false, &["create_shelf", "create_book"]);

    let admins = collect_owner_page(&f, "team", "admins").await;
    stored(&admins, principal, Some(&["create_shelf", "create_book"]));
    stored(
        &admins,
        &json!(f.setup.owner_key.principal_id.to_string()),
        None,
    );
    let keys = collect_owner_page(&f, "keys", "keys").await;
    stored(&keys, &member["key_id"], None);
    stored(&keys, &extra["key_id"], Some(&["create_shelf"]));

    let created = admin_action(&f, bearer, SHELF, &shelf(&f, "bearer"), 200).await;
    post(&f, &cookie, proof, SHELF, &shelf(&f, "cookie"), 200).await;
    let book = json!({
        "workspace_id":f.setup.workspace_id.to_string(), "shelf_id":created["id"],
        "name":"notes", "description":""
    });
    admin_action(&f, bearer, BOOK, &book, 403).await;
    post(&f, &cookie, proof, BOOK, &book, 403).await;

    let narrow = account_change(&f, principal, grant.clone(), json!(["create_book"]));
    let completed = json!({"completed":true});
    assert_eq!(
        admin_action(&f, owner, ACCOUNT, &narrow, 200).await,
        completed
    );
    let stale = account_change(&f, principal, grant, Value::Null);
    admin_action(&f, owner, ACCOUNT, &stale, 409).await;
    post(&f, &cookie, proof, SHELF, &shelf(&f, "blocked"), 403).await;
    admin_action(&f, bearer, SHELF, &shelf(&f, "blocked"), 403).await;
    post(&f, &cookie, proof, BOOK, &book, 403).await;
    let admins = collect_owner_page(&f, "team", "admins").await;
    stored(&admins, principal, Some(&["create_book"]));
    let keys = collect_owner_page(&f, "keys", "keys").await;
    stored(&keys, &extra["key_id"], Some(&["create_shelf"]));
    identity(
        &status(&f, &inherited, 200).await["data"],
        "admin",
        false,
        &["create_book"],
    );
    identity(&status(&f, &cookie, 200).await["data"], "admin", true, &[]);

    // Compare against the stored cap even while its effective intersection is empty.
    let stale = key_change(&f, &extra["key_id"], json!([]), Value::Null);
    admin_action(&f, owner, KEY, &stale, 409).await;
    let inherit = key_change(&f, &extra["key_id"], cap, Value::Null);
    assert_eq!(admin_action(&f, owner, KEY, &inherit, 200).await, completed);
    identity(
        &status(&f, &cookie, 200).await["data"],
        "admin",
        false,
        &["create_book"],
    );
    post(&f, &cookie, proof, BOOK, &book, 200).await;
    admin_action(&f, bearer, SHELF, &shelf(&f, "still blocked"), 403).await;
    let keys = collect_owner_page(&f, "keys", "keys").await;
    stored(&keys, &extra["key_id"], None);
    let restore = account_change(&f, principal, json!(["create_book"]), Value::Null);
    assert_eq!(
        admin_action(&f, owner, ACCOUNT, &restore, 200).await,
        completed
    );
    identity(&status(&f, &cookie, 200).await["data"], "admin", false, ALL);
    admin_action(&f, bearer, SHELF, &shelf(&f, "restored"), 200).await;
    team_page(&f, bearer, "team", None, 10, 403).await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn owner_can_cap_a_second_key_but_cannot_restrict_the_owner_account_or_current_key() {
    let f = Fixture::new().await;
    let owner = f.setup.owner_key.secret();
    let (cookie, session) = login(&f, owner, None).await;
    let proof = session["csrf_token"].as_str().unwrap();
    identity(&session, "owner", false, ALL);
    let who = &session["identity"];
    let member = team_member(&f, "recipient").await;
    let request = issue(&f, &who["principal_id"], Value::Null);
    let extra = admin_action(&f, owner, ISSUE, &request, 200).await;
    let secret = extra["secret"].as_str().unwrap();
    let (second, initial) = login(&f, secret, None).await;
    let csrf = initial["csrf_token"].as_str().unwrap();
    identity(&initial, "owner", false, ALL);

    let account = account_change(&f, &who["principal_id"], Value::Null, json!([]));
    post(&f, &cookie, proof, ACCOUNT, &account, 403).await;
    let current = key_change(&f, &who["key_id"], Value::Null, json!([]));
    post(&f, &cookie, proof, KEY, &current, 403).await;
    admin_action(&f, owner, KEY, &current, 403).await;
    let cap = json!(["create_shelf"]);
    let restrict = key_change(&f, &extra["key_id"], Value::Null, cap.clone());
    assert_eq!(
        post(&f, &cookie, proof, KEY, &restrict, 200).await["data"],
        json!({"completed":true})
    );
    identity(&status(&f, &cookie, 200).await["data"], "owner", false, ALL);
    identity(
        &status(&f, &second, 200).await["data"],
        "owner",
        true,
        &["create_shelf"],
    );
    post(&f, &second, csrf, SHELF, &shelf(&f, "owner shelf"), 200).await;
    let lift = key_change(&f, &extra["key_id"], cap, Value::Null);
    let edit = account_change(&f, &member["principal_id"], Value::Null, json!([]));
    let workspace = target(&f);
    for (path, body) in [
        (KEY, &lift),
        (ACCOUNT, &edit),
        (ISSUE, &request),
        (ARCHIVE, &workspace),
    ] {
        post(&f, &second, csrf, path, body, 403).await;
        admin_action(&f, secret, path, body, 403).await;
    }
    team_page(&f, secret, "team", None, 10, 403).await;
    team_page(&f, secret, "keys", None, 10, 403).await;
    transfer_owner(&f, secret, &member["principal_id"], 403).await;
    admin_action(&f, owner, KEY, &lift, 200).await;
    identity(&status(&f, &second, 200).await["data"], "owner", false, ALL);
    post(&f, &second, csrf, ACCOUNT, &edit, 200).await;

    // Even a cap naming every action excludes owner-only operations.
    let explicit = key_change(&f, &extra["key_id"], Value::Null, json!(ALL));
    admin_action(&f, owner, KEY, &explicit, 200).await;
    post(&f, &second, csrf, ISSUE, &request, 403).await;
    identity(&status(&f, &second, 200).await["data"], "owner", true, ALL);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn read_only_account_and_key_keep_client_invitation_and_recovery_reads() {
    let f = Fixture::new().await;
    let owner = f.setup.owner_key.secret();
    let (client, key) = f.enroll().await;
    let scope = json!({"kind":"workspace","workspace_id":f.setup.workspace_id.to_string()});
    let ticket = recovery_ticket(&f, owner, &client, scope.clone()).await;
    let recovery = json!({"client_id":client["client_id"],"scope":scope});
    let member = admin_action(&f, owner, APPOINT, &appointment(&f, json!([])), 200).await;
    let full = team_member(&f, "full administrator").await;
    let request = issue(&f, &full["principal_id"], json!([]));
    let limited = admin_action(&f, owner, ISSUE, &request, 200).await;
    let admins = collect_owner_page(&f, "team", "admins").await;
    stored(&admins, &member["principal_id"], Some(&[]));
    stored(&admins, &full["principal_id"], None);
    let keys = collect_owner_page(&f, "keys", "keys").await;
    stored(&keys, &limited["key_id"], Some(&[]));

    for (credential, restricted) in [(&member, false), (&limited, true)] {
        let secret = credential["secret"].as_str().unwrap();
        let (cookie, session) = login(&f, secret, None).await;
        identity(&session, "admin", restricted, &[]);
        let proof = session["csrf_token"].as_str().unwrap();
        let grants = grant_page(&f, secret, f.setup.workspace_id, None, 10, 200).await;
        assert_eq!(grants["grants"][0]["client_id"], client["client_id"]);
        let invitations = admin_action(
            &f,
            secret,
            "/api/v1/admin/invitations/list",
            &target(&f),
            200,
        )
        .await;
        assert_eq!(invitations["invitations"][0]["status"]["uses"], 1);
        let tickets = post(
            &f,
            &cookie,
            proof,
            "/api/v1/admin/recovery/list",
            &recovery,
            200,
        )
        .await;
        assert_eq!(
            tickets["data"]["invitations"][0]["invitation_id"],
            ticket["invitation_id"]
        );
        assert!(
            !tickets
                .to_string()
                .contains(ticket["secret"].as_str().unwrap())
        );
        post(&f, &cookie, proof, RETENTION, &target(&f), 200).await;
        post(&f, &cookie, proof, SHELF, &shelf(&f, "denied"), 403).await;
        let revoke = json!({"grant_id":grants["grants"][0]["id"]});
        admin_action(&f, secret, "/api/v1/admin/grants/revoke", &revoke, 403).await;
        let revoke = json!({"invitation_id":ticket["invitation_id"]});
        admin_action(&f, secret, "/api/v1/admin/recovery/revoke", &revoke, 403).await;
    }

    // The enrolled read-write client still uses its own grant.
    let private = f.private_client(client["certificate_pem"].as_str().unwrap(), &key);
    let response = private
        .post(f.mtls(SHELF))
        .json(&shelf(&f, "client"))
        .send()
        .await
        .unwrap();
    assert_eq!(json_reply(response, 200).await["data"]["name"], "client");
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn permission_requests_validate_both_lists_and_reject_non_owner_escalation() {
    let f = Fixture::new().await;
    let owner = f.setup.owner_key.secret();
    let member = admin_action(&f, owner, APPOINT, &appointment(&f, json!([])), 200).await;
    let principal = &member["principal_id"];
    let extra = admin_action(&f, owner, ISSUE, &issue(&f, principal, json!([])), 200).await;
    let (cookie, session) = login(&f, member["secret"].as_str().unwrap(), None).await;
    let proof = session["csrf_token"].as_str().unwrap();
    let invalid = [
        json!(["create_shelf", "create_shelf"]),
        json!(["manage_keys"]),
    ];
    let admins = collect_owner_page(&f, "team", "admins").await;
    let keys = collect_owner_page(&f, "keys", "keys").await;
    for bad in &invalid {
        admin_action(&f, owner, APPOINT, &appointment(&f, bad.clone()), 400).await;
        admin_action(&f, owner, ISSUE, &issue(&f, principal, bad.clone()), 400).await;
    }
    for (path, body) in [
        (
            ACCOUNT,
            account_change(&f, principal, json!([]), Value::Null),
        ),
        (
            KEY,
            key_change(&f, &extra["key_id"], json!([]), Value::Null),
        ),
    ] {
        for field in ["permissions", "expected_permissions"] {
            let mut malformed = body.clone();
            malformed.as_object_mut().unwrap().remove(field).unwrap();
            admin_action(&f, owner, path, &malformed, 400).await;
            for bad in &invalid {
                malformed[field] = bad.clone();
                admin_action(&f, owner, path, &malformed, 400).await;
            }
        }
        post(&f, &cookie, proof, path, &body, 403).await;
        admin_action(&f, extra["secret"].as_str().unwrap(), path, &body, 403).await;
        admin_action(&f, f.setup.instance_key.secret(), path, &body, 403).await;
        let mut conflict = body;
        conflict["expected_permissions"] = Value::Null;
        conflict["permissions"] = json!(["create_shelf"]);
        admin_action(&f, owner, path, &conflict, 409).await;
    }
    assert_eq!(collect_owner_page(&f, "team", "admins").await, admins);
    assert_eq!(collect_owner_page(&f, "keys", "keys").await, keys);
    identity(&status(&f, &cookie, 200).await["data"], "admin", false, &[]);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reappointment_resets_only_that_membership_and_never_revives_revoked_keys() {
    let f = Fixture::new().await;
    let owner = f.setup.owner_key.secret();
    let other = f.second();
    let first = admin_action(&f, owner, APPOINT, &appointment(&f, json!([])), 200).await;
    let principal = &first["principal_id"];
    let old = first["secret"].as_str().unwrap();
    let (old_cookie, _) = login(&f, old, None).await;
    let mut existing = json!({
        "workspace_id":other.workspace_id.to_string(),
        "principal":{"kind":"existing","principal_id":principal},
        "permissions":["invite_read"]
    });
    let second = admin_action(&f, other.owner_key.secret(), APPOINT, &existing, 200).await;
    let (other_cookie, second_session) = login(&f, second["secret"].as_str().unwrap(), None).await;
    identity(&second_session, "admin", false, &["invite_read"]);
    let mut edit = account_change(&f, principal, json!(["invite_read"]), Value::Null);
    edit["workspace_id"] = existing["workspace_id"].clone();
    admin_action(&f, owner, ACCOUNT, &edit, 403).await;
    let mut cap = key_change(&f, &second["key_id"], Value::Null, json!([]));
    admin_action(&f, owner, KEY, &cap, 403).await;
    cap["workspace_id"] = existing["workspace_id"].clone();
    admin_action(&f, owner, KEY, &cap, 403).await;

    let revoke = json!({"workspace_id":f.setup.workspace_id.to_string(),"principal_id":principal});
    admin_action(&f, owner, "/api/v1/admin/team/revoke", &revoke, 200).await;
    existing["workspace_id"] = revoke["workspace_id"].clone();
    existing["permissions"] = Value::Null;
    let fresh = admin_action(&f, owner, APPOINT, &existing, 200).await;
    assert_eq!(&fresh["principal_id"], principal);
    assert_ne!(fresh["key_id"], first["key_id"]);
    status(&f, &old_cookie, 401).await;
    admin_action(&f, old, SHELF, &shelf(&f, "revoked"), 401).await;
    let secret = fresh["secret"].as_str().unwrap();
    let (_, session) = login(&f, secret, None).await;
    identity(&session, "admin", false, ALL);
    admin_action(&f, secret, SHELF, &shelf(&f, "fresh"), 200).await;
    let mut foreign = shelf(&f, "foreign");
    foreign["workspace_id"] = json!(other.workspace_id.to_string());
    admin_action(&f, secret, SHELF, &foreign, 403).await;
    identity(
        &status(&f, &other_cookie, 200).await["data"],
        "admin",
        false,
        &["invite_read"],
    );
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn workspace_state_and_transfer_change_live_authority_without_removing_key_caps() {
    let f = Fixture::new().await;
    let owner = f.setup.owner_key.secret();
    let grant = appointment(&f, json!(["invite_read"]));
    let member = admin_action(&f, owner, APPOINT, &grant, 200).await;
    let secret = member["secret"].as_str().unwrap();
    let (cookie, session) = login(&f, secret, None).await;
    let proof = session["csrf_token"].as_str().unwrap();
    identity(&session, "admin", false, &["invite_read"]);
    let invitation = |role: &str| json!({"workspace_id":f.setup.workspace_id.to_string(),"role":role,"expires_at":now()+3600});
    let read = invitation("read");
    let write = invitation("read_write");
    post(&f, &cookie, proof, INVITE, &read, 200).await;
    post(&f, &cookie, proof, INVITE, &write, 403).await;
    admin_action(&f, owner, ARCHIVE, &target(&f), 200).await;
    identity(&status(&f, &cookie, 200).await["data"], "admin", false, &[]);
    post(&f, &cookie, proof, INVITE, &read, 403).await;
    admin_action(
        &f,
        owner,
        "/api/v1/admin/workspaces/reactivate",
        &target(&f),
        200,
    )
    .await;
    identity(
        &status(&f, &cookie, 200).await["data"],
        "admin",
        false,
        &["invite_read"],
    );
    admin_action(&f, secret, INVITE, &read, 200).await;

    let request = issue(&f, &member["principal_id"], json!([]));
    let limited = admin_action(&f, owner, ISSUE, &request, 200).await;
    let capped = limited["secret"].as_str().unwrap();
    let (second, initial) = login(&f, capped, None).await;
    identity(&initial, "admin", true, &[]);
    transfer_owner(&f, owner, &member["principal_id"], 200).await;
    identity(&status(&f, &cookie, 200).await["data"], "owner", false, ALL);
    identity(&status(&f, &second, 200).await["data"], "owner", true, &[]);
    post(&f, &cookie, proof, INVITE, &write, 200).await;
    admin_action(&f, capped, INVITE, &read, 403).await;
    team_page(&f, capped, "keys", None, 10, 403).await;
    let roster = team_page(&f, secret, "team", None, 10, 200).await;
    stored(
        roster["admins"].as_array().unwrap(),
        &member["principal_id"],
        None,
    );
    f.finish().await;
}
