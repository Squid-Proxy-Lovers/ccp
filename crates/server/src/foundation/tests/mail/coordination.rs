// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use protocol::workspace::mail::{Activity, Board, DashboardCommand, Message, Task};
use serde_json::{Value, json};

fn setup() -> (Fixture, Uuid, Uuid, Uuid) {
    let mut f = fixture();
    let a = enroll(&mut f, DataRole::ReadWrite).credential_id;
    let b = enroll(&mut f, DataRole::ReadWrite).credential_id;
    let c = enroll(&mut f, DataRole::ReadWrite).credential_id;
    for (credential, agent) in [(a, "codex"), (b, "claude"), (c, "other")] {
        run(
            &mut f,
            credential,
            agent,
            Command::Heartbeat {
                state: Activity::Online,
            },
        )
        .unwrap();
    }
    (f, a, b, c)
}
fn op() -> String {
    Uuid::new_v4().to_string()
}

fn wire<T: serde::de::DeserializeOwned>(input: Value) -> T {
    serde_json::from_value(input).unwrap()
}

fn invoke(
    f: &mut Fixture,
    credential: Uuid,
    agent: &str,
    mut input: Value,
) -> anyhow::Result<Reply> {
    if input.get("operation_id").is_none() {
        input["operation_id"] = json!(op());
    }
    run(f, credential, agent, wire(input))
}

fn id(reply: Reply) -> String {
    let Reply::Changed { id } = reply else {
        panic!("expected changed")
    };
    id
}

fn board(f: &mut Fixture, a: Uuid) -> Box<Board> {
    let r = run(f, a, "codex", Command::Board).unwrap();
    let json = serde_json::to_value(&r).unwrap();
    assert_eq!(json["result"], "board");
    let Reply::Board(b) = serde_json::from_value(json).unwrap() else {
        panic!()
    };
    b
}

fn inbox(f: &mut Fixture, a: Uuid, agent: &str) -> Vec<Message> {
    let Reply::Inbox { messages } = run(f, a, agent, Command::Poll { limit: 32 }).unwrap() else {
        panic!()
    };
    messages
}

fn update(t: &str, revision: i64, state: &str, assignee: &str) -> Value {
    json!({"action":"task_update","id":t,"revision":revision,"state":state,"assignee":assignee,
        "handoff":"read test report", "outcome":"attached"})
}

fn get_task(f: &mut Fixture, a: Uuid, t: &str) -> Task {
    board(f, a).tasks.into_iter().find(|i| i.id == t).unwrap()
}

#[test]
fn delegation_replay_assignment_and_ownership_are_atomic() {
    let (mut f, a, b, c) = setup();
    let mut create = json!({"action":"task_create","title":"Review fix", "assignee":"claude", "operation_id":op()});
    let t = id(invoke(&mut f, a, "codex", create.clone()).unwrap());
    assert_eq!(id(invoke(&mut f, a, "codex", create.clone()).unwrap()), t);
    create["title"] = json!("changed");
    assert!(invoke(&mut f, a, "codex", create).is_err());
    let queue = inbox(&mut f, b, "claude");
    assert_eq!(queue.len(), 1);
    assert_eq!(queue[0].task_id.as_ref(), Some(&t));
    let mut claim = update(&t, 1, "working", "claude");
    claim["operation_id"] = json!(op());
    assert!(invoke(&mut f, c, "other", claim.clone()).is_err());
    assert_eq!(id(invoke(&mut f, b, "claude", claim.clone()).unwrap()), t);
    assert_eq!(id(invoke(&mut f, b, "claude", claim).unwrap()), t);
    assert_eq!(get_task(&mut f, a, &t).revision, 2);
    assert!(invoke(&mut f, b, "claude", update(&t, 1, "working", "claude")).is_err());
    let Reply::Presence { agents, .. } = run(&mut f, a, "codex", Command::Presence).unwrap() else {
        panic!()
    };
    assert_eq!(agents[0].task.as_deref(), Some("Review fix"));
    invoke(&mut f, b, "claude", update(&t, 2, "assigned", "other")).unwrap();
    let handed = get_task(&mut f, a, &t);
    assert_eq!(handed.creator, "codex");
    assert_eq!(handed.assigned_by.as_deref(), Some("claude"));
    assert_eq!(handed.handoff, "read test report");
    assert!(invoke(&mut f, b, "claude", update(&t, 3, "completed", "other")).is_err());
    invoke(&mut f, c, "other", update(&t, 3, "completed", "other")).unwrap();
    assert_eq!(get_task(&mut f, a, &t).outcome, "attached");
    assert!(invoke(&mut f, a, "codex", update(&t, 4, "working", "codex")).is_err());
    let q = inbox(&mut f, a, "codex");
    assert_eq!(q.len(), 1);
    assert!(q[0].body.contains("completed"));
}

