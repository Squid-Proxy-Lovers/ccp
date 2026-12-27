// SPDX-License-Identifier: AGPL-3.0-or-later

//! Exercise the exact browser contracts used after local confirmation.
// An old review or a suggested plan is never authority to write.
use super::*;

const CREATE: &str = "/api/v1/admin/workspaces/create";
const SHELF: &str = "/api/v1/content/shelves/create";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn manager_creation_contracts_check_current_authority_and_isolate_receipts() {
    let f = Fixture::new().await;
    let owner = f.setup.owner_key.secret();
    let workspace = f.setup.workspace_id.to_string();
    let grant = json!(["create_shelf"]);
    let admin = admin_action(
        &f,
        owner,
        "/api/v1/admin/team/appoint",
        &json!({
            "workspace_id": workspace, "principal": {"kind":"new_principal","name":"reviewer"},
            "permissions": grant
        }),
        200,
    )
    .await;
    let key = admin["secret"].as_str().unwrap();
    let (cookie, session) = login(&f, key, None).await;
    let proof = session["csrf_token"].as_str().unwrap();
    let create = json!({
        "name": "Design reviews", "owner": {"kind":"new_principal","name":"Sam"},
        "key_expires_at": null
    });
    let mut shelf = json!({"workspace_id":workspace,"name":"Open","description":""});
    post(&f, &cookie, proof, CREATE, &create, 403).await;
    post(&f, &cookie, proof, SHELF, &shelf, 200).await;
    shelf["name"] = json!("Pending review");

    // Same cookie and CSRF proof. The operator lost permission after review.
    admin_action(
        &f,
        owner,
        "/api/v1/admin/team/permissions",
        &json!({
            "workspace_id": workspace, "principal_id": admin["principal_id"],
            "expected_permissions": grant, "permissions": []
        }),
        200,
    )
    .await;
    post(&f, &cookie, proof, SHELF, &shelf, 403).await;
    post(&f, &cookie, proof, CREATE, &create, 403).await;
    let (global, account) = login(&f, f.setup.instance_key.secret(), None).await;
    let instance_proof = account["csrf_token"].as_str().unwrap();
    post(&f, &global, instance_proof, SHELF, &shelf, 403).await;
    let created = post(&f, &global, instance_proof, CREATE, &create, 200).await;
    let issued = created["data"]["owner_key"].as_str().unwrap();
    let stats = "/api/v1/admin/workspaces/overview";
    let body = json!({"workspace_id":workspace, "days":1});
    let result = post(&f, &cookie, proof, stats, &body, 200).await;
    assert_eq!(result["data"]["totals"]["shelves"], 1);
    for private in [issued, key, proof, owner] {
        assert!(!result.to_string().contains(private));
    }
    let other = json!({"workspace_id":created["data"]["workspace_id"], "days":1});
    post(&f, &cookie, proof, stats, &other, 403).await;
    post(&f, &cookie, proof, LOGOUT, &json!({}), 200).await;
    post(&f, &cookie, proof, stats, &body, 401).await;
    f.finish().await;
}
