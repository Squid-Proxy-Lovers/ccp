// SPDX-License-Identifier: AGPL-3.0-or-later

use clap::{Args, Subcommand, ValueEnum};
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Args)]
#[command(
    version,
    after_help = "Use the instance CA and ID from a trusted operator. JSON receipts go to stdout, errors to stderr. Never pass a key or link as an argument. Verify state before retrying any write."
)]
pub(crate) struct Admin {
    /// Admin HTTPS origin, without a path.
    #[arg(long)]
    pub https_origin: String,
    /// Expected instance UUID, checked before authentication.
    #[arg(long)]
    pub instance_id: Uuid,
    /// Pinned instance CA certificate in PEM format.
    #[arg(long)]
    pub ca_file: PathBuf,
    #[command(flatten)]
    pub(super) key: Key,
    #[command(subcommand)]
    pub(super) command: Command,
}

#[derive(Args)]
#[group(required = true, multiple = false)]
pub(super) struct Key {
    /// Owner-only regular file on Unix. Symlinks are refused.
    #[arg(long)]
    pub key_file: Option<PathBuf>,
    /// Read one key from piped stdin through EOF. Terminals are refused.
    #[arg(long)]
    key_stdin: bool,
}

#[derive(Subcommand)]
pub(super) enum Command {
    /// List visible workspaces. Continue with the returned cursor.
    Workspaces {
        #[arg(long)]
        after: Option<String>,
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=500))]
        limit: Option<u32>,
    },
    /// Inspect a workspace's identity, owner and archive state.
    Inspect(Workspace),
    /// Page through retained client grants, including revoked grants.
    Grants(Page),
    /// Inspect enrollment and manage workspace invitations.
    #[command(subcommand)]
    Invitations(Invitation),
    /// Read both applicable boards or replace exactly one board.
    #[command(subcommand)]
    Guidance(Guidance),
    /// Inspect and change shelf visibility.
    #[command(subcommand)]
    Shelves(Shelves),
}

#[derive(Args)]
pub(super) struct Workspace {
    #[arg(long)]
    pub workspace_id: Uuid,
}

#[derive(Args)]
pub(super) struct Page {
    #[command(flatten)]
    pub workspace: Workspace,
    #[arg(long)]
    pub after: Option<Uuid>,
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..=500))]
    pub limit: Option<u32>,
}

#[derive(Args)]
pub(super) struct Confirm {
    /// Confirm the reviewed target and effect.
    #[arg(long, required = true)]
    confirm: bool,
}

#[derive(ValueEnum, Clone, Copy)]
pub(super) enum Role {
    Read,
    ReadWrite,
}

#[derive(Subcommand)]
pub(super) enum Invitation {
    /// Check the initial group window before issuing an individual link.
    Enrollment(Workspace),
    /// Issue a single-use, 30-minute invitation. Seals an unused group window.
    Link {
        #[command(flatten)]
        workspace: Workspace,
        #[arg(long)]
        role: Role,
        /// Export the private link once to a NEW 0600 file on Unix. Otherwise discard it.
        #[arg(long)]
        link_out: Option<PathBuf>,
        /// Advertised client mTLS HTTPS origin if the server's default differs.
        #[arg(long)]
        mtls_origin: Option<String>,
        #[command(flatten)]
        confirm: Confirm,
    },
    /// Page through invitations without bearer secrets.
    List(Page),
    /// Revoke remaining uses. Does not remove existing grants.
    Revoke {
        #[command(flatten)]
        workspace: Workspace,
        #[arg(long)]
        invitation_id: Uuid,
        #[command(flatten)]
        confirm: Confirm,
    },
}

#[derive(Args)]
#[group(required = true, multiple = false)]
pub(super) struct Scope {
    /// Target the instance-wide board.
    #[arg(long)]
    global: bool,
    #[arg(long)]
    pub workspace_id: Option<Uuid>,
}

#[derive(Args)]
pub(super) struct Change {
    /// Revision returned by the most recent read of this target.
    #[arg(long, value_parser = clap::value_parser!(u64).range(0..i64::MAX as u64))]
    pub expected_revision: u64,
    /// Fresh UUID. Preserve it with the exact request for reconciliation.
    #[arg(long)]
    pub operation_id: Uuid,
    #[command(flatten)]
    confirm: Confirm,
}

#[derive(Subcommand)]
pub(super) enum Guidance {
    /// Return guidance including board text. Keep output private.
    Get(Scope),
    /// Replace one board, including whitespace. An empty file clears the board.
    Save {
        #[command(flatten)]
        scope: Scope,
        /// UTF-8 text, at most 8192 bytes.
        #[arg(long)]
        text_file: PathBuf,
        #[command(flatten)]
        change: Change,
    },
}

#[derive(Args)]
pub(super) struct Shelf {
    #[command(flatten)]
    pub workspace: Workspace,
    #[arg(long)]
    pub shelf_id: Uuid,
}

#[derive(Args)]
pub(super) struct Transition {
    #[command(flatten)]
    pub shelf: Shelf,
    #[command(flatten)]
    pub change: Change,
}

#[derive(Subcommand)]
pub(super) enum Shelves {
    /// Read the current revision and archive state.
    State(Shelf),
    /// Hide a shelf and its contents from active views.
    Archive(Transition),
    /// Make the shelf visible again without changing archived entry flags.
    Restore(Transition),
}
