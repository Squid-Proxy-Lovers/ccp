// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use reqwest::{Client, RequestBuilder};
use serde::de::DeserializeOwned;
use std::time::Duration;
use url::Url;

mod slack;

const DISCORD: &str = "https://discord.com/oauth2/authorize";
const SLACK: &str = "https://slack.com/openid/connect/authorize";
const MAX_RESPONSE: usize = 64 * 1024;

pub(super) fn snowflake(value: &str) -> bool {
    !value.starts_with('0')
        && value.bytes().all(|b| b.is_ascii_digit())
        && value.parse::<u64>().is_ok()
}

pub(super) fn valid_config(provider: Provider, client: &str, tenant: &str) -> bool {
    match provider {
        Provider::Discord => snowflake(client) && (tenant.is_empty() || snowflake(tenant)),
        Provider::Slack => {
            client
                .split_once('.')
                .is_some_and(|(a, b)| snowflake(a) && snowflake(b))
                && tenant.starts_with('T')
                && slack::valid_id(tenant)
        }
    }
}

pub(super) fn authorize(config: &Registration, state: &str, proof: &str) -> Result<String, Error> {
    let url = match config.provider {
        Provider::Discord => DISCORD,
        Provider::Slack => SLACK,
    };
    let mut url = Url::parse(url).map_err(unavailable)?;
    let mut pairs = url.query_pairs_mut();
    pairs
        .append_pair("client_id", &config.client_id)
        .append_pair("response_type", "code")
        .append_pair("redirect_uri", &callback(config))
        .append_pair("state", state);
    match config.provider {
        Provider::Discord => {
            let scope = if config.tenant.is_empty() {
                "identify"
            } else {
                "identify guilds.members.read"
            };
            pairs
                .append_pair("scope", scope)
                .append_pair("prompt", "consent")
                .append_pair("code_challenge_method", "S256")
                .append_pair(
                    "code_challenge",
                    &URL_SAFE_NO_PAD.encode(Sha256::digest(proof)),
                );
        }
        Provider::Slack => {
            pairs
                .append_pair("scope", "openid")
                .append_pair("team", &config.tenant)
                .append_pair("nonce", proof);
        }
    }
    drop(pairs);
    Ok(url.into())
}

// Production always uses the fixed provider URLs above and below. Local tests
// intercept the fully built requests before they reach a network transport.
#[cfg(test)]
pub(super) type Mock =
    std::sync::Arc<dyn Fn(reqwest::Request) -> Result<Vec<u8>, Error> + Send + Sync>;

struct Http {
    client: Client,
    #[cfg(test)]
    mock: Option<Mock>,
}

impl Http {
    async fn fetch<T: DeserializeOwned>(&self, request: RequestBuilder) -> Result<T, Error> {
        decode(&self.bytes(request).await?)
    }

    async fn bytes(&self, request: RequestBuilder) -> Result<Vec<u8>, Error> {
        let request = request.build().map_err(unavailable)?;
        #[cfg(test)]
        if let Some(mock) = &self.mock {
            return mock(request);
        }
        let mut response = self.client.execute(request).await.map_err(unavailable)?;
        if !response.status().is_success() {
            return Err(Error::Unavailable);
        }
        let mut data = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(unavailable)? {
            if chunk.len() > MAX_RESPONSE - data.len() {
                return Err(Error::Unavailable);
            }
            data.extend_from_slice(&chunk);
        }
        Ok(data)
    }
}

fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, Error> {
    if bytes.len() > MAX_RESPONSE {
        return Err(Error::Unavailable);
    }
    serde_json::from_slice(bytes).map_err(unavailable)
}

#[derive(Deserialize)]
struct Token {
    access_token: String,
    token_type: String,
    ok: Option<bool>,
    id_token: Option<String>,
}

pub(super) fn verify(
    state: &State,
    config: &Registration,
    code: &str,
    proof: &str,
) -> Result<Verified, Error> {
    let _permit = state
        .browser_sessions
        .flows
        .exchanges
        .try_acquire()
        .map_err(unavailable)?;
    let secret = secrets::read(secrets::directory(state)?, config.id)?;
    // Dispatch runs on a blocking worker. Never hold a SQL transaction, a
    // flow lock or the session table across the provider calls.
    tokio::runtime::Handle::current().block_on(async {
        let http = Http {
            client: Client::builder()
                .https_only(true)
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(6))
                .user_agent(concat!("CCP/", env!("CARGO_PKG_VERSION")))
                .build()
                .map_err(unavailable)?,
            #[cfg(test)]
            mock: state.browser_sessions.flows.mock.clone(),
        };
        tokio::time::timeout(
            Duration::from_secs(12),
            exchange(&http, config, &secret, code, proof),
        )
        .await
        .map_err(unavailable)?
    })
}

