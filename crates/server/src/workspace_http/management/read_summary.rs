// SPDX-License-Identifier: AGPL-3.0-or-later

//! Bearer-only projection. No names, individual activity or content.
use super::{AccessStore, Actor, Error, Input, Reply, decode, id, operation, response};
use serde::{Deserialize, Serialize};

pub(super) const PATH: &str = "/api/v1/admin/workspaces/read-summary";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    instance_id: String,
    workspace_id: String,
    owner_id: String,
    principal_id: String,
    key_id: String,
}

#[derive(Serialize)]
struct Summary {
    instance_id: String,
    workspace_id: String,
    expires_at: i64,
    shelves: u64,
    books: u64,
    entries: u64,
    archived_entries: u64,
}

pub(super) fn read(
    store: &mut AccessStore<'_>,
    actor: Actor,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    let body: Request = decode(&input.body)?;
    // IDs constrain an already authenticated actor. They never select one.
    if input.authorization.is_none()
        || input.cookie.is_some()
        || actor != Actor::AdminKey(id(&body.key_id)?)
        || store.instance_id().map_err(operation)? != id(&body.instance_id)?
    {
        return Err(Error::Forbidden);
    }
    let (counts, expires_at) = store
        .workspace_read_summary(
            actor,
            id(&body.workspace_id)?,
            id(&body.principal_id)?,
            id(&body.owner_id)?,
            now,
        )
        .map_err(operation)?;
    response::success(Summary {
        instance_id: body.instance_id,
        workspace_id: body.workspace_id,
        expires_at,
        shelves: counts.shelves,
        books: counts.books,
        entries: counts.entries,
        archived_entries: counts.archived_entries,
    })
}
