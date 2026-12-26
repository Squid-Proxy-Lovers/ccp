// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Stable updates for standalone CCP executables.
use anyhow::{Context, Result, ensure};
use semver::Version;
use serde::Deserialize;
use std::time::Duration;

mod install;
mod manifest;
pub use install::Target;

const REPO: &str = "Squid-Proxy-Lovers/ccp";
// Contract changes require reviewing standalone upgrade compatibility. The owning
// crates test these values against their storage implementations.
pub const CLIENT_PROFILE: (u32, u32) = (1, 5);
pub const SERVER_SCHEMA: u32 = 28;
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Component {
    Client,
    Server,
}

impl Component {
    fn name(self) -> &'static str {
        match self {
            Self::Client => "ccp-client",
            Self::Server => "ccp-server",
        }
    }
}

#[derive(Deserialize)]
struct Listing {
    tag_name: String,
    prerelease: bool,
    draft: bool,
}

/// A stable release discovered on the official repository.
pub struct Release {
    version: Version,
}

fn select(current: &Version, listings: impl IntoIterator<Item = Listing>) -> Result<Release> {
    listings
        .into_iter()
        .filter_map(|item| Release::parse(item).ok())
        .max_by(|a, b| (a.patch_for(current), &a.version).cmp(&(b.patch_for(current), &b.version)))
        .context("no stable release found")
}

impl Release {
    fn parse(listing: Listing) -> Result<Self> {
        let version = Version::parse(listing.tag_name.strip_prefix('v').context("invalid tag")?)?;
        ensure!(
            !listing.draft
                && !listing.prerelease
                && version.pre.is_empty()
                && version.build.is_empty(),
            "expected a stable release"
        );
        Ok(Self { version })
    }

    pub async fn latest() -> Result<Self> {
        let base = format!("https://api.github.com/repos/{REPO}/releases");
        // A newly published backport can move GitHub's latest pointer.
        // Include that pointer even when nightlies fill the recent pages.
        let mut listings = vec![serde_json::from_slice::<Listing>(
            &download(&format!("{base}/latest"), 1024 * 1024).await?,
        )?];
        for page in 1..=2 {
            let url = format!("{base}?per_page=50&page={page}");
            let items: Vec<Listing> =
                serde_json::from_slice(&download(&url, 4 * 1024 * 1024).await?)?;
            let count = items.len();
            listings.extend(items);
            if count < 50 {
                break;
            }
        }
        select(&Version::parse(CURRENT)?, listings)
    }

    pub fn version(&self) -> String {
        self.version.to_string()
    }

    pub fn available(&self) -> Result<bool> {
        Ok(self.version > Version::parse(CURRENT)?)
    }

    pub fn is_patch(&self) -> Result<bool> {
        Ok(self.patch_for(&Version::parse(CURRENT)?))
    }

    fn patch_for(&self, current: &Version) -> bool {
        self.version.major == current.major
            && self.version.minor == current.minor
            && self.version > *current
            && current.pre.is_empty()
    }

    fn allowed(&self, component: Component, current: &Version) -> bool {
        // The manifest cannot establish CLI compatibility with a separately
        // installed MCP bridge across release series.
        self.version > *current && (component == Component::Server || self.patch_for(current))
    }

    /// Advisory preflight only. Installation fetches and verifies the signed release again.
    pub async fn compatible(&self, component: Component) -> Result<bool> {
        if !self.allowed(component, &Version::parse(CURRENT)?) {
            return Ok(false);
        }
        let Ok(name) = component.asset_name() else {
            return Ok(false);
        };
        let raw = self.asset("ccp-release.json", 64 * 1024).await?;
        manifest::compatible(&raw, &self.version(), &name)
    }

    async fn asset(&self, name: &str, limit: usize) -> Result<Vec<u8>> {
        let url = format!(
            "https://github.com/{REPO}/releases/download/v{}/{name}",
            self.version
        );
        download(&url, limit)
            .await
            .with_context(|| format!("could not download {name}"))
    }

    pub async fn install(&self, target: &Target) -> Result<()> {
        ensure!(
            self.allowed(target.component, &Version::parse(CURRENT)?),
            "refusing downgrade, reinstall or cross-series client update"
        );
        target.preflight()?;
        let name = target.component.asset_name()?;
        let artifact = manifest::verified(self, &name).await?;
        let bytes = self.asset(&name, artifact.size).await?;
        let destination = target.clone();
        let staged = tokio::task::spawn_blocking(move || {
            artifact.verify(&bytes)?;
            destination.stage(&bytes)
        })
        .await??;
        // A blocking job can outlive server shutdown. Only the live update
        // future may publish, so a cancelled job drops its temporary file.
        target.publish(staged)
    }
}

async fn download(url: &str, limit: usize) -> Result<Vec<u8>> {
    let client = reqwest::Client::builder()
        .https_only(true)
        .user_agent(concat!("ccp-update/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .timeout(Duration::from_secs(90 + u64::try_from(limit)? / 65536))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() < 4
                && matches!(
                    attempt.url().host_str(),
                    Some(
                        "github.com"
                            | "release-assets.githubusercontent.com"
                            | "objects.githubusercontent.com"
                    )
                )
            {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()?;
    let mut response = client.get(url).send().await?;
    ensure!(
        response.status() == reqwest::StatusCode::OK,
        "GitHub returned {}",
        response.status()
    );
    let mut body = Vec::new();
    while let Some(part) = response.chunk().await? {
        ensure!(
            part.len() <= limit.saturating_sub(body.len()),
            "oversized release download"
        );
        body.extend_from_slice(&part);
    }
    Ok(body)
}

pub async fn run_cli(component: Component, check: bool) -> Result<()> {
    let target = (!check).then(|| Target::current(component)).transpose()?;
    let latest = Release::latest()
        .await
        .context("cannot check the latest stable CCP release")?;
    println!(
        "{} {CURRENT} (selected stable {})",
        component.name(),
        latest.version()
    );
    if !latest.available()? {
        println!("No newer stable release.");
    } else if !latest.compatible(component).await? {
        let message = "Manual upgrade required. Review the release notes and use the matching installer for the client and MCP bridge or server.";
        ensure!(check, "{message}");
        println!("{message}");
    } else if let Some(target) = target {
        latest.install(&target).await?;
        println!("Installed {} {}.", component.name(), latest.version());
        if component == Component::Server {
            println!("Restart any running server to use the new version.");
        } else {
            println!(
                "MCP packages were not changed. Rerun the client installer to update the bridge."
            );
        }
    } else {
        println!("Update available.");
    }
    Ok(())
}

#[cfg(test)]
mod tests;