#[test]
fn blocked_tasks_wait_for_all_prerequisites_then_unblock_once() {
    let (mut f, a, b, _) = setup();
    let make = || json!({"action":"task_create","title":"first","assignee":"codex"});
    let t1 = id(invoke(&mut f, a, "codex", make()).unwrap());
    let t2 = id(invoke(&mut f, a, "codex", make()).unwrap());
    let dependent = |deps: Vec<&str>| json!({"action":"task_create","title":"release","assignee":"claude","dependencies":deps});
    assert!(invoke(&mut f, a, "codex", dependent(vec![&t1, &t1])).is_err());
    assert!(invoke(&mut f, a, "codex", dependent(vec![&op()])).is_err());
    let t = id(invoke(&mut f, a, "codex", dependent(vec![&t1, &t2])).unwrap());
    assert_eq!(get_task(&mut f, a, &t).state, "blocked");
    assert!(invoke(&mut f, b, "claude", update(&t, 1, "working", "claude")).is_err());
    invoke(&mut f, a, "codex", update(&t1, 1, "completed", "codex")).unwrap();
    assert_eq!(get_task(&mut f, a, &t).revision, 1);
    invoke(&mut f, a, "codex", update(&t2, 1, "completed", "codex")).unwrap();
    let done = get_task(&mut f, a, &t);
    assert_eq!((done.state.as_str(), done.revision), ("assigned", 2));
    assert_eq!(inbox(&mut f, b, "claude").len(), 2);
    invoke(&mut f, b, "claude", update(&t, 2, "blocked", "claude")).unwrap();
    let t3 = id(invoke(&mut f, a, "codex", make()).unwrap());
    invoke(&mut f, a, "codex", update(&t3, 1, "completed", "codex")).unwrap();
    assert_eq!(get_task(&mut f, a, &t).state, "blocked");
}

#[test]
fn private_threads_broadcast_receipts_and_acknowledgments() {
    let (mut f, a, b, c) = setup();
    let broadcast = json!({"action":"broadcast","body":"secret notice","operation_id":op()});
    let result = id(invoke(&mut f, a, "codex", broadcast.clone()).unwrap());
    assert_eq!(id(invoke(&mut f, a, "codex", broadcast).unwrap()), result);
    assert!(inbox(&mut f, a, "codex").is_empty());
    let q = inbox(&mut f, b, "claude");
    assert_eq!(q.len(), 1);
    let root = &q[0].message_id;
    assert_eq!(q[0].thread_id, *root);
    assert_ne!(&inbox(&mut f, c, "other")[0].thread_id, root);
    let reply =
        json!({"action":"reply","message_id":root,"body":"private response","operation_id":op()});
    assert!(invoke(&mut f, c, "other", reply.clone()).is_err());
    run(
        &mut f,
        b,
        "claude",
        Command::Ack {
            message_id: root.clone(),
        },
    )
    .unwrap();
    let rid = id(invoke(&mut f, b, "claude", reply.clone()).unwrap());
    assert_eq!(id(invoke(&mut f, b, "claude", reply).unwrap()), rid);
    let thread = || Command::Thread {
        message_id: rid.clone(),
    };
    assert!(run(&mut f, c, "other", thread()).is_err());
    let Reply::Thread {
        thread_id,
        messages,
        ..
    } = run(&mut f, a, "codex", thread()).unwrap()
    else {
        panic!()
    };
    assert_eq!(thread_id, *root);
    assert_eq!(messages.len(), 2);
    assert!(messages[0].body.is_none());
    assert_eq!(messages[1].reply_to.as_ref(), Some(root));
    assert_eq!(messages[1].body.as_deref(), Some("private response"));
    assert_eq!(inbox(&mut f, a, "codex")[0].thread_id, *root);
    let snapshot = serde_json::to_string(&board(&mut f, a)).unwrap();
    assert!(!snapshot.contains("private response") && !snapshot.contains("secret notice"));
}

