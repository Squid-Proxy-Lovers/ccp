// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use clap::{Args, Subcommand};
use std::path::PathBuf;

#[derive(Args)]
pub(crate) struct ContentArgs {
    #[arg(long)]
    profile: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct Scope {
    #[arg(long)]
    workspace_id: String,
}

#[derive(Args)]
struct Paging {
    #[arg(long)]
    after: Option<String>,
    #[arg(long, default_value_t = 32, value_parser = crate::workspace::cli::page_limit)]
    limit: u16,
}

#[derive(Subcommand)]
enum Command {
    NativeHistory(super::native::Args),
    #[command(flatten)]
    ShelfLifecycle(super::shelves::cli::Command),
    #[command(flatten)]
    Creation(super::create::cli::Command),
    #[command(flatten)]
    Mutation(super::mutation::cli::Command),
    Shelves {
        #[command(flatten)]
        scope: Scope,
        #[command(flatten)]
        page: Paging,
    },
    Books {
        #[command(flatten)]
        scope: Scope,
        #[arg(long)]
        shelf_id: String,
        #[command(flatten)]
        page: Paging,
    },
    Shelf {
        #[command(flatten)]
        scope: Scope,
        #[arg(long)]
        node_id: String,
    },
    Book {
        #[command(flatten)]
        scope: Scope,
        #[arg(long)]
        node_id: String,
    },
    Entry {
        #[command(flatten)]
        scope: Scope,
        #[arg(long)]
        entry_id: String,
        #[arg(long)]
        revision: Option<u64>,
    },
    Entries {
        #[command(flatten)]
        scope: Scope,
        #[arg(long)]
        book_id: String,
        #[arg(long)]
        archived: bool,
        #[command(flatten)]
        page: Paging,
    },
    History {
        #[command(flatten)]
        scope: Scope,
        #[arg(long)]
        entry_id: String,
        #[arg(long)]
        after: Option<u64>,
        #[arg(long, default_value_t = 32, value_parser = crate::workspace::cli::page_limit)]
        limit: u16,
    },
    /// List committed revisions in order, or wait for the next one.
    Changes(ChangesArgs),
}

#[derive(clap::Args)]
struct ChangesArgs {
    #[command(flatten)]
    scope: Scope,
    /// `next` of the last answer, or 0 for the start of the list. Without it,
    /// only `next` is returned.
    #[arg(long)]
    after: Option<String>,
    #[arg(long, default_value_t = 32, value_parser = crate::workspace::cli::page_limit)]
    limit: u16,
    /// Let the server hold the request this long while nothing is new.
    #[arg(long, default_value_t = 0, value_parser = clap::value_parser!(u16).range(0..=i64::from(MAX_WAIT_SECONDS)))]
    wait_seconds: u16,
}

impl From<ChangesArgs> for ChangePage {
    fn from(args: ChangesArgs) -> Self {
        Self {
            workspace_id: args.scope.workspace_id,
            after: args.after,
            limit: Some(args.limit),
            wait_seconds: Some(args.wait_seconds),
        }
    }
}

impl ContentArgs {
    pub(crate) fn is_read_for(&self, path: &std::path::Path) -> bool {
        self.profile == path
            && matches!(
                self.command,
                Command::NativeHistory(_)
                    | Command::ShelfLifecycle(_)
                    | Command::Shelves { .. }
                    | Command::Books { .. }
                    | Command::Shelf { .. }
                    | Command::Book { .. }
                    | Command::Entry { .. }
                    | Command::Entries { .. }
                    | Command::History { .. }
                    | Command::Changes(_)
            )
    }
}

pub(crate) async fn run(args: ContentArgs) -> anyhow::Result<()> {
    match args.command {
        Command::NativeHistory(command) => super::native::run(&args.profile, command).await,
        Command::ShelfLifecycle(command) => super::shelves::cli::run(&args.profile, command).await,
        Command::Creation(command) => super::create::cli::run(&args.profile, command).await,
        Command::Mutation(command) => super::mutation::cli::run(&args.profile, command).await,
        command => run_read(&args.profile, command).await,
    }
}

async fn run_read(path: &std::path::Path, command: Command) -> anyhow::Result<()> {
    let mut profile = ReadOnlyProfile::open(path)?;
    match command {
        Command::NativeHistory(_) => bail!("source history requires its dispatcher"),
        Command::ShelfLifecycle(_) => bail!("shelf lifecycle reads require their dispatcher"),
        Command::Creation(_) => bail!("container creation requires the creation dispatcher"),
        Command::Mutation(_) => bail!("entry mutation command requires the mutation dispatcher"),
        Command::Shelves { scope, page } => output(
            &profile
                .content_shelves(&ShelfPage {
                    workspace_id: scope.workspace_id,
                    after: page.after,
                    limit: Some(page.limit),
                })
                .await?,
        ),
        Command::Books {
            scope,
            shelf_id,
            page,
        } => output(
            &profile
                .content_books(&BookPage {
                    workspace_id: scope.workspace_id,
                    shelf_id,
                    after: page.after,
                    limit: Some(page.limit),
                })
                .await?,
        ),
        Command::Shelf { scope, node_id } => output(
            &profile
                .content_shelf(&NodeTarget {
                    workspace_id: scope.workspace_id,
                    node_id,
                })
                .await?,
        ),
        Command::Book { scope, node_id } => output(
            &profile
                .content_book(&NodeTarget {
                    workspace_id: scope.workspace_id,
                    node_id,
                })
                .await?,
        ),
        Command::Entry {
            scope,
            entry_id,
            revision,
        } => output(
            &profile
                .content_entry(&EntryTarget {
                    workspace_id: scope.workspace_id,
                    entry_id,
                    revision,
                })
                .await?,
        ),
        Command::Entries {
            scope,
            book_id,
            archived,
            page,
        } => output(
            &profile
                .content_entries(&EntryPage {
                    workspace_id: scope.workspace_id,
                    book_id,
                    archived,
                    after: page.after,
                    limit: Some(page.limit),
                })
                .await?,
        ),
        Command::History {
            scope,
            entry_id,
            after,
            limit,
        } => output(
            &profile
                .content_history(&HistoryPage {
                    workspace_id: scope.workspace_id,
                    entry_id,
                    after,
                    limit: Some(limit),
                })
                .await?,
        ),
        Command::Changes(args) => output(&profile.content_changes(&args.into()).await?),
    }
}

fn output(value: &impl Serialize) -> anyhow::Result<()> {
    println!("{}", serde_json::to_string(value)?);
    Ok(())
}
