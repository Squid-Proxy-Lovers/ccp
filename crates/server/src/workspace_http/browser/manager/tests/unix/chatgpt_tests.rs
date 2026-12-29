// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use std::fs::{Permissions, set_permissions};
use tokio::net::UnixListener;

fn authorize() -> String {
    format!(
        "https://auth.openai.com/api/accounts/authorize?client_id=dynamic_agent_client\
        &ext_agent_host_id=urn%3Auuid%3A{}&response_type=code\
        &redirect_uri=http%3A%2F%2F127.0.0.1%3A42123%2Fauth%2Fcallback\
        &scope=openid+profile+email+offline_access+resource.invoke+chatgpt.tokens.use.direct\
        &resource=https%3A%2F%2Fapi.openai.com%2Fv1&state={}&nonce={}\
        &code_challenge_method=S256&code_challenge={}&agent_name_hint=CCP+Manager",
        Uuid::new_v4(),
        "a".repeat(43),
        "b".repeat(43),
        "c".repeat(43)
    )
}

impl Fixture {
    pub(super) fn broker(&mut self) -> UnixListener {
        let directory = self.dir.path().canonicalize().unwrap();
        Arc::get_mut(&mut self.state)
            .unwrap()
            .browser_sessions
            .manager = Manager::parse(directory.clone());
        let path = directory.join("chatgpt.sock");
        let listener = UnixListener::bind(&path).unwrap();
        set_permissions(&path, Permissions::from_mode(0o600)).unwrap();
        listener
    }

    fn prepare(&self) -> Input {
        let mut input = self.input(self.setup.instance_key.id, None);
        edit(&mut input, json!({"provider":"chatgpt"}));
        input
    }