fn admin(f: &mut Fixture, key: Uuid, mut input: Value) -> anyhow::Result<Reply> {
    if input.get("operation_id").is_none() {
        input["operation_id"] = json!(op());
    }
    let cmd: DashboardCommand = wire(input);
    AccessStore::new(&mut f.connection)?.agent_dashboard(
        Actor::AdminKey(key),
        f.workspace,
        &cmd,
        NOW,
    )
}

fn manager(f: &mut Fixture) -> Uuid {
    AccessStore::new(&mut f.connection)
        .unwrap()
        .issue_admin_key(
            Actor::Admin(f.owner),
            &AdminKeyRequest {
                principal_id: f.owner,
                scope: AdminKeyScope::Workspace(f.workspace),
                name: "manager".into(),
                expires_at: None,
            },
            NOW,
        )
        .unwrap()
        .id
}

#[test]
fn groups_target_members_and_preserve_workspace_visibility() {
    let (mut f, a, b, c) = setup();
    let key = manager(&mut f);
    let create = json!({"action":"group_create","name":"Review","members":["codex","claude"],"operation_id":op()});
    let group = id(admin(&mut f, key, create.clone()).unwrap());
    assert_eq!(id(admin(&mut f, key, create.clone()).unwrap()), group);
    assert!(serde_json::from_value::<Command>(create).is_err());
    assert!(
        admin(
            &mut f,
            key,
            json!({"action":"group_create","name":"review","members":[]})
        )
        .is_err()
    );
    assert!(
        admin(
            &mut f,
            key,
            json!({"action":"group_create","name":"test","members":["unknown"]})
        )
        .is_err()
    );
    let second = id(admin(
        &mut f,
        key,
        json!({"action":"group_create","name":"API","members":["claude"]}),
    )
    .unwrap());
    let Reply::Board(visible) = run(&mut f, c, "other", Command::Board).unwrap() else {
        panic!()
    };
    assert_eq!(visible.groups.len(), 2);
    admin(
        &mut f,
        key,
        json!({"action":"broadcast","group_id":second,"body":"Hello"}),
    )
    .unwrap();
    assert!(inbox(&mut f, a, "codex").is_empty());
    assert!(inbox(&mut f, c, "other").is_empty());
    assert_eq!(inbox(&mut f, b, "claude").len(), 1);
    let task = json!({"action":"task_create","group_id":group,"title":"review PR"});
    let t = id(invoke(&mut f, a, "codex", task).unwrap());
    let view = get_task(&mut f, a, &t);
    assert_eq!(view.assignee.as_deref(), Some("claude"));
    assert_eq!(view.group_name.as_deref(), Some("Review"));
    assert!(invoke(&mut f, a, "codex", update(&t, 1, "assigned", "other")).is_err());
    let edit = json!({"action":"group_update","id":group,"name":"Review","members":["other"],"revision":1});
    admin(&mut f, key, edit.clone()).unwrap();
    assert!(admin(&mut f, key, edit).is_err());
    invoke(&mut f, a, "codex", update(&t, 1, "assigned", "other")).unwrap();
    admin(
        &mut f,
        key,
        json!({"action":"group_delete","id":group,"revision":2}),
    )
    .unwrap();
    assert_eq!(
        get_task(&mut f, a, &t).group_name.as_deref(),
        Some("Review")
    );
    assert_eq!(board(&mut f, a).groups.len(), 1);
    assert!(
        admin(
            &mut f,
            key,
            json!({"action":"broadcast","group_id":group,"body":"stale"})
        )
        .is_err()
    );
}

