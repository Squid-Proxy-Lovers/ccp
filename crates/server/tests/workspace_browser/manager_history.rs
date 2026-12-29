// SPDX-License-Identifier: AGPL-3.0-or-later

//! Exercise durable Manager history without configuring a chat provider.
use super::*;

const HISTORY: &str = "/api/v1/admin/manager/history";

// Manager configuration is process-wide. Run each case in its own environment
// without mutating any variables while other HTTP tests are running.
fn configured(test: &str, mode: &str) -> bool {
    if std::env::var("CCP_MANAGER").unwrap_or_default() == mode
        && std::env::var_os("CCP_MANAGER_CHAT_SOCKET").is_none()
    {
        return true;
    }
    let module = module_path!().split_once("::").unwrap().1;
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg(format!("{module}::{test}"))
        .env("CCP_MANAGER", mode)
        .env_remove("CCP_MANAGER_CHAT_SOCKET")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("1 passed"),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    false
}

struct Browser<'a> {
    f: &'a Fixture,
    cookie: String,
    proof: String,
}

impl<'a> Browser<'a> {
    async fn new(f: &'a Fixture, key: &str) -> Self {
        let (cookie, session) = login(f, key, None).await;
        Self {
            f,
            cookie,
            proof: session["csrf_token"].as_str().unwrap().into(),
        }
    }

    async fn send(&self, mut body: Value, expected: u16) -> Value {
        if body.get("workspace_id").is_none() {
            body["workspace_id"] = target(self.f)["workspace_id"].take();
        }
        post(self.f, &self.cookie, &self.proof, HISTORY, &body, expected).await
    }

    async fn ok(&self, body: Value) -> Value {
        self.send(body, 200).await["data"].take()
    }
}

