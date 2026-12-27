// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

pub(super) fn providers(store: &AccessStore<'_>, origin: &str) -> Result<Reply, Error> {
    let mut enabled = Vec::new();
    let mut signup = false;
    for provider in ALL {
        if let Some(reg) = store.oauth_registration(provider).map_err(unavailable)?
            && reg.enabled
            && reg.origin == origin
        {
            if provider == Provider::Discord {
                signup = store.discord_signup(reg.id).map_err(unavailable)?.is_some();
            }
            enabled.push(provider);
        }
    }
    if signup {
        return response::success(json!({"providers":enabled,"discord_signup":true}));
    }
    response::success(json!({"providers":enabled}))
}

pub(super) fn account(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    let session = resolve(state, store, input)?;
    let key = handlers::identity(store, session.key_id, now)?;
    let instance = key.scope == AdminKeyScope::Instance;
    let mut providers = Vec::new();
    for provider in ALL {
        let Some(reg) = store.oauth_registration(provider).map_err(unavailable)? else {
            continue;
        };
        let link = store
            .oauth_for_key(reg.id, key.key_id)
            .map_err(unavailable)?
            .map(|link| json!({"id":link.id.to_string(),"subject":link.subject}));
        let available = reg.enabled && reg.origin == input.target_origin;
        if !instance && !available && link.is_none() {
            continue;
        }
        let signup = if provider == Provider::Discord
            && available
            && !reg.tenant.is_empty()
            && session.link.is_none()
            && (instance || (key.is_owner && !key.key_restricted))
        {
            let current = store.discord_signup(reg.id).map_err(unavailable)?;
            let here = current.is_some_and(|(id, _)| key.scope == AdminKeyScope::Workspace(id));
            Some(
                json!({"provider_id":reg.id.to_string(),"open":current.is_some(),
                "invitation":current.filter(|_|here).map(|(_,id)|id.to_string())}),
            )
        } else {
            None
        };
        providers.push(json!({
            "signup":signup,
            "provider":provider,"tenant":reg.tenant,"enabled":reg.enabled,
            "available":available,"link":link,
            "configuration":instance.then(||json!({
                "id":reg.id.to_string(),"client_id":reg.client_id,"callback":callback(&reg),
                "here":reg.origin==input.target_origin,
                "roles":(session.link.is_none() && provider == Provider::Discord)
                    .then(|| json!({"revision":reg.revision.map(|id|id.to_string()),"policy":reg.policy})),
            }))
        }));
    }
    response::success(
        json!({"providers":providers,"direct":session.link.is_none(),"supported":cfg!(unix)}),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Configure {
    provider: Provider,
    client_id: String,
    client_secret: String,
    tenant: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    id: String,
}

fn ensure_origin(store: &AccessStore<'_>, id: Uuid, origin: &str) -> Result<(), Error> {
    for provider in ALL {
        if store
            .oauth_registration(provider)
            .map_err(unavailable)?
            .is_some_and(|reg| reg.id == id && reg.origin == origin)
        {
            return Ok(());
        }
    }
    Err(Error::Conflict)
}

pub(super) fn change(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    now: i64,
    action: &str,
) -> Result<Reply, Error> {
    let key = direct(state, store, input, now, action != "unlink")?;
    let dir = secrets::directory(state)?;
    match action {
        "configure" => {
            let data: Configure = dispatch::decode(&input.body)?;
            if !providers::valid_config(data.provider, &data.client_id, &data.tenant)
                || !secrets::valid(&data.client_secret)
            {
                return Err(Error::BadRequest);
            }
            let config = Registration {
                id: Uuid::new_v4(),
                provider: data.provider,
                origin: input.target_origin.clone(),
                client_id: data.client_id,
                tenant: data.tenant,
                enabled: false,
                revision: None,
                policy: Default::default(),
            };
            secrets::save(dir, config.id, &data.client_secret)?;
            let saved = store.oauth_configure(key, &config, now);
            if !matches!(saved, Ok(true)) {
                secrets::remove(dir, config.id)?;
                return Err(if saved.is_err() {
                    Error::Unavailable
                } else {
                    Error::Conflict
                });
            }
        }
        "roles" => {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Update {
                id: String,
                revision: Option<String>,
                tenant: String,
                policy: crate::foundation::oauth::Policy,
            }
            let data: Update = dispatch::decode(&input.body)?;
            let reg = registration(store, Provider::Discord)?;
            let revision = data.revision.as_deref().map(dispatch::id).transpose()?;
            if reg.id != dispatch::id(&data.id)?
                || reg.origin != input.target_origin
                || reg.revision != revision
            {
                return Err(Error::Conflict);
            }
            if !providers::snowflake(&data.tenant)
                || (!reg.tenant.is_empty() && reg.tenant != data.tenant)
                || !data.policy.valid(&data.tenant)
            {
                return Err(Error::BadRequest);
            }
            store
                .oauth_save_roles(key, &reg, &data.tenant, &data.policy, now)
                .map_err(|e| response::operation(e, Error::Conflict))?;
        }
        "unlink" => {
            let data: Target = dispatch::decode(&input.body)?;
            store
                .oauth_unlink(key, dispatch::id(&data.id)?, now)
                .map_err(|e| response::operation(e, Error::Conflict))?;
        }
        "enable" | "remove" => {
            let data: Target = dispatch::decode(&input.body)?;
            let id = dispatch::id(&data.id)?;
            let remove = action == "remove";
            if !remove {
                ensure_origin(store, id, &input.target_origin)?;
                secrets::read(dir, id)?;
            }
            store
                .oauth_change(key, id, remove, now)
                .map_err(|e| response::operation(e, Error::Conflict))?;
            // Revoke even if a host filesystem problem prevents cleanup.
            if remove {
                secrets::remove(dir, id)?;
            }
        }
        _ => return Err(Error::NotFound),
    }
    response::success(json!({"changed":true}))
}

/// Only a direct workspace owner may open their own workspace. Instance
/// configuration alone must never opt other people's workspaces into signup.
pub(super) fn signup(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Signup {
        provider_id: String,
        workspace_id: String,
        tenant: String,
        close: Option<String>,
    }
    let key = direct(state, store, input, now, false)?;
    let identity = handlers::identity(store, key, now)?;
    let AdminKeyScope::Workspace(workspace) = identity.scope else {
        return Err(Error::Forbidden);
    };
    if !identity.is_owner || identity.key_restricted {
        return Err(Error::Forbidden);
    }
    let data: Signup = dispatch::decode(&input.body)?;
    let reg = registration(store, Provider::Discord)?;
    if reg.origin != input.target_origin
        || reg.tenant.is_empty()
        || !reg.enabled
        || reg.id != dispatch::id(&data.provider_id)?
        || workspace != dispatch::id(&data.workspace_id)?
        || reg.tenant != data.tenant
    {
        return Err(Error::Conflict);
    }
    let close = data.close.as_deref().map(dispatch::id).transpose()?;
    store
        .set_discord_signup(key, workspace, &reg, close, now)
        .map_err(|e| response::operation(e, Error::Conflict))?;
    response::success(json!({"changed":true}))
}