#[test]
fn advisory_leases_usage_and_agent_metadata_are_bound_to_the_sender() {
    let (mut f, a, b, _) = setup();
    let descriptor = json!({"action":"capabilities","model":"test","repo":"test","tools":["format"],"skills":["review"]});
    invoke(&mut f, a, "codex", descriptor).unwrap();
    let mut usage = json!({"action":"usage","model":"test","input_tokens":123,"output_tokens":12,"cost_micros":33,"operation_id":op()});
    invoke(&mut f, a, "codex", usage.clone()).unwrap();
    invoke(&mut f, a, "codex", usage.clone()).unwrap();
    usage["operation_id"] = json!(op());
    invoke(&mut f, a, "codex", usage.clone()).unwrap();
    usage["operation_id"] = json!(op());
    usage["cost_micros"] = json!(-1);
    assert!(invoke(&mut f, a, "codex", usage).is_err());
    let reserve = |path: &str| json!({"action":"reserve","repo":"test","path":path,"seconds":1});
    for bad in [
        "", "/root", "../file", "a//file", "./path", "C:/path", "a/..", "a\\b",
    ] {
        assert!(invoke(&mut f, b, "claude", reserve(bad)).is_err());
    }
    let mut lease = reserve("README");
    lease["operation_id"] = json!(op());
    invoke(&mut f, a, "codex", lease.clone()).unwrap();
    assert!(invoke(&mut f, b, "claude", reserve("README")).is_err());
    let release = json!({"action":"release","repo":"test","path":"README"});
    assert!(invoke(&mut f, b, "claude", release.clone()).is_err());
    let snapshot = board(&mut f, a);
    assert_eq!(snapshot.reservations[0].agent, "codex");
    assert_eq!(snapshot.usage[0].input_tokens, 246);
    assert_eq!(snapshot.usage[0].cost_micros, 66);
    assert_eq!(snapshot.capabilities[0].agent, "codex");
    assert!(snapshot.events.iter().any(|e| e.kind == "reserve"));
    invoke(&mut f, a, "codex", release).unwrap();
    invoke(&mut f, a, "codex", lease).unwrap();
    assert!(board(&mut f, a).reservations.is_empty());
    invoke(&mut f, a, "codex", reserve("README")).unwrap();
    let ws = f.workspace.to_string();
    let command = Command::Reserve {
        repo: "test".into(),
        path: "README".into(),
        seconds: 1,
        operation_id: op(),
    };
    AccessStore::new(&mut f.connection)
        .unwrap()
        .mail(
            Actor::Credential(b),
            f.workspace,
            &Request {
                workspace_id: ws,
                agent: "claude".into(),
                command,
            },
            NOW + 1,
        )
        .unwrap();
    assert_eq!(board(&mut f, a).reservations[0].agent, "claude");
}

#[test]
fn failed_fanout_and_assignment_cannot_leave_partial_mail_or_receipts() {
    let (mut f, a, b, c) = setup();
    let announce = json!({"action":"broadcast","body":"notice","operation_id":op()});
    let task =
        json!({"action":"task_create","title":"review","assignee":"other","operation_id":op()});
    f.connection.execute_batch("CREATE TRIGGER test_mail_failure BEFORE INSERT ON ccp_mail WHEN NEW.recipient='other' BEGIN SELECT RAISE(ABORT,'cannot enqueue'); END;").unwrap();
    assert!(invoke(&mut f, a, "codex", announce.clone()).is_err());
    assert!(invoke(&mut f, a, "codex", task.clone()).is_err());
    assert!(inbox(&mut f, b, "claude").is_empty());
    assert!(inbox(&mut f, c, "other").is_empty());
    assert!(board(&mut f, a).tasks.is_empty());
    f.connection
        .execute_batch("DROP TRIGGER test_mail_failure")
        .unwrap();
    invoke(&mut f, a, "codex", announce).unwrap();
    invoke(&mut f, a, "codex", task).unwrap();
    assert_eq!(inbox(&mut f, b, "claude").len(), 1);
    assert_eq!(inbox(&mut f, c, "other").len(), 2);
    assert_eq!(board(&mut f, a).tasks.len(), 1);
}

