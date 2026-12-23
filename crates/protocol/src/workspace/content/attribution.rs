// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Additive shelf and book metadata. Only the server identifies the creator.
use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CreatorKind {
    Client,
    Admin,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Creator {
    pub kind: CreatorKind,
    pub id: String,
    pub name: String,
    /// Optional self-reported label, independent of the registered identity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

/// A shelf or book. Legacy responses and records may have no known creator.
#[derive(Serialize, Deserialize)]
pub struct Attributed<T> {
    #[serde(flatten)]
    pub node: T,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<Creator>,
}

// Keep the original request DTOs source-compatible. Explicit fields preserve
// strict decoding, which serde does not support with flattened requests.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateShelfRequest {
    pub workspace_id: String,
    pub name: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateBookRequest {
    pub workspace_id: String,
    pub shelf_id: String,
    pub name: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}
