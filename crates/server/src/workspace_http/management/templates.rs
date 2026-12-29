// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::super::{
    content,
    dispatch::id,
    request::Input,
    response::{self, Error, Reply},
    setup,
};
use crate::foundation::{AccessStore, Actor};
use crate::setup_templates::{Manifest, Variables};
use serde::{Deserialize, Serialize};

pub(super) const PREVIEW: &str = "/api/v1/admin/workspaces/template-preview";
pub(super) const APPLY: &str = "/api/v1/admin/workspaces/template-apply";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    workspace_id: String,
    name: String,
    #[serde(default, deserialize_with = "setup::variables")]
    variables: Variables,
    expected_preview: Option<String>,
}

#[derive(Serialize)]
struct Preview {
    workspace_id: String,
    expected_preview: String,
    #[serde(flatten)]
    plan: Manifest,
}

pub(super) fn dispatch(
    store: &mut AccessStore<'_>,
    actor: Actor,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    let body: Request = setup::object(&input.body)?;
    let workspace = id(&body.workspace_id)?;
    let plan = setup::render(&body.name, body.variables)?;
    match (input.path.as_str(), body.expected_preview) {
        (PREVIEW, None) => {
            let expected_preview = store
                .preview_template(actor, workspace, &plan, now)
                .map_err(content::operation)?;
            response::success(Preview {
                workspace_id: workspace.to_string(),
                expected_preview,
                plan,
            })
        }
        (APPLY, Some(expected)) => {
            let shelf = store
                .apply_template(actor, workspace, plan, &expected, now)
                .map_err(content::operation)?;
            response::success(serde_json::json!({
                "workspace_id": workspace.to_string(),
                "shelf_id": shelf.to_string(),
            }))
        }
        _ => Err(Error::BadRequest),
    }
}
