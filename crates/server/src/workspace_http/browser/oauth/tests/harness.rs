// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::{
    foundation::BootstrappedInstance,
    workspace_http::{Config, Report, WorkspaceServer},
};
use reqwest::{Client, Response};
use std::sync::Arc;
use tokio::sync::oneshot;
use url::Url;

const PREFIX: &str = "/api/v1/admin/oauth/";

pub(super) struct Browser {
    pub cookie: String,
    pub proof: String,
}

impl Browser {
    pub fn guest() -> Self {
        Self {
            cookie: String::new(),
            proof: "login".into(),
        }
    }
    fn with_flow(&self, flow: &str) -> Self {
        let cookie = if self.cookie.is_empty() {
            flow.into()
        } else {
            format!("{}; {flow}", self.cookie)
        };
        Self {
            cookie,
            proof: self.proof.clone(),
        }
    }
}

pub(super) struct Fixture {
    pub dir: tempfile::TempDir,
    pub setup: BootstrappedInstance,
    pub origin: String,
    pub client: Client,
    pub provider: &'static str,
    pub double: Arc<doubles::Double>,
    stop: oneshot::Sender<()>,
    task: tokio::task::JoinHandle<anyhow::Result<Report>>,
}

pub(super) fn cookie(reply: &Response, policy: &str) -> String {
    let header = reply.headers()["set-cookie"].to_str().unwrap();
    assert!(
        header.starts_with("__Host-ccp_")
            && header.contains("Path=/; Secure; HttpOnly; SameSite=")
            && header.contains(policy)
    );
    header.split(';').next().unwrap().into()
}

pub(super) async fn data(reply: Response, status: u16) -> Value {
    assert_eq!(reply.status().as_u16(), status);
    assert_eq!(reply.headers()["cache-control"], "no-store");
    let body = reply.text().await.unwrap();
    for secret in [
        "local-access",
        "local-refresh",
        "local-secret",
        "ccp_admin_",
        "approved",
    ] {
        assert!(!body.contains(secret));
    }
    serde_json::from_str::<Value>(&body).unwrap()["data"].clone()
}