async fn exchange(
    http: &Http,
    config: &Registration,
    secret: &str,
    code: &str,
    proof: &str,
) -> Result<Verified, Error> {
    let redirect = callback(config);
    let mut form = vec![
        ("grant_type", "authorization_code"),
        ("redirect_uri", redirect.as_str()),
        ("code", code),
    ];
    let endpoint = match config.provider {
        Provider::Discord => {
            form.push(("code_verifier", proof));
            "https://discord.com/api/oauth2/token"
        }
        Provider::Slack => "https://slack.com/api/openid.connect.token",
    };
    let token: Token = http
        .fetch(
            http.client
                .post(endpoint)
                .basic_auth(&config.client_id, Some(secret))
                .form(&form),
        )
        .await?;
    if token.access_token.is_empty() || !token.token_type.eq_ignore_ascii_case("Bearer") {
        return Err(Error::Forbidden);
    }
    match config.provider {
        Provider::Discord => discord(http, config, &token.access_token).await,
        Provider::Slack => slack::verify(http, config, proof, &token)
            .await
            .map(|subject| Verified {
                subject,
                roles: vec![],
                profile: None,
            }),
    }
}

#[derive(Deserialize)]
struct User {
    id: String,
    username: Option<String>,
    global_name: Option<String>,
    avatar: Option<String>,
}
#[derive(Deserialize)]
struct Member {
    #[serde(default)]
    pending: bool,
    user: Option<User>,
    nick: Option<String>,
    avatar: Option<String>,
    roles: Vec<String>,
}

async fn discord(http: &Http, config: &Registration, token: &str) -> Result<Verified, Error> {
    let user: User = http
        .fetch(
            http.client
                .get("https://discord.com/api/v10/users/@me")
                .bearer_auth(token),
        )
        .await?;
    if !snowflake(&user.id) {
        return Err(Error::Forbidden);
    }
    let mut name = user.global_name.or(user.username);
    let mut avatar = user.avatar.map(|h| (false, h));
    let mut roles = Vec::new();
    if !config.tenant.is_empty() {
        let url = format!(
            "https://discord.com/api/v10/users/@me/guilds/{}/member",
            config.tenant
        );
        let Member {
            pending,
            user: member,
            roles: assigned,
            nick,
            avatar: custom,
        } = http.fetch(http.client.get(url).bearer_auth(token)).await?;
        if pending
            || !assigned.iter().all(|id| snowflake(id))
            || member.is_some_and(|member| member.id != user.id)
        {
            return Err(Error::Forbidden);
        }
        roles = assigned;
        name = nick.or(name);
        if let Some(hash) = custom {
            avatar = Some((true, hash));
        }
    }
    let name = name
        .filter(|name| crate::foundation::validate_name(name).is_ok())
        .unwrap_or_else(|| format!("Discord {}", user.id));
    let picture = if let Some((guild, hash)) = avatar {
        discord_avatar(http, &user.id, &config.tenant, guild, &hash).await
    } else {
        None
    };
    Ok(Verified {
        subject: user.id,
        roles,
        profile: Some(Profile {
            name: name.trim().to_owned(),
            avatar: picture.is_some(),
            picture,
            member: false,
        }),
    })
}

// Fetch only a fixed-size Discord CDN image. No bearer, referring page or
// browser address reaches the CDN. A missing picture falls back to initials.
async fn discord_avatar(
    http: &Http,
    id: &str,
    tenant: &str,
    guild: bool,
    hash: &str,
) -> Option<hyper::body::Bytes> {
    let digits = hash.strip_prefix("a_").unwrap_or(hash);
    if digits.len() != 32 || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let path = if guild {
        format!("guilds/{tenant}/users/{id}/avatars")
    } else {
        format!("avatars/{id}")
    };
    let url = format!("https://cdn.discordapp.com/{path}/{hash}.png?size=64");
    let data = tokio::time::timeout(Duration::from_secs(2), http.bytes(http.client.get(url)))
        .await
        .ok()?
        .ok()?;
    if data.len() > MAX_RESPONSE || !data.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    Some(data.into())
}
