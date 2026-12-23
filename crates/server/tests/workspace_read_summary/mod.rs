// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

const PATH: &str = "/api/v1/admin/workspaces/read-summary";

async fn issue(f: &Fixture, principal: &Value, expires: Option<i64>) -> (String, Value) {
    let workspace = f.setup.workspace_id.to_string();
    let key = admin_action(
        f,
        f.setup.owner_key.secret(),
        "/api/v1/admin/keys/issue",
        &json!({"workspace_id":workspace, "principal_id":principal,
            "name":"summary", "expires_at":expires, "permissions":[]}),
        200,
    )
    .await;
    let body = json!({"instance_id":f.trust.instance_id, "workspace_id":workspace,
        "owner_id":f.setup.owner_key.principal_id.to_string(),
        "key_id":key["key_id"], "principal_id":principal});
    (key["secret"].as_str().unwrap().to_owned(), body)
}

#[tokio::test]
async fn read_summary_checks_every_binding_and_returns_only_scoped_totals() {
    let f = Fixture::new().await;
    let second = f.second();
    let owner = f.setup.owner_key.secret();
    let principal = team_member(&f, "private name").await["principal_id"].clone();
    let expiry = now() + 3600;
    let (key, body) = issue(&f, &principal, Some(expiry)).await;
    let shelf =
        |id: Uuid| json!({"workspace_id":id.to_string(), "name":"private", "description":""});
    let create = "/api/v1/content/shelves/create";
    admin_action(
        &f,
        second.owner_key.secret(),
        create,
        &shelf(second.workspace_id),
        200,
    )
    .await;
    admin_action(&f, &key, create, &shelf(f.setup.workspace_id), 403).await;
    assert_eq!(admin_action(&f, &key, PATH, &body, 200).await["shelves"], 0);
    admin_action(&f, owner, create, &shelf(f.setup.workspace_id), 200).await;
    let before = management_counts(&f);
    assert_eq!(
        admin_action(&f, &key, PATH, &body, 200).await,
        json!({"instance_id":f.trust.instance_id, "workspace_id":body["workspace_id"],
            "expires_at":expiry,"shelves":1, "books":0, "entries":0, "archived_entries":0})
    );
    public_action(&f, PATH, &body, 401).await;
    for field in [
        "principal_id",
        "key_id",
        "instance_id",
        "owner_id",
        "workspace_id",
    ] {
        let mut changed = body.clone();
        changed[field] = json!(second.workspace_id.to_string());
        admin_action(&f, &key, PATH, &changed, 403).await;
    }
    let mut changed = body.clone();
    changed["user"] = json!("extra");
    admin_action(&f, &key, PATH, &changed, 400).await;
    for unscoped in [&f.setup.instance_key, &f.setup.owner_key] {
        let mut changed = body.clone();
        changed["key_id"] = json!(unscoped.id.to_string());
        changed["principal_id"] = json!(unscoped.principal_id.to_string());
        admin_action(&f, unscoped.secret(), PATH, &changed, 403).await;
    }
    assert_eq!(before, management_counts(&f));
    f.finish().await;
}

#[tokio::test]
async fn read_summary_refuses_widened_cap_archive_and_changed_owner_even_for_surviving_admin() {
    let f = Fixture::new().await;
    let owner = f.setup.owner_key.secret();
    let principal = team_member(&f, "reader").await["principal_id"].clone();
    let (key, body) = issue(&f, &principal, Some(now() + 3600)).await;
    admin_action(&f, &key, PATH, &body, 200).await;
    for (previous, next, status) in [
        (json!([]), json!(["create_shelf"]), 403),
        (json!(["create_shelf"]), Value::Null, 403),
        (Value::Null, json!([]), 200),
    ] {
        admin_action(
            &f,
            owner,
            "/api/v1/admin/keys/permissions",
            &json!({"workspace_id":body["workspace_id"],"key_id":body["key_id"],
                "expected_permissions":previous,"permissions":next}),
            200,
        )
        .await;
        admin_action(&f, &key, PATH, &body, status).await;
    }
    for (action, status) in [("archive", 403), ("reactivate", 200)] {
        admin_action(
            &f,
            owner,
            &format!("/api/v1/admin/workspaces/{action}"),
            &json!({"workspace_id":body["workspace_id"]}),
            200,
        )
        .await;
        admin_action(&f, &key, PATH, &body, status).await;
    }
    let new_owner = team_member(&f, "successor").await;
    transfer_owner(&f, owner, &new_owner["principal_id"], 200).await;
    inspect_workspace(&f, &key, &body["workspace_id"], 200).await;
    admin_action(&f, &key, PATH, &body, 403).await;
    f.finish().await;
}

#[tokio::test]
async fn read_summary_requires_live_expiring_key_and_principal() {
    let f = Fixture::new().await;
    let principal = team_member(&f, "reader").await["principal_id"].clone();
    let (permanent, target) = issue(&f, &principal, None).await;
    admin_action(&f, &permanent, PATH, &target, 403).await;
    for change in ["expiry", "revocation", "disabled"] {
        let (key, body) = issue(&f, &principal, Some(now() + 3600)).await;
        admin_action(&f, &key, PATH, &body, 200).await;
        if change == "revocation" {
            admin_action(
                &f,
                f.setup.owner_key.secret(),
                "/api/v1/admin/keys/revoke",
                &json!({"workspace_id":body["workspace_id"],"key_id":body["key_id"]}),
                200,
            )
            .await;
        } else if change == "expiry" {
            f.db()
                .execute(
                    "UPDATE ccp_admin_keys SET expires_at=?1 WHERE id=?2",
                    rusqlite::params![now(), body["key_id"].as_str().unwrap()],
                )
                .unwrap();
        } else {
            f.db()
                .execute(
                    "UPDATE ccp_admin_principals SET enabled=0 WHERE id=?1",
                    [principal.as_str().unwrap()],
                )
                .unwrap();
        }
        admin_action(&f, &key, PATH, &body, 401).await;
    }
    f.finish().await;
}
