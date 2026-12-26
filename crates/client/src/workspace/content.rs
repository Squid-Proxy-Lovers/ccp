// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Explicit workspace content reads and durable entry intents over pinned mTLS.
pub use protocol::workspace::content::{
    ArchivedShelf, Book, BookPage, ContentActor, CreateBook, CreateShelf, EntryChange,
    EntryContent, EntryMutation, EntryOperationOutcome, EntryOperationResolution, EntryPage,
    EntryReceipt, EntryRevision, EntrySnapshot, EntrySummary, EntryTarget, History, HistoryPage,
    NativeHistory, NativeRecord, NativeRow, NativeSource, NativeValue, NodeTarget, Page, Shelf,
    ShelfPage, ShelfState,
};

use super::*;
use protocol::workspace::content::{
    Attributed, CreateBookRequest, CreateShelfRequest, Creator, CreatorKind,
};
use serde::de::DeserializeOwned;

pub(crate) mod cli;
pub(crate) mod create;
pub(crate) mod mutation;
pub use mutation::ContentOperationInfo;
pub(crate) mod native;
pub(crate) mod shelves;
mod validate;

#[cfg(test)]
mod tests;

fn nodes<T>(page: Page<Attributed<T>>) -> Page<T> {
    Page {
        items: page.items.into_iter().map(|item| item.node).collect(),
        next_cursor: page.next_cursor,
    }
}

impl WorkspaceProfile {
    pub async fn content_shelf(&mut self, request: &NodeTarget) -> anyhow::Result<Shelf> {
        Ok(self.attributed_shelf(request).await?.node)
    }

    pub(super) async fn attributed_shelf(
        &mut self,
        request: &NodeTarget,
    ) -> anyhow::Result<Attributed<Shelf>> {
        validate::ids(&[&request.workspace_id, &request.node_id])?;
        self.content_read("shelves/get", request, |value: &Attributed<Shelf>| {
            validate::creator(value.created_by.as_ref())?;
            validate::shelf(&value.node, &request.workspace_id)?;
            validate::same(&value.node.id, &request.node_id)
        })
        .await
    }

    pub async fn content_book(&mut self, request: &NodeTarget) -> anyhow::Result<Book> {
        Ok(self.attributed_book(request).await?.node)
    }

    pub(super) async fn attributed_book(
        &mut self,
        request: &NodeTarget,
    ) -> anyhow::Result<Attributed<Book>> {
        validate::ids(&[&request.workspace_id, &request.node_id])?;
        self.content_read("books/get", request, |value: &Attributed<Book>| {
            validate::creator(value.created_by.as_ref())?;
            validate::book(&value.node, &request.workspace_id, None)?;
            validate::same(&value.node.id, &request.node_id)
        })
        .await
    }

    pub async fn content_shelves(&mut self, request: &ShelfPage) -> anyhow::Result<Page<Shelf>> {
        Ok(nodes(self.attributed_shelves(request).await?))
    }

    pub(super) async fn attributed_shelves(
        &mut self,
        request: &ShelfPage,
    ) -> anyhow::Result<Page<Attributed<Shelf>>> {
        validate::ids(&[&request.workspace_id])?;
        validate::page_input(request.after.as_deref(), request.limit)?;
        self.content_read(
            "shelves/list",
            request,
            |value: &Page<Attributed<Shelf>>| {
                validate::page(
                    value,
                    request.after.as_deref(),
                    request.limit,
                    |v| &v.node.id,
                    |v| {
                        validate::creator(v.created_by.as_ref())?;
                        validate::shelf(&v.node, &request.workspace_id)
                    },
                )
            },
        )
        .await
    }

    pub async fn content_books(&mut self, request: &BookPage) -> anyhow::Result<Page<Book>> {
        Ok(nodes(self.attributed_books(request).await?))
    }

    pub(super) async fn attributed_books(
        &mut self,
        request: &BookPage,
    ) -> anyhow::Result<Page<Attributed<Book>>> {
        validate::ids(&[&request.workspace_id, &request.shelf_id])?;
        validate::page_input(request.after.as_deref(), request.limit)?;
        self.content_read("books/list", request, |value: &Page<Attributed<Book>>| {
            validate::page(
                value,
                request.after.as_deref(),
                request.limit,
                |v| &v.node.id,
                |v| {
                    validate::creator(v.created_by.as_ref())?;
                    validate::book(&v.node, &request.workspace_id, Some(&request.shelf_id))
                },
            )
        })
        .await
    }

    pub async fn content_entry(&mut self, request: &EntryTarget) -> anyhow::Result<EntrySnapshot> {
        validate::ids(&[&request.workspace_id, &request.entry_id])?;
        if let Some(revision) = request.revision {
            validate::revision_number(revision)?;
        }
        self.content_read("entries/get", request, |value: &EntrySnapshot| {
            validate::snapshot(value, request)
        })
        .await
    }

    pub async fn content_entries(
        &mut self,
        request: &EntryPage,
    ) -> anyhow::Result<Page<EntrySummary>> {
        validate::ids(&[&request.workspace_id, &request.book_id])?;
        validate::page_input(request.after.as_deref(), request.limit)?;
        self.content_read("entries/list", request, |value: &Page<EntrySummary>| {
            validate::page(
                value,
                request.after.as_deref(),
                request.limit,
                |v| &v.id,
                |v| {
                    validate::summary(v, &request.workspace_id)?;
                    validate::same(&v.book_id, &request.book_id)?;
                    if v.archived != request.archived {
                        bail!("content response archive state does not match target");
                    }
                    Ok(())
                },
            )
        })
        .await
    }

    pub async fn content_history(&mut self, request: &HistoryPage) -> anyhow::Result<History> {
        validate::ids(&[&request.workspace_id, &request.entry_id])?;
        validate::page_input(None, request.limit)?;
        if request.after.is_some_and(|n| n > i64::MAX.unsigned_abs()) {
            bail!("invalid content revision cursor");
        }
        self.content_read("entries/history", request, |value: &History| {
            validate::history(value, request)
        })
        .await
    }

    async fn content_read<Q: Serialize, T: DeserializeOwned>(
        &mut self,
        path: &str,
        request: &Q,
        check: impl Fn(&T) -> anyhow::Result<()>,
    ) -> anyhow::Result<T> {
        self.authenticated_read(
            &format!("api/v1/content/{path}"),
            request,
            true,
            |_, value| check(value),
        )
        .await
    }

    async fn content_request<Q: Serialize, T: DeserializeOwned>(
        &self,
        path: &str,
        request: &Q,
    ) -> anyhow::Result<T> {
        self.authenticated_request(&format!("api/v1/content/{path}"), request)
            .await
    }
}
