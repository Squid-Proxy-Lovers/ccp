// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Persistent foundations for the workspace redesign.
//!
//! These APIs are not external authentication endpoints. Callers must construct
//! actors from verified transport credentials, never a request's claimed ID.
//! Workspace HTTPS/mTLS adapters authenticate callers before constructing actors.
//! Stores recheck workspace permissions and entry ownership for each operation.
//! The existing native transport remains a separate compatibility path.

mod access;
mod admin;
mod certificate;
mod content;
mod entry;
mod guidance;
mod invitation;
mod invitation_links;
mod invitation_migration;
mod model;
mod native_provenance;
mod operation_ledger;
mod overview;
mod permissions;
pub(crate) use permissions::{PermissionTarget, Permissions};
mod provisioning;
mod recovery;
mod retention;
mod store;
pub(crate) mod structure_policy;
mod team;
mod work_status;
mod workspace_deletion;

pub use access::authorize;
pub(crate) use admin::AdminKeyIdentity;
pub use admin::{
    AdminKeyRequest, AdminKeyScope, BootstrappedInstance, IssuedAdminKey, LocalKeyReset,
    LocalKeyTarget,
};
pub(crate) use certificate::strict_pem_der;
pub use certificate::{
    EnrollmentReceipt, IssuingAuthority, RedemptionRequest, RenewalReceipt, RenewalRequest,
};
pub use content::{
    ArchivedShelf, HierarchyPage, NodeDraft, ShelfState, ShelfTransition, WorkspaceBook,
    WorkspaceShelf,
};
pub use entry::{
    ContentError, EntryChange, EntryContent, EntryMutation, EntryOperationOutcome,
    EntryOperationTarget, EntryPageRequest, EntryPurge, EntryPurgeReceipt, EntryReceipt,
    EntryRevision, EntrySnapshot, EntrySummary, RevisionPage, RevisionPageRequest,
};
pub use guidance::{
    GUIDANCE_TEXT_BYTES, GuidanceBoard, GuidanceBundle, GuidanceContext, GuidancePrecedence,
    GuidancePublisher, GuidanceRead, GuidanceReceipt, GuidanceSave, GuidanceScope,
};
pub use invitation::{
    IndividualInvitationRequest, InitialEnrollmentPhase, InitialEnrollmentStatus,
    InitialInvitationRequest, InvitationKind, InvitationPage, InvitationStatus, InvitationSummary,
    IssuedInvitation, ReadmissionInvitationRequest,
};
pub use invitation_links::{
    DEFAULT_LINK_LIFETIME_SECONDS, LinkAdmission, LinkInvitationRequest, LinkLifetime,
};
pub use model::{
    Action, Actor, Admission, ClientRegistration, DataRole, Enrollment, GrantPage, GrantSummary,
    WorkspaceAdministration, WorkspacePage, WorkspaceSummary,
};
pub use native_provenance::{
    NativeEntryHistory, NativeEntryRecord, NativeHistoryRequest, NativeImportInfo, NativeRow,
    NativeSqlValue,
};
pub use overview::{
    AccessCounts, ContentTotals, DailyActivity, OVERVIEW_MAX_DAYS, WorkspaceOverview,
    WriterActivity,
};
pub use provisioning::{InitialOwner, OwnerProvisioning, ProvisionedWorkspace};
pub use recovery::{
    IssuedRecoveryInvitation, RecoveryInvitationPage, RecoveryInvitationRequest,
    RecoveryInvitationStatus, RecoveryInvitationSummary, RecoveryPageRequest, RecoveryReceipt,
    RecoveryRedemptionRequest, RecoveryScope,
};
pub use retention::{EntryRetentionChange, EntryRetentionPolicy, TimedEntryPurge};
pub use store::AccessStore;
pub(crate) use store::discord;
pub(crate) use store::manager_history;
pub(crate) use store::oauth;
pub use team::{
    AdminAppointment, AdminKeyPage, AdminKeySummary, AdminPage, AdminSummary, PrincipalSelection,
};
pub use work_status::{
    WORK_STATUS_AGENT_BYTES, WORK_STATUS_LIVE_LIMIT, WORK_STATUS_MESSAGE_BYTES,
    WORK_STATUS_STALE_SECONDS, WorkStatus, WorkStatusChange, WorkStatusClear, WorkStatusMutation,
    WorkStatusPage, WorkStatusReceipt,
};
pub use workspace_deletion::{
    WorkspaceDeletion, WorkspaceDeletionPreview, WorkspaceDeletionRequest,
};