fn create(id: &str) -> Value {
    json!({
        "operation":"append", "id":id, "expected_revision":0, "title":"Design review",
        "messages":[{"role":"user","content":"Which invitations are open?"}]
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn disabled() {
    if !configured("disabled", "") {
        return;
    }
    let f = Fixture::new().await;
    let owner = Browser::new(&f, f.setup.owner_key.secret()).await;
    for body in [
        json!({"operation":"list"}),
        create(&Uuid::new_v4().to_string()),
    ] {
        code(&owner.send(body, 404).await, "not_found");
    }
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn persists_searches_and_checks_revisions() {
    if !configured("persists_searches_and_checks_revisions", "local") {
        return;
    }
    let f = Fixture::new().await;
    let owner = Browser::new(&f, f.setup.owner_key.secret()).await;
    let id = Uuid::new_v4().to_string();
    let first = create(&id);
    let start = now();
    let created = owner.ok(first.clone()).await;
    let timestamp = created["updated_at"].as_i64().unwrap();
    assert!((start..=now()).contains(&timestamp));
    assert_eq!(
        created,
        json!({
            "id":id,"title":"Design review","revision":1,"count":1,"updated_at":timestamp
        })
    );
    code(&owner.send(first.clone(), 409).await, "content_conflict");
    let reply = json!({"role":"assistant","content":"Two invitations are open."});
    let append = json!({"operation":"append","id":id,"expected_revision":1,"messages":[reply]});
    let updated = owner.ok(append.clone()).await;
    assert_eq!(updated["revision"], 2);
    assert_eq!(updated["count"], 2);

    let mut other = create(&Uuid::new_v4().to_string());
    other["title"] = json!("Onboarding");
    other["messages"][0]["content"] = json!("Explain shelves.");
    let second = owner.ok(other).await;
    let list = json!({"operation":"list"});
    assert_eq!(
        owner.ok(list.clone()).await,
        json!({"chats":[second,updated]})
    );
    let rename = json!({"operation":"rename","id":id,"expected_revision":2,"title":"Launch"});
    let renamed = owner.ok(rename.clone()).await;
    assert_eq!(
        renamed,
        json!({
            "id":id, "title":"Launch", "revision":3, "count":2, "updated_at":renamed["updated_at"]
        })
    );
    for stale in [
        append,
        rename,
        json!({"operation":"delete","id":id,"expected_revision":2}),
    ] {
        code(&owner.send(stale, 409).await, "content_conflict");
    }
    let f = deletion::restart(f).await;
    let owner = Browser::new(&f, f.setup.owner_key.secret()).await;
    assert_eq!(
        owner.ok(list.clone()).await,
        json!({"chats":[renamed,second]})
    );
    for query in ["Launch", "invitations"] {
        assert_eq!(
            owner.ok(json!({"operation":"list","query":query})).await,
            json!({"chats":[renamed]})
        );
    }
    let get = json!({"operation":"get","id":id});
    let mut expected = renamed;
    expected["messages"] = json!([first["messages"][0], reply]);
    assert_eq!(owner.ok(get.clone()).await, expected);
    let delete = json!({"operation":"delete","id":id,"expected_revision":3});
    assert_eq!(owner.ok(delete).await, json!({"id":id,"deleted":true}));
    code(&owner.send(get, 404).await, "not_found");
    assert_eq!(owner.ok(list).await, json!({"chats":[second]}));
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn requires_live_browser_session_and_matching_scope() {
    if !configured("requires_live_browser_session_and_matching_scope", "local") {
        return;
    }
    let f = Fixture::new().await;
    let key = f.setup.owner_key.secret();
    let owner = Browser::new(&f, key).await;
    let mut list = target(&f);
    list["operation"] = json!("list");
    public_action(&f, HISTORY, &list, 401).await;
    admin_action(&f, key, HISTORY, &list, 400).await;
    let (identity, pair) = f.enroll().await;
    let mtls = f.private_client(identity["certificate_pem"].as_str().unwrap(), &pair);
    json_reply(
        mtls.post(f.mtls(HISTORY)).json(&list).send().await.unwrap(),
        404,
    )
    .await;
    post(&f, &owner.cookie, "wrong", HISTORY, &list, 403).await;
    let without_origin = f
        .public_client()
        .post(f.url(HISTORY))
        .header("cookie", &owner.cookie)
        .header("x-ccp-csrf", &owner.proof)
        .json(&list)
        .send()
        .await
        .unwrap();
    json_reply(without_origin, 403).await;
    for workspace in [Value::Null, json!(f.second().workspace_id.to_string())] {
        owner
            .send(json!({"operation":"list","workspace_id":workspace}), 403)
            .await;
    }
    let id = Uuid::new_v4().to_string();
    let created = owner.ok(create(&id)).await;
    let another = admin_action(&f, key, "/api/v1/admin/team/appoint", &json!({
        "workspace_id":list["workspace_id"],"principal":{"kind":"new_principal","name":"Reviewer"}
    }), 200).await;
    let same_owner = admin_action(&f, key, "/api/v1/admin/keys/issue", &json!({
        "workspace_id":list["workspace_id"],"principal_id":f.setup.owner_key.principal_id.to_string(),
        "name":"Other owner key","expires_at":null
    }), 200).await;
    for other in [
        another["secret"].as_str().unwrap(),
        same_owner["secret"].as_str().unwrap(),
        f.setup.instance_key.secret(),
    ] {
        let browser = Browser::new(&f, other).await;
        assert_eq!(browser.ok(list.clone()).await, json!({"chats":[]}));
        for request in [
            json!({"operation":"get","id":id}),
            json!({"operation":"append","id":id,"expected_revision":1,"messages":create(&id)["messages"]}),
            json!({"operation":"rename","id":id,"title":"Other","expected_revision":1}),
            json!({"operation":"delete","id":id,"expected_revision":1}),
        ] {
            code(&browser.send(request, 404).await, "not_found");
        }
    }
    let revoked = Browser::new(&f, another["secret"].as_str().unwrap()).await;
    let revoke = json!({"workspace_id":list["workspace_id"],"key_id":another["key_id"]});
    admin_action(&f, key, "/api/v1/admin/keys/revoke", &revoke, 200).await;
    revoked.send(list.clone(), 401).await;

    let global = Browser::new(&f, f.setup.instance_key.secret()).await;
    let mut unselected = create(&id);
    unselected["workspace_id"] = Value::Null;
    let global_chat = global.ok(unselected).await;
    assert_eq!(global.ok(list.clone()).await, json!({"chats":[]}));
    assert_eq!(
        global
            .ok(json!({"operation":"list","workspace_id":null}))
            .await,
        json!({"chats":[global_chat]})
    );
    assert_eq!(owner.ok(list.clone()).await, json!({"chats":[created]}));
    post(&f, &owner.cookie, &owner.proof, LOGOUT, &json!({}), 200).await;
    owner.send(list, 401).await;
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn validates_bytes_roles_and_private_text_before_writing() {
    if !configured(
        "validates_bytes_roles_and_private_text_before_writing",
        "local",
    ) {
        return;
    }
    let f = Fixture::new().await;
    let owner = Browser::new(&f, f.setup.owner_key.secret()).await;
    let id = Uuid::new_v4().to_string();
    let mut boundary = create(&id);
    boundary["title"] = json!("🦑".repeat(40));
    boundary["messages"][0]["content"] = json!("🦑".repeat(2048));
    let mut too_long = boundary.clone();
    too_long["title"] = json!(format!("{}x", "🦑".repeat(40)));
    owner.send(too_long, 400).await;
    let mut too_long = boundary.clone();
    too_long["messages"][0]["content"] = json!(format!("{}x", "🦑".repeat(2048)));
    owner.send(too_long, 400).await;
    let meta = owner.ok(boundary.clone()).await;
    for private in [
        f.setup.owner_key.secret(),
        &owner.proof,
        "Authorization: Bearer example",
    ] {
        for request in [
            json!({"operation":"list","query":private}),
            json!({"operation":"rename","id":id,"title":private,"expected_revision":1}),
            json!({"operation":"append","id":id,"expected_revision":1,"messages":[
                {"role":"user","content":"Safe first message"}, {"role":"result","content":private}
            ]}),
        ] {
            let result = owner.send(request, 400).await;
            code(&result, "invalid_request");
            assert!(!result.to_string().contains(private));
        }
    }
    for messages in [
        json!([]),
        json!([{"role":"system","content":"Instructions"}]),
        json!([{"role":"action","content":"Create","command":"create_shelf"}]),
    ] {
        owner
            .send(
                json!({"operation":"append","id":id,"expected_revision":1,"messages":messages}),
                400,
            )
            .await;
    }
    let mut expected = meta;
    expected["messages"] = boundary["messages"].take();
    assert_eq!(owner.ok(json!({"operation":"get","id":id})).await, expected);
    f.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn full_transcript_round_trips_as_text_only() {
    if !configured("full_transcript_round_trips_as_text_only", "local") {
        return;
    }
    let f = Fixture::new().await;
    let owner = Browser::new(&f, f.setup.owner_key.secret()).await;
    let id = Uuid::new_v4().to_string();
    let roles = [
        "user",
        "assistant",
        "planner",
        "reviewer",
        "researcher",
        "analyst",
        "local_user",
        "local_assistant",
        "action",
        "result",
    ];
    let messages: Vec<_> = roles
        .iter()
        .cycle()
        .take(200)
        .enumerate()
        .map(|(n, role)| json!({"role":role,"content":format!("Create shelf {n}")}))
        .collect();
    let mut body = create(&id);
    body["messages"] = json!(messages);
    let mut saved = owner.ok(body).await;
    assert_eq!(saved["count"], 200);
    assert_eq!(saved["revision"], 1);
    let append = json!({
        "operation":"append","id":id,"expected_revision":1,
        "messages":[{"role":"user","content":"One more question"}]
    });
    code(&owner.send(append, 413).await, "request_too_large");
    saved["messages"] = json!(messages);
    assert_eq!(owner.ok(json!({"operation":"get","id":id})).await, saved);

    let overview = json!({"workspace_id":f.setup.workspace_id.to_string(),"days":1});
    let reply = post(
        &f,
        &owner.cookie,
        &owner.proof,
        "/api/v1/admin/workspaces/overview",
        &overview,
        200,
    )
    .await;
    assert_eq!(reply["data"]["totals"]["shelves"], 0);
    f.finish().await;
}
