// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use uuid::Uuid;

/// An identity already authenticated by the caller's trusted transport layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Actor {
    Admin(Uuid),
    AdminKey(Uuid),
    /// An OAuth session with a live link and an optional workspace restriction.
    LinkedKey(Uuid, super::oauth::LinkedAccess),
    Credential(Uuid),
}

/// Workspace-level capabilities. Entry ownership is checked by the content
/// layer in addition to these coarse create/append/write capabilities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    ReadContext,
    WriteContext,
    CreateShelf,
    CreateBook,
    CreateEntry,
    AppendEntry,
    ReviseEntry,
    ArchiveEntry,
    RestoreEntry,
    ArchiveShelf,
    RestoreShelf,
    ClearStatus,
    InviteRead,
    InviteWrite,
    ReadmitClient,
    OpenEnrollment,
    CloseEnrollment,
    RevokeInvitation,
    ViewInvitations,
    ViewRecovery,
    RevokeRecovery,
    SaveWorkspaceBoard,
    AdmitClient,
    RevokeGrant,
    RecoverWorkspaceClient,
    AppointAdmin,
    RevokeAdmin,
    TransferOwner,
    ArchiveWorkspace,
    ReactivateWorkspace,
    PurgeWorkspace,
    InspectWorkspaceDeletion,
    PurgeEntry,
    ManageArchives,
    ManageRetention,
    CreateWorkspace,
    SaveGlobalBoard,
    DisableClient,
    RecoverGlobalClient,
    ManageInstanceKeys,
    ManageWorkspaceKeys,
}

impl Action {
    pub(super) fn instance_wide(self) -> bool {
        matches!(
            self,
            Self::CreateWorkspace
                | Self::SaveGlobalBoard
                | Self::DisableClient
                | Self::RecoverGlobalClient
                | Self::ManageInstanceKeys
                | Self::InspectWorkspaceDeletion
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataRole {
    Read,
    ReadWrite,
}

impl DataRole {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::ReadWrite => "read_write",
        }
    }
}

/// Records a new registration and its first workspace grant. Certificate
/// issuance and invitation redemption happen at the external enrollment
/// boundary, not here.
#[derive(Clone, Debug)]
pub struct ClientRegistration {
    pub workspace_id: Uuid,
    pub role: DataRole,
    pub expires_at: i64,
}

/// Adds a grant to an existing client proven by a live presented credential.
#[derive(Clone, Copy, Debug)]
pub struct Admission {
    pub workspace_id: Uuid,
    pub presented_credential: Uuid,
    pub role: DataRole,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Enrollment {
    pub client_id: Uuid,
    pub credential_id: Uuid,
    pub grant_id: Uuid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceSummary {
    pub id: Uuid,
    pub name: String,
    pub archived: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspacePage {
    pub workspaces: Vec<WorkspaceSummary>,
    pub next_cursor: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceAdministration {
    pub workspace: WorkspaceSummary,
    pub owner_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantSummary {
    pub id: Uuid,
    pub client_id: Uuid,
    pub client_name: String,
    pub role: DataRole,
    pub revoked_at: Option<i64>,
    pub client_disabled: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GrantPage {
    pub grants: Vec<GrantSummary>,
    pub next_cursor: Option<Uuid>,
}
