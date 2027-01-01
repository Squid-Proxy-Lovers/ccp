// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Ephemeral HTTPS browser authentication under existing current admin key scope.
use super::{
    State, dispatch,
    request::Input,
    response::{self, Error, Reply},
};
use crate::foundation::{AccessStore, Actor};
use hyper::Method;

mod cookie;
mod handlers;
mod manager;
mod oauth;
mod sessions;
pub(super) use oauth::callback_path;
pub(super) use sessions::Sessions;

pub(super) struct Runtime {
    pub https_port: u16,
    pub connection_limit: u16,
    pub websocket_tunnels: bool,
}

const SERVER_INFO: &str = "/api/v1/admin/server-info";
const UPDATES: &str = "/api/v1/admin/updates";
const LOGIN: &str = "/api/v1/admin/session/login";
const STATUS: &str = "/api/v1/admin/session";
const ACTIVITY: &str = "/api/v1/admin/session/activity";
const LOGOUT: &str = "/api/v1/admin/session/logout";

pub(super) fn handles(path: &str) -> bool {
    matches!(
        path,
        LOGIN
            | STATUS
            | ACTIVITY
            | LOGOUT
            | SERVER_INFO
            | UPDATES
            | manager::PATH
            | manager::CHAT_PATH
            | manager::HISTORY_PATH
    ) || path.starts_with("/api/v1/admin/oauth/")
}

pub(super) fn dispatch(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    if input.authorization.is_some() {
        return Err(Error::BadRequest);
    }
    if input.path.starts_with("/api/v1/admin/oauth/") {
        return oauth::route(state, store, input, now);
    }
    match (&input.method, input.path.as_str()) {
        (&Method::POST, manager::PATH) => manager::handle(state, store, input, now),
        (&Method::POST, manager::CHAT_PATH) => manager::chat(state, store, input, now),
        (&Method::POST, manager::HISTORY_PATH) => manager::history(state, store, input, now),
        (&Method::GET, SERVER_INFO) => {
            let session = resolve(state, store, input)?;
            let metadata = handlers::identity(store, session.key_id, now)?;
            if metadata.scope != crate::foundation::AdminKeyScope::Instance {
                return Err(Error::Forbidden);
            }
            let runtime = state
                .browser_sessions
                .runtime
                .get()
                .ok_or(Error::Unavailable)?;
            let trust = state.identity.trust();
            // Only public certificate metadata and effective settings. No host
            // paths, bind addresses, connector paths or environment variables.
            response::success(serde_json::json!({
                "instance_id":trust.instance_id,
                "version":env!("CARGO_PKG_VERSION"),
                "https_port":runtime.https_port,
                "mtls_port":state.mtls_port,
                "connection_limit":runtime.connection_limit,
                "websocket_tunnels":runtime.websocket_tunnels,
                "names":trust.names,
                "server_sha256":trust.server_sha256,
                "ca_sha256":trust.ca_sha256,
                "server_expires_at":trust.server_expires_at,
                "ca_expires_at":trust.ca_expires_at,
            }))
        }
        (&Method::GET | &Method::POST, UPDATES) => {
            let session = resolve(state, store, input)?;
            let metadata = handlers::identity(store, session.key_id, now)?;
            if !matches!(metadata.scope, crate::foundation::AdminKeyScope::Instance) {
                return Err(Error::Forbidden);
            }
            state.updates.request(input, session.key_id)
        }
        (&Method::POST, LOGIN) => handlers::login(state, store, input, now),
        (&Method::GET, STATUS) => handlers::status(state, store, input, now),
        (&Method::POST, ACTIVITY) => handlers::activity(state, store, input, now),
        (&Method::POST, LOGOUT) => handlers::logout(state, input),
        _ => Err(Error::Method),
    }
}

pub(super) fn authenticate(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    now: i64,
) -> Result<Actor, Error> {
    let token = cookie::read(input.cookie.as_deref(), &cookie::name(state))?;
    if input.authorization.is_some() {
        if token.is_some() {
            return Err(Error::BadRequest);
        }
        return dispatch::admin(store, input.authorization.as_deref(), now);
    }
    let session = resolve(state, store, input)?;
    handlers::identity(store, session.key_id, now)?;
    Ok(session.actor())
}

fn resolve(
    state: &State,
    store: &AccessStore<'_>,
    input: &Input,
) -> Result<sessions::Resolved, Error> {
    let session = resolve_cookie(state, input)?;
    if let Some(id) = session.link
        && !store
            .oauth_active(session.key_id, id)
            .map_err(|_db| Error::Unavailable)?
    {
        return Err(Error::Unauthorized);
    }
    Ok(session)
}

fn resolve_cookie(state: &State, input: &Input) -> Result<sessions::Resolved, Error> {
    let token =
        cookie::read(input.cookie.as_deref(), &cookie::name(state))?.ok_or(Error::Unauthorized)?;
    let proof = if input.method == Method::GET {
        None
    } else {
        if !input.origin_present {
            return Err(Error::Forbidden);
        }
        Some(input.csrf.as_deref().ok_or(Error::Forbidden)?)
    };
    state
        .browser_sessions
        .resolve(token, &input.target_origin, proof)
}
