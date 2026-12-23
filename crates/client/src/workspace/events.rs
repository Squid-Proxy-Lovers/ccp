// SPDX-License-Identifier: AGPL-3.0-or-later
//! Consume one bounded mTLS event subscription. Never stream message bodies.
use super::{ReadOnlyProfile, crypto, network};
use anyhow::{Context, bail};
use std::{io::Write, path::Path, time::Duration};
use tokio::time::timeout;

#[derive(Clone, Copy, clap::ValueEnum, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Topic {
    Messages,
    Tasks,
    Status,
    Board,
    Content,
}

#[derive(serde::Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
struct Notice {
    kind: String,
}

pub(super) async fn listen(
    directory: &Path,
    workspace: &str,
    agent: &str,
    topic: Option<Topic>,
) -> anyhow::Result<()> {
    let reader = ReadOnlyProfile::open(directory)?;
    if reader.holds_lease() {
        bail!("profile needs a regular read before subscribing")
    }
    let p = &reader.profile;
    let material = p.credential.as_ref().context("missing credential")?;
    crypto::credential(&p.trust, material, crypto::now()?)?;
    let http = network::client(&p.trust, Some(material))?;
    let origin = &p.trust.mtls_origin;
    network::health(&http, origin, &p.trust.instance_id).await?;
    let pending = http
        .post(format!("{origin}api/v1/events"))
        .json(&serde_json::json!({"workspace_id":workspace,"agent":agent,"topic":topic}))
        .timeout(Duration::from_secs(112))
        .send();
    let mut response = timeout(Duration::from_secs(10), pending)
        .await?
        .context("event connection unavailable")?;
    if response.status() != reqwest::StatusCode::OK
        || response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            != Some("text/event-stream")
    {
        bail!("event subscription refused or unsupported")
    }
    let mut line = Vec::new();
    while let Some(bytes) = timeout(Duration::from_secs(25), response.chunk()).await?? {
        for b in bytes {
            if b == b'\n' {
                if !line.is_empty() {
                    let data = line
                        .strip_prefix(b"data: ")
                        .context("invalid event frame")?;
                    let item: Notice = serde_json::from_slice(data)?;
                    if !matches!(
                        item.kind.as_str(),
                        "sync" | "messages" | "tasks" | "status" | "board" | "content" | "ping"
                    ) {
                        bail!("unknown event")
                    }
                    let mut out = std::io::stdout().lock();
                    writeln!(out, "{}", serde_json::to_string(&item)?)?;
                    out.flush()?;
                    line.clear();
                }
            } else if line.len() < 256 {
                line.push(b)
            } else {
                bail!("oversized event frame")
            }
        }
    }
    if !line.is_empty() {
        bail!("truncated event")
    }
    Ok(())
}
