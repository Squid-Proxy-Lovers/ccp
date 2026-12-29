// SPDX-License-Identifier: AGPL-3.0-or-later

//! A single, explicitly confirmed brief. No conversation, workspace context
//! or action fields are part of this protocol.
use super::*;
use serde::de::{MapAccess, Visitor, value::MapAccessDeserializer};

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Role {
    Planner,
    Reviewer,
    Researcher,
    Analyst,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Task {
    #[serde(deserialize_with = "word")]
    role: Role,
    brief: String,
    confirmed: bool,
}

impl Task {
    pub(super) fn valid(&self) -> bool {
        self.confirmed
            && self.brief.len() <= 2000
            && self.brief.trim() == self.brief
            && chat::plain_text(&self.brief)
    }
}

// Deriving Deserialize for a struct also permits positional arrays. Require
// an object with named fields and preserve duplicate-field detection.
pub(super) fn task<'de, D: serde::Deserializer<'de>>(de: D) -> Result<Option<Task>, D::Error> {
    struct Object;

    impl<'de> Visitor<'de> for Object {
        type Value = Task;

        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a task object")
        }

        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Task, A::Error> {
            Task::deserialize(MapAccessDeserializer::new(map))
        }
    }

    de.deserialize_map(Object).map(Some)
}

pub(super) fn valid_answer(answer: &str) -> bool {
    answer.len() <= 6000 && chat::plain_text(answer)
}