#[test]
fn upgrade_keeps_pre_thread_messages_and_retry_receipts() {
    let (mut f, a, b, _) = setup();
    let old = Uuid::new_v4();
    let acked = Uuid::new_v4();
    let Reply::Sent { message_id, .. } = run(&mut f, a, "codex", send(old, "existing")).unwrap()
    else {
        panic!()
    };
    let Reply::Sent {
        message_id: done, ..
    } = run(&mut f, a, "codex", send(acked, "to clear")).unwrap()
    else {
        panic!()
    };
    run(&mut f, b, "claude", Command::Ack { message_id: done }).unwrap();
    f.connection
        .execute_batch(
            "DROP INDEX ccp_mail_thread;
      ALTER TABLE ccp_mail DROP COLUMN task_id;
      ALTER TABLE ccp_mail DROP COLUMN reply_to;
      ALTER TABLE ccp_mail DROP COLUMN thread_id;",
        )
        .unwrap();
    for _ in 0..2 {
        let tx = f.connection.transaction().unwrap();
        migrate(&tx).unwrap();
        tx.commit().unwrap();
    }
    assert!(matches!(
        run(&mut f, a, "codex", send(acked, "to clear")).unwrap(),
        Reply::Sent {
            acknowledged: true,
            ..
        }
    ));
    let retained = inbox(&mut f, b, "claude");
    assert_eq!(retained.len(), 1);
    assert_eq!(retained[0].thread_id, message_id);
    let reply = json!({"action":"reply","message_id":message_id,"body":"reply"});
    invoke(&mut f, b, "claude", reply).unwrap();
    assert_eq!(inbox(&mut f, a, "codex")[0].thread_id, message_id);
}

#[test]
fn claims_require_self_assignment_and_unblocking_preserves_last_editor() {
    let (mut f, a, b, c) = setup();
    let backlog = id(invoke(
        &mut f,
        a,
        "codex",
        json!({"action":"task_create","title":"Unassigned"}),
    )
    .unwrap());
    assert!(
        invoke(
            &mut f,
            c,
            "other",
            update(&backlog, 1, "assigned", "claude")
        )
        .is_err()
    );
    assert!(
        invoke(
            &mut f,
            b,
            "claude",
            update(&backlog, 1, "completed", "claude")
        )
        .is_err()
    );
    invoke(
        &mut f,
        b,
        "claude",
        update(&backlog, 1, "working", "claude"),
    )
    .unwrap();
    assert!(invoke(&mut f, c, "other", update(&backlog, 1, "working", "other")).is_err());
    let t = id(invoke(
        &mut f,
        a,
        "codex",
        json!({"action":"task_create","title":"Next","assignee":"claude","dependencies":[backlog]}),
    )
    .unwrap());
    let key = AccessStore::new(&mut f.connection)
        .unwrap()
        .issue_admin_key(
            Actor::Admin(f.owner),
            &AdminKeyRequest {
                principal_id: f.owner,
                scope: AdminKeyScope::Workspace(f.workspace),
                name: "manager".into(),
                expires_at: None,
            },
            NOW,
        )
        .unwrap()
        .id;
    admin(&mut f, key, update(&t, 1, "blocked", "claude")).unwrap();
    invoke(
        &mut f,
        b,
        "claude",
        update(&backlog, 2, "completed", "claude"),
    )
    .unwrap();
    let after = get_task(&mut f, a, &t);
    assert_eq!(after.revision, 3);
    assert_eq!(after.state, "assigned");
    assert_eq!(after.updated_by, format!("@admin:{key}"));
    assert_eq!(after.creator, "codex");
    assert_eq!(after.assigned_by.as_deref(), Some("codex"));
}

#[test]
fn existing_workspace_gets_covering_and_partial_indexes_once() {
    let mut db = database();
    db.execute_batch(
        "DROP INDEX ccp_agent_tasks_open;
         DROP INDEX ccp_agent_tasks_working;
         DROP INDEX ccp_content_versions_overview;
         CREATE INDEX ccp_content_versions_recorded ON ccp_content_versions(workspace_id,recorded_at);",
    ).unwrap();
    for _ in 0..2 {
        let tx = db.transaction().unwrap();
        migrate(&tx).unwrap();
        tx.commit().unwrap();
        let names = db.query_row(
            "SELECT count(*) FROM sqlite_schema WHERE type='index' AND
             name IN ('ccp_agent_tasks_open','ccp_agent_tasks_working') AND sql LIKE '%WHERE state%'",
            [], |row| row.get::<_, i64>(0)).unwrap();
        assert_eq!(names, 2);
        let columns = db.query_row(
            "SELECT group_concat(name, ',') FROM pragma_index_info('ccp_content_versions_overview')",
            [], |row| row.get::<_, String>(0)).unwrap();
        assert_eq!(columns, "workspace_id,recorded_at,action,client_id");
        assert!(!db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE name='ccp_content_versions_recorded')",
            [], |row| row.get::<_, bool>(0)).unwrap());
    }
}

