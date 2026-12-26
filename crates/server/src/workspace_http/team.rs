// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{
    dispatch::{decode, id},
    management::principal,
    request::Input,
    response::{self, Error, Reply},
};
use crate::foundation::{
    AccessStore, Actor, AdminAppointment, AdminKeyRequest, AdminKeyScope, IssuedAdminKey,
    PermissionTarget, Permissions,
};
use hyper::Method;
use protocol::workspace as api;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Appointment {
    workspace_id: String,
    principal: api::InitialOwner,
    key_expires_at: Option<i64>,
    permissions: Option<Permissions>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Issue {
    workspace_id: String,
    principal_id: String,
    name: String,
    expires_at: Option<i64>,
    permissions: Option<Permissions>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PermissionChange {
    workspace_id: String,
    principal_id: Option<String>,
    key_id: Option<String>,
    // A missing field must never lift a restriction. Only explicit null can.
    #[serde(deserialize_with = "Option::deserialize")]
    permissions: Option<Permissions>,
    #[serde(deserialize_with = "Option::deserialize")]
    expected_permissions: Option<Permissions>,
}

#[derive(Serialize)]
struct WithPermissions<T> {
    #[serde(flatten)]
    record: T,
    permissions: Option<Permissions>,
}

#[derive(Serialize)]
struct Admins {
    admins: Vec<WithPermissions<api::WorkspaceAdmin>>,
    next_cursor: Option<String>,
}

#[derive(Serialize)]
struct Keys {
    keys: Vec<WithPermissions<api::WorkspaceAdminKey>>,
    next_cursor: Option<String>,
}

pub(super) fn handles(path: &str) -> bool {
    matches!(
        path,
        "/api/v1/admin/team/appoint"
            | "/api/v1/admin/team/permissions"
            | "/api/v1/admin/keys/permissions"
            | "/api/v1/admin/team/revoke"
            | "/api/v1/admin/team/list"
            | "/api/v1/admin/keys/issue"
            | "/api/v1/admin/keys/revoke"
            | "/api/v1/admin/keys/list"
            | "/api/v1/admin/workspaces/transfer-owner"
    )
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
        "/api/v1/admin/team/appoint" => {
            let body: Appointment = decode(&input.body)?;
            let request = AdminAppointment {
                principal: principal(body.principal)?,
                key_expires_at: body.key_expires_at,
            };
            issued(
                store
                    .appoint_with_permissions(
                        actor,
                        id(&body.workspace_id)?,
                        &request,
                        body.permissions,
                        now,
                    )
                    .map_err(operation)?,
            )
        }
        "/api/v1/admin/team/permissions" | "/api/v1/admin/keys/permissions" => {
            change_permissions(store, actor, input, now)
        }
        "/api/v1/admin/team/revoke" => {
            let body: api::AdminTarget = decode(&input.body)?;
            store
                .revoke_workspace_admin(
                    actor,
                    id(&body.workspace_id)?,
                    id(&body.principal_id)?,
                    now,
                )
                .map_err(operation)?;
            complete()
        }
        "/api/v1/admin/workspaces/transfer-owner" => {
            let body: api::OwnerTransfer = decode(&input.body)?;
            store
                .transfer_workspace_owner(
                    actor,
                    id(&body.workspace_id)?,
                    id(&body.new_owner_id)?,
                    now,
                )
                .map_err(operation)?;
            complete()
        }
        "/api/v1/admin/keys/issue" => {
            let body: Issue = decode(&input.body)?;
            let request = AdminKeyRequest {
                principal_id: id(&body.principal_id)?,
                scope: AdminKeyScope::Workspace(id(&body.workspace_id)?),
                name: body.name,
                expires_at: body.expires_at,
            };
            issued(
                store
                    .issue_with_permissions(actor, &request, body.permissions, now)
                    .map_err(operation)?,
            )
        }
        "/api/v1/admin/keys/revoke" => {
            let body: api::WorkspaceKeyTarget = decode(&input.body)?;
            store
                .revoke_admin_key(
                    actor,
                    AdminKeyScope::Workspace(id(&body.workspace_id)?),
                    id(&body.key_id)?,
                    now,
                )
                .map_err(operation)?;
            complete()
        }
        "/api/v1/admin/team/list" | "/api/v1/admin/keys/list" => page(store, actor, input, now),
        _ => Err(Error::NotFound),
    }
}

fn change_permissions(
    store: &mut AccessStore<'_>,
    actor: Actor,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    let body: PermissionChange = decode(&input.body)?;
    let target = match (input.path.as_str(), body.principal_id, body.key_id) {
        ("/api/v1/admin/team/permissions", Some(admin), None) => {
            PermissionTarget::Admin(id(&admin)?)
        }
        ("/api/v1/admin/keys/permissions", None, Some(key)) => PermissionTarget::Key(id(&key)?),
        _ => return Err(Error::BadRequest),
    };
    if !store
        .change_permissions(
            actor,
            id(&body.workspace_id)?,
            target,
            body.expected_permissions,
            body.permissions,
            now,
        )
        .map_err(operation)?
    {
        return Err(Error::Conflict);
    }
    complete()
}

fn page(
    store: &mut AccessStore<'_>,
    actor: Actor,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    let body: api::GrantPage = decode(&input.body)?;
    let limit = body.limit.unwrap_or(100);
    if limit == 0 || limit > 500 {
        return Err(Error::BadRequest);
    }
    let limit = usize::try_from(limit).map_err(|_limit| Error::BadRequest)?;
    let workspace = id(&body.workspace_id)?;
    let after = body.after.as_deref().map(id).transpose()?;
    if input.path == "/api/v1/admin/team/list" {
        let page = store
            .workspace_admins_page(actor, workspace, after, limit, now)
            .map_err(operation)?;
        return response::success(Admins {
            admins: page
                .admins
                .into_iter()
                .map(|a| WithPermissions {
                    permissions: a.permissions,
                    record: api::WorkspaceAdmin {
                        id: a.id.to_string(),
                        name: a.name,
                        enabled: a.enabled,
                        is_owner: a.is_owner,
                    },
                })
                .collect(),
            next_cursor: page.next_cursor.map(|id| id.to_string()),
        });
    }
    let page = store
        .workspace_admin_keys_page(actor, workspace, after, limit, now)
        .map_err(operation)?;
    response::success(Keys {
        keys: page
            .keys
            .into_iter()
            .map(|k| WithPermissions {
                permissions: k.permissions,
                record: api::WorkspaceAdminKey {
                    id: k.id.to_string(),
                    principal_id: k.principal_id.to_string(),
                    name: k.name,
                    expires_at: k.expires_at,
                    revoked_at: k.revoked_at,
                    role_active: k.role_active,
                },
            })
            .collect(),
        next_cursor: page.next_cursor.map(|id| id.to_string()),
    })
}

fn issued(key: IssuedAdminKey) -> Result<Reply, Error> {
    response::success(api::AdminKeySecret {
        key_id: key.id.to_string(),
        principal_id: key.principal_id.to_string(),
        secret: key.secret().to_string(),
    })
}
fn complete() -> Result<Reply, Error> {
    response::success(api::OperationComplete { completed: true })
}
fn operation(error: anyhow::Error) -> Error {
    response::operation(error, Error::Forbidden)
}
