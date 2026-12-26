// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! HTTPS settings and a single isolated background consumer. No browser,
//! admin or client request waits for a webhook, even for the test action.
use super::{
    State,
    dispatch::{decode, id},
    request::Input,
    response::{self, Error, Reply},
};
use crate::foundation::{
    AccessStore, Actor, ContentError,
    discord::{self, Command, Context, Job, Outcome},
};
use anyhow::Context as _;
use hyper::Method;
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use std::{path::Path, sync::Arc, time::Duration};
use tokio::sync::watch;

mod transport;
use transport::{Discord, Transport};

pub(super) const PATH: &str = "/api/v1/admin/discord";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    workspace_id: String,
    command: Command,
}

pub(super) fn dispatch(
    state: &State,
    store: &mut AccessStore<'_>,
    actor: Actor,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    if input.method != Method::POST {
        return Err(Error::Method);
    }
    let body: Request = decode(&input.body)?;
    let context = Context {
        directory: state.database.parent().ok_or(Error::Unavailable)?,
        panel: panel_link(&input.target_origin, &state.identity.trust().names),
        now,
    };
    let settings = store
        .discord(actor, id(&body.workspace_id)?, body.command, context)
        .map_err(|error| match error.downcast_ref::<ContentError>() {
            Some(ContentError::Forbidden) => Error::Forbidden,
            Some(ContentError::InvalidInput) => Error::BadRequest,
            Some(ContentError::Conflict) => Error::Conflict,
            _ => Error::Unavailable,
        })?;
    response::success(settings)
}

// Only the canonical, credential-free origin of a configured TLS name. Never
// propagate a request path, invitation fragment, query, workspace ID or key.
fn panel_link(origin: &str, names: &[String]) -> Option<String> {
    let url = url::Url::parse(origin).ok()?;
    let host = url.host_str()?.trim_matches(['[', ']']);
    (url.scheme() == "https"
        && url.origin().ascii_serialization() == origin
        && names.iter().any(|name| name == host))
    .then(|| format!("{origin}/admin/"))
}

pub(super) async fn run(state: Arc<State>, mut stop: watch::Receiver<bool>) {
    let mut client = Discord::default();
    let mut failed = false;
    loop {
        tokio::select! {
            biased;
            _ = stop.changed() => return,
            _ = tokio::time::sleep(Duration::from_secs(1)) => {}
        }
        // Finish any current bounded operation before releasing the directory lease.
        let result = step(&state, &mut client).await;
        if result.is_err() && !failed {
            eprintln!("Discord queue unavailable. Will retry.");
        }
        failed = result.is_err();
    }
}

async fn database<T: Send + 'static>(
    state: &Arc<State>,
    operation: impl FnOnce(&mut Connection, &Path, i64) -> anyhow::Result<T> + Send + 'static,
) -> anyhow::Result<T> {
    let state = state.clone();
    tokio::task::spawn_blocking(move || {
        let mut db =
            Connection::open_with_flags(&state.database, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        db.busy_timeout(Duration::from_millis(500))?;
        db.pragma_update(None, "foreign_keys", true)?;
        db.pragma_update(None, "synchronous", "FULL")?;
        let directory = state.database.parent().context("missing data directory")?;
        operation(&mut db, directory, crate::instance_tls::now()?)
    })
    .await?
}

async fn step(state: &Arc<State>, transport: &mut impl Transport) -> anyhow::Result<()> {
    let update = state.updates.available_version();
    let job = database(state, move |db, dir, now| {
        discord::claim(db, dir, now, update.as_deref())
    })
    .await?;
    let Some(job) = job else { return Ok(()) };
    let job = Arc::new(job);
    let result = match transport::verify(transport, &job).await {
        Ok(lookup_reset) => {
            let check = job.clone();
            if !database(state, move |db, _, now| {
                discord::start_send(db, &check, now)
            })
            .await?
            {
                return Ok(());
            }
            let panel = job.panel.as_ref().and_then(|link| {
                panel_link(link.strip_suffix("/admin/")?, &state.identity.trust().names)
            });
            transport::post(transport, &job, panel.as_deref(), lookup_reset).await
        }
        Err(outcome) => outcome,
    };
    database(state, move |db, _, now| {
        discord::finish(db, &job, result, now)
    })
    .await
}

#[cfg(test)]
mod tests;
