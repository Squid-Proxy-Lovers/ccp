// Cephalopod Coordination Protocol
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
mod provisioning;
mod recovery;
mod retention;
mod store;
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
    ChangeCursor, ContentError, EntryChange, EntryChangePage, EntryChangePageRequest, EntryContent,
    EntryMutation, EntryOperationOutcome, EntryOperationTarget, EntryPageRequest, EntryPurge,
    EntryPurgeReceipt, EntryReceipt, EntryRevision, EntrySnapshot, EntrySummary, NumberedChange,
    RevisionPage, RevisionPageRequest,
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
    transaction.execute_batch(include_str!("content.sql"))?;
    transaction.execute_batch(include_str!("entry.sql"))?;
    operation_ledger::migrate(transaction)?;
    transaction.execute_batch(include_str!("changes.sql"))?;
    transaction.execute_batch(include_str!("operation_resolution.sql"))?;
    transaction.execute_batch(include_str!("shelf_lifecycle.sql"))?;
    transaction.execute_batch(include_str!("guidance.sql"))?;
    transaction.execute_batch(include_str!("entry_purge.sql"))?;
    transaction.execute_batch(include_str!("retention.sql"))?;
    transaction.execute_batch(include_str!("work_status.sql"))?;
    // Schema 28 bound every sender to an enrolled client. Preserve the FIFO
    // sequence and retry receipts when adding distinct administrator senders.
    let old_mail: bool = transaction.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('ccp_mail') WHERE name='sender')
         AND NOT EXISTS(SELECT 1 FROM pragma_table_info('ccp_mail') WHERE name='admin_key_id')",
        [],
        |row| row.get(0),
    )?;
    if old_mail {
        transaction.execute_batch(
            "DROP TRIGGER IF EXISTS ccp_no_incomplete_workspace_deletion;
            DROP INDEX IF EXISTS ccp_mail_inbox;
            DROP INDEX IF EXISTS ccp_mail_receipts;
            ALTER TABLE ccp_mail RENAME TO ccp_mail_v28;",
        )?;
    }
    transaction.execute_batch(include_str!("mail.sql"))?;
    if old_mail {
        transaction.execute_batch("INSERT INTO ccp_mail
            (sequence, workspace_id, message_id, sender, recipient, operation_id, digest, body, sent_at, ack_at)
            SELECT sequence, workspace_id, message_id, sender, recipient, operation_id, digest, body, sent_at, ack_at
            FROM ccp_mail_v28;
            DROP TABLE ccp_mail_v28;")?;
    }
    migrate_coordination(transaction)?;
    transaction.execute_batch(include_str!("native_provenance.sql"))?;
    workspace_deletion::migrate(transaction)?;
    let has_key_audit = transaction
        .prepare("PRAGMA table_info(ccp_access_audit)")?
        .query_map([], |row| row.get::<_, String>(1))?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .iter()
        .any(|name| name == "admin_key_id");
    if !has_key_audit {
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

fn migrate_coordination(tx: &Transaction<'_>) -> anyhow::Result<()> {
    // Existing root messages keep their original message UUID as their thread ID.
    let linked: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM pragma_table_info('ccp_mail') WHERE name='thread_id')",
        [],
        |row| row.get(0),
    )?;
    if !linked {
        tx.execute_batch(
            "ALTER TABLE ccp_mail ADD COLUMN thread_id TEXT;
            ALTER TABLE ccp_mail ADD COLUMN reply_to TEXT;
            ALTER TABLE ccp_mail ADD COLUMN task_id TEXT;",
        )?;
    }
    tx.execute_batch(include_str!("coordination.sql"))?;
    Ok(())
}
