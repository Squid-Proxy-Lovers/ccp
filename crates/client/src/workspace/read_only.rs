// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Independent reads that do not hold the exclusive profile lease across
//! their network round trip.
use super::content::{
    ArchivedShelf, Book, BookPage, ChangePage, Changes, EntryPage, EntrySnapshot, EntrySummary,
    EntryTarget, History, HistoryPage, NativeHistory, NodeTarget, Page, Shelf, ShelfPage,
    ShelfState,
};
use super::*;
use std::path::PathBuf;

/// A profile opened only for reads.
///
/// Opening validates, migrates and loads the profile under the exclusive
/// lease, as [`WorkspaceProfile::open`] does. If no lifecycle, entry or status
/// intent is pending, the credential is currently valid and renewal is not
/// due, it then releases the lease before any request is sent. Calls sharing
/// one profile therefore wait for each other only while loading local state,
/// not during the network round trip. Otherwise it keeps the lease and reads
/// exactly as [`WorkspaceProfile`] does, including any pending or routine
/// renewal.
///
/// It offers no write. A released handle has no connection to the profile
/// file, so it cannot save an intent, rotate a credential or record a result.
/// Its local state is the snapshot loaded when it was opened.
pub struct ReadOnlyProfile {
    directory: PathBuf,
    pub(super) profile: WorkspaceProfile,
}

impl ReadOnlyProfile {
    pub fn open(directory: &Path) -> anyhow::Result<Self> {
        let mut profile = WorkspaceProfile::open(directory)?;
        if profile.reads_are_independent()? {
            // Closing the leased connection releases SQLite's exclusive lock.
            // Its replacement is private memory, not the profile file, and
            // refuses writes, so no later call can change saved state.
            let detached = rusqlite::Connection::open_in_memory()?;
            detached.execute_batch("PRAGMA query_only = ON;")?;
            drop(std::mem::replace(&mut profile.connection, detached));
            profile.lease_released = true;
        }
        Ok(Self {
            directory: directory.to_path_buf(),
            profile,
        })
    }

    /// Whether this handle still holds the exclusive profile lease.
    pub fn holds_lease(&self) -> bool {
        !self.profile.lease_released
    }

    pub async fn workspaces(
        &mut self,
        after: Option<&str>,
        limit: u32,
    ) -> anyhow::Result<api::Workspaces> {
        self.read(async |p: &mut WorkspaceProfile| p.workspaces(after, limit).await)
            .await
    }

    pub(super) fn supports_mail(command: &protocol::workspace::mail::Command) -> bool {
        use protocol::workspace::mail::Command as Mail;
        matches!(
            command,
            Mail::List | Mail::Presence | Mail::Board | Mail::Poll { .. } | Mail::Thread { .. }
        )
    }

    pub(super) async fn mail(
        &mut self,
        request: &api::mail::Request,
    ) -> anyhow::Result<api::mail::Result> {
        // The retry path may replay a request after credential rotation.
        // Never allow a mutation through this handle.
        if !Self::supports_mail(&request.command) {
            bail!("expected a read-only mail command");
        }
        self.read(async |p: &mut WorkspaceProfile| {
            p.authenticated_read(api::mail::PATH, request, true, |_, _| Ok(()))
                .await
        })
        .await
    }

    pub async fn guidance(&mut self, workspace: Option<&str>) -> anyhow::Result<guidance::Bundle> {
        self.read(async |p: &mut WorkspaceProfile| p.guidance(workspace).await)
            .await
    }

    pub async fn guidance_delivery(
        &mut self,
        workspace: Option<&str>,
    ) -> anyhow::Result<guidance::Delivery> {
        self.read(async |p: &mut WorkspaceProfile| p.guidance_delivery(workspace).await)
            .await
    }

    pub async fn content_shelf(&mut self, request: &NodeTarget) -> anyhow::Result<Shelf> {
        self.read(async |p: &mut WorkspaceProfile| p.content_shelf(request).await)
            .await
    }

    pub async fn content_book(&mut self, request: &NodeTarget) -> anyhow::Result<Book> {
        self.read(async |p: &mut WorkspaceProfile| p.content_book(request).await)
            .await
    }

    pub async fn content_shelves(&mut self, request: &ShelfPage) -> anyhow::Result<Page<Shelf>> {
        self.read(async |p: &mut WorkspaceProfile| p.content_shelves(request).await)
            .await
    }

    pub async fn content_books(&mut self, request: &BookPage) -> anyhow::Result<Page<Book>> {
        self.read(async |p: &mut WorkspaceProfile| p.content_books(request).await)
            .await
    }

