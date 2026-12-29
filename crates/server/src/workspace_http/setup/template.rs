// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::setup_templates::{Manifest, Variables, builtin};
use serde::de::{MapAccess, Visitor, value::MapAccessDeserializer};
use serde::{Deserialize, Deserializer};
use std::fmt;

use super::Error;

// Preview and claim select the same built-in. Never accept a caller-supplied
// manifest, rendered plan or file path on these first-boot endpoints.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Template {
    name: String,
    #[serde(default, deserialize_with = "variables")]
    variables: Variables,
}

impl Template {
    pub(super) fn render(self) -> Result<Manifest, Error> {
        render(&self.name, self.variables)
    }
}

// Setup and workspace management both render only the server's built-ins.
pub(in crate::workspace_http) fn render(
    name: &str,
    variables: Variables,
) -> Result<Manifest, Error> {
    let mut plan = builtin(name).map_err(|_unknown| Error::BadRequest)?;
    let _note = plan
        .render(variables, None)
        .map_err(|_invalid| Error::BadRequest)?;
    Ok(plan)
}

// Omission means an empty workspace. Reject null and positional arrays for
// the nested field, just as the outer request requires a JSON object.
pub(super) fn present<'de, D: Deserializer<'de>>(de: D) -> Result<Option<Template>, D::Error> {
    struct Object;

    impl<'de> Visitor<'de> for Object {
        type Value = Template;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a template selection object")
        }

        fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Template, A::Error> {
            Template::deserialize(MapAccessDeserializer::new(map))
        }
    }

    de.deserialize_map(Object).map(Some)
}

// An ordinary map deserializer silently accepts duplicate keys, so two
// clients could disagree about which value the preview represents.
pub(in crate::workspace_http) fn variables<'de, D: Deserializer<'de>>(
    de: D,
) -> Result<Variables, D::Error> {
    struct Unique;

    impl<'de> Visitor<'de> for Unique {
        type Value = Variables;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a map of unique variable names to strings")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Variables, A::Error> {
            let mut vars = Variables::new();
            while let Some((name, value)) = map.next_entry()? {
                if vars.insert(name, value).is_some() {
                    return Err(serde::de::Error::custom("duplicate template variable"));
                }
            }
            Ok(vars)
        }
    }

    de.deserialize_map(Unique)
}
