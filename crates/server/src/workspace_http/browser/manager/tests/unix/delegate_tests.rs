// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

const COMPLETED: &str = r#"{"status":"completed","answer":"Start by confirming the goal."}"#;

fn delegate(input: &mut Input) {
    edit(
        input,
        json!({
            "provider":"chatgpt", "operation":"delegate",
            "task":{"role":"planner", "brief":"Draft a short outline.", "confirmed":true},
        }),
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn delegate_sends_only_the_confirmed_brief_on_the_existing_chatgpt_binding() {
    let mut f = Fixture::new().await;
    let broker = f.broker();
    for (key, workspace) in [
        (f.setup.instance_key.id, None),
        (f.setup.owner_key.id, Some(f.setup.workspace_id)),
    ] {
        let mut input = f.input(key, workspace);
        let original = input.body.clone();
        edit(
            &mut input,
            json!({"provider":"chatgpt", "operation":"plan", "topics":["guidance"]}),
        );
        let mut plan = Value::Null;
        f.ask(
            &input,
            &broker,
            r#"{"status":"planned","plan":"guidance"}"#,
            |frame| plan = frame,
        )
        .await
        .unwrap();
        for (role, effort, brief) in [
            ("planner", None, "Draft a timeline.".to_string()),
            (
                "reviewer",
                Some("low"),
                "Review this.\nGive two reasons.".to_string(),
            ),
            ("researcher", Some("medium"), "é".repeat(1000)),
            ("analyst", Some("high"), "\"".repeat(2000)),
        ] {
            input.body = original.clone();
            let task = json!({"role":role,"brief":brief,"confirmed":true});
            edit(
                &mut input,
                json!({"provider":"chatgpt","operation":"delegate","task":task}),
            );
            let mut expected = plan.clone();
            expected["operation"] = json!("delegate");
            expected["topics"] = json!([]);
            expected["task"] = task;
            if let Some(level) = effort {
                edit(&mut input, json!({"effort":level}));
                expected["effort"] = json!(level);
            }
            let reply = json!({"status":"completed","answer":"é".repeat(3000)});
            let result = f
                .ask(&input, &broker, &reply.to_string(), |frame| {
                    assert_eq!(frame, expected);
                })
                .await
                .unwrap();
            assert_eq!(result, reply);
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn delegate_requires_an_exact_confirmed_task_and_excludes_other_operations() {
    let f = Fixture::new().await;
    let mut input = f.input(f.setup.instance_key.id, None);
    edit(
        &mut input,
        json!({"provider":"chatgpt","operation":"delegate"}),
    );
    assert!(matches!(f.send(&input).await, Err(Error::BadRequest)));
    delegate(&mut input);
    let original = input.body.clone();
    for invalid in [
        json!({"provider":"claude"}),
        json!({"provider":"codex"}),
        json!({"provider":"codex_cli"}),
        json!({"operation":"prepare"}),
        json!({"operation":"plan","topics":["guidance"]}),
        json!({"operation":"connect","proof":"a".repeat(64)}),
        json!({"operation":"disconnect"}),
        json!({"operation":"skill","provider":"codex_cli","skill":"grants"}),
        json!({"topics":["guidance"]}),
        json!({"skill":"grants"}),
        json!({"proof":"b".repeat(64)}),
        json!({"effort":null}),
        json!({"effort":"xhigh"}),
        json!({"history":[]}),
        json!({"task":null}),
        json!({"task":["planner","Outline",true]}),
        json!({"task":{"role":"editor","brief":"Outline","confirmed":true}}),
        json!({"task":{"role":{"planner":null},"brief":"Outline","confirmed":true}}),
        json!({"task":{"role":"planner","confirmed":true}}),
        json!({"task":{"brief":"Outline","confirmed":true}}),
        json!({"task":{"role":"planner","brief":"Outline"}}),
        json!({"task":{"role":"planner","brief":"Outline","confirmed":false}}),
        json!({"task":{"role":"planner","brief":"Outline","confirmed":"true"}}),
        json!({"task":{"role":"planner","brief":"Outline","confirmed":true,"tools":[]}}),
    ] {
        input.body = original.clone();
        edit(&mut input, invalid);
        assert!(matches!(f.send(&input).await, Err(Error::BadRequest)));
    }
    input.body = String::from_utf8(original)
        .unwrap()
        .replace(
            r#""confirmed":true"#,
            r#""confirmed":false,"confirmed":true"#,
        )
        .into_bytes();
    assert!(matches!(f.send(&input).await, Err(Error::BadRequest)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn delegate_filters_sensitive_text_controls_and_utf8_bytes_in_both_directions() {
    let mut f = Fixture::new().await;
    let broker = f.broker();
    let mut input = f.input(f.setup.owner_key.id, Some(f.setup.workspace_id));
    delegate(&mut input);
    let original = input.body.clone();
    for text in [
        "".into(),
        "\t  \n".into(),
        "abc\u{0000}".into(),
        "a\u{202e}b".into(),
        "<script>".into(),
        "BEAR ER private".into(),
        "token = private".into(),
        "https://localhost/join#invitation".into(),
        "CcP_recover_private".into(),
        f.setup.workspace_id.to_string(),
        f.setup.owner_key.secret().to_owned(),
        input.csrf.clone().unwrap(),
        "é".repeat(3001),
    ] {
        edit(
            &mut input,
            json!({"task":{"role":"reviewer","brief":text,"confirmed":true}}),
        );
        assert!(matches!(f.send(&input).await, Err(Error::BadRequest)));
        input.body = original.clone();
        let reply = json!({"status":"completed","answer":text});
        assert!(matches!(
            f.ask(&input, &broker, &reply.to_string(), |_| {}).await,
            Err(Error::Unavailable)
        ));
    }
    for brief in [
        " Draft".to_string(),
        "Draft \n".to_string(),
        "é".repeat(1001),
    ] {
        edit(
            &mut input,
            json!({"task":{"role":"planner","brief":brief,"confirmed":true}}),
        );
        assert!(matches!(f.send(&input).await, Err(Error::BadRequest)));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn delegate_accepts_only_bounded_text_and_cannot_return_a_plan_or_action() {
    let mut f = Fixture::new().await;
    let broker = f.broker();
    let mut input = f.input(f.setup.instance_key.id, None);
    delegate(&mut input);
    for reply in [
        r#"["completed","Outline"]"#,
        r#"{"status":"completed"}"#,
        r#"{"status":"completed","answer":null}"#,
        r#"{"status":"completed","answer":{"plan":"overview"}}"#,
        r#"{"status":"completed","answer":"Fine","plan":"create_shelf"}"#,
        r#"{"status":"completed","answer":"Fine","answer":"Other"}"#,
        r#"{"status":"planned","plan":"create_workspace"}"#,
        r#"{"status":"ran"}"#,
        r#"{"status":"unavailable","answer":"Other"}"#,
        &format!("{COMPLETED:12289}"),
    ] {
        assert!(matches!(
            f.ask(&input, &broker, reply, |_| {}).await,
            Err(Error::Unavailable)
        ));
    }
    for status in ["denied", "unavailable"] {
        let reply = json!({"status":status});
        assert_eq!(
            f.ask(&input, &broker, &reply.to_string(), |_| {})
                .await
                .unwrap(),
            reply
        );
    }
    let answer = json!({"status":"completed","answer":"\"".repeat(6000)});
    assert_eq!(
        f.ask(&input, &broker, &answer.to_string(), |_| {})
            .await
            .unwrap(),
        answer
    );
    let mut plan = f.input(f.setup.instance_key.id, None);
    edit(
        &mut plan,
        json!({"provider":"chatgpt","operation":"plan","topics":["guidance"]}),
    );
    let planned = r#"{"status":"planned","plan":"guidance"}"#;
    for reply in [COMPLETED, &format!("{planned:257}")] {
        assert!(matches!(
            f.ask(&plan, &broker, reply, |_| {}).await,
            Err(Error::Unavailable)
        ));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn delegate_requires_a_live_loopback_session_and_an_active_matching_scope() {
    let mut f = Fixture::new().await;
    let broker = f.broker();
    let owner = f.setup.owner_key.id;
    let instance = f.setup.instance_key.id;
    let id = f.setup.workspace_id;
    for (key, workspace) in [
        (instance, Some(id)),
        (owner, None),
        (owner, Some(Uuid::new_v4())),
    ] {
        let mut input = f.input(key, workspace);
        delegate(&mut input);
        assert!(matches!(f.send(&input).await, Err(Error::Forbidden)));
    }
    let mut remote = f.input_at(instance, None, "https://panel.example");
    delegate(&mut remote);
    assert!(matches!(f.send(&remote).await, Err(Error::Forbidden)));
    let mut input = f.input(instance, None);
    delegate(&mut input);
    let slots = &f.state.browser_sessions.manager.as_ref().unwrap().slots;
    let held = slots.try_acquire_many(2).unwrap();
    assert!(matches!(f.send(&input).await, Err(Error::Unavailable)));
    drop(held);
    let csrf = input.csrf.take();
    assert!(matches!(f.send(&input).await, Err(Error::Forbidden)));
    input.csrf = csrf;
    let token = input.cookie.as_deref().unwrap().split_once('=').unwrap().1;
    let result = f
        .ask(&input, &broker, COMPLETED, |_| {
            f.state.browser_sessions.remove(token).unwrap();
        })
        .await;
    assert!(matches!(result, Err(Error::Unauthorized)));
    assert_eq!(slots.available_permits(), 2);

    let mut workspace = f.input(owner, Some(id));
    delegate(&mut workspace);
    let result = f
        .ask(&workspace, &broker, COMPLETED, |_| {
            let mut db = rusqlite::Connection::open(&f.state.database).unwrap();
            AccessStore::new(&mut db)
                .unwrap()
                .set_archived(Actor::AdminKey(owner), id, true, now())
                .unwrap();
        })
        .await;
    assert!(matches!(result, Err(Error::Forbidden)));
    assert!(matches!(f.send(&workspace).await, Err(Error::Forbidden)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn delegate_discards_answers_after_permission_changes_or_key_revocation() {
    let mut f = Fixture::new().await;
    let broker = f.broker();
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
    delegate(&mut input);
    let result = f
        .ask(&input, &broker, COMPLETED, |_| {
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
    let revoked = f
        .ask(&input, &broker, COMPLETED, |_| {
            store
                .revoke_admin_key(owner, AdminKeyScope::Workspace(id), key.id, now())
                .unwrap();
        })
        .await;
    assert!(matches!(revoked, Err(Error::Unauthorized)));
    assert!(matches!(f.send(&input).await, Err(Error::Unauthorized)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn delegate_discards_answers_if_a_linked_sign_in_is_removed() {
    use crate::foundation::oauth::{Provider, Registration};

    let mut f = Fixture::new().await;
    let broker = f.broker();
    let mut db = rusqlite::Connection::open(&f.state.database).unwrap();
    let mut store = AccessStore::new(&mut db).unwrap();
    let instance = f.setup.instance_key.id;
    let key = f.setup.owner_key.id;
    let workspace = Some(f.setup.workspace_id);
    let registration = Registration {
        id: Uuid::new_v4(),
        provider: Provider::Discord,
        origin: ORIGIN.into(),
        client_id: "123".into(),
        tenant: String::new(),
        enabled: false,
        revision: None,
        policy: Default::default(),
    };
    assert!(
        store
            .oauth_configure(instance, &registration, now())
            .unwrap()
    );
    store
        .oauth_change(instance, registration.id, false, now())
        .unwrap();
    assert!(
        store
            .oauth_link(key, registration.id, "reader", now())
            .unwrap()
    );
    let link = store.oauth_for_key(registration.id, key).unwrap().unwrap();
    let access = registration.policy.scope(link.id, None, &[], false);
    let issued = f
        .state
        .browser_sessions
        .issue_bound(key, workspace, ORIGIN, None, now(), Some((access, None)))
        .unwrap();
    let mut input = f.input(key, workspace);
    input.cookie = Some(format!("{}={}", cookie::name(&f.state), issued.token));
    input.csrf = Some(issued.session.csrf);
    delegate(&mut input);
    let result = f
        .ask(&input, &broker, COMPLETED, |_| {
            store.oauth_unlink(key, link.id, now()).unwrap();
        })
        .await;
    assert!(matches!(result, Err(Error::Unauthorized)));
    assert!(matches!(f.send(&input).await, Err(Error::Unauthorized)));
}
