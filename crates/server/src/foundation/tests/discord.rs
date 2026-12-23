// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::foundation::discord::{
    Command, Context, Events, Outcome, Settings, claim, finish, start_send,
};
use std::path::Path;

const CHANNEL: &str = "100000000000000001";
const SECOND: &str = "100000000000000002";

fn url() -> String {
    format!(
        "https://discord.com/api/webhooks/100000000000000003/{}",
        "x".repeat(64)
    )
}

fn owner(f: &mut Fixture, other: bool) -> Actor {
    let (principal_id, ws) = if other {
        (f.other_owner, f.other_workspace)
    } else {
        (f.owner, f.workspace)
    };
    let key = AccessStore::new(&mut f.connection)
        .unwrap()
        .issue_admin_key(
            Actor::Admin(principal_id),
            &AdminKeyRequest {
                principal_id,
                scope: AdminKeyScope::Workspace(ws),
                name: "notifications".into(),
                expires_at: Some(EXPIRES),
            },
            NOW,
        )
        .unwrap();
    Actor::AdminKey(key.id)
}

fn call(
    db: &mut Connection,
    dir: &Path,
    actor: Actor,
    ws: Uuid,
    command: Command,
) -> anyhow::Result<Settings> {
    AccessStore::new(db)?.discord(
        actor,
        ws,
        command,
        Context {
            directory: dir,
            panel: None,
            now: NOW,
        },
    )
}

fn save(channel: &str, events: Events) -> Command {
    Command::Save {
        channel_id: channel.into(),
        revision: None,
        webhook_url: Some(url()),
        events,
        include_panel: false,
    }
}

fn test(revision: &str, id: Uuid) -> Command {
    Command::Test {
        revision: revision.into(),
        request_id: id.to_string(),
    }
}

#[test]
fn opt_in_only_and_strict_discord_destination_grammar() {
    let mut f = fixture();
    let actor = owner(&mut f, false);
    let ws = f.workspace;
    let dir = tempfile::tempdir().unwrap();
    let db = &mut f.connection;
    assert!(
        call(db, dir.path(), actor, ws, Command::List {})
            .unwrap()
            .routes
            .is_empty()
    );
    assert!(claim(db, dir.path(), NOW, Some("2")).unwrap().is_none());
    let good = url();
    for bad in [
        good.replace("https:", "http:"),
        good.replace("discord.com", "discord.com.evil.example"),
        good.replace("discord.com", "discord.com@localhost"),
        good.replace("discord.com", "discord.com:8443"),
        good.replace("/api/", "/./api/"),
        good.replace("/api/", "/api/v9/"),
        good.replace("/api/", "/api/%2f/"),
        format!("{good}?thread_id={SECOND}"),
        format!("{good}#fragment"),
        format!("{good}/messages"),
        format!("{good}\n"),
        "https://discord.com/api/webhooks/1/short".into(),
    ] {
        let mut command = save(CHANNEL, Events::default());
        if let Command::Save { webhook_url, .. } = &mut command {
            *webhook_url = Some(bad);
        }
        let error = call(db, dir.path(), actor, ws, command).err().unwrap();
        assert_eq!(
            error.downcast_ref::<ContentError>(),
            Some(&ContentError::InvalidInput)
        );
        assert!(!format!("{error:#}").contains("discord.com"));
    }
    for channel in ["0", "-10000000000000000", "99999999999999999999", "@here"] {
        assert!(call(db, dir.path(), actor, ws, save(channel, Events::default())).is_err());
    }
    assert!(!dir.path().join("ccp-discord.key").exists());
    let settings = call(db, dir.path(), actor, ws, save(CHANNEL, Events::default())).unwrap();
    let json = serde_json::to_string(&settings).unwrap();
    assert!(!json.contains("discord.com") && !json.contains(&"x".repeat(32)));
    let encrypted: Vec<u8> = db
        .query_row("SELECT endpoint FROM ccp_discord_routes", [], |r| r.get(0))
        .unwrap();
    assert!(!String::from_utf8_lossy(&encrypted).contains("discord.com"));
    let audit: String = db
        .query_row(
            "SELECT group_concat(action||target_id) FROM ccp_access_audit",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!audit.contains("discord.com"));
    enroll(&mut f, DataRole::Read);
    assert!(
        claim(&mut f.connection, dir.path(), NOW, Some("2"))
            .unwrap()
            .is_none()
    );
}

