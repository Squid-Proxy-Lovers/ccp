// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{ReadOnlyProfile, WorkspaceProfile, WorkspaceTrust, selection, store};
use anyhow::bail;
use clap::{Parser, Subcommand};
use std::{
    io::Read,
    path::{Path, PathBuf},
};

mod reader;

#[derive(Parser)]
pub(crate) struct WorkspaceArgs {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    /// Internal, profile-bound reader for the workspace bridge.
    #[command(hide = true)]
    McpRead {
        #[arg(long)]
        profile: PathBuf,
    },
    /// Read software compatibility metadata without opening any profile.
    SoftwareInfo,
    /// Inspect profile/server compatibility without migration, renewal or writes.
    UpdatePreflight {
        #[arg(long)]
        profile: PathBuf,
    },
    /// Read current global guidance and an optional explicit workspace board.
    Guidance {
        #[arg(long)]
        profile: PathBuf,
        #[arg(long)]
        workspace_id: Option<String>,
        /// Include authenticated context for guidance delivery bookkeeping.
        #[arg(long)]
        delivery_context: bool,
    },
    /// Stream JSON notices over mTLS. Refresh on sync and reconnect after EOF.
    Events {
        #[arg(long)]
        profile: PathBuf,
        #[arg(long)]
        workspace_id: String,
        #[arg(long)]
        agent: String,
        #[arg(long)]
        topic: Option<super::events::Topic>,
    },
    /// Send, list, acknowledge or poll agent mail using a private JSON file.
    Mail {
        #[arg(long)]
        profile: PathBuf,
        #[arg(long)]
        request_file: PathBuf,
    },
    Status {
        #[command(flatten)]
        args: super::work_status::cli::StatusArgs,
    },
    Content {
        #[command(flatten)]
        args: super::content::cli::ContentArgs,
    },
    Selection {
        #[command(flatten)]
        args: selection::cli::SelectionArgs,
    },
    Trust {
        #[arg(long)]
        profile: PathBuf,
        #[arg(long)]
        instance_id: String,
        #[arg(long)]
        https_origin: String,
        #[arg(long)]
        mtls_origin: String,
        #[arg(long)]
        ca_file: PathBuf,
    },
    Info {
        #[arg(long)]
        profile: PathBuf,
    },
    Enroll {
        #[arg(long)]
        profile: PathBuf,
        #[arg(long)]
        invitation_file: PathBuf,
    },
    Join {
        #[arg(long)]
        profile: PathBuf,
        #[arg(long)]
        invitation_file: PathBuf,
    },
    Renew {
        #[arg(long)]
        profile: PathBuf,
    },
    Recover {
        #[arg(long)]
        profile: PathBuf,
        #[arg(long)]
        expected_client_id: String,
        #[arg(long)]
        invitation_file: PathBuf,
    },
    Workspaces {
        #[arg(long)]
        profile: PathBuf,
        #[arg(long, value_parser = workspace_cursor)]
        after: Option<String>,
        #[arg(long, default_value_t = 100, value_parser = workspace_page_limit)]
        limit: u32,
    },
}
#[derive(clap::Args)]
pub(crate) struct RemoteSessions {
    #[arg(long)]
    profile: Option<PathBuf>,
    #[arg(long, value_parser = workspace_cursor)]
    after: Option<String>,
    #[arg(long, default_value_t = 100, value_parser = workspace_page_limit)]
    limit: u32,
}

impl RemoteSessions {
    pub(crate) async fn run(self) -> anyhow::Result<()> {
        let profile = match self.profile {
            Some(path) => path,
            None => super::links::single_managed()?,
        };
        dispatch(Command::Workspaces {
            profile,
            after: self.after,
            limit: self.limit,
        })
        .await
    }
}

pub(crate) async fn run(args: WorkspaceArgs) -> anyhow::Result<()> {
    match args.command {
        Command::McpRead { profile } => reader::serve(&profile).await,
        command => dispatch(command).await,
    }
}

