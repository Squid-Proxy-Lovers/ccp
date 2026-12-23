// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

// Keep this list separate from plans. A classifier may suggest a write, but
// only an explicit request for one of these reads can reach the terminal.
#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Skill {
    Grants,
    Guidance,
    Shelves,
    Invitations,
    Workspaces,
}

impl Skill {
    pub(super) fn plan(self) -> Plan {
        match self {
            Self::Grants => Plan::Grants,
            Self::Guidance => Plan::Guidance,
            Self::Shelves => Plan::Shelves,
            Self::Invitations => Plan::Invitations,
            Self::Workspaces => Plan::Workspaces,
        }
    }
}

// Serde defaults a missing field to None. Explicit null must fail.
pub(super) fn present<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Option<Skill>, D::Error> {
    word(de).map(Some)
}

impl Request {
    pub(super) fn frame(&self, state: &State, binding: &Binding) -> Result<Vec<u8>, Error> {
        let frame = if let Some(skill) = self.skill {
            let instance = Uuid::parse_str(&state.identity.trust().instance_id)
                .map_err(|_id| Error::Unavailable)?;
            serde_json::json!({
                "provider": self.provider, "operation": self.operation, "topics": self.topics,
                "skill": skill, "instance_id": instance.to_string(),
                "workspace_id": binding.selected.map(|id| id.to_string()),
            })
        } else {
            serde_json::json!({
                "provider": self.provider, "operation": self.operation, "topics": self.topics
            })
        };
        serde_json::to_vec(&frame).map_err(|_encoding| Error::Unavailable)
    }
}