use anyhow::{Context, bail};
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use uuid::Uuid;

const SCHEMA: &str = include_str!("schema.sql");

pub(crate) fn migrate(transaction: &Transaction<'_>) -> anyhow::Result<()> {
    invitation_migration::migrate(transaction)?;
    transaction.execute_batch(SCHEMA)?;
    transaction.execute_batch(include_str!("permissions.sql"))?;
    transaction.execute_batch(include_str!("content.sql"))?;
    transaction.execute_batch(include_str!("entry.sql"))?;
    operation_ledger::migrate(transaction)?;
    transaction.execute_batch(include_str!("operation_resolution.sql"))?;
    transaction.execute_batch(include_str!("shelf_lifecycle.sql"))?;
    transaction.execute_batch(include_str!("guidance.sql"))?;
    transaction.execute_batch(include_str!("entry_purge.sql"))?;
    transaction.execute_batch(include_str!("retention.sql"))?;
    transaction.execute_batch(include_str!("work_status.sql"))?;
    transaction.execute_batch(include_str!("native_provenance.sql"))?;
    transaction.execute_batch(include_str!("structure_policy.sql"))?;
    transaction.execute_batch(include_str!("oauth.sql"))?;
    transaction.execute_batch(include_str!("discord.sql"))?;
    transaction.execute_batch(include_str!("manager_history.sql"))?;
    workspace_deletion::migrate(transaction)?;
    let audit_columns = transaction
        .prepare("PRAGMA table_info(ccp_access_audit)")?
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if !audit_columns.iter().any(|column| column == "creator_agent") {
        transaction.execute_batch("ALTER TABLE ccp_access_audit ADD COLUMN creator_agent TEXT;")?;
    }
    if !audit_columns.iter().any(|column| column == "admin_key_id") {
        transaction.execute_batch(
            "ALTER TABLE ccp_access_audit ADD COLUMN admin_key_id TEXT
             REFERENCES ccp_admin_keys(id) ON DELETE RESTRICT;",
        )?;
    }
    transaction.execute(
        "INSERT OR IGNORE INTO ccp_instance(singleton, instance_id) VALUES (1, ?1)",
        [Uuid::new_v4().to_string()],
    )?;
    parse_id(transaction.query_row(
        "SELECT instance_id FROM ccp_instance WHERE singleton = 1",
        [],
        |row| row.get(0),
    )?)?;
    let sessions = transaction
        .prepare("SELECT id FROM sessions ORDER BY id")?
        .query_map([], |row| row.get::<_, i64>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for session in sessions {
        map_legacy_session(transaction, session)?;
    }
    Ok(())
}

pub(crate) fn map_legacy_session(connection: &Connection, session_id: i64) -> anyhow::Result<Uuid> {
    if let Some(id) = connection
        .query_row(
            "SELECT id FROM ccp_workspaces WHERE legacy_session_id = ?1",
            [session_id],
            |row| row.get::<_, String>(0),
        )
        .optional()?
    {
        return parse_id(id);
    }
    let name: String = connection.query_row(
        "SELECT name FROM sessions WHERE id = ?1",
        [session_id],
        |row| row.get(0),
    )?;
    let id = Uuid::new_v4();
    connection.execute(
        "INSERT INTO ccp_workspaces(id, legacy_session_id, name) VALUES (?1, ?2, ?3)",
        params![id.to_string(), session_id, name],
    )?;
    Ok(id)
}

fn parse_id(id: String) -> anyhow::Result<Uuid> {
    Uuid::parse_str(&id).context("invalid persisted foundation identity")
}

pub(crate) fn validate_name(name: &str) -> anyhow::Result<&str> {
    let name = name.trim();
    if name.is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
        bail!("name must contain 1..256 bytes without control characters");
    }
    Ok(name)
}

#[cfg(test)]
mod tests;
