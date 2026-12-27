// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::manifest::{Book, Manifest, Seed, Shelf};
use crate::workspace::{WorkspaceProfile, content as api, crypto};
use anyhow::{Context, ensure};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Builder;

#[derive(Serialize)]
pub(super) struct Step {
    kind: &'static str,
    name: String,
    id: String,
    parent_id: String,
    outcome: &'static str,
}

struct Writer<'a> {
    profile: &'a mut WorkspaceProfile,
    workspace: &'a str,
    plan_hash: String,
    steps: Vec<Step>,
}

pub(super) async fn execute(
    profile: &mut WorkspaceProfile,
    workspace: &str,
    plan: &Manifest,
) -> anyhow::Result<Vec<Step>> {
    let info = profile.info()?;
    let client = info
        .client_id
        .context("template requires an enrolled profile")?;
    ensure!(
        info.pending_status.is_none(),
        "finish the pending status operation first"
    );
    if let Some(pending) = info.pending_content {
        ensure!(
            pending.workspace_id == workspace,
            "pending entry belongs to another workspace"
        );
    }
    let mut writer = Writer {
        profile,
        workspace,
        plan_hash: crypto::hash(&serde_json::to_vec(&(client, workspace, plan))?),
        steps: Vec::new(),
    };
    writer.shelves(&plan.shelves).await.with_context(||format!(
        "template stopped after {} completed steps. Inspect the workspace and rerun the same plan to resume", writer.steps.len()
    ))?;
    // A wholly existing layout must not mask an unrelated pending operation.
    writer.profile.require_no_content_pending()?;
    Ok(writer.steps)
}

// The content client validates the workspace, parent and forward progress of
// each cursor. Keep just the requested active siblings, even on long listings.
async fn matching<T>(
    wanted: impl Iterator<Item = &str>,
    name: fn(&T) -> &str,
    mut list: impl AsyncFnMut(Option<String>) -> anyhow::Result<api::Page<T>>,
) -> anyhow::Result<BTreeMap<String, T>> {
    let mut remaining: BTreeSet<_> = wanted.collect();
    let mut found = BTreeMap::new();
    let mut after = None;
    while !remaining.is_empty() {
        let page = list(after).await?;
        for item in page.items {
            if remaining.remove(name(&item)) {
                found.insert(name(&item).to_owned(), item);
            }
        }
        after = page.next_cursor;
        if after.is_none() {
            break;
        }
    }
    Ok(found)
}

fn existing(exact: bool) -> &'static str {
    if exact { "reused" } else { "preserved" }
}

