// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! One offline renderer and one leased writer for the CLI and stdio bridge.
use super::{WorkspaceProfile, output, read};
use crate::workspace::{crypto, network};
use anyhow::{Context, bail, ensure};
use clap::Subcommand;
use manifest::{Manifest, Variables};
use serde::Deserialize;
use serde_json::json;
use std::path::PathBuf;

mod apply;
#[path = "../../../../../templates/manifest.rs"]
mod manifest;
#[cfg(test)]
#[path = "template/manifest/tests.rs"]
mod manifest_tests;

const MAX_INPUT: u64 = 512 * 1024;

#[derive(clap::Args)]
pub(super) struct Args {
    /// Explicit workspace profile directory. Required for writes.
    #[arg(long, global = true)]
    profile: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List built-in templates and their variables offline.
    List,
    /// Print a built-in JSON manifest for inspection or customization.
    Show { name: String },
    /// Create missing items in an explicit workspace. Guidance stays a draft.
    Apply {
        /// Built-in template name. Use --file for a local JSON manifest.
        #[arg(required_unless_present = "file")]
        name: Option<String>,
        #[arg(long, alias = "manifest", conflicts_with = "name")]
        file: Option<PathBuf>,
        #[arg(long, alias = "workspace-id", value_name = "UUID")]
        workspace: String,
        /// Supply a variable, repeat once per key.
        #[arg(long = "var", value_name = "KEY=VALUE")]
        variables: Vec<String>,
        /// Replace the shelf name for a single-shelf template.
        #[arg(long)]
        shelf_name: Option<String>,
        /// Render the full plan offline without opening a profile.
        #[arg(long)]
        dry_run: bool,
    },
    // Only the host supplies paths. MCP callers can pass inline JSON.
    #[command(hide = true)]
    ApplyRequest {
        #[arg(long)]
        request_file: PathBuf,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    workspace_id: String,
    name: Option<String>,
    manifest: Option<Manifest>,
    #[serde(default)]
    variables: Variables,
    shelf_name: Option<String>,
    #[serde(default)]
    dry_run: bool,
}

fn variables(arguments: Vec<String>) -> anyhow::Result<Variables> {
    let mut vars = Variables::new();
    for pair in arguments {
        let (key, value) = pair.split_once('=').context("expected --var KEY=VALUE")?;
        ensure!(
            vars.insert(key.into(), value.into()).is_none(),
            "duplicate template variable"
        );
    }
    Ok(vars)
}

pub(super) async fn run(args: Args) -> anyhow::Result<()> {
    let request: Request = match args.command {
        Command::List => {
            let templates: Vec<_> = manifest::builtins()?.into_iter().map(|m| json!({
                "name":m.name, "version":m.version, "description":m.description, "variables":m.variables
            })).collect();
            return output(&json!({"templates":templates}));
        }
        Command::Show { name } => return output(&manifest::builtin(&name)?),
        Command::Apply {
            name,
            file,
            workspace,
            variables: vars,
            shelf_name,
            dry_run,
        } => Request {
            workspace_id: workspace,
            name,
            manifest: file
                .map(|path| manifest::parse(&read(&path, MAX_INPUT, false)?))
                .transpose()?,
            variables: variables(vars)?,
            shelf_name,
            dry_run,
        },
        Command::ApplyRequest { request_file } => {
            serde_json::from_str(&read(&request_file, MAX_INPUT, true)?)
                .map_err(|_invalid| anyhow::anyhow!("invalid template request JSON"))?
        }
    };
    let workspace = &request.workspace_id;
    ensure!(
        !crypto::canonical_id(workspace)?.is_nil(),
        "expected a non-nil workspace UUID"
    );
    let mut plan = match (request.name, request.manifest) {
        (Some(name), None) => manifest::builtin(&name)?,
        (None, Some(manifest)) => manifest,
        _ => bail!("choose one built-in name or one manifest"),
    };
    let guidance = plan.render(request.variables, request.shelf_name)?;
    if request.dry_run {
        return output(
            &json!({"workspace_id":workspace, "dry_run":true, "plan":plan, "guidance":guidance}),
        );
    }
    let path = args
        .profile
        .context("--profile is required to apply a template")?;
    let mut profile = WorkspaceProfile::open(&path)?;
    let steps = network::with_read_pool(apply::execute(&mut profile, workspace, &plan)).await?;
    output(&json!({
        "workspace_id": workspace, "dry_run":false, "name":plan.name, "version":plan.version,
        "labels":plan.labels, "guidance":guidance, "steps":steps
    }))
}
