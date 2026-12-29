// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{
    Surface,
    dispatch::decode,
    request::Input,
    response::{self, Error, Reply},
    session::Context,
};
use crate::foundation::{AccessStore, BootstrappedInstance, validate_name};
use crate::setup_templates::Manifest;
use hyper::Method;
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use std::{path::Path, sync::Mutex, time::Duration};

mod template;
use template::Template;
pub(super) use template::{render, variables};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Status {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Claim {
    operator: String,
    workspace: String,
    #[serde(default, deserialize_with = "template::present")]
    template: Option<Template>,
}

/// Serialize first-owner creation. SQLite records the durable result, including
/// a successful commit whose response never reached the browser.
#[derive(Default)]
pub(super) struct FirstBoot {
    complete: Mutex<bool>,
}

impl FirstBoot {
    // A status read during a write must not tell the caller to try again yet.
    fn status(&self, db: &Connection) -> Result<(), Error> {
        let mut complete = self
            .complete
            .try_lock()
            .map_err(|_busy_or_poisoned| Error::Unavailable)?;
        if *complete || owned(db)? {
            *complete = true;
            return Err(Error::SetupComplete);
        }
        Ok(())
    }

    fn claim<T>(&self, create: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
        let mut complete = self
            .complete
            .lock()
            .map_err(|_poisoned| Error::Unavailable)?;
        if *complete {
            return Err(Error::SetupComplete);
        }
        let result = create();
        *complete = matches!(result, Ok(_) | Err(Error::SetupComplete));
        result
    }
}

pub(super) fn handles(path: &str) -> bool {
    path.starts_with("/api/v1/setup/")
}

/// Only a matching pending reservation may start browser setup. An instance
/// initialized by the local CLI can have administrators without a reservation.
pub(super) fn owned(connection: &Connection) -> Result<bool, Error> {
    let admins: bool = connection
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM ccp_server_admins)",
            [],
            |row| row.get(0),
        )
        .map_err(|_database| Error::Unavailable)?;
    if admins {
        return Ok(true);
    }
    connection
        .query_row(
            "SELECT r.claimed_at IS NOT NULL FROM ccp_setup_reservation r
             JOIN ccp_instance i ON i.instance_id = r.instance_id
             WHERE r.singleton = 1 AND i.singleton = 1",
            [],
            |row| row.get(0),
        )
        .map_err(|_database| Error::Unavailable)
}

fn create_owner(
    database: &Path,
    operator: &str,
    workspace: &str,
    plan: Option<Manifest>,
) -> Result<BootstrappedInstance, Error> {
    let mut db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(|_db| Error::Unavailable)?;
    db.busy_timeout(Duration::from_secs(2))
        .map_err(|_db| Error::Unavailable)?;
    db.pragma_update(None, "synchronous", "FULL")
        .map_err(|_db| Error::Unavailable)?;
    if owned(&db)? {
        return Err(Error::SetupComplete);
    }
    let now = crate::instance_tls::now().map_err(|_clock| Error::Unavailable)?;
    let result = AccessStore::new(&mut db)
        .map_err(|_db| Error::Unavailable)?
        .bootstrap_with_template(operator, workspace, plan, now);
    match result {
        Ok(value) => Ok(value),
        Err(_) if owned(&db)? => Err(Error::SetupComplete),
        Err(_) => Err(Error::Unavailable),
    }
}

// Serde also accepts positional arrays for a struct. Setup requires named
// fields, including an empty JSON object for a status check.
pub(super) fn object<T: serde::de::DeserializeOwned>(body: &[u8]) -> Result<T, Error> {
    if !body.trim_ascii_start().starts_with(b"{") {
        return Err(Error::BadRequest);
    }
    decode(body)
}

/// Called only by the blocking dispatcher.
pub(super) fn dispatch(context: &Context, input: Input) -> Result<Reply, Error> {
    if !matches!(context.surface, Surface::Https)
        || !matches!(
            input.path.as_str(),
            "/api/v1/setup/status" | "/api/v1/setup/preview" | "/api/v1/setup/claim"
        )
    {
        return Err(Error::NotFound);
    }
    if input.method != Method::POST || input.query.is_some() {
        return Err(Error::BadRequest);
    }
    if !input.origin_present
        || input.csrf.as_deref() != Some("setup")
        || input.authorization.is_some()
    {
        return Err(Error::Forbidden);
    }
    let setup = context.state.setup.as_ref().ok_or(Error::SetupComplete)?;
    let database = &context.state.database;
    if input.path != "/api/v1/setup/claim" {
        let preview = if input.path == "/api/v1/setup/preview" {
            Some(object::<Template>(&input.body)?)
        } else {
            object::<Status>(&input.body)?;
            None
        };
        let db = Connection::open_with_flags(database, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|_db| Error::Unavailable)?;
        setup.status(&db)?;
        if let Some(selection) = preview {
            return response::success(selection.render()?);
        }
        return response::success(serde_json::json!({
            "pending": true,
            "instance_id": context.state.identity.trust().instance_id,
        }));
    }
    let request: Claim = object(&input.body)?;
    validate_name(&request.operator).map_err(|_name| Error::BadRequest)?;
    validate_name(&request.workspace).map_err(|_name| Error::BadRequest)?;
    let plan = request.template.map(Template::render).transpose()?;
    let value =
        setup.claim(|| create_owner(database, &request.operator, &request.workspace, plan))?;
    response::success(serde_json::json!({
        "instance_id": value.instance_id.to_string(),
        "workspace_id": value.workspace_id.to_string(),
        "principal_id": value.instance_key.principal_id.to_string(),
        "instance_admin_key": {"id":value.instance_key.id.to_string(),"secret":value.instance_key.secret()},
        "workspace_owner_key": {"id":value.owner_key.id.to_string(),"secret":value.owner_key.secret()},
    }))
}

#[cfg(test)]
#[path = "../setup_code/tests.rs"]
mod tests;