#[test]
fn committed_events_are_scoped_coalesced_and_never_replay_private_content() {
    let mut f = fixture();
    let a = owner(&mut f, false);
    let b = owner(&mut f, true);
    let ws = f.workspace;
    let other = f.other_workspace;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let client = enroll(&mut f, DataRole::ReadWrite);
    let selected = Events {
        enrollment: true,
        work: true,
        guidance: true,
        update: false,
    };
    call(&mut f.connection, path, a, ws, save(CHANNEL, selected)).unwrap();
    call(&mut f.connection, path, b, other, save(SECOND, selected)).unwrap();
    assert!(claim(&mut f.connection, path, NOW, None).unwrap().is_none());
    enroll(&mut f, DataRole::Read);
    enroll(&mut f, DataRole::Read);
    let mut store = AccessStore::new(&mut f.connection).unwrap();
    let guidance = GuidanceSave {
        operation_id: Uuid::new_v4(),
        expected_revision: 0,
        text: "private @everyone".into(),
    };
    let work = WorkStatusMutation {
        operation_id: Uuid::new_v4(),
        status_id: Uuid::new_v4(),
        expected_revision: 0,
        change: WorkStatusChange::Set {
            agent: None,
            message: "private status @here".into(),
        },
    };
    for _ in 0..2 {
        store
            .save_guidance(a, GuidanceScope::Workspace(ws), &guidance, NOW)
            .unwrap();
        store
            .mutate_work_status(Actor::Credential(client.credential_id), ws, &work, NOW)
            .unwrap();
    }
    store
        .register_client(b, &registration(other, DataRole::Read), NOW)
        .unwrap();
    let mut sent = Vec::new();
    let db = &mut f.connection;
    for now in [NOW, NOW + 5, NOW + 10, NOW + 15] {
        let job = claim(db, path, now, Some("ignored")).unwrap().unwrap();
        assert!(start_send(db, &job, now).unwrap());
        assert!(!start_send(db, &job, now).unwrap());
        finish(db, &job, Outcome::Delivered { reset_after: 0 }, now).unwrap();
        sent.push((job.channel, job.summary));
    }
    sent.sort();
    assert_eq!(
        sent,
        vec![
            (CHANNEL.into(), "New client enrollment."),
            (CHANNEL.into(), "Reported work changed."),
            (CHANNEL.into(), "Workspace guidance revised."),
            (SECOND.into(), "New client enrollment."),
        ]
    );
    assert!(claim(db, path, NOW + 20, None).unwrap().is_none());
}

#[test]
fn rate_limits_retry_budget_and_unconfirmed_posts_survive_polling() {
    let mut f = fixture();
    let actor = owner(&mut f, false);
    let ws = f.workspace;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let db = &mut f.connection;
    let settings = call(
        db,
        path,
        actor,
        ws,
        save(
            CHANNEL,
            Events {
                update: true,
                ..Events::default()
            },
        ),
    )
    .unwrap();
    let revision = &settings.routes[0].revision;
    let next = |db: &mut Connection, now| claim(db, path, now, Some("2.1.0")).unwrap();
    let job = next(db, NOW).unwrap();
    assert_eq!(job.summary, "A server update is available.");
    finish(
        db,
        &job,
        Outcome::Limited {
            seconds: 90,
            global: false,
        },
        NOW,
    )
    .unwrap();
    assert!(next(db, NOW + 89).is_none());
    for now in [NOW + 90, NOW + 110, NOW + 170] {
        let job = next(db, now).unwrap();
        finish(db, &job, Outcome::Retry, now).unwrap();
    }
    assert!(next(db, NOW + 300).is_none());
    let settings = call(db, path, actor, ws, Command::List {}).unwrap();
    assert_eq!(settings.routes[0].status, "failed");
    let id = Uuid::new_v4();
    for _ in 0..2 {
        call(db, path, actor, ws, test(revision, id)).unwrap();
    }
    assert_eq!(rows(db, "ccp_discord_queue"), 1);
    let unconfirmed = next(db, NOW + 310).unwrap();
    assert!(start_send(db, &unconfirmed, NOW + 310).unwrap());
    assert!(next(db, NOW + 345).is_none());
    let status = call(db, path, actor, ws, test(revision, id)).unwrap();
    assert_eq!(status.routes[0].status, "unconfirmed");
    assert_eq!(status.routes[0].pending, 0);
    call(db, path, actor, ws, test(revision, Uuid::new_v4())).unwrap();
    let another = next(db, NOW + 400).unwrap();
    finish(db, &another, Outcome::Unconfirmed, NOW + 400).unwrap();
    assert_eq!(
        call(db, path, actor, ws, test(revision, id))
            .unwrap()
            .routes[0]
            .pending,
        0
    );
}

