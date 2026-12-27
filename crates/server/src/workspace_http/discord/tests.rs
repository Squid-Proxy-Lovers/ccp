// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::foundation::{
    BootstrappedInstance,
    discord::{Events, Settings},
};
use crate::workspace_http::{Config, WorkspaceServer};
use serde_json::{Value, json};
use std::collections::VecDeque;
use transport::Response;
use uuid::Uuid;

const CHANNEL: &str = "100000000000000001";
const HOOK: &str = "100000000000000002";

struct Fixture {
    directory: tempfile::TempDir,
    setup: BootstrappedInstance,
    server: WorkspaceServer,
}

impl Fixture {
    async fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let setup =
            crate::local_admin::bootstrap(directory.path(), "operator", "private @everyone")
                .unwrap();
        crate::instance_tls::initialize(directory.path(), &["127.0.0.1".into()]).unwrap();
        let server = WorkspaceServer::bind(Config {
            data_dir: directory.path().into(),
            https_listen: "127.0.0.1:0".parse().unwrap(),
            mtls_listen: "127.0.0.1:0".parse().unwrap(),
            activate_workspace: true,
        })
        .await
        .unwrap();
        Self {
            directory,
            setup,
            server,
        }
    }
    fn settings(&self, command: Command) -> Settings {
        let mut db = Connection::open(&self.server.state.database).unwrap();
        let ctx = Context {
            directory: self.directory.path(),
            now: crate::instance_tls::now().unwrap(),
            panel: Some("https://127.0.0.1/admin/".into()),
        };
        AccessStore::new(&mut db)
            .unwrap()
            .discord(
                Actor::AdminKey(self.setup.owner_key.id),
                self.setup.workspace_id,
                command,
                ctx,
            )
            .unwrap()
    }
    fn queue(&self) -> String {
        let saved = self.settings(Command::Save {
            channel_id: CHANNEL.into(),
            revision: None,
            webhook_url: Some(format!(
                "https://discord.com/api/v10/webhooks/{HOOK}/{}",
                "x".repeat(64)
            )),
            events: Events::default(),
            include_panel: true,
        });
        let revision = saved.routes[0].revision.clone();
        self.settings(Command::Test {
            revision: revision.clone(),
            request_id: Uuid::new_v4().to_string(),
        });
        revision
    }
}

#[derive(Default)]
struct Mock<'a> {
    responses: VecDeque<Result<Response, Outcome>>,
    messages: Vec<Value>,
    disconnect: Option<(&'a Fixture, String)>,
}

fn response(status: u16, body: Value) -> Response {
    Response {
        status,
        headers: Default::default(),
        body,
    }
}

fn metadata() -> Response {
    response(
        200,
        json!({"id":HOOK,"type":1,"channel_id":CHANNEL,"token":"mock response secret"}),
    )
}

impl Transport for Mock<'_> {
    async fn request(&mut self, url: &str, payload: Option<Value>) -> Result<Response, Outcome> {
        assert!(url.starts_with("https://discord.com/api/v10/webhooks/"));
        if let Some(payload) = payload {
            self.messages.push(payload);
        } else if let Some((fixture, revision)) = self.disconnect.take() {
            // Mutate during the network await, while no database transaction is open.
            fixture.settings(Command::Disconnect { revision });
        }
        self.responses
            .pop_front()
            .expect("unexpected outbound request")
    }
}

#[tokio::test]
async fn test_action_is_confirmed_only_after_a_safe_mock_post() {
    let f = Fixture::new().await;
    f.queue();
    let mut client = Mock::default();
    let mut receipt = response(200, json!({}));
    receipt
        .headers
        .insert("x-ratelimit-remaining", "0".parse().unwrap());
    receipt
        .headers
        .insert("x-ratelimit-reset-after", "13.2".parse().unwrap());
    client.responses.extend([Ok(metadata()), Ok(receipt)]);
    step(&f.server.state, &mut client).await.unwrap();
    assert_eq!(
        client.messages,
        vec![json!({
            "content":"CCP · Discord notification test. <https://127.0.0.1/admin/>",
            "allowed_mentions":{"parse":[]}, "flags":4
        })]
    );
    let result = f.settings(Command::List {});
    assert_eq!(result.routes[0].status, "delivered");
    assert_eq!(result.routes[0].pending, 0);
    assert_eq!(result.routes[0].next_at - result.routes[0].status_at, 15);
    assert!(!serde_json::to_string(&result).unwrap().contains("secret"));
}

#[tokio::test]
async fn endpoint_refusal_redirect_and_channel_moves_stop_the_route() {
    let f = Fixture::new().await;
    for (reply, status) in [
        (response(404, Value::Null), "revoked"),
        (response(403, Value::Null), "revoked"),
        (response(302, Value::Null), "rejected"),
        (
            response(200, json!({"id":HOOK,"type":1,"channel_id":"another"})),
            "wrong_channel",
        ),
        (
            response(200, json!({"id":HOOK,"type":2,"channel_id":CHANNEL})),
            "wrong_channel",
        ),
    ] {
        let revision = f.queue();
        let mut client = Mock::default();
        client.responses.push_back(Ok(reply));
        step(&f.server.state, &mut client).await.unwrap();
        assert!(client.messages.is_empty());
        let snapshot = f.settings(Command::List {});
        assert_eq!(snapshot.routes[0].status, status);
        assert!(!snapshot.routes[0].enabled);
        assert_eq!(snapshot.routes[0].pending, 0);
        f.settings(Command::Disconnect { revision });
    }
}

#[tokio::test]
async fn disconnect_during_metadata_request_prevents_post() {
    let f = Fixture::new().await;
    let mut client = Mock {
        disconnect: Some((&f, f.queue())),
        ..Mock::default()
    };
    client.responses.push_back(Ok(metadata()));
    step(&f.server.state, &mut client).await.unwrap();
    assert!(client.messages.is_empty());
    assert!(f.settings(Command::List {}).routes.is_empty());
}

#[tokio::test]
async fn unreachable_and_rate_limited_endpoints_back_off_without_blocking_work() {
    let f = Fixture::new().await;
    let mut limited = response(429, json!({"global":true,"retry_after":71.1}));
    limited.headers.insert("retry-after", "70".parse().unwrap());
    for (reply, status, delay) in [
        (Err(Outcome::Retry), "retrying", 5),
        (Ok(response(503, Value::Null)), "retrying", 5),
        (Ok(limited), "rate_limited", 73),
    ] {
        let revision = f.queue();
        let mut client = Mock::default();
        client.responses.push_back(reply);
        step(&f.server.state, &mut client).await.unwrap();
        step(&f.server.state, &mut client).await.unwrap();
        let snapshot = f.settings(Command::List {});
        let route = &snapshot.routes[0];
        assert_eq!(route.status, status);
        assert_eq!(route.next_at - route.status_at, delay);
        assert_eq!(route.pending, 1);
        f.settings(Command::Disconnect { revision });
    }
}

#[test]
fn optional_panel_link_only_uses_configured_origins() {
    let names = vec!["panel.example".to_owned()];
    for bad in [
        "http://panel.example",
        "https://other.example",
        "https://panel.example/join#secret",
        "https://user@panel.example",
        "https://panel.example?secret",
    ] {
        assert!(panel_link(bad, &names).is_none());
    }
    assert_eq!(
        panel_link("https://panel.example:1234", &names).unwrap(),
        "https://panel.example:1234/admin/"
    );
}