fn at(
    f: &mut Fixture,
    credential: Uuid,
    agent: &str,
    command: Command,
    now: i64,
) -> anyhow::Result<Reply> {
    AccessStore::new(&mut f.connection)?.mail(
        Actor::Credential(credential),
        f.workspace,
        &Request {
            workspace_id: f.workspace.to_string(),
            agent: agent.into(),
            command,
        },
        now,
    )
}

fn recover(f: &mut Fixture, now: i64) -> Vec<Uuid> {
    AccessStore::new(&mut f.connection)
        .unwrap()
        .recover_tasks(now, 16)
        .unwrap()
}

#[test]
fn lease_renewal_fences_expired_work_and_requeues_once() {
    let (mut f, a, b, c) = setup();
    let make = || json!({"action":"task_create","title":"test","assignee":"claude"});
    let manual = id(invoke(&mut f, a, "codex", make()).unwrap());
    invoke(&mut f, b, "claude", update(&manual, 1, "working", "claude")).unwrap();
    let t = id(invoke(&mut f, a, "codex", make()).unwrap());
    let claim = |revision| Command::TaskClaim {
        id: t.clone(),
        revision,
    };
    let renew = || Command::TaskRenew {
        id: t.clone(),
        revision: 2,
    };
    assert!(run(&mut f, c, "other", claim(1)).is_err());
    run(&mut f, b, "claude", claim(1)).unwrap();
    assert!(run(&mut f, b, "claude", claim(1)).is_err());
    assert!(run(&mut f, c, "other", renew()).is_err());
    assert_eq!(get_task(&mut f, a, &t).lease_until, Some(NOW + 120));
    at(&mut f, b, "claude", renew(), NOW + 30).unwrap();
    assert!(recover(&mut f, NOW + 149).is_empty());
    assert!(at(&mut f, b, "claude", renew(), NOW + 150).is_err());
    let stale = || {
        let mut input = update(&t, 2, "completed", "claude");
        input["operation_id"] = json!(op());
        wire(input)
    };
    assert!(at(&mut f, b, "claude", stale(), NOW + 150).is_err());
    assert_eq!(recover(&mut f, NOW + 150), vec![f.workspace]);
    assert!(recover(&mut f, NOW + 151).is_empty());
    let result = get_task(&mut f, a, &t);
    assert_eq!(result.state, "backlog");
    assert_eq!(result.recoveries, 1);
    assert_eq!(result.assignee, None);
    assert_eq!(result.lease_until, None);
    assert_eq!(get_task(&mut f, a, &manual).state, "working");
    at(&mut f, b, "claude", claim(3), NOW + 151).unwrap();
    assert!(at(&mut f, b, "claude", stale(), NOW + 152).is_err());
    assert!(at(&mut f, b, "claude", renew(), NOW + 152).is_err());
}

#[test]
fn recovery_reassigns_only_to_a_live_group_peer() {
    let (mut f, a, b, c) = setup();
    let key = manager(&mut f);
    let g = id(admin(
        &mut f,
        key,
        json!({"action":"group_create","name":"review","members":["claude","other"]}),
    )
    .unwrap());
    let t = id(invoke(
        &mut f,
        a,
        "codex",
        json!({"action":"task_create","title":"review","group_id":g,"assignee":"claude"}),
    )
    .unwrap());
    run(
        &mut f,
        b,
        "claude",
        Command::TaskClaim {
            id: t.clone(),
            revision: 1,
        },
    )
    .unwrap();
    at(
        &mut f,
        c,
        "other",
        Command::Heartbeat {
            state: Activity::Online,
        },
        NOW + 110,
    )
    .unwrap();
    assert_eq!(recover(&mut f, NOW + 120), vec![f.workspace]);
    let task = get_task(&mut f, a, &t);
    assert_eq!(task.state, "assigned");
    assert_eq!(task.assignee.as_deref(), Some("other"));
    assert_eq!(task.assigned_by.as_deref(), Some("@recovery"));
    at(
        &mut f,
        c,
        "other",
        Command::TaskClaim {
            id: t.clone(),
            revision: 3,
        },
        NOW + 121,
    )
    .unwrap();
    assert_eq!(recover(&mut f, NOW + 241), vec![f.workspace]);
    assert_eq!(get_task(&mut f, a, &t).state, "backlog");
    assert!(
        at(
            &mut f,
            a,
            "codex",
            Command::TaskClaim { id: t, revision: 5 },
            NOW + 242
        )
        .is_err()
    );
}
