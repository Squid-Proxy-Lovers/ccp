// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Mirror the stable publisher policy in the managed release verifier.
mod metadata;

use super::{CLIENT_PROFILE, REPO, Release, SERVER_SCHEMA};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, process::Stdio, time::Duration};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    format: u32,
    repository: String,
    source_sha: String,
    package_version: String,
    platforms: Vec<String>,
    contracts: Contracts,
    artifacts: BTreeMap<String, serde_json::Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Contracts {
    native_wire: u32,
    workspace_api: u32,
    client_profile_read_min: u32,
    client_profile_write: u32,
    server_schema_write: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Artifact {
    pub size: usize,
    sha256: String,
}

impl Artifact {
    pub fn verify(&self, bytes: &[u8]) -> Result<()> {
        ensure!(
            bytes.len() == self.size && format!("{:x}", Sha256::digest(bytes)) == self.sha256,
            "release binary does not match the signed manifest"
        );
        Ok(())
    }
}

fn hex(value: &str, size: usize) -> bool {
    value.len() == size
        && value
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
}

pub(super) fn compatible(raw: &[u8], version: &str, name: &str) -> Result<bool> {
    Ok(inspect(raw, version, name)?.2)
}

fn parse(raw: &[u8], version: &str, name: &str) -> Result<(String, Artifact)> {
    let (sha, artifact, compatible) = inspect(raw, version, name)?;
    ensure!(
        compatible,
        "release contracts changed. See When an update is refused in docs/install.md"
    );
    Ok((sha, artifact))
}

fn inspect(raw: &[u8], version: &str, name: &str) -> Result<(String, Artifact, bool)> {
    let manifest = metadata::decode(raw)?;
    let platform = name
        .strip_prefix("ccp-client-")
        .or_else(|| name.strip_prefix("ccp-server-"))
        .context("unexpected executable name")?;
    ensure!(
        manifest.format == 1
            && manifest.repository == REPO
            && manifest.package_version == version
            && hex(&manifest.source_sha, 40)
            && manifest.platforms.iter().any(|p| p == platform),
        "unexpected release identity or platform"
    );
    let c = &manifest.contracts;
    // Standalone updates cannot migrate server data or inspect every client profile.
    let compatible = c.native_wire == protocol::PROTOCOL_VERSION
        && c.workspace_api == protocol::workspace::API_VERSION
        && (c.client_profile_read_min, c.client_profile_write) == CLIENT_PROFILE
        && c.server_schema_write == SERVER_SCHEMA;
    let sha = manifest.source_sha.clone();
    Ok((sha, metadata::select(manifest, name)?, compatible))
}

pub(super) async fn verified(release: &Release, name: &str) -> Result<Artifact> {
    let raw = release.asset("ccp-release.json", 64 * 1024).await?;
    let (sha, artifact) = parse(&raw, &release.version(), name)?;
    let bundle = release
        .asset("ccp-provenance.json", 4 * 1024 * 1024)
        .await?;
    let stage = tokio::task::spawn_blocking(move || stage_files(&raw, &bundle)).await??;
    verify_attestation(stage, &release.version(), &sha).await?;
    Ok(artifact)
}

fn stage_files(raw: &[u8], bundle: &[u8]) -> Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix("ccp-provenance-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let stage = builder.tempdir()?;
    let manifest = stage.path().join("ccp-release.json");
    let provenance = stage.path().join("ccp-provenance.json");
    fs::write(&manifest, raw)?;
    fs::write(&provenance, bundle)?;
    Ok(stage)
}

async fn verify_attestation(stage: tempfile::TempDir, version: &str, sha: &str) -> Result<()> {
    let manifest = stage.path().join("ccp-release.json");
    let provenance = stage.path().join("ccp-provenance.json");
    let source = format!("refs/tags/v{version}");
    let identity = format!("https://github.com/{REPO}/.github/workflows/ci.yml@{source}");
    let mut command = tokio::process::Command::new("gh");
    command
        .args(["attestation", "verify"])
        .arg(manifest)
        .arg("--bundle")
        .arg(provenance)
        .args([
            "--hostname",
            "github.com",
            "--repo",
            REPO,
            "--cert-identity",
            &identity,
            "--cert-oidc-issuer",
            "https://token.actions.githubusercontent.com",
            "--source-ref",
            &source,
            "--source-digest",
            sha,
            "--signer-digest",
            sha,
            "--deny-self-hosted-runners",
        ])
        .env("GH_PROMPT_DISABLED", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = command
        .spawn()
        .context("GitHub CLI (gh) is required for provenance verification")?;
    let stderr = child
        .stderr
        .take()
        .context("cannot read verifier diagnostics")?;
    let (status, diagnostic) = tokio::time::timeout(Duration::from_secs(60), async {
        let diagnostic = diagnostics(stderr).await?;
        std::io::Result::Ok((child.wait().await?, diagnostic))
    })
    .await
    .context("GitHub CLI provenance verification timed out")??;
    ensure!(
        status.success(),
        "GitHub CLI could not verify official release provenance ({status}): {diagnostic}"
    );
    Ok(())
}

async fn diagnostics(
    mut reader: impl tokio::io::AsyncRead + Unpin,
) -> std::io::Result<&'static str> {
    use tokio::io::AsyncReadExt;
    // Drain without retaining arbitrary verifier output or logging local credentials.
    let mut prefix = Vec::new();
    (&mut reader).take(4096).read_to_end(&mut prefix).await?;
    tokio::io::copy(&mut reader, &mut tokio::io::sink()).await?;
    let message = String::from_utf8_lossy(&prefix).to_ascii_lowercase();
    Ok(if message.contains("unknown flag") {
        "upgrade gh to a version supporting attestation policy flags"
    } else if message.contains("sigstore verifier") || message.contains("trust root") {
        "check Sigstore trust root and cache access"
    } else if message.contains("digest") || message.contains("certificate") {
        "check the release digest and signing identity"
    } else if message.contains("timeout") || message.contains("connection") {
        "check network access"
    } else {
        "verify the release manually as described in docs/client-release-bundles.md"
    })
}

#[cfg(test)]
mod tests;