async fn dispatch(command: Command) -> anyhow::Result<()> {
    match command {
        Command::McpRead { .. } => bail!("nested workspace reader"),
        Command::SoftwareInfo => output(&serde_json::json!({
            "format":1,"package_version":env!("CARGO_PKG_VERSION"),
            "native_wire":protocol::PROTOCOL_VERSION,
            "workspace_api":protocol::workspace::API_VERSION,
            "client_profile_read_min":store::PROFILE_MIN_FORMAT,
            "client_profile_write":store::PROFILE_FORMAT,
        })),
        Command::UpdatePreflight { profile } => output(&super::update_preflight(&profile).await?),
        Command::Guidance {
            profile,
            workspace_id,
            delivery_context,
        } => {
            let mut profile = ReadOnlyProfile::open(&profile)?;
            if delivery_context {
                output(&profile.guidance_delivery(workspace_id.as_deref()).await?)
            } else {
                output(&profile.guidance(workspace_id.as_deref()).await?)
            }
        }
        Command::Events {
            profile,
            workspace_id,
            agent,
            topic,
        } => super::events::listen(&profile, &workspace_id, &agent, topic).await,
        Command::Mail {
            profile,
            request_file,
        } => mail(&profile, &request_file, false).await,
        Command::Status { args } => super::work_status::cli::run(args).await,
        Command::Content { args } => super::content::cli::run(args).await,
        Command::Selection { args } => selection::cli::run(args).await,
        Command::Trust {
            profile,
            instance_id,
            https_origin,
            mtls_origin,
            ca_file,
        } => {
            let ca = read(&ca_file, 16 * 1024, false)?;
            let trust = WorkspaceTrust::new(&instance_id, &https_origin, &mtls_origin, &ca)?;
            output(&WorkspaceProfile::trust(&profile, trust).await?)
        }
        Command::Info { profile } => output(&WorkspaceProfile::open(&profile)?.info()?),
        Command::Enroll {
            profile,
            invitation_file,
        } => {
            let invitation = read(&invitation_file, 256, true)?;
            output(
                &WorkspaceProfile::open(&profile)?
                    .enroll(&invitation)
                    .await?,
            )
        }
        Command::Join {
            profile,
            invitation_file,
        } => {
            let invitation = read(&invitation_file, 256, true)?;
            output(&WorkspaceProfile::open(&profile)?.join(&invitation).await?)
        }
        Command::Renew { profile } => output(&WorkspaceProfile::open(&profile)?.renew().await?),
        Command::Recover {
            profile,
            expected_client_id,
            invitation_file,
        } => {
            let invitation = read(&invitation_file, 256, true)?;
            output(
                &WorkspaceProfile::open(&profile)?
                    .recover(&expected_client_id, &invitation)
                    .await?,
            )
        }
        Command::Workspaces {
            profile,
            after,
            limit,
        } => output(
            &ReadOnlyProfile::open(&profile)?
                .workspaces(after.as_deref(), limit)
                .await?,
        ),
    }
}
/// Largest page the server accepts for content and status lists.
///
/// Mirrors the server's content and status page bounds (1..=32), which keep
/// worst-case list responses inside their response budget.
pub(crate) const PAGE_LIMIT_MAX: u16 = 32;
/// Largest page the server accepts for workspace discovery (1..=500).
pub(crate) const WORKSPACE_PAGE_LIMIT_MAX: u32 = 500;

/// Parse a content or status `--limit` before any profile or network access.
pub(crate) fn page_limit(value: &str) -> Result<u16, String> {
    let limit = bounded_limit(value, u32::from(PAGE_LIMIT_MAX))?;
    u16::try_from(limit).map_err(|_out_of_range| limit_error(u32::from(PAGE_LIMIT_MAX)))
}

fn workspace_cursor(value: &str) -> Result<String, String> {
    if value.len() > super::WORKSPACE_CURSOR_BYTES {
        return Err(format!(
            "--after must be at most {} bytes",
            super::WORKSPACE_CURSOR_BYTES
        ));
    }
    Ok(value.to_owned())
}

/// Parse a workspace discovery `--limit` before any profile or network access.
pub(crate) fn workspace_page_limit(value: &str) -> Result<u32, String> {
    bounded_limit(value, WORKSPACE_PAGE_LIMIT_MAX)
}

async fn mail(profile: &Path, file: &Path, reader: bool) -> anyhow::Result<()> {
    use protocol::workspace::mail;
    let request: mail::Request = serde_json::from_str(&read(file, 65536, true)?)?;
    // Validate the same parsed object that goes over the wire. Never reopen
    // the request file after checking the action.
    if ReadOnlyProfile::supports_mail(&request.command) {
        return output(&ReadOnlyProfile::open(profile)?.mail(&request).await?);
    }
    if reader {
        bail!("expected a read-only mail command");
    }
    let mut profile = WorkspaceProfile::open(profile)?;
    let result: mail::Result = profile
        .authenticated_read(mail::PATH, &request, true, |_, _| Ok(()))
        .await?;
    output(&result)
}

fn bounded_limit(value: &str, max: u32) -> Result<u32, String> {
    value
        .parse::<u32>()
        .ok()
        .filter(|limit| (1..=max).contains(limit))
        .ok_or_else(|| limit_error(max))
}

fn limit_error(max: u32) -> String {
    format!("--limit must be between 1 and {max}")
}

fn output(value: &impl serde::Serialize) -> anyhow::Result<()> {
    println!("{}", serde_json::to_string(value)?);
    Ok(())
}
pub(super) fn read(path: &Path, limit: u64, private: bool) -> anyhow::Result<String> {
    if private {
        store::private_file(path)?;
    }
    if !std::fs::metadata(path)?.is_file() {
        bail!("input must be a regular file");
    }
    let file = std::fs::File::open(path)?;
    if !file.metadata()?.is_file() {
        bail!("input must be a regular file");
    }
    let mut value = String::new();
    file.take(limit + 1).read_to_string(&mut value)?;
    if u64::try_from(value.len())? > limit {
        bail!("input exceeds size limit");
    }
    Ok(value)
}
