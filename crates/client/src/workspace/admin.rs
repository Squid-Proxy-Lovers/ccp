// SPDX-License-Identifier: AGPL-3.0-or-later

//! Stateless HTTPS administration. Never share browser sessions, client
//! profiles or native session selection with an administrative command.
mod args;
mod files;
mod invitations;
mod revisions;

use super::{WorkspaceTrust, network};
pub(crate) use args::Admin;
use args::{Command, Page, Workspace};
use protocol::workspace as api;
use reqwest::{
    Client, RequestBuilder,
    header::{AUTHORIZATION, HeaderValue},
};
use serde::{Serialize, de::DeserializeOwned};
use std::io::{self, Write};

type Result<T> = std::result::Result<T, &'static str>;
const UNKNOWN: &str = "write_outcome_unknown_verify_before_retry";

struct Session {
    http: Client,
    trust: WorkspaceTrust,
    authorization: HeaderValue,
}

impl Workspace {
    fn target(&self) -> api::WorkspaceTarget {
        api::WorkspaceTarget {
            workspace_id: self.workspace_id.to_string(),
        }
    }
}

impl Page {
    fn request(self) -> api::GrantPage {
        api::GrantPage {
            workspace_id: self.workspace.workspace_id.to_string(),
            after: self.after.map(|id| id.to_string()),
            limit: self.limit,
        }
    }
}

impl Admin {
    async fn execute(self) -> Result<String> {
        let pem = files::read(&self.ca_file, 16384).map_err(|_error| "cannot_read_ca")?;
        let trust = WorkspaceTrust::new(
            &self.instance_id.to_string(),
            &self.https_origin,
            &self.https_origin,
            &pem,
        )
        .map_err(|_error| "invalid_origin_or_ca")?;
        let http = network::client(&trust, None).map_err(|_error| "invalid_trust")?;
        let authorization = files::authorization(self.key)?;
        network::health(&http, &trust.https_origin, &trust.instance_id)
            .await
            .map_err(|_error| "check_connection_ca_and_instance")?;
        Session {
            http,
            trust,
            authorization,
        }
        .execute(self.command)
        .await
    }
}

impl Session {
    fn post(&self, path: &str, body: impl Serialize) -> RequestBuilder {
        self.http
            .post(format!("{}api/v1/{path}", self.trust.https_origin))
            .json(&body)
    }

    async fn send<T: DeserializeOwned>(&self, request: RequestBuilder, write: bool) -> Result<T> {
        let request = request.header(AUTHORIZATION, &self.authorization);
        network::operation_json(request).await.map_err(|error| {
            if network::content_conflict(&error) {
                return "content_conflict_reload_state";
            }
            match network::refusal_status(&error) {
                Some(400 | 413) => "invalid_request",
                Some(401) => "unauthorized",
                Some(403) => "forbidden",
                Some(404 | 405) => "endpoint_or_target_unavailable",
                _ if write => UNKNOWN,
                _ => "read_failed",
            }
        })
    }

    async fn execute(&self, command: Command) -> Result<String> {
        match command {
            Command::Workspaces { after, limit } => {
                if after.as_deref().is_some_and(sensitive) {
                    return Err("invalid_cursor");
                }
                let request = self
                    .http
                    .get(format!(
                        "{}api/v1/admin/workspaces",
                        self.trust.https_origin
                    ))
                    .query(&[("after", after), ("limit", limit.map(|v| v.to_string()))]);
                output(self.send::<api::Workspaces>(request, false).await?)
            }
            Command::Inspect(workspace) => {
                let request = self.post("admin/workspaces/inspect", workspace.target());
                let info: api::WorkspaceAdministration = self.send(request, false).await?;
                if info.workspace.id != workspace.workspace_id.to_string() {
                    return Err("workspace_mismatch");
                }
                output(info)
            }
            Command::Grants(page) => {
                let request = self.post("admin/workspaces/grants", page.request());
                output(self.send::<api::Grants>(request, false).await?)
            }
            Command::Invitations(args) => self.invitations(args).await,
            Command::Guidance(args) => self.guidance(args).await,
            Command::Shelves(args) => self.shelves(args).await,
        }
    }
}

// Serialize only typed responses. Also guard against secret-bearing values in
// display names and board text, and never forward server error bodies.
fn sensitive(value: &str) -> bool {
    ["ccp_admin_", "ccp_join_", "ccp_recover_", "/join#"]
        .iter()
        .any(|s| value.contains(s))
}

fn output(data: impl Serialize) -> Result<String> {
    let json = serde_json::to_string(&api::Success {
        api_version: api::API_VERSION,
        data,
    })
    .map_err(|_error| "serialization_failed")?;
    if sensitive(&json) {
        return Err("sensitive_response_withheld_verify_state");
    }
    Ok(json)
}

pub(crate) async fn run(args: Admin) -> anyhow::Result<()> {
    let error = match args.execute().await {
        Ok(json) if writeln!(io::stdout().lock(), "{json}").is_ok() => return Ok(()),
        Ok(_) => "output_failed_verify_state",
        Err(error) => error,
    };
    writeln!(
        io::stderr().lock(),
        "{}",
        serde_json::json!({"error": error})
    )?;
    std::process::exit(1);
}