impl Writer<'_> {
    fn record(
        &mut self,
        kind: &'static str,
        name: &str,
        id: &str,
        parent: &str,
        outcome: &'static str,
    ) {
        self.steps.push(Step {
            kind,
            name: name.into(),
            id: id.into(),
            parent_id: parent.into(),
            outcome,
        });
    }

    async fn shelves(&mut self, shelves: &[Shelf]) -> anyhow::Result<()> {
        let mut found = matching(
            shelves.iter().map(|s| s.name.as_str()),
            |s: &api::Shelf| &s.name,
            async |after| {
                self.profile
                    .content_shelves(&api::ShelfPage {
                        workspace_id: self.workspace.into(),
                        after,
                        limit: None,
                    })
                    .await
            },
        )
        .await?;
        for shelf in shelves {
            let (id, outcome) = if let Some(row) = found.remove(&shelf.name) {
                (row.id, existing(row.description == shelf.description))
            } else {
                let row = self
                    .profile
                    .content_create_shelf(&api::CreateShelf {
                        workspace_id: self.workspace.into(),
                        name: shelf.name.clone(),
                        description: shelf.description.clone(),
                    })
                    .await?;
                (row.id, "created")
            };
            self.record("shelf", &shelf.name, &id, self.workspace, outcome);
            self.books(&id, &shelf.books).await?;
        }
        Ok(())
    }

    async fn books(&mut self, parent: &str, books: &[Book]) -> anyhow::Result<()> {
        let mut found = matching(
            books.iter().map(|b| b.name.as_str()),
            |b: &api::Book| &b.name,
            async |after| {
                self.profile
                    .content_books(&api::BookPage {
                        workspace_id: self.workspace.into(),
                        shelf_id: parent.into(),
                        after,
                        limit: None,
                    })
                    .await
            },
        )
        .await?;
        for book in books {
            let (id, outcome) = if let Some(row) = found.remove(&book.name) {
                (row.id, existing(row.description == book.description))
            } else {
                let row = self
                    .profile
                    .content_create_book(&api::CreateBook {
                        workspace_id: self.workspace.into(),
                        shelf_id: parent.into(),
                        name: book.name.clone(),
                        description: book.description.clone(),
                    })
                    .await?;
                (row.id, "created")
            };
            self.record("book", &book.name, &id, parent, outcome);
            self.seeds(&id, &book.seed_entries).await?;
        }
        Ok(())
    }

    async fn seeds(&mut self, book: &str, seeds: &[Seed]) -> anyhow::Result<()> {
        let mut found = matching(
            seeds.iter().map(|s| s.name.as_str()),
            |s: &api::EntrySummary| &s.name,
            async |after| {
                self.profile
                    .content_entries(&api::EntryPage {
                        workspace_id: self.workspace.into(),
                        book_id: book.into(),
                        archived: false,
                        after,
                        limit: None,
                    })
                    .await
            },
        )
        .await?;
        for seed in seeds {
            let active = found.remove(&seed.name);
            let operation_id = self.operation_id(book, &seed.name)?;
            let pending = self.profile.pending_entry_operation();
            let resume = pending
                .as_ref()
                .is_some_and(|p| p.operation_id == operation_id);
            // A commit can be visible in the listing before the local receipt
            // was saved. Finish that exact intent even when the name exists.
            let (id, outcome) = if resume || active.is_none() {
                ensure!(
                    resume || pending.is_none(),
                    "a different entry operation is pending"
                );
                let receipt = self
                    .profile
                    .mutate_entry(seed.request(self.workspace, book, operation_id))
                    .await?;
                if resume {
                    ensure!(
                        active.is_none_or(|a| a.id == receipt.entry_id),
                        "active seed differs from saved receipt"
                    );
                    let exact = self.identical(&receipt.entry_id, book, seed).await?;
                    (
                        receipt.entry_id,
                        if exact { "resumed" } else { "preserved" },
                    )
                } else {
                    (receipt.entry_id, "created")
                }
            } else {
                let row = active.context("missing listed entry")?;
                let exact = self.identical(&row.id, book, seed).await?;
                (row.id, existing(exact))
            };
            self.record("entry", &seed.name, &id, book, outcome);
        }
        Ok(())
    }

    async fn identical(&mut self, id: &str, book: &str, seed: &Seed) -> anyhow::Result<bool> {
        let row = self
            .profile
            .content_entry(&api::EntryTarget {
                workspace_id: self.workspace.into(),
                entry_id: id.into(),
                revision: None,
            })
            .await?;
        ensure!(
            row.entry.book_id == book && row.entry.name == seed.name,
            "entry does not match the planned target"
        );
        Ok(row.content.text == seed.text
            && row.content.description == seed.description
            && row.content.labels == seed.labels)
    }

    // The profile atomically advances 'last' only when an intent reaches a
    // terminal state. This gives each new attempt (including after cancellation)
    // a fresh UUID, stable across crashes without a second journal. mutate_entry
    // additionally matches the original credential, workspace and payload hash.
    fn operation_id(&self, book: &str, name: &str) -> anyhow::Result<String> {
        let previous = self
            .profile
            .content_state
            .last_info()
            .map(|last| last.operation_id);
        let input = serde_json::to_vec(&(
            "workspace-template-1",
            &self.plan_hash,
            book,
            name,
            previous,
        ))?;
        let digest = Sha256::digest(input);
        let mut bytes = [0; 16];
        bytes.copy_from_slice(digest.get(..16).context("missing operation digest")?);
        Ok(Builder::from_custom_bytes(bytes).into_uuid().to_string())
    }
}

impl Seed {
    fn request(&self, workspace: &str, book: &str, operation_id: String) -> api::EntryMutation {
        api::EntryMutation {
            workspace_id: workspace.into(),
            operation_id,
            agent: None,
            change: api::EntryChange::Create {
                book_id: book.into(),
                name: self.name.clone(),
                content: api::EntryContent {
                    text: self.text.clone(),
                    description: self.description.clone(),
                    labels: self.labels.clone(),
                },
            },
        }
    }
}
