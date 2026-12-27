// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Validate the whole format-1 envelope, including currently unused assets.
use super::{Artifact, Manifest, hex};
use anyhow::{Result, ensure};
use serde::de::{Deserialize, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use std::{collections::BTreeSet, fmt};

fn alphanumeric(c: u8) -> bool {
    c.is_ascii_lowercase() || c.is_ascii_digit()
}

fn platform(value: &str) -> bool {
    let Some((os, arch)) = value.split_once('-') else {
        return false;
    };
    os.starts_with(|c: char| c.is_ascii_lowercase())
        && os.bytes().all(alphanumeric)
        && arch
            .split(['-', '_'])
            .all(|part| !part.is_empty() && part.bytes().all(alphanumeric))
}

fn asset_name(value: &str) -> bool {
    value.split('.').all(|part| {
        part.bytes().next().is_some_and(alphanumeric)
            && part
                .bytes()
                .all(|c| alphanumeric(c) || matches!(c, b'-' | b'_'))
    })
}

fn known_asset(name: &str) -> bool {
    matches!(
        name,
        "ccp-client-windows-x86_64.exe" | "ccp-mcp.tar.gz" | "build-info.json"
    ) || matches!(
        name.strip_prefix("ccp-client-")
            .or_else(|| name.strip_prefix("ccp-server-")),
        Some("linux-x86_64" | "linux-aarch64" | "darwin-x86_64" | "darwin-aarch64")
    )
}

pub(super) fn decode(raw: &[u8]) -> Result<Manifest> {
    ensure!(raw.len() <= 64 * 1024, "oversized release manifest");
    // Maps and serde_json::Value discard repeated keys. Check before decoding,
    // including nested objects in opaque future metadata.
    serde_json::from_slice::<Unique>(raw)?;
    let manifest: Manifest = serde_json::from_slice(raw)?;
    let mut seen = BTreeSet::new();
    ensure!(
        manifest
            .platforms
            .iter()
            .all(|p| platform(p) && seen.insert(p)),
        "invalid or duplicate release platform"
    );
    Ok(manifest)
}

pub(super) fn select(manifest: Manifest, name: &str) -> Result<Artifact> {
    let mut selected = None;
    for (key, value) in manifest.artifacts {
        ensure!(asset_name(&key), "invalid release asset name");
        if !known_asset(&key) {
            continue;
        }
        let artifact: Artifact = serde_json::from_value(value)?;
        ensure!(
            (1..=256 * 1024 * 1024).contains(&artifact.size) && hex(&artifact.sha256, 64),
            "invalid release asset"
        );
        if key == name {
            selected = Some(artifact);
        }
    }
    selected.ok_or_else(|| anyhow::anyhow!("missing release asset"))
}

struct Unique;

impl<'de> Deserialize<'de> for Unique {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(Self)
    }
}

impl<'de> Visitor<'de> for Unique {
    type Value = Self;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("JSON without duplicate fields")
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<Self, M::Error> {
        let mut keys = BTreeSet::new();
        while let Some(key) = map.next_key::<String>()? {
            if !keys.insert(key) {
                return Err(M::Error::custom("duplicate release field"));
            }
            map.next_value::<Unique>()?;
        }
        Ok(self)
    }

    fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Self, S::Error> {
        while seq.next_element::<Unique>()?.is_some() {}
        Ok(self)
    }

    fn visit_bool<E>(self, _: bool) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_i64<E>(self, _: i64) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_u64<E>(self, _: u64) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_f64<E>(self, _: f64) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_str<E>(self, _: &str) -> Result<Self, E> {
        Ok(self)
    }
    fn visit_unit<E>(self) -> Result<Self, E> {
        Ok(self)
    }
}
