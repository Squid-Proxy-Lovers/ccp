// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
mod coordination;
use protocol::workspace::mail::{Command, Request, Result as Reply};

fn run(f: &mut Fixture, credential: Uuid, name: &str, cmd: Command) -> anyhow::Result<Reply> {
    AccessStore::new(&mut f.connection)?.mail(
        Actor::Credential(credential),
        f.workspace,
        &Request {
            workspace_id: f.workspace.to_string(),
            agent: name.into(),
            command: cmd,
        },
        NOW,
    )
}
fn send(id: Uuid, body: &str) -> Command {
    Command::Send {
        to: "claude".into(),
        body: body.into(),
        operation_id: id.to_string(),
    }
}
#[test]
fn agent_queue_is_fifo_recipient_only_and_idempotent() {
    let mut f = fixture();
    let a = enroll(&mut f, DataRole::ReadWrite).credential_id;
    let b = enroll(&mut f, DataRole::ReadWrite).credential_id;
    let reader = enroll(&mut f, DataRole::Read).credential_id;
    assert!(run(&mut f, reader, "other", Command::Register).is_err());
    run(&mut f, a, "codex", Command::Register).unwrap();
    assert!(
        run(
            &mut f,
            a,
            "codex",
            send(Uuid::new_v4(), "unknown destination")
        )
        .is_err()
    );
    run(&mut f, b, "claude", Command::Register).unwrap();
    run(&mut f, b, "claude", Command::Register).unwrap();
    assert!(run(&mut f, a, "claude", Command::Register).is_err());
    assert!(run(&mut f, a, "claude", Command::Poll { limit: 1 }).is_err());
    let op = Uuid::new_v4();
    let Reply::Sent {
        message_id,
        acknowledged: false,
    } = run(&mut f, a, "codex", send(op, "Hello 🌊")).unwrap()
    else {
        panic!()
    };
    assert!(
        matches!(run(&mut f,a,"codex",send(op,"Hello 🌊")).unwrap(),Reply::Sent{message_id:id,..} if id==message_id)
    );
    assert!(run(&mut f, a, "codex", send(op, "changed")).is_err());
    run(&mut f, a, "codex", send(Uuid::new_v4(), "second")).unwrap();
    for _ in 0..2 {
        let Reply::Inbox { messages } =
            run(&mut f, b, "claude", Command::Poll { limit: 2 }).unwrap()
        else {
            panic!()
        };
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].message_id, message_id);
        assert_eq!(messages[0].body, "Hello 🌊");
        assert_eq!(messages[1].body, "second");
    }
    let ack = || Command::Ack {
        message_id: message_id.clone(),
    };
    assert!(run(&mut f, a, "codex", ack()).is_err());
    run(&mut f, b, "claude", ack()).unwrap();
    run(&mut f, b, "claude", ack()).unwrap();
    assert!(matches!(
        run(&mut f, a, "codex", send(op, "Hello 🌊")).unwrap(),
        Reply::Sent {
            acknowledged: true,
            ..
        }
    ));
    let Reply::Inbox { messages } = run(&mut f, b, "claude", Command::Poll { limit: 32 }).unwrap()
    else {
        panic!()
    };
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].body, "second");
    assert!(run(&mut f, a, "codex", send(Uuid::new_v4(), &"x".repeat(4097))).is_err());
    assert!(run(&mut f, b, "claude", Command::Poll { limit: 0 }).is_err());
    f.workspace = f.other_workspace;
    assert!(run(&mut f, b, "claude", Command::Poll { limit: 1 }).is_err());
}

#[test]
fn heartbeat_registers_only_the_holder_and_expires_at_ninety_seconds() {
    use protocol::workspace::mail::Activity;
    let mut f = fixture();
    let a = enroll(&mut f, DataRole::ReadWrite).credential_id;
    let b = enroll(&mut f, DataRole::ReadWrite).credential_id;
    let reader = enroll(&mut f, DataRole::Read).credential_id;
    let pulse = || Command::Heartbeat {
        state: Activity::Working,
    };
    assert!(run(&mut f, reader, "reader", pulse()).is_err());
    run(&mut f, a, "claude", pulse()).unwrap();
    assert!(run(&mut f, b, "claude", pulse()).is_err());
    run(&mut f, b, "codex", Command::Register).unwrap();
    run(&mut f, b, "codex", send(Uuid::new_v4(), "queued")).unwrap();
    for (now, state) in [
        (NOW - 1, "offline"),
        (NOW + 89, "working"),
        (NOW + 90, "offline"),
    ] {
        let Reply::Presence { agents, .. } = AccessStore::new(&mut f.connection)
            .unwrap()
            .mail(
                Actor::Credential(b),
                f.workspace,
                &Request {
                    workspace_id: f.workspace.to_string(),
                    agent: "codex".into(),
                    command: Command::Presence,
                },
                now,
            )
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(agents.len(), 2);
        assert_eq!(agents[0].state, state);
        assert_eq!(agents[0].last_seen, Some(NOW));
        assert_eq!(agents[0].pending, 1);
        assert_eq!(agents[1].state, "offline");
        assert_eq!(agents[1].last_seen, None);
    }
}

#[test]
fn admin_delivery_is_scoped_identified_and_safe_to_retry() {
    use protocol::workspace::mail::DashboardCommand;
    let mut f = fixture();
    let a = enroll(&mut f, DataRole::ReadWrite).credential_id;
    run(&mut f, a, "claude", Command::Register).unwrap();
    let cmd = DashboardCommand::Send {
        to: "claude".into(),
        operation_id: Uuid::new_v4().to_string(),
        body: "notice".into(),
    };
    let mut store = AccessStore::new(&mut f.connection).unwrap();
    let key = store
        .issue_admin_key(
            Actor::Admin(f.owner),
            &AdminKeyRequest {
                principal_id: f.owner,
                scope: AdminKeyScope::Workspace(f.workspace),
                name: "test".into(),
                expires_at: None,
            },
            NOW,
        )
        .unwrap();
    let actor = Actor::AdminKey(key.id);
    assert!(
        store
            .agent_dashboard(actor, f.other_workspace, &DashboardCommand::List, NOW)
            .is_err()
    );
    assert!(
        store
            .agent_dashboard(actor, f.other_workspace, &cmd, NOW)
            .is_err()
    );
    assert!(
        store
            .agent_dashboard(Actor::Credential(a), f.workspace, &cmd, NOW)
            .is_err()
    );
    for _ in 0..2 {
        store
            .agent_dashboard(actor, f.workspace, &cmd, NOW)
            .unwrap();
    }
    let Reply::Inbox { messages } = run(&mut f, a, "claude", Command::Poll { limit: 10 }).unwrap()
    else {
        panic!()
    };
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].sender, format!("@admin:{}", key.id));
    assert!(messages[0].sender_client_id.is_empty());
    assert_eq!(messages[0].sender_admin_key_id, Some(key.id.to_string()));
    assert!(run(&mut f, a, &messages[0].sender, Command::Register).is_err());
}