    pub async fn content_entry(&mut self, request: &EntryTarget) -> anyhow::Result<EntrySnapshot> {
        self.read(async |p: &mut WorkspaceProfile| p.content_entry(request).await)
            .await
    }

    pub async fn content_entries(
        &mut self,
        request: &EntryPage,
    ) -> anyhow::Result<Page<EntrySummary>> {
        self.read(async |p: &mut WorkspaceProfile| p.content_entries(request).await)
            .await
    }

    pub async fn content_history(&mut self, request: &HistoryPage) -> anyhow::Result<History> {
        self.read(async |p: &mut WorkspaceProfile| p.content_history(request).await)
            .await
    }

    /// Waits only after releasing the lease. Otherwise nothing else could use
    /// the profile meanwhile, so a leased call returns what is there now.
    pub async fn content_changes(&mut self, request: &ChangePage) -> anyhow::Result<Changes> {
        let mut request = request.clone();
        if self.holds_lease() {
            request.wait_seconds = None;
        }
        self.read(async |p: &mut WorkspaceProfile| p.content_changes(&request).await)
            .await
    }

    pub async fn content_native_history(
        &mut self,
        request: &HistoryPage,
    ) -> anyhow::Result<NativeHistory> {
        self.read(async |p: &mut WorkspaceProfile| p.content_native_history(request).await)
            .await
    }

    pub async fn content_shelf_state(
        &mut self,
        request: &NodeTarget,
    ) -> anyhow::Result<ShelfState> {
        self.read(async |p: &mut WorkspaceProfile| p.content_shelf_state(request).await)
            .await
    }

    pub async fn content_archived_shelves(
        &mut self,
        request: &ShelfPage,
    ) -> anyhow::Result<Page<ArchivedShelf>> {
        self.read(async |p: &mut WorkspaceProfile| p.content_archived_shelves(request).await)
            .await
    }

    pub async fn status_message(
        &mut self,
        request: &work_status::Get,
    ) -> anyhow::Result<work_status::Status> {
        self.read(async |p: &mut WorkspaceProfile| p.status_message(request).await)
            .await
    }

    pub async fn status_messages(
        &mut self,
        request: &work_status::List,
    ) -> anyhow::Result<work_status::Page> {
        self.read(async |p: &mut WorkspaceProfile| p.status_messages(request).await)
            .await
    }

    async fn read<T>(
        &mut self,
        read: impl AsyncFn(&mut WorkspaceProfile) -> anyhow::Result<T>,
    ) -> anyhow::Result<T> {
        let error = match read(&mut self.profile).await {
            Ok(value) => return Ok(value),
            Err(error) => error,
        };
        if self.holds_lease() {
            return Err(error);
        }
        // Another caller may have rotated the credential this read presented
        // while the lease was released; the server refuses a superseded
        // credential for data reads. Retry once, and only when the saved
        // credential really changed. A read has no server-side effect.
        let Ok(current) = Self::open(&self.directory) else {
            return Err(error);
        };
        // Replacing a directory can also change the saved credential.
        // Never replay the original request against a different target or
        // registration, or resume a new pending operation during the retry.
        let (Some(previous), Some(next)) = (&self.profile.credential, &current.profile.credential)
        else {
            return Err(error);
        };
        let original = &self.profile.trust;
        let saved = &current.profile.trust;
        if current.holds_lease()
            || saved.instance_id != original.instance_id
            || saved.ca_pem != original.ca_pem
            || saved.mtls_origin != original.mtls_origin
            || saved.https_origin != original.https_origin
            || previous.receipt.client_id != next.receipt.client_id
            || previous.receipt.credential_id == next.receipt.credential_id
        {
            return Err(error);
        }
        *self = current;
        read(&mut self.profile).await
    }
}

impl WorkspaceProfile {
    // Only state that never needs a local write may release the lease: any
    // pending intent must be resumed or resolved under it, and a due renewal
    // must rotate the credential under it.
    fn reads_are_independent(&self) -> anyhow::Result<bool> {
        if self.pending.is_some()
            || self.content_state.is_pending()
            || self.status_state.is_pending()
        {
            return Ok(false);
        }
        let Some(credential) = &self.credential else {
            return Ok(false);
        };
        let now = crypto::now()?;
        // An unusable credential keeps the leased path, which reports why.
        Ok(crypto::credential(&self.trust, credential, now).is_ok()
            && self.renewal_due(now).is_ok_and(|due| !due))
    }
}

#[cfg(test)]
mod tests;