#[test]
fn interrupted_delivery_preserves_only_newer_enrollments() {
    for (sending, newer) in [(true, false), (true, true), (false, true)] {
        let mut f = fixture();
        let actor = owner(&mut f, false);
        let ws = f.workspace;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let events = Events {
            enrollment: true,
            ..Events::default()
        };
        call(&mut f.connection, path, actor, ws, save(CHANNEL, events)).unwrap();
        enroll(&mut f, DataRole::Read);
        let db = &mut f.connection;
        if sending {
            let job = claim(db, path, NOW, None).unwrap().unwrap();
            assert!(start_send(db, &job, NOW).unwrap());
        } else {
            // Interrupt the fourth lookup after three known retryable failures.
            for now in [NOW, NOW + 5, NOW + 25] {
                let job = claim(db, path, now, None).unwrap().unwrap();
                finish(db, &job, Outcome::Retry, now).unwrap();
            }
            assert!(claim(db, path, NOW + 85, None).unwrap().is_some());
        }
        if newer {
            enroll(&mut f, DataRole::Read);
        }
        let db = &mut f.connection;
        assert!(claim(db, path, NOW + 120, None).unwrap().is_none());
        let settings = call(db, path, actor, ws, Command::List {}).unwrap();
        let expected = if sending { "unconfirmed" } else { "failed" };
        assert_eq!(settings.routes[0].status, expected);
        assert_eq!(settings.routes[0].pending, 0);
        let next = claim(db, path, NOW + 125, None).unwrap();
        assert_eq!(next.is_some(), newer);
        if let Some(job) = next {
            assert_eq!(job.summary, "New client enrollment.");
            assert!(start_send(db, &job, NOW + 125).unwrap());
            finish(db, &job, Outcome::Delivered { reset_after: 0 }, NOW + 125).unwrap();
        }
        assert!(claim(db, path, NOW + 160, None).unwrap().is_none());
    }
}

#[test]
fn expiry_restriction_revocation_and_archive_fence_inflight_jobs() {
    for mode in ["expire", "restrict", "revoke", "archive"] {
        let mut f = fixture();
        let actor = owner(&mut f, false);
        let Actor::AdminKey(key) = actor else {
            panic!()
        };
        let ws = f.workspace;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path();
        let db = &mut f.connection;
        for wrong in [
            Actor::Admin(f.owner),
            Actor::Admin(f.global),
            Actor::Admin(f.admin),
        ] {
            assert!(call(db, path, wrong, ws, Command::List {}).is_err());
        }
        assert!(
            call(
                db,
                path,
                actor,
                f.other_workspace,
                save(CHANNEL, Events::default())
            )
            .is_err()
        );
        let settings = call(db, path, actor, ws, save(CHANNEL, Events::default())).unwrap();
        call(
            db,
            path,
            actor,
            ws,
            test(&settings.routes[0].revision, Uuid::new_v4()),
        )
        .unwrap();
        let job = claim(db, path, NOW, None).unwrap().unwrap();
        let mut store = AccessStore::new(db).unwrap();
        let owner = Actor::Admin(f.owner);
        match mode {
            "restrict" => {
                assert!(
                    store
                        .change_permissions(
                            owner,
                            ws,
                            PermissionTarget::Key(key),
                            None,
                            Some(serde_json::from_str("[]").unwrap()),
                            NOW
                        )
                        .unwrap()
                );
            }
            "revoke" => store
                .revoke_admin_key(owner, AdminKeyScope::Workspace(ws), key, NOW)
                .unwrap(),
            "archive" => store.set_archived(owner, ws, true, NOW).unwrap(),
            _ => {}
        }
        let time = if mode == "expire" { EXPIRES } else { NOW };
        assert!(!start_send(db, &job, time).unwrap());
        assert_eq!(rows(db, "ccp_discord_routes"), 0);
        assert_eq!(rows(db, "ccp_discord_queue"), 0);
        assert!(
            AccessStore::new(db)
                .unwrap()
                .discord(
                    actor,
                    ws,
                    Command::List {},
                    Context {
                        directory: path,
                        now: time,
                        panel: None
                    }
                )
                .is_err()
        );
    }
}

