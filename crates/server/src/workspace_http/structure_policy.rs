// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{
    content::operation,
    dispatch::{decode, id},
    request::Input,
    response::{self, Error, Reply},
};
use crate::foundation::{
    AccessStore, Actor,
    structure_policy::{Change, Policy},
};
use hyper::Method;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

const GET: &str = "/api/v1/admin/content/structure-policy/get";
const CHANGE: &str = "/api/v1/admin/content/structure-policy/change";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Get {
    workspace_id: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Update {
    workspace_id: String,
    operation_id: String,
    expected_revision: u64,
    clients_create_shelves: bool,
    clients_create_books: bool,
}

pub(super) fn handles(path: &str) -> bool {
    matches!(path, GET | CHANGE)
}

pub(super) fn dispatch(
    store: &mut AccessStore<'_>,
    actor: Actor,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    if input.method != Method::POST {
        return Err(Error::Method);
    }
    match input.path.as_str() {
        GET => {
            let body: Get = decode(&input.body)?;
            let workspace = id(&body.workspace_id)?;
            let result = store
                .structure_policy(actor, workspace, now)
                .map_err(operation)?;
            response::success(policy(workspace, result))
        }
        CHANGE => {
            let body: Update = decode(&input.body)?;
            let workspace = id(&body.workspace_id)?;
            let change = Change {
                operation_id: id(&body.operation_id)?,
                expected_revision: body.expected_revision,
                clients_create_shelves: body.clients_create_shelves,
                clients_create_books: body.clients_create_books,
            };
            let saved = store
                .change_structure_policy(actor, workspace, &change, now)
                .map_err(operation)?;
            response::success(json!({
                "operation_id": change.operation_id.to_string(),
                "policy": policy(workspace, saved)
            }))
        }
        _ => Err(Error::NotFound),
    }
}

fn policy(workspace: Uuid, value: Policy) -> Value {
    json!({
        "workspace_id": workspace.to_string(),
        "revision": value.revision,
        "clients_create_shelves": value.clients_create_shelves,
        "clients_create_books": value.clients_create_books
    })
}
