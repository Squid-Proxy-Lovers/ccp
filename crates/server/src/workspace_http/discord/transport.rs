// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Discord's response bodies and request errors may contain the webhook token.
//! Keep them inside this boundary. Only fixed outcomes reach SQLite or the UI.
use super::{Duration, Job, Outcome};
use reqwest::{Client, header::HeaderMap};
use serde_json::{Value, json};

pub(super) struct Response {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Value,
}

pub(super) trait Transport {
    async fn request(&mut self, url: &str, payload: Option<Value>) -> Result<Response, Outcome>;
}

#[derive(Default)]
pub(super) struct Discord(Option<Client>);

impl Transport for Discord {
    async fn request(&mut self, url: &str, payload: Option<Value>) -> Result<Response, Outcome> {
        if self.0.is_none() {
            self.0 = Client::builder()
                .https_only(true)
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .retry(reqwest::retry::never())
                .connect_timeout(Duration::from_secs(3))
                .timeout(Duration::from_secs(7))
                .user_agent(concat!(
                    "DiscordBot (https://github.com/Squid-Proxy-Lovers/ccp, ",
                    env!("CARGO_PKG_VERSION"),
                    ")"
                ))
                .build()
                .ok();
        }
        let client = self.0.as_ref().ok_or(Outcome::Retry)?;
        let post = payload.is_some();
        let request = match payload {
            None => client.get(url),
            Some(body) => client.post(url).query(&[("wait", "true")]).json(&body),
        };
        let mut response = request.send().await.map_err(|error| {
            if post && !error.is_connect() {
                Outcome::Unconfirmed
            } else {
                Outcome::Retry
            }
        })?;
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let mut bytes = Vec::new();
        if status == 429 || (status == 200 && !post) {
            while let Ok(Some(chunk)) = response.chunk().await {
                if bytes.len() + chunk.len() > 32 * 1024 {
                    break;
                }
                bytes.extend_from_slice(&chunk);
            }
        }
        Ok(Response {
            status,
            headers,
            body: serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        })
    }
}

fn seconds(value: f64) -> Option<i64> {
    if value.is_finite() && value > 0.0 {
        // CCP timestamps have whole-second resolution. Leave one extra
        // second so truncating the current instant cannot shorten the wait.
        i64::try_from(Duration::try_from_secs_f64(value.ceil()).ok()?.as_secs())
            .ok()?
            .checked_add(1)
    } else {
        None
    }
}

fn reset_after(response: &Response) -> i64 {
    let header = |key: &str| response.headers.get(key).and_then(|v| v.to_str().ok());
    if header("x-ratelimit-remaining") != Some("0") {
        return 0;
    }
    header("x-ratelimit-reset-after")
        .and_then(|s| s.parse().ok())
        .and_then(seconds)
        .unwrap_or(0)
}

fn classify(response: &Response) -> Result<(), Outcome> {
    let header = |key: &str| response.headers.get(key).and_then(|v| v.to_str().ok());
    match response.status {
        200..=299 => Ok(()),
        429 => {
            let delay = header("retry-after")
                .and_then(|v| v.parse().ok())
                .and_then(seconds)
                .max(
                    response
                        .body
                        .get("retry_after")
                        .and_then(Value::as_f64)
                        .and_then(seconds),
                )
                .unwrap_or(60)
                .max(reset_after(response));
            let global = header("x-ratelimit-global") == Some("true")
                || header("x-ratelimit-scope") == Some("global")
                || response.body.get("global").and_then(Value::as_bool) == Some(true);
            Err(Outcome::Limited {
                seconds: delay,
                global,
            })
        }
        408 | 500..=599 => Err(Outcome::Retry),
        401 | 403 | 404 => Err(Outcome::Disabled("revoked")),
        _ => Err(Outcome::Disabled("rejected")),
    }
}

pub(super) async fn verify(client: &mut impl Transport, job: &Job) -> Result<i64, Outcome> {
    let response = client.request(&job.url, None).await?;
    classify(&response)?;
    if response.body.is_null() {
        return Err(Outcome::Retry);
    }
    let field = |name: &str| response.body.get(name).and_then(Value::as_str);
    if field("channel_id") != Some(&job.channel)
        || field("id") != Some(&job.webhook)
        || response.body.get("type").and_then(Value::as_u64) != Some(1)
    {
        return Err(Outcome::Disabled("wrong_channel"));
    }
    Ok(reset_after(&response))
}

pub(super) async fn post(
    client: &mut impl Transport,
    job: &Job,
    panel: Option<&str>,
    lookup_reset: i64,
) -> Outcome {
    let mut content = format!("CCP · {}", job.summary);
    if let Some(link) = panel {
        content.push_str(&format!(" <{link}>"));
    }
    let payload = json!({"content":content, "allowed_mentions":{"parse":[]}, "flags":4});
    match client.request(&job.url, Some(payload)).await {
        Err(outcome) => outcome,
        Ok(response) => match classify(&response) {
            Ok(()) => Outcome::Delivered {
                reset_after: lookup_reset.max(reset_after(&response)),
            },
            Err(outcome) => outcome,
        },
    }
}
