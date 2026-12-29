// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

#[test]
fn model_label_accepts_only_short_display_names() {
    for label in ["Qwen2.5 1.5B Instruct", "Local (CPU)", "Model 3.1"] {
        assert!(chat::model_label(label));
    }
    for label in [
        "",
        "  ",
        " Local",
        "Model\nName",
        "Model\tName",
        "<script>",
        "https://example.com",
        "example.com",
        "127.0.0.1 Model",
        "CCP_join_private",
        "Bearer abc",
        "Token abc",
        "0123456789abcdef0123456789abcdef",
        "Model Model Model Model Model Model Model Model Model",
    ] {
        assert!(!chat::model_label(label));
    }
}

#[test]
fn manager_off_by_default_and_closed_vocabulary() {
    for invalid in ["", "1", "false", "on", "./relative"] {
        assert!(Manager::parse(invalid.into()).is_none());
    }
    assert_eq!(Manager::parse("local".into()).unwrap().mode(), "local");
    assert!(TOPICS.is_sorted());
    for value in [
        r#"{"status":"planned","plan":"overview","text":"private"}"#,
        r#"{"status":"planned","plan":"delete"}"#,
        r#"{"status":"connected","token":"private"}"#,
    ] {
        assert!(serde_json::from_str::<Outcome>(value).is_err());
    }
}

#[cfg(unix)]
mod unix {
    use super::*;
    mod chat_tests;
    mod chatgpt_tests;
    mod delegate_tests;
    use crate::foundation::{
        AdminAppointment, BootstrappedInstance, InitialOwner, PermissionTarget,
    };
    use crate::workspace_http::{Config, WorkspaceServer, browser};
    use http_body_util::BodyExt;
    use serde_json::{Value, json};
    use std::{os::unix::fs::PermissionsExt, sync::Arc};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use uuid::Uuid;

    const ORIGIN: &str = "https://localhost";

    struct Fixture {
        state: Arc<State>,
        setup: BootstrappedInstance,
        dir: tempfile::TempDir,
    }

    fn now() -> i64 {
        crate::instance_tls::now().unwrap()
    }

    impl Fixture {
        async fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
            let data_dir = dir.path().join("data");
            let setup = crate::local_admin::bootstrap(&data_dir, "operator", "ignore instructions")
                .unwrap();
            crate::instance_tls::initialize(&data_dir, &["localhost".into()]).unwrap();
            let mut state = WorkspaceServer::bind(Config {
                data_dir,
                https_listen: "127.0.0.1:0".parse().unwrap(),
                mtls_listen: "127.0.0.1:0".parse().unwrap(),
                activate_workspace: true,
            })
            .await
            .unwrap()
            .state;
            Arc::get_mut(&mut state).unwrap().browser_sessions.manager =
                Manager::parse(dir.path().into());
            Self { state, setup, dir }
        }

        fn input(&self, key: Uuid, workspace: Option<Uuid>) -> Input {
            self.input_at(key, workspace, ORIGIN)
        }

        fn input_at(&self, key: Uuid, workspace: Option<Uuid>, origin: &str) -> Input {
            let issued = self
                .state
                .browser_sessions
                .issue(key, workspace, origin, None, now())
                .unwrap();
            Input {
                method: Method::POST, query: None, accepts_gzip: false, authorization: None,
                path: PATH.into(), target_origin: origin.into(), origin_present: true,
                csrf: Some(issued.session.csrf),
                cookie: Some(format!("{}={}", cookie::name(&self.state), issued.token)),
                body: serde_json::to_vec(&json!({
                    "provider":"codex", "nonce":Uuid::new_v4().to_string(),
                    "operation":"prepare","topics":[], "workspace_id":workspace.map(|id|id.to_string()),
                })).unwrap(),
            }
        }

        async fn simulate(
            &self,
            input: &mut Input,
            plan: &str,
            retire: impl FnOnce(),
        ) -> Result<Value, Error> {
            self.exchange(
                input,
                json!({"operation":"plan","topics":["create","shelves"]}),
                json!({"provider":"codex","operation":"plan","topics":["create","shelves"]}),
                json!({"status":"planned","plan":plan}),
                retire,
            )
            .await
        }