#[test]
fn rotating_discards_old_jobs_and_preserves_the_channel_limit() {
    let mut f = fixture();
    let actor = owner(&mut f, false);
    let ws = f.workspace;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let db = &mut f.connection;
    let first = call(db, path, actor, ws, save(CHANNEL, Events::default())).unwrap();
    let initial = first.routes[0].revision.clone();
    let edit = |revision: &str, webhook_url: Option<String>| Command::Save {
        channel_id: CHANNEL.into(),
        revision: Some(revision.into()),
        webhook_url,
        events: Events {
            work: true,
            ..Events::default()
        },
        include_panel: false,
    };
    let pending = |db: &mut Connection, revision: &str, time| {
        call(db, path, actor, ws, test(revision, Uuid::new_v4())).unwrap();
        claim(db, path, time, None).unwrap().unwrap()
    };
    let old_job = pending(db, &initial, NOW);
    let new_url = url().replace(&"x".repeat(64), &"y".repeat(64));
    let rotated = call(db, path, actor, ws, edit(&initial, Some(new_url.clone()))).unwrap();
    assert!(!start_send(db, &old_job, NOW).unwrap());
    finish(db, &old_job, Outcome::Disabled("wrong_channel"), NOW).unwrap();
    assert!(call(db, path, actor, ws, edit(&initial, None)).is_err());
    let current = call(db, path, actor, ws, edit(&rotated.routes[0].revision, None)).unwrap();
    assert!(current.routes[0].enabled);
    assert_eq!(current.routes[0].pending, 0);
    let job = pending(db, &current.routes[0].revision, NOW + 31);
    assert!(job.url == new_url);
    finish(
        db,
        &job,
        Outcome::Limited {
            seconds: 100,
            global: false,
        },
        NOW + 31,
    )
    .unwrap();
    call(
        db,
        path,
        actor,
        ws,
        Command::Disconnect {
            revision: current.routes[0].revision.clone(),
        },
    )
    .unwrap();
    let fresh = call(db, path, actor, ws, save(CHANNEL, Events::default())).unwrap();
    call(
        db,
        path,
        actor,
        ws,
        test(&fresh.routes[0].revision, Uuid::new_v4()),
    )
    .unwrap();
    assert!(claim(db, path, NOW + 130, None).unwrap().is_none());
    let job = claim(db, path, NOW + 131, None).unwrap().unwrap();
    assert!(job.url == url());
}

#[test]
fn ciphertext_is_bound_to_one_route_and_damage_cannot_break_workspace_writes() {
    let mut f = fixture();
    let actor = owner(&mut f, false);
    let ws = f.workspace;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path();
    let db = &mut f.connection;
    for channel in [CHANNEL, SECOND] {
        call(
            db,
            path,
            actor,
            ws,
            save(
                channel,
                Events {
                    enrollment: true,
                    ..Events::default()
                },
            ),
        )
        .unwrap();
    }
    db.execute(
        "UPDATE ccp_discord_routes SET endpoint=
        (SELECT endpoint FROM ccp_discord_routes WHERE channel_id=?1) WHERE channel_id=?2",
        params![CHANNEL, SECOND],
    )
    .unwrap();
    enroll(&mut f, DataRole::Read);
    let db = &mut f.connection;
    let mut delivered = 0;
    for _ in 0..2 {
        if let Some(job) = claim(db, path, NOW, None).unwrap() {
            assert_eq!(job.channel, CHANNEL);
            finish(db, &job, Outcome::Delivered { reset_after: 0 }, NOW).unwrap();
            delivered += 1;
        }
    }
    assert_eq!(delivered, 1);
    let status = call(db, path, actor, ws, Command::List {}).unwrap();
    assert_eq!(status.routes[1].status, "storage_error");
    assert!(!status.routes[1].enabled);
    enroll(&mut f, DataRole::Read);
}
