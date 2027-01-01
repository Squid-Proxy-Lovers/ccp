// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::foundation::{AdminKeyIdentity, AdminKeyScope};
use protocol::workspace::browser as api;
use uuid::Uuid;

pub(super) fn identity(
    store: &mut AccessStore<'_>,
    key: Uuid,
    now: i64,
) -> Result<AdminKeyIdentity, Error> {
    store
        .browser_admin_key(key, now)
        .map_err(|error| response::operation(error, Error::Unauthorized))?
        .ok_or(Error::Unauthorized)
}
pub(super) fn login(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    if !input.origin_present || input.csrf.as_deref() != Some("login") {
        return Err(Error::Forbidden);
    }
    let request: api::Login = dispatch::decode(&input.body)?;
    let actor = store
        .authenticate_admin_key(&request.key, now)
        .map_err(|error| response::operation(error, Error::Unauthorized))?;
    let Actor::AdminKey(key) = actor else {
        return Err(Error::Unauthorized);
    };
    let metadata = identity(store, key, now)?;
    issue(state, input, metadata, None, now)
}

pub(super) fn issue(
    state: &State,
    input: &Input,
    metadata: AdminKeyIdentity,
    link: Option<sessions::ProviderSession>,
    now: i64,
) -> Result<Reply, Error> {
    let key = metadata.key_id;
    let workspace = match metadata.scope {
        AdminKeyScope::Instance => None,
        AdminKeyScope::Workspace(id) => Some(id),
    };
    let previous = cookie::read(input.cookie.as_deref(), &cookie::name(state))?;
    let issued = if link.is_some() {
        state.browser_sessions.issue_bound(
            key,
            workspace,
            &input.target_origin,
            previous,
            now,
            link,
        )?
    } else {
        state
            .browser_sessions
            .issue(key, workspace, &input.target_origin, previous, now)?
    };
    let mut reply = response::success(view(state, issued.session, metadata, &input.target_origin))?;
    cookie::set(&mut reply, state, &issued.token, issued.age)?;
    Ok(reply)
}
pub(super) fn status(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    let session = resolve(state, store, input)?;
    let metadata = identity(store, session.key_id, now)?;
    response::success(view(state, session, metadata, &input.target_origin))
}
// Activity is explicit. Session checks, background refreshes and ordinary
// requests (including POST reads) must never extend either deadline.
pub(super) fn activity(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    let body: serde_json::Value = dispatch::decode(&input.body)?;
    if body != serde_json::json!({}) {
        return Err(Error::BadRequest);
    }
    let session = resolve(state, store, input)?;
    identity(store, session.key_id, now)?;
    if session.link.is_some() {
        // Only a new provider login can refresh the membership check.
        return response::success(serde_json::json!({"expires_at": session.expires_at}));
    }
    let token =
        cookie::read(input.cookie.as_deref(), &cookie::name(state))?.ok_or(Error::Unauthorized)?;
    let expires_at = state.browser_sessions.renew(token, &input.target_origin)?;
    let mut reply = response::success(serde_json::json!({"expires_at":expires_at}))?;
    cookie::set(&mut reply, state, token, sessions::IDLE_SECONDS)?;
    Ok(reply)
}

pub(super) fn logout(state: &State, input: &Input) -> Result<Reply, Error> {
    let _: api::Logout = dispatch::decode(&input.body)?;
    resolve_cookie(state, input)?;
    let token =
        cookie::read(input.cookie.as_deref(), &cookie::name(state))?.ok_or(Error::Unauthorized)?;
    state.browser_sessions.remove(token)?;
    let mut reply = response::success(api::LoggedOut { signed_out: true })?;
    cookie::set(&mut reply, state, "", 0)?;
    Ok(reply)
}
#[derive(serde::Serialize)]
struct SessionView {
    #[serde(skip_serializing_if = "Option::is_none")]
    discord: Option<oauth::Profile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    manager: Option<&'static str>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    manager_chat: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    manager_chatgpt: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    manager_chat_model: Option<String>,
    instance_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    idle_timeout_seconds: Option<u64>,
    expires_at: i64,
    csrf_token: String,
    identity: IdentityView,
}

#[derive(serde::Serialize)]
struct IdentityView {
    #[serde(flatten)]
    identity: api::Identity,
    #[serde(skip_serializing_if = "Option::is_none")]
    permissions: Option<crate::foundation::Permissions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    key_restricted: Option<bool>,
}

fn view(
    state: &State,
    session: sessions::Resolved,
    mut identity: AdminKeyIdentity,
    origin: &str,
) -> SessionView {
    if let Some(access) = session.link {
        access.filter(&mut identity);
    }
    let scope = match identity.scope {
        AdminKeyScope::Instance => api::Scope::Instance {},
        AdminKeyScope::Workspace(id) => api::Scope::Workspace {
            workspace_id: id.to_string(),
            role: if identity.is_owner {
                api::WorkspaceRole::Owner
            } else {
                api::WorkspaceRole::Admin
            },
        },
    };
    let manager = state.browser_sessions.manager.as_ref();
    let chat = manager.filter(|manager| manager.chat_enabled());
    SessionView {
        discord: session.profile,
        manager: manager.map(manager::Manager::mode),
        manager_chat: chat.is_some(),
        manager_chatgpt: manager.is_some_and(|manager| manager.chatgpt_enabled(origin)),
        manager_chat_model: chat.and_then(|manager| manager.chat_model.clone()),
        instance_id: state.identity.trust().instance_id.clone(),
        idle_timeout_seconds: session.link.is_none().then_some(sessions::IDLE_SECONDS),
        expires_at: session.expires_at,
        csrf_token: session.csrf,
        identity: IdentityView {
            key_restricted: identity
                .permissions
                .as_ref()
                .map(|_| identity.key_restricted),
            permissions: identity.permissions,
            identity: api::Identity {
                key_id: identity.key_id.to_string(),
                principal_id: identity.principal_id.to_string(),
                principal_name: identity.principal_name,
                key_name: identity.key_name,
                scope,
            },
        },
    }
}
