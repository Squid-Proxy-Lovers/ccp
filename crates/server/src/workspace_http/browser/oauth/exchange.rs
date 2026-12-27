// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hyper::{StatusCode, header::LOCATION};

fn random() -> Result<String, Error> {
    let mut bytes = [0; 32];
    getrandom::getrandom(&mut bytes).map_err(unavailable)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Start {
    provider: Provider,
    intent: Intent,
}

fn login_proof(input: &Input) -> Result<(), Error> {
    if input.csrf.as_deref() != Some("login") {
        return Err(Error::Forbidden);
    }
    Ok(())
}

pub(super) fn start(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    let Start { provider, intent } = dispatch::decode(&input.body)?;
    if intent == Intent::Login {
        login_proof(input)?;
    } else {
        direct(state, store, input, now, intent == Intent::Test)?;
    }
    let reg = registration(store, provider)?;
    if reg.origin != input.target_origin || (!reg.enabled && intent != Intent::Test) {
        return Err(Error::NotFound);
    }
    let signup =
        if intent == Intent::Login && provider == Provider::Discord && !reg.tenant.is_empty() {
            store
                .discord_signup(reg.id)
                .map_err(unavailable)?
                .map(|(_, id)| id)
        } else {
            None
        };
    let token = random()?;
    let csrf = random()?;
    let proof = random()?;
    let url = providers::authorize(&reg, &csrf, &proof)?;
    let mut reply = response::success(json!({"url":url}))?;
    let cookie = format!(
        "{}={token}; Path=/; Secure; HttpOnly; SameSite=Lax; Max-Age={TTL}",
        flow_cookie(state)
    );
    reply.headers_mut().insert(
        SET_COOKIE,
        HeaderValue::from_str(&cookie).map_err(unavailable)?,
    );
    state.browser_sessions.flows.put(
        token,
        Flow {
            registration: reg.id,
            revision: reg.revision,
            provider,
            origin: reg.origin,
            intent,
            browser: binding(state, input)?,
            deadline: Instant::now() + Duration::from_secs(TTL),
            phase: Phase::Started {
                state: csrf,
                proof,
                signup,
            },
        },
    )?;
    Ok(reply)
}

fn code(input: &Input, provider: Provider, expected: &str) -> Result<String, Error> {
    let (path, issuer) = match provider {
        Provider::Discord => (DISCORD_CALLBACK, "https://discord.com"),
        Provider::Slack => (SLACK_CALLBACK, "https://slack.com"),
    };
    if input.path != path {
        return Err(Error::Forbidden);
    }
    let mut fields = HashMap::new();
    for (key, value) in
        url::form_urlencoded::parse(input.query.as_deref().unwrap_or_default().as_bytes())
    {
        if fields
            .insert(key.into_owned(), value.into_owned())
            .is_some()
        {
            return Err(Error::BadRequest);
        }
    }
    if fields.contains_key("error")
        || fields.get("state").map(String::as_str) != Some(expected)
        || fields.get("iss").is_some_and(|iss| iss != issuer)
    {
        return Err(Error::Forbidden);
    }
    fields
        .remove("code")
        .filter(|s| !s.is_empty() && s.len() <= 4096 && s.bytes().all(|b| b.is_ascii_graphic()))
        .ok_or(Error::Forbidden)
}

// The cross-site GET can only create a short-lived verification result. It
// never sets an admin session, links an identity or weakens SameSite=Strict.
pub(super) fn redirect(
    state: &State,
    store: &AccessStore<'_>,
    input: &Input,
) -> Result<Reply, Error> {
    let destination = match receive(state, store, input) {
        Ok(Intent::Login) => "/admin#oauth-login",
        Ok(Intent::Link | Intent::Test) => "/admin#oauth-account",
        Err(_denied) => "/admin#oauth-denied",
    };
    let mut reply = response::success(())?;
    *reply.status_mut() = StatusCode::SEE_OTHER;
    let headers = reply.headers_mut();
    headers.insert(LOCATION, HeaderValue::from_static(destination));
    headers.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    headers.insert(
        "content-security-policy",
        HeaderValue::from_static("default-src 'none'; frame-ancestors 'none'; base-uri 'none'"),
    );
    Ok(reply)
}

fn receive(state: &State, store: &AccessStore<'_>, input: &Input) -> Result<Intent, Error> {
    let flows = &state.browser_sessions.flows;
    let token = flow_token(state, input)?;
    let mut flow = flows.take(token, &input.target_origin)?;
    let Phase::Started {
        state: csrf,
        proof,
        signup,
    } = &flow.phase
    else {
        return Err(Error::Forbidden);
    };
    let code = code(input, flow.provider, csrf)?;
    let config = current(store, &flow)?;
    let Verified {
        subject,
        roles,
        profile,
    } = providers::verify(state, &config, &code, proof)?;
    if flow.intent != Intent::Test && !config.policy.accepts(&roles, false) {
        return Err(Error::Forbidden);
    }
    let link = if flow.intent == Intent::Login {
        let existing = store
            .oauth_login(config.id, &subject)
            .map_err(unavailable)?;
        if existing.is_none() && (signup.is_none() || profile.is_none()) {
            return Err(Error::Forbidden);
        }
        existing.map(|link| link.id)
    } else {
        None
    };
    flow.phase = Phase::Verified {
        subject,
        link,
        roles,
        profile,
        signup: *signup,
    };
    let intent = flow.intent;
    flows.put(token.into(), flow)?;
    Ok(intent)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

pub(super) fn finish(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    let _: Empty = dispatch::decode(&input.body)?;
    let flows = &state.browser_sessions.flows;
    let token = flow_token(state, input)?;
    let mut flow = flows.take(token, &input.target_origin)?;
    let reg = current(store, &flow)?;
    if binding(state, input)? != flow.browser {
        return Err(Error::Forbidden);
    }
    let Phase::Verified {
        subject,
        link,
        roles,
        signup,
        mut profile,
    } = flow.phase
    else {
        return Err(Error::Forbidden);
    };
    if flow.intent == Intent::Login {
        login_proof(input)?;
        let grant = match link {
            Some(id) => store
                .oauth_login(reg.id, &subject)
                .map_err(unavailable)?
                .filter(|grant| grant.id == id)
                .ok_or(Error::Forbidden)?,
            None => {
                let invitation = signup.ok_or(Error::Forbidden)?;
                let name = &profile.as_ref().ok_or(Error::Forbidden)?.name;
                if reg.provider != Provider::Discord || !reg.policy.accepts(&roles, false) {
                    return Err(Error::Forbidden);
                }
                store
                    .join_discord(&reg, invitation, &subject, name, now)
                    .map_err(|_closed| Error::Forbidden)?
            }
        };
        if let Some(p) = &mut profile {
            p.member = store.discord_member(grant.key).map_err(unavailable)?;
        }
        let identity = handlers::identity(store, grant.key, now)?;
        let instance = identity.scope == AdminKeyScope::Instance;
        if !reg.policy.accepts(&roles, instance) {
            return Err(Error::Forbidden);
        }
        let access = reg.policy.scope(grant.id, reg.revision, &roles, instance);
        return handlers::issue(state, input, identity, Some((access, profile)), now);
    }
    let key = direct(state, store, input, now, flow.intent == Intent::Test)?;
    if flow.intent == Intent::Test {
        if reg.revision.is_some() {
            return response::success(json!({"intent":"test","provider":reg.provider,
                "workspace_access":reg.policy.accepts(&roles,false),
                "instance_access":reg.policy.accepts(&roles,true)}));
        }
        return response::success(json!({"intent":"test","provider":reg.provider}));
    }
    let identity = handlers::identity(store, key, now)?;
    if !reg
        .policy
        .accepts(&roles, identity.scope == AdminKeyScope::Instance)
    {
        return Err(Error::Forbidden);
    }
    let ticket = Uuid::new_v4();
    let reply = response::success(
        json!({"intent":"link","provider":reg.provider,"tenant":reg.tenant,
        "subject":subject,"ticket":ticket.to_string()}),
    )?;
    flow.phase = Phase::Reviewed { subject, ticket };
    flows.put(token.into(), flow)?;
    Ok(reply)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    ticket: String,
}

pub(super) fn link(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    let data: Approval = dispatch::decode(&input.body)?;
    let key = direct(state, store, input, now, false)?;
    let flow = state
        .browser_sessions
        .flows
        .take(flow_token(state, input)?, &input.target_origin)?;
    let reg = current(store, &flow)?;
    let Phase::Reviewed { subject, ticket } = flow.phase else {
        return Err(Error::Forbidden);
    };
    if flow.intent != Intent::Link
        || binding(state, input)? != flow.browser
        || data.ticket != ticket.to_string()
    {
        return Err(Error::Forbidden);
    }
    if !store
        .oauth_link(key, reg.id, &subject, now)
        .map_err(unavailable)?
    {
        return Err(Error::Conflict);
    }
    response::success(json!({"linked":true}))
}