    async fn session(&self, origin: &str) -> Value {
        let mut status = self.input_at(self.setup.instance_key.id, None, origin);
        status.path = browser::STATUS.into();
        status.method = Method::GET;
        status.body.clear();
        self.send(&status).await.unwrap()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn chatgpt_requires_private_socket_and_https_loopback_on_login_status_and_use() {
    let mut f = Fixture::new().await;
    let input = f.prepare();
    assert!(f.session(ORIGIN).await.get("manager_chatgpt").is_none());
    assert!(matches!(f.send(&input).await, Err(Error::Unavailable)));
    let _broker = f.broker();
    for origin in [
        ORIGIN,
        "https://127.0.0.1",
        "https://localhost:9443",
        "https://127.0.0.1:443",
    ] {
        assert_eq!(f.session(origin).await["manager_chatgpt"], true);
    }
    for origin in [
        "http://localhost",
        "https://localhost.example",
        "https://[::1]",
        "https://127.0.0.1:0",
        "https://127.0.0.1:65536",
        "https://localhost/",
    ] {
        assert!(f.session(origin).await.get("manager_chatgpt").is_none());
        let mut remote = f.input_at(f.setup.instance_key.id, None, origin);
        remote.body = input.body.clone();
        assert!(matches!(f.send(&remote).await, Err(Error::Forbidden)));
    }
    let mut login = f.prepare();
    login.path = browser::LOGIN.into();
    login.cookie = None;
    login.csrf = Some("login".into());
    login.body = serde_json::to_vec(&json!({"key":f.setup.instance_key.secret()})).unwrap();
    assert_eq!(f.send(&login).await.unwrap()["manager_chatgpt"], true);

    let path = f.dir.path().canonicalize().unwrap().join("chatgpt.sock");
    let manager = &mut Arc::get_mut(&mut f.state).unwrap().browser_sessions.manager;
    manager.as_mut().unwrap().chat_socket = Some(path.clone());
    assert!(f.session(ORIGIN).await.get("manager_chat").is_none());
    set_permissions(&path, Permissions::from_mode(0o660)).unwrap();
    assert!(f.session(ORIGIN).await.get("manager_chatgpt").is_none());
    assert!(matches!(f.send(&input).await, Err(Error::Unavailable)));
    set_permissions(&path, Permissions::from_mode(0o600)).unwrap();
    let other = path.with_file_name("other.sock");
    std::fs::rename(&path, &other).unwrap();
    std::os::unix::fs::symlink(other, &path).unwrap();
    assert!(f.session(ORIGIN).await.get("manager_chatgpt").is_none());
    assert!(matches!(f.send(&input).await, Err(Error::Unavailable)));
}

#[test]
fn chatgpt_only_relays_broker_authorization_urls() {
    let url = authorize();
    assert!(chatgpt::authorize_url(&url));
    let returning = url
        .replace("dynamic_agent_client", "issued.client")
        .replace("&agent_name_hint=CCP+Manager", "");
    assert!(chatgpt::authorize_url(&returning));
    for (from, to) in [
        ("https:", "http:"),
        ("auth.openai.com", "auth.openai.com.example"),
        ("auth.openai.com", "user@auth.openai.com"),
        ("/api/", "/other/../api/"),
        ("127.0.0.1", "127.1"),
        ("127.0.0.1", "localhost"),
        ("127.0.0.1", "example.com"),
        ("42123", "65536"),
        ("42123", "0"),
        ("callback", "callback%23fragment"),
        ("callback", "elsewhere"),
        ("http%3A", "https%3A"),
        ("S256", "plain"),
        ("&nonce=", "&state="),
        ("&nonce=", "&other="),
        ("offline_access", "other_scope"),
        ("CCP+Manager", "CCP+Manager#fragment"),
        ("api.openai.com", "example.com"),
        ("&agent_name_hint=", "&code_verifier="),
        ("CCP+Manager", "CCP+Manager&extra=1"),
    ] {
        assert!(
            !chatgpt::authorize_url(&url.replace(from, to)),
            "{from} -> {to}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn chatgpt_frame_separates_the_session_from_the_saved_account() {
    let mut f = Fixture::new().await;
    let broker = f.broker();
    let mut input = f.prepare();
    let original = input.body.clone();
    let nonce = serde_json::from_slice::<Value>(&original).unwrap()["nonce"].clone();
    let account = format!(
        "{:x}",
        Sha256::digest(
            serde_json::to_vec(&json!([
                "ccp-manager-chatgpt-account-v1",
                f.state.identity.trust().instance_id,
                f.setup.instance_key.principal_id.to_string(),
                f.setup.instance_key.id.to_string()
            ]))
            .unwrap()
        )
    );
    let mut binding = Value::Null;
    for (change, reply) in [
        (json!({}), json!({"status":"authorize","url":authorize()})),
        (
            json!({"operation":"connect","proof":"d".repeat(64)}),
            json!({"status":"connected","first":true}),
        ),
        (
            json!({"operation":"connect","proof":"e".repeat(64)}),
            json!({"status":"connected","first":false}),
        ),
        (
            json!({"operation":"plan","topics":["workspaces"]}),
            json!({"status":"planned","plan":"workspaces"}),
        ),
        (
            json!({"operation":"plan","topics":["workspaces"],"effort":"high"}),
            json!({"status":"planned","plan":"workspaces"}),
        ),
        (
            json!({"operation":"disconnect"}),
            json!({"status":"disconnected"}),
        ),
    ] {
        input.body = original.clone();
        edit(&mut input, change);
        let request: Value = serde_json::from_slice(&input.body).unwrap();
        let result = f
            .ask(&input, &broker, &reply.to_string(), |frame| {
                if binding.is_null() {
                    binding = frame["binding"].clone();
                    let code = binding.as_str().unwrap();
                    assert_eq!(code.len(), 32);
                    assert!(
                        code.bytes()
                            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                    );
                }
                let mut expected = json!({
                    "provider":"chatgpt", "operation":request["operation"], "nonce":nonce,
                    "binding":binding, "account":account, "origin":ORIGIN,
                    "proof":request["proof"], "topics":request["topics"],
                });
                if let Some(effort) = request.get("effort") {
                    expected["effort"] = effort.clone();
                }
                assert_eq!(frame, expected);
            })
            .await
            .unwrap();
        assert_eq!(result, reply);
    }
    let mut other = f.prepare();
    other.body = original;
    let denied = json!({"status":"denied"});
    assert_eq!(
        f.ask(&other, &broker, &denied.to_string(), |frame| {
            assert_ne!(frame["binding"], binding);
            assert_eq!(frame["account"], account);
        })
        .await
        .unwrap(),
        denied
    );
    let mut owner = f.input(f.setup.owner_key.id, Some(f.setup.workspace_id));
    edit(&mut owner, json!({"provider":"chatgpt"}));
    f.ask(&owner, &broker, r#"{"status":"unavailable"}"#, |frame| {
        assert_ne!(frame["account"], account);
    })
    .await
    .unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn chatgpt_proof_is_required_only_on_connect_and_native_reads_are_closed() {
    let f = Fixture::new().await;
    let mut input = f.prepare();
    let original = input.body.clone();
    for invalid in [
        json!({"operation":"connect"}),
        json!({"proof":null}),
        json!({"operation":"connect","proof":"a".repeat(63)}),
        json!({"operation":"connect","proof":"a".repeat(65)}),
        json!({"operation":"connect","proof":"A".repeat(64)}),
        json!({"operation":"connect","proof":"g".repeat(64)}),
        json!({"operation":"connect","provider":"codex","proof":"a".repeat(64)}),
        json!({"proof":"a".repeat(64)}),
        json!({"operation":"disconnect","proof":"a".repeat(64)}),
        json!({"operation":"plan","topics":["grants"],"proof":"a".repeat(64)}),
        json!({"operation":"skill","skill":"grants"}),
        json!({"operation":"plan","topics":["secret"]}),
        json!({"url":authorize()}),
        json!({"origin":ORIGIN}),
        json!({"account":"a".repeat(64)}),
    ] {
        input.body = original.clone();
        edit(&mut input, invalid);
        assert!(matches!(f.send(&input).await, Err(Error::BadRequest)));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn chatgpt_rechecks_permissions_and_discards_replies_after_logout() {
    let mut f = Fixture::new().await;
    let broker = f.broker();
    let mut input = f.prepare();
    let slots = &f.state.browser_sessions.manager.as_ref().unwrap().slots;
    let held = slots.try_acquire_many(2).unwrap();
    assert!(matches!(f.send(&input).await, Err(Error::Unavailable)));
    drop(held);
    let mut invalid = f.prepare();
    invalid.csrf = None;
    assert!(matches!(f.send(&invalid).await, Err(Error::Forbidden)));
    invalid.cookie = None;
    assert!(matches!(f.send(&invalid).await, Err(Error::Unauthorized)));
    let mut wrong = f.input(f.setup.owner_key.id, None);
    wrong.body = input.body.clone();
    assert!(matches!(f.send(&wrong).await, Err(Error::Forbidden)));
    edit(&mut input, json!({"operation":"plan","topics":["grants"]}));
    let result = f
        .ask(
            &input,
            &broker,
            r#"{"status":"planned","plan":"grants"}"#,
            |_| {},
        )
        .await
        .unwrap();
    assert_eq!(result, json!({"status":"planned","plan":"unknown"}));

    let pending = f.prepare();
    let token = pending
        .cookie
        .as_deref()
        .unwrap()
        .split_once('=')
        .unwrap()
        .1;
    let response = json!({"status":"authorize","url":authorize()});
    let result = f
        .ask(&pending, &broker, &response.to_string(), |_| {
            f.state.browser_sessions.remove(token).unwrap();
        })
        .await;
    assert!(matches!(result, Err(Error::Unauthorized)));
    assert_eq!(slots.available_permits(), 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn chatgpt_rejects_extra_fields_wrong_operations_and_oversized_replies() {
    let mut f = Fixture::new().await;
    let broker = f.broker();
    let mut input = f.prepare();
    let original = input.body.clone();
    let authorize = json!({"status":"authorize","url":authorize()}).to_string();
    let connect = json!({"operation":"connect","proof":"a".repeat(64)});
    let plan = json!({"operation":"plan","topics":["guidance"]});
    for (change, reply) in [
        (json!({}), format!("{authorize:4097}")),
        (
            json!({}),
            r#"{"status":"authorize","url":"https://example.com"}"#.into(),
        ),
        (
            json!({}),
            r#"{"status":"denied","reason":"private"}"#.into(),
        ),
        (json!({}), r#"{"status":"connected","first":true}"#.into()),
        (connect.clone(), authorize),
        (connect.clone(), r#"{"status":"connected"}"#.into()),
        (
            connect.clone(),
            r#"{"status":"connected","first":null}"#.into(),
        ),
        (
            connect.clone(),
            r#"{"status":"connected","first":true,"token":"private"}"#.into(),
        ),
        (
            connect,
            format!("{:257}", r#"{"status":"connected","first":true}"#),
        ),
        (
            plan.clone(),
            r#"{"status":"planned","plan":{"guidance":null}}"#.into(),
        ),
        (
            plan,
            r#"{"status":"planned","plan":"guidance","url":"private"}"#.into(),
        ),
        (
            json!({"operation":"disconnect"}),
            r#"{"status":"ran"}"#.into(),
        ),
    ] {
        input.body = original.clone();
        edit(&mut input, change);
        assert!(matches!(
            f.ask(&input, &broker, &reply, |_| {}).await,
            Err(Error::Unavailable)
        ));
    }
    let mut legacy = f.input(f.setup.instance_key.id, None);
    for reply in [
        json!({"status":"connected"}),
        json!({"status":"connected","first":false}),
    ] {
        let result = f
            .exchange(
                &mut legacy,
                json!({"operation":"connect"}),
                json!({"operation":"connect","provider":"codex","topics":[]}),
                reply.clone(),
                || {},
            )
            .await;
        if reply.get("first").is_some() {
            assert!(matches!(result, Err(Error::Unavailable)));
        } else {
            assert_eq!(result.unwrap(), reply);
        }
    }
}
