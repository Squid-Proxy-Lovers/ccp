// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::foundation::{
    AdminKeyScope,
    oauth::{Provider, Registration},
};
use hyper::header::{HeaderValue, SET_COOKIE};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};
use uuid::Uuid;

mod config;
mod exchange;
mod providers;
mod secrets;

const DISCORD_CALLBACK: &str = "/api/v1/admin/oauth/callback/discord";
const SLACK_CALLBACK: &str = "/api/v1/admin/oauth/callback/slack";
const TTL: u64 = 300;
const ALL: [Provider; 2] = [Provider::Discord, Provider::Slack];

pub(in crate::workspace_http) fn callback_path(path: &str) -> bool {
    matches!(path, DISCORD_CALLBACK | SLACK_CALLBACK)
}

fn callback(reg: &Registration) -> String {
    let path = match reg.provider {
        Provider::Slack => SLACK_CALLBACK,
        Provider::Discord => DISCORD_CALLBACK,
    };
    format!("{}{path}", reg.origin)
}

fn unavailable<T>(_: T) -> Error {
    Error::Unavailable
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Intent {
    Login,
    Link,
    Test,
}

#[derive(Clone, Serialize)]
pub(super) struct Profile {
    name: String,
    avatar: bool,
    member: bool,
    #[serde(skip)]
    picture: Option<hyper::body::Bytes>,
}

struct Verified {
    subject: String,
    roles: Vec<String>,
    profile: Option<Profile>,
}

enum Phase {
    Started {
        state: String,
        proof: String,
        signup: Option<Uuid>,
    },
    Verified {
        subject: String,
        link: Option<Uuid>,
        signup: Option<Uuid>,
        roles: Vec<String>,
        profile: Option<Profile>,
    },
    Reviewed {
        subject: String,
        ticket: Uuid,
    },
}

struct Flow {
    registration: Uuid,
    revision: Option<Uuid>,
    provider: Provider,
    origin: String,
    intent: Intent,
    browser: Option<[u8; 32]>,
    deadline: Instant,
    phase: Phase,
}

pub(super) struct Flows {
    pending: Mutex<HashMap<String, Flow>>,
    exchanges: tokio::sync::Semaphore,
    #[cfg(test)]
    mock: Option<providers::Mock>,
}

impl Default for Flows {
    fn default() -> Self {
        Self {
            pending: Mutex::default(),
            exchanges: tokio::sync::Semaphore::new(4),
            #[cfg(test)]
            mock: None,
        }
    }
}

impl Flows {
    fn put(&self, token: String, flow: Flow) -> Result<(), Error> {
        let mut pending = self.pending.lock().map_err(unavailable)?;
        let now = Instant::now();
        pending.retain(|_, f| f.deadline > now);
        if pending.len() >= 512 || flow.deadline <= now {
            return Err(Error::Unavailable);
        }
        pending.insert(token, flow);
        Ok(())
    }

    fn take(&self, token: &str, origin: &str) -> Result<Flow, Error> {
        self.pending
            .lock()
            .map_err(unavailable)?
            .remove(token)
            .filter(|flow| flow.origin == origin && flow.deadline > Instant::now())
            .ok_or(Error::Forbidden)
    }
}

fn flow_cookie(state: &State) -> String {
    format!("__Host-ccp_oauth_{}", state.identity.trust().instance_id)
}
fn flow_token<'a>(state: &State, input: &'a Input) -> Result<&'a str, Error> {
    cookie::read(input.cookie.as_deref(), &flow_cookie(state))?.ok_or(Error::Forbidden)
}

fn binding(state: &State, input: &Input) -> Result<Option<[u8; 32]>, Error> {
    Ok(cookie::read(input.cookie.as_deref(), &cookie::name(state))?
        .map(|v| Sha256::digest(v).into()))
}

fn registration(store: &AccessStore<'_>, provider: Provider) -> Result<Registration, Error> {
    store
        .oauth_registration(provider)
        .map_err(unavailable)?
        .ok_or(Error::NotFound)
}

fn current(store: &AccessStore<'_>, flow: &Flow) -> Result<Registration, Error> {
    let reg = registration(store, flow.provider)?;
    if reg.id != flow.registration
        || reg.revision != flow.revision
        || reg.origin != flow.origin
        || (!reg.enabled && flow.intent != Intent::Test)
    {
        return Err(Error::Forbidden);
    }
    Ok(reg)
}

// An OAuth session can use the key's workspace rights, but cannot bootstrap
// another login method. Require direct key sign-in for identity management.
fn direct(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    now: i64,
    instance: bool,
) -> Result<Uuid, Error> {
    let session = resolve(state, store, input)?;
    let key = handlers::identity(store, session.key_id, now)?;
    if session.link.is_some() || (instance && key.scope != AdminKeyScope::Instance) {
        return Err(Error::Forbidden);
    }
    Ok(key.key_id)
}

pub(super) fn route(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    if callback_path(&input.path) {
        if input.method != Method::GET {
            return Err(Error::Method);
        }
        return exchange::redirect(state, store, input);
    }
    let action = input
        .path
        .strip_prefix("/api/v1/admin/oauth/")
        .ok_or(Error::NotFound)?;
    if input.method == Method::GET {
        return match action {
            "providers" => config::providers(store, &input.target_origin),
            "account" => config::account(state, store, input, now),
            "avatar" => {
                let session = resolve(state, store, input)?;
                handlers::identity(store, session.key_id, now)?;
                let png = session
                    .profile
                    .and_then(|p| p.picture)
                    .ok_or(Error::NotFound)?;
                hyper::Response::builder()
                    .header("content-type", "image/png")
                    .header("cache-control", "private, no-store")
                    .header("x-content-type-options", "nosniff")
                    .header("cross-origin-resource-policy", "same-origin")
                    .body(http_body_util::Full::new(png))
                    .map_err(unavailable)
            }
            _ => Err(Error::NotFound),
        };
    }
    if input.method != Method::POST {
        return Err(Error::Method);
    }
    if !input.origin_present {
        return Err(Error::Forbidden);
    }
    match action {
        "start" => exchange::start(state, store, input, now),
        "finish" => exchange::finish(state, store, input, now),
        "link" => exchange::link(state, store, input, now),
        "signup" => config::signup(state, store, input, now),
        "roles" | "unlink" | "configure" | "enable" | "remove" => {
            config::change(state, store, input, now, action)
        }
        _ => Err(Error::NotFound),
    }
}

#[cfg(test)]
#[cfg(unix)]
mod tests;