impl Fixture {
    pub async fn new(provider: &'static str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let setup = crate::local_admin::bootstrap(dir.path(), "operator", "first").unwrap();
        let trust =
            crate::instance_tls::initialize(dir.path(), &["localhost".into(), "127.0.0.1".into()])
                .unwrap();
        let mut server = WorkspaceServer::bind(Config {
            data_dir: dir.path().into(),
            https_listen: "127.0.0.1:0".parse().unwrap(),
            mtls_listen: "127.0.0.1:0".parse().unwrap(),
            activate_workspace: true,
        })
        .await
        .unwrap();
        let origin = format!("https://{}", server.startup().unwrap().https_address);
        let double = Arc::new(doubles::Double::new());
        let stub = double.clone();
        Arc::get_mut(&mut server.state)
            .unwrap()
            .browser_sessions
            .flows
            .mock = Some(Arc::new(move |request| stub.reply(request)));
        let (stop, signal) = oneshot::channel();
        let task = tokio::spawn(server.run_until(async {
            signal.await?;
            Ok(())
        }));
        let client = Client::builder()
            .no_proxy()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .add_root_certificate(
                reqwest::Certificate::from_pem(trust.ca_certificate_pem.as_bytes()).unwrap(),
            )
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        Self {
            dir,
            setup,
            origin,
            client,
            provider,
            double,
            stop,
            task,
        }
    }
    pub fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.dir.path().join("ccp.sqlite3")).unwrap()
    }
    pub async fn shutdown(self) {
        drop(self.stop_server().await);
    }
    pub async fn stop_server(self) -> tempfile::TempDir {
        self.stop.send(()).unwrap();
        self.task.await.unwrap().unwrap();
        self.dir
    }
    pub fn url(&self, path: &str) -> String {
        if path.starts_with('/') {
            format!("{}{path}", self.origin)
        } else {
            format!("{}{PREFIX}{path}", self.origin)
        }
    }
    pub async fn post(&self, browser: &Browser, path: &str, body: Value) -> Response {
        self.client
            .post(self.url(path))
            .header("Cookie", &browser.cookie)
            .header("Origin", &self.origin)
            .header("X-CCP-CSRF", &browser.proof)
            .json(&body)
            .send()
            .await
            .unwrap()
    }
    pub async fn get(&self, browser: &Browser, path: &str, status: u16) -> Value {
        data(
            self.client
                .get(self.url(path))
                .header("Cookie", &browser.cookie)
                .send()
                .await
                .unwrap(),
            status,
        )
        .await
    }
    pub async fn key(&self, secret: &str) -> Browser {
        session(
            self.post(&Browser::guest(), LOGIN, json!({"key":secret}))
                .await,
        )
        .await
    }
    pub async fn configure(&self, admin: &Browser) -> Value {
        let (client, tenant) = if self.provider == "discord" {
            ("123", "9988")
        } else {
            ("123.456", "T456")
        };
        data(
            self.post(
                admin,
                "configure",
                json!({"provider":self.provider,"client_id":client,
            "client_secret":"local-secret","tenant":tenant}),
            )
            .await,
            200,
        )
        .await;
        let account = self.get(admin, "account", 200).await;
        let config = &account["providers"][0]["configuration"];
        assert_eq!(
            config["callback"],
            self.url(&format!("callback/{}", self.provider))
        );
        json!({"id":config["id"]})
    }
    pub async fn enable(&self, admin: &Browser) -> Value {
        let target = self.configure(admin).await;
        data(self.post(admin, "enable", target.clone()).await, 200).await;
        target
    }
    pub async fn begin(&self, browser: &Browser, intent: &str) -> (String, String) {
        let reply = self
            .post(
                browser,
                "start",
                json!({"provider":self.provider,"intent":intent}),
            )
            .await;
        let flow = cookie(&reply, "Lax; Max-Age=300");
        let result = data(reply, 200).await;
        let url = Url::parse(result["url"].as_str().unwrap()).unwrap();
        let params = url.query_pairs().collect::<HashMap<_, _>>();
        let callback = self.url(&format!("callback/{}", self.provider));
        assert_eq!(params["redirect_uri"], callback);
        let proof = if self.provider == "discord" {
            assert_eq!(url.host_str(), Some("discord.com"));
            assert_eq!(params["scope"], "identify guilds.members.read");
            assert_eq!(params["code_challenge_method"], "S256");
            &params["code_challenge"]
        } else {
            assert_eq!(url.host_str(), Some("slack.com"));
            assert_eq!(params["scope"], "openid");
            assert_eq!(params["team"], "T456");
            &params["nonce"]
        };
        assert_ne!(proof, &params["state"]);
        *self.double.challenge.lock().unwrap() = proof.to_string();
        (
            flow,
            format!("{callback}?code=approved&state={}", params["state"]),
        )
    }
    pub async fn callback(&self, flow: &str, url: &str, outcome: &str) {
        // Deliberately omit the Strict admin cookie on this cross-site GET.
        let reply = self
            .client
            .get(url)
            .header("Cookie", flow)
            .send()
            .await
            .unwrap();
        assert_eq!(reply.status().as_u16(), 303);
        assert_eq!(
            reply.headers()["location"],
            format!("/admin#oauth-{outcome}")
        );
        assert_eq!(reply.headers()["referrer-policy"], "no-referrer");
        assert!(!reply.headers().contains_key("set-cookie"));
        data(reply, 303).await;
    }
    pub async fn verify(&self, browser: &Browser, intent: &str) -> Browser {
        let (flow, url) = self.begin(browser, intent).await;
        self.callback(
            &flow,
            &url,
            if intent == "login" {
                "login"
            } else {
                "account"
            },
        )
        .await;
        browser.with_flow(&flow)
    }
    pub async fn link(&self, browser: &Browser, status: u16) {
        let pending = self.verify(browser, "link").await;
        let preview = data(self.post(&pending, "finish", json!({})).await, 200).await;
        assert_eq!(preview["intent"], "link");
        assert_eq!(
            preview["subject"],
            if self.provider == "discord" {
                "112233"
            } else {
                "U123"
            }
        );
        let ticket = json!({"ticket":preview["ticket"]});
        data(self.post(&pending, "link", ticket.clone()).await, status).await;
        data(self.post(&pending, "link", ticket).await, 403).await;
    }
    pub async fn login(&self) -> Browser {
        let guest = self.verify(&Browser::guest(), "login").await;
        let reply = self.post(&guest, "finish", json!({})).await;
        assert!(
            reply.headers()["set-cookie"]
                .to_str()
                .unwrap()
                .contains("Max-Age=900")
        );
        let logged = session(reply).await;
        let original = self.get(&logged, STATUS, 200).await;
        assert!(original.get("idle_timeout_seconds").is_none());
        let activity = self
            .post(&logged, super::super::super::ACTIVITY, json!({}))
            .await;
        assert!(!activity.headers().contains_key("set-cookie"));
        assert_eq!(
            data(activity, 200).await,
            json!({"expires_at":original["expires_at"]})
        );
        assert_eq!(self.get(&logged, STATUS, 200).await, original);
        data(self.post(&guest, "finish", json!({})).await, 403).await;
        logged
    }
    pub async fn denied(&self) {
        let (flow, url) = self.begin(&Browser::guest(), "login").await;
        self.callback(&flow, &url, "denied").await;
        data(
            self.post(&Browser::guest().with_flow(&flow), "finish", json!({}))
                .await,
            403,
        )
        .await;
    }
}

async fn session(reply: Response) -> Browser {
    let cookie = cookie(&reply, "Strict");
    let response = data(reply, 200).await;
    Browser {
        cookie,
        proof: response["csrf_token"].as_str().unwrap().into(),
    }
}
