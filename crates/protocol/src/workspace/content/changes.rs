// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::EntryRevision;
use serde::{Deserialize, Serialize};

/// The longest that a server holds a request for changes.
pub const MAX_WAIT_SECONDS: u16 = 25;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChangePage {
    pub workspace_id: String,
    /// `next` of the last answer, or "0" for the start of the list. None reads
    /// nothing and returns the position to continue from.
    pub after: Option<String>,
    pub limit: Option<u16>,
    /// How long the server may hold the request while nothing is new. It may
    /// answer with an empty page sooner.
    pub wait_seconds: Option<u16>,
}

/// One committed revision. Its content is read separately.
#[derive(Debug, Serialize, Deserialize)]
pub struct Change {
    pub sequence: u64,
    pub entry_id: String,
    pub book_id: String,
    pub name: String,
    pub revision: EntryRevision,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Changes {
    pub items: Vec<Change>,
    /// What to send as `after` in the next request.
    pub next: String,
}
