// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use anyhow::{Context, ensure};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const DRAFT: &str = "Guidance draft";
pub(super) const NOTE: &str = "Guidance remains a draft in the first book. A workspace owner must review and publish it separately.";
const MAX_PLAN: usize = 512 * 1024;
pub(super) type Variables = BTreeMap<String, String>;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Manifest {
    pub name: String,
    pub version: u32,
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variables: Vec<Variable>,
    #[serde(default)]
    pub labels: Vec<String>,
    pub shelves: Vec<Shelf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    guidance: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Variable {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    default: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Shelf {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub books: Vec<Book>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Book {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub seed_entries: Vec<Seed>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Seed {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub text: String,
    #[serde(default)]
    pub labels: Vec<String>,
}

pub(super) fn parse(text: &str) -> anyhow::Result<Manifest> {
    serde_json::from_str(text).map_err(|e| {
        anyhow::anyhow!(
            "invalid template manifest at line {}, column {}",
            e.line(),
            e.column()
        )
    })
}

pub(super) fn builtins() -> anyhow::Result<Vec<Manifest>> {
    [
        include_str!("builtins/hill-climbing.json"),
        include_str!("builtins/code-review.json"),
        include_str!("builtins/research-handoff.json"),
    ]
    .into_iter()
    .map(parse)
    .collect()
}

pub(super) fn builtin(name: &str) -> anyhow::Result<Manifest> {
    builtins()?
        .into_iter()
        .find(|item| item.name == name)
        .context("unknown template name, see workspace template list")
}

impl Manifest {
    /// Fully validate before opening a profile. A draft goes through the same
    /// name collision checks and durable writes as every other seed.
    pub(super) fn render(
        &mut self,
        vars: Variables,
        shelf_name: Option<String>,
    ) -> anyhow::Result<Option<&'static str>> {
        ensure!(self.version == 1, "unsupported template version");
        ensure!(plain(&self.name, 256), "invalid template name");
        ensure!(!self.shelves.is_empty(), "template needs a shelf");
        ensure!(
            shelf_name.is_none() || self.shelves.len() == 1,
            "--shelf-name requires one shelf"
        );
        let mut render = Renderer::new(std::mem::take(&mut self.variables), vars)?;
        render.field(&mut self.description, 4096)?;
        render.labels(&mut self.labels)?;
        let mut guidance = self.guidance.take();
        let note = guidance.as_ref().map(|_| NOTE);
        if let Some(text) = &mut guidance {
            render.field(text, 8192)?;
            ensure!(!text.trim().is_empty(), "empty guidance draft");
        }
        let mut names = BTreeSet::new();
        for shelf in &mut self.shelves {
            ensure!(!shelf.books.is_empty(), "each shelf needs a book");
            if let Some(name) = &shelf_name {
                shelf.name.clone_from(name);
            } else {
                render.field(&mut shelf.name, 256)?;
            }
            render.node(&mut shelf.name, &mut shelf.description, &mut names)?;
            let mut books = BTreeSet::new();
            for book in &mut shelf.books {
                render.field(&mut book.name, 256)?;
                render.node(&mut book.name, &mut book.description, &mut books)?;
                render.seeds(book, guidance.take())?;
            }
        }
        ensure!(
            serde_json::to_vec(self)?.len() <= MAX_PLAN,
            "encoded template plan exceeds 512 KiB"
        );
        Ok(note)
    }
}

fn plain(value: &str, max: usize) -> bool {
    !value.trim().is_empty() && value.len() <= max && !value.chars().any(char::is_control)
}

struct Renderer {
    values: Variables,
    bytes_left: usize,
    steps_left: usize,
}

impl Renderer {
    fn new(declarations: Vec<Variable>, mut input: Variables) -> anyhow::Result<Self> {
        let mut values = Variables::new();
        for var in declarations {
            let key = var.name;
            ensure!(
                !key.is_empty()
                    && key.len() <= 64
                    && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'),
                "invalid template variable name"
            );
            let value = input
                .remove(&key)
                .or(var.default)
                .with_context(|| format!("missing template variable {key}"))?;
            ensure!(!value.trim().is_empty(), "empty template variable {key}");
            ensure!(
                values.insert(key, value).is_none(),
                "duplicate variable declaration"
            );
        }
        ensure!(input.is_empty(), "unknown template variable");
        Ok(Self {
            values,
            bytes_left: MAX_PLAN,
            steps_left: 256,
        })
    }

    // Never interpret a supplied value as another placeholder. Bound each
    // expansion as it happens, even with many copies of a large variable.
    fn field(&mut self, field: &mut String, max: usize) -> anyhow::Result<()> {
        let mut out = String::new();
        let mut rest = field.as_str();
        while let Some((head, tail)) = rest.split_once("{{") {
            ensure!(!head.contains("}}"), "unmatched template delimiter");
            let (key, suffix) = tail
                .split_once("}}")
                .context("unclosed template variable")?;
            let value = self
                .values
                .get(key)
                .context("undeclared template variable")?;
            ensure!(
                out.len() + head.len() + value.len() <= max,
                "expanded template field exceeds {max} bytes"
            );
            out.push_str(head);
            out.push_str(value);
            rest = suffix;
        }
        ensure!(!rest.contains("}}"), "unmatched template delimiter");
        ensure!(
            out.len() + rest.len() <= max,
            "expanded template field exceeds {max} bytes"
        );
        out.push_str(rest);
        self.bytes_left = self
            .bytes_left
            .checked_sub(out.len())
            .context("template plan exceeds 512 KiB")?;
        *field = out;
        Ok(())
    }

    fn node(
        &mut self,
        name: &mut String,
        description: &mut String,
        siblings: &mut BTreeSet<String>,
    ) -> anyhow::Result<()> {
        self.steps_left = self
            .steps_left
            .checked_sub(1)
            .context("template exceeds 256 steps")?;
        *name = name.trim().to_owned();
        ensure!(plain(name, 256), "invalid template node name");
        ensure!(
            siblings.insert(name.clone()),
            "duplicate template name under the same parent"
        );
        self.field(description, 4096)
    }

    fn labels(&mut self, labels: &mut [String]) -> anyhow::Result<()> {
        ensure!(labels.len() <= 32, "too many template labels");
        let mut seen = BTreeSet::new();
        for label in labels {
            self.field(label, 128)?;
            ensure!(
                plain(label, 128) && seen.insert(label.as_str()),
                "invalid or duplicate template label"
            );
        }
        Ok(())
    }

    fn seeds(&mut self, book: &mut Book, guidance: Option<String>) -> anyhow::Result<()> {
        let mut names = BTreeSet::new();
        for seed in &mut book.seed_entries {
            self.field(&mut seed.name, 256)?;
            self.node(&mut seed.name, &mut seed.description, &mut names)?;
            self.field(&mut seed.text, 256 * 1024)?;
            self.labels(&mut seed.labels)?;
        }
        if let Some(text) = guidance {
            let mut draft = Seed {
                name: DRAFT.into(),
                description: NOTE.into(),
                text,
                labels: vec![],
            };
            self.node(&mut draft.name, &mut draft.description, &mut names)?;
            book.seed_entries.push(draft);
        }
        Ok(())
    }
}