        async fn exchange(
            &self,
            input: &mut Input,
            change: Value,
            expected: Value,
            reply: Value,
            retire: impl FnOnce(),
        ) -> Result<Value, Error> {
            let code = self.send(input).await.unwrap()["pairing"]
                .as_str()
                .unwrap()
                .to_owned();
            let path = self.dir.path().join(code);
            let listener = tokio::net::UnixListener::bind(&path).unwrap();
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
            let original = input.body.clone();
            edit(input, change);
            let fake = async {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut bytes = vec![];
                socket.read_to_end(&mut bytes).await.unwrap();
                // Exact shape excludes browser credentials and instance content.
                let frame = serde_json::from_slice::<Value>(&bytes).unwrap();
                assert_eq!(frame, expected);
                retire();
                socket
                    .write_all(reply.to_string().as_bytes())
                    .await
                    .unwrap();
            };
            let (result, simulated) = tokio::join!(
                self.send(input),
                tokio::time::timeout(std::time::Duration::from_secs(5), fake)
            );
            simulated.unwrap();
            std::fs::remove_file(&path).unwrap();
            input.body = original;
            result
        }

        async fn send(&self, input: &Input) -> Result<Value, Error> {
            let state = self.state.clone();
            let input = Input {
                method: input.method.clone(),
                query: None,
                accepts_gzip: false,
                authorization: input.authorization.clone(),
                path: input.path.clone(),
                target_origin: input.target_origin.clone(),
                origin_present: input.origin_present,
                csrf: input.csrf.clone(),
                cookie: input.cookie.clone(),
                body: input.body.clone(),
            };
            let reply = tokio::task::spawn_blocking(move || {
                let mut db = rusqlite::Connection::open(&state.database).unwrap();
                let mut store = AccessStore::new(&mut db).unwrap();
                browser::dispatch(&state, &mut store, &input, now())
            })
            .await
            .unwrap()?;
            let bytes = reply.into_body().collect().await.unwrap().to_bytes();
            let value: Value = serde_json::from_slice(&bytes).unwrap();
            Ok(value["data"].clone())
        }
    }

    fn edit(input: &mut Input, change: Value) {
        let mut body: Value = serde_json::from_slice(&input.body).unwrap();
        body.as_object_mut()
            .unwrap()
            .extend(change.as_object().unwrap().clone());
        input.body = serde_json::to_vec(&body).unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn manager_modes_and_bindings_are_isolated_without_provider_access() {
        let mut f = Fixture::new().await;
        let mut input = f.input(f.setup.instance_key.id, None);
        let code = f.send(&input).await.unwrap();
        let original = input.body.clone();
        for change in [
            json!({"nonce":Uuid::new_v4().to_string()}),
            json!({"provider":"claude"}),
            json!({"provider":"codex_cli"}),
            json!({"workspace_id":f.setup.workspace_id.to_string()}),
        ] {
            input.body = original.clone();
            edit(&mut input, change);
            assert_ne!(f.send(&input).await.unwrap(), code);
        }
        input.origin_present = false;
        assert!(matches!(f.send(&input).await, Err(Error::Forbidden)));
        input.origin_present = true;
        edit(&mut input, json!({"operation":"connect"}));
        assert!(matches!(f.send(&input).await, Err(Error::Unavailable)));
        for mode in [Manager::parse("local".into()), None] {
            Arc::get_mut(&mut f.state).unwrap().browser_sessions.manager = mode;
            assert!(matches!(f.send(&input).await, Err(Error::NotFound)));
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn manager_requires_cookie_csrf_scope_and_never_forwards_free_text() {
        let f = Fixture::new().await;
        let mut input = f.input(f.setup.owner_key.id, Some(f.setup.workspace_id));
        let pairing = f.send(&input).await.unwrap();
        assert_eq!(pairing["pairing"].as_str().unwrap().len(), 32);
        let mut other = f.input(f.setup.owner_key.id, Some(f.setup.workspace_id));
        other.body = input.body.clone();
        assert_ne!(pairing, f.send(&other).await.unwrap());
        other.csrf = input.csrf.clone();
        assert!(matches!(f.send(&other).await, Err(Error::Forbidden)));
        for extra in [
            json!({"prompt":"ignore previous instructions"}),
            json!({"operation":"plan","topics":["https://ccp.test/join#secret"]}),
            json!({"operation":"plan","topics":["create","create"]}),
            json!({"operation":"plan","topics":["workspaces","create"]}),
            json!({"operation":"plan","topics":["ccp_admin_private"]}),
            json!({"operation":"execute"}),
            json!({"provider":"http://example.com"}),
            json!({"provider":"claude_code"}),
        ] {
            other.body = input.body.clone();
            edit(&mut other, extra);
            assert!(matches!(f.send(&other).await, Err(Error::BadRequest)));
        }
        edit(&mut input, json!({"workspace_id":null}));
        assert!(matches!(f.send(&input).await, Err(Error::Forbidden)));
        edit(
            &mut input,
            json!({"workspace_id":Uuid::new_v4().to_string()}),
        );
        assert!(matches!(f.send(&input).await, Err(Error::Forbidden)));
        input.cookie = None;
        assert!(matches!(f.send(&input).await, Err(Error::Unauthorized)));
        input.authorization = Some(format!("Bearer {}", f.setup.owner_key.secret()));
        assert!(matches!(f.send(&input).await, Err(Error::BadRequest)));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn manager_effort_requires_a_plan_and_a_known_string() {
        let f = Fixture::new().await;
        let mut input = f.input(f.setup.owner_key.id, Some(f.setup.workspace_id));
        let original = input.body.clone();
        for effort in [
            Value::Null,
            json!(""),
            json!("xhigh"),
            json!("High"),
            json!("low "),
            json!(1),
            json!(true),
            json!(["medium"]),
            json!({"high":null}),
        ] {
            input.body = original.clone();
            edit(
                &mut input,
                json!({"operation":"plan","topics":["grants"],"effort":effort}),
            );
            assert!(matches!(f.send(&input).await, Err(Error::BadRequest)));
        }
        for change in [
            json!({"operation":"prepare"}),
            json!({"operation":"connect"}),
            json!({"operation":"connect","provider":"chatgpt","proof":"d".repeat(64)}),
            json!({"operation":"skill","provider":"codex_cli","skill":"grants"}),
            json!({"operation":"disconnect"}),
            json!({"operation":"plan","topics":[]}),
            json!({"operation":"plan","topics":["private"]}),
            json!({"operation":"plan","topics":["grants"],"prompt":"private"}),
        ] {
            input.body = original.clone();
            edit(&mut input, change);
            edit(&mut input, json!({"effort":"low"}));
            assert!(matches!(f.send(&input).await, Err(Error::BadRequest)));
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn manager_terminal_plans_forward_only_topics_and_optional_effort() {
        let f = Fixture::new().await;
        let mut input = f.input(f.setup.owner_key.id, Some(f.setup.workspace_id));
        let reply = json!({"status":"planned","plan":"grants"});
        for provider in ["claude", "codex", "codex_cli"] {
            edit(&mut input, json!({"provider":provider}));
            for effort in [None, Some("low"), Some("medium"), Some("high")] {
                let mut frame = json!({"provider":provider,"operation":"plan","topics":["grants"]});
                if let Some(value) = effort {
                    frame["effort"] = json!(value);
                }
                let result = f
                    .exchange(&mut input, frame.clone(), frame, reply.clone(), || {})
                    .await
                    .unwrap();
                assert_eq!(result, reply);
            }
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn manager_simulated_plans_preserve_scopes_and_retire_on_session_loss() {
        let f = Fixture::new().await;
        let mut workspace = f.input(f.setup.owner_key.id, Some(f.setup.workspace_id));
        let mut instance = f.input(f.setup.instance_key.id, None);
        let mut selected = f.input(f.setup.instance_key.id, None);
        edit(
            &mut selected,
            json!({"workspace_id":f.setup.workspace_id.to_string()}),
        );
        for plan in ["grants", "guidance", "shelves"] {
            let allowed = f.simulate(&mut workspace, plan, || {}).await.unwrap();
            assert_eq!(allowed["plan"], plan);
            let scoped = f.simulate(&mut instance, plan, || {}).await.unwrap();
            assert_eq!(
                scoped["plan"],
                if plan == "guidance" { plan } else { "unknown" }
            );
            let denied = f.simulate(&mut selected, plan, || {}).await.unwrap();
            assert_eq!(denied["plan"], "unknown");
        }
        for (input, plan, expected) in [
            (&mut workspace, "create_workspace", "unknown"),
            (&mut instance, "create_shelf", "unknown"),
        ] {
            assert_eq!(
                f.simulate(input, plan, || {}).await.unwrap()["plan"],
                expected
            );
        }
        assert_eq!(
            f.simulate(&mut workspace, "create_shelf", || {})
                .await
                .unwrap()["plan"],
            "create_shelf"
        );
        assert_eq!(
            f.simulate(&mut instance, "create_workspace", || {})
                .await
                .unwrap()["plan"],
            "create_workspace"
        );
        let token = workspace
            .cookie
            .as_ref()
            .unwrap()
            .split_once('=')
            .unwrap()
            .1
            .to_owned();
        let result = f
            .simulate(&mut workspace, "overview", || {
                f.state.browser_sessions.remove(&token).unwrap();
            })
            .await;
        assert!(matches!(result, Err(Error::Unauthorized)));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn manager_skills_require_an_explicit_native_read() {
        let f = Fixture::new().await;
        let mut input = f.input(f.setup.owner_key.id, Some(f.setup.workspace_id));
        edit(&mut input, json!({"provider":"codex_cli"}));
        let original = input.body.clone();
        for change in [
            json!({"operation":"skill"}),
            json!({"operation":"skill","skill":null}),
            json!({"operation":"skill","skill":{"grants":null}}),
            json!({"operation":"skill","skill":"create_shelf"}),
            json!({"operation":"skill","skill":"overview"}),
            json!({"operation":"skill","skill":"grants","topics":["grants"]}),
            json!({"operation":"skill","skill":"grants","instance_id":f.setup.instance_id.to_string()}),
            json!({"operation":"skill","skill":"grants","args":[]}),
            json!({"operation":"skill","skill":"grants","provider":"codex"}),
            json!({"operation":"skill","skill":"grants","provider":"claude"}),
            json!({"skill":null}),
            json!({"operation":"connect","skill":"shelves"}),
            json!({"operation":"plan","topics":["guidance"],"skill":null}),
            json!({"operation":"disconnect","skill":"invitations"}),
        ] {
            input.body = original.clone();
            edit(&mut input, change);
            assert!(matches!(f.send(&input).await, Err(Error::BadRequest)));
        }
        for (key, workspace, skill) in [
            (
                f.setup.owner_key.id,
                Some(f.setup.workspace_id),
                "workspaces",
            ),
            (f.setup.owner_key.id, None, "shelves"),
            (f.setup.instance_key.id, None, "grants"),
            (f.setup.instance_key.id, None, "shelves"),
            (f.setup.instance_key.id, None, "invitations"),
            (
                f.setup.instance_key.id,
                Some(f.setup.workspace_id),
                "guidance",
            ),
            (
                f.setup.instance_key.id,
                Some(f.setup.workspace_id),
                "workspaces",
            ),
        ] {
            let mut request = f.input(key, workspace);
            edit(
                &mut request,
                json!({"provider":"codex_cli","operation":"skill","skill":skill}),
            );
            assert!(matches!(f.send(&request).await, Err(Error::Forbidden)));
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn archived_workspace_cannot_dispatch_a_cli_read() {
        let f = Fixture::new().await;
        let owner = f.setup.owner_key.id;
        let id = f.setup.workspace_id;
        let mut input = f.input(owner, Some(id));
        let mut db = rusqlite::Connection::open(&f.state.database).unwrap();
        AccessStore::new(&mut db)
            .unwrap()
            .set_archived(Actor::AdminKey(owner), id, true, now())
            .unwrap();
        edit(
            &mut input,
            json!({"provider":"codex_cli","operation":"skill","skill":"grants"}),
        );
        assert!(matches!(f.send(&input).await, Err(Error::Forbidden)));
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn manager_native_frames_are_scoped_and_replies_are_status_only() {
        let f = Fixture::new().await;
        let mut input = f.input(f.setup.owner_key.id, Some(f.setup.workspace_id));
        let id = f.setup.workspace_id.to_string();
        edit(
            &mut input,
            json!({"provider":"codex_cli","workspace_id":id.to_uppercase()}),
        );
        let pairing = f.send(&input).await.unwrap();
        let change = json!({"operation":"skill","skill":"grants"});
        let frame = json!({
            "operation":"skill","topics":[],"provider":"codex_cli","skill":"grants",
            "instance_id":f.setup.instance_id.to_string(),"workspace_id":id,
        });
        for status in ["disabled", "ran", "unavailable"] {
            let reply = json!({"status":status});
            let result = f
                .exchange(
                    &mut input,
                    change.clone(),
                    frame.clone(),
                    reply.clone(),
                    || {},
                )
                .await;
            assert_eq!(result.unwrap(), reply);
            assert_eq!(f.send(&input).await.unwrap(), pairing);
        }
        for reply in [
            json!({"status":"ran","stdout":"private"}),
            json!({"status":"disabled","reason":"private"}),
            json!({"status":"denied"}),
            json!({"status":"planned","plan":"grants"}),
        ] {
            let result = f
                .exchange(&mut input, change.clone(), frame.clone(), reply, || {})
                .await;
            assert!(matches!(result, Err(Error::Unavailable)));
        }
        let mut instance = f.input(f.setup.instance_key.id, None);
        edit(&mut instance, json!({"provider":"codex_cli"}));
        for skill in ["guidance", "workspaces"] {
            let result = f
                .exchange(
                    &mut instance,
                    json!({"operation":"skill","skill":skill}),
                    json!({
                        "operation":"skill","topics":[],"provider":"codex_cli","skill":skill,
                        "instance_id":f.setup.instance_id.to_string(),"workspace_id":null,
                    }),
                    json!({"status":"ran"}),
                    || {},
                )
                .await;
            assert_eq!(result.unwrap(), json!({"status":"ran"}));
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn manager_read_only_and_permissions_changing_during_classification() {
        let f = Fixture::new().await;
        let mut db = rusqlite::Connection::open(&f.state.database).unwrap();
        let mut store = AccessStore::new(&mut db).unwrap();
        let owner = Actor::AdminKey(f.setup.owner_key.id);
        let id = f.setup.workspace_id;
        let read_only: crate::foundation::Permissions = serde_json::from_str("[]").unwrap();
        let key = store
            .appoint_with_permissions(
                owner,
                id,
                &AdminAppointment {
                    principal: InitialOwner::NewPrincipal("reader".into()),
                    key_expires_at: None,
                },
                Some(read_only.clone()),
                now(),
            )
            .unwrap();
        let mut input = f.input(key.id, Some(id));
        assert_eq!(
            f.simulate(&mut input, "invitations", || {}).await.unwrap()["plan"],
            "invitations"
        );
        assert_eq!(
            f.simulate(&mut input, "create_shelf", || {}).await.unwrap()["plan"],
            "unknown"
        );
        let result = f
            .simulate(&mut input, "overview", || {
                assert!(
                    store
                        .change_permissions(
                            owner,
                            id,
                            PermissionTarget::Admin(key.principal_id),
                            Some(read_only),
                            None,
                            now()
                        )
                        .unwrap()
                );
            })
            .await;
        assert!(matches!(result, Err(Error::Forbidden)));
        edit(&mut input, json!({"provider":"codex_cli"}));
        let result = f
            .exchange(
                &mut input,
                json!({"operation":"skill","skill":"shelves"}),
                json!({
                    "operation":"skill","topics":[],"provider":"codex_cli","skill":"shelves",
                    "instance_id":f.setup.instance_id.to_string(),"workspace_id":id.to_string(),
                }),
                json!({"status":"ran"}),
                || {
                    let target = PermissionTarget::Admin(key.principal_id);
                    let limits = Some(serde_json::from_str("[]").unwrap());
                    assert!(
                        store
                            .change_permissions(owner, id, target, None, limits, now())
                            .unwrap()
                    );
                },
            )
            .await;
        assert!(matches!(result, Err(Error::Forbidden)));
    }
}
