// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

const DAY: Duration = Duration::from_secs(86400);
const CHECK_ERROR: &str = "Could not check GitHub for a stable release. Try again later.";
const INSTALL_ERROR: &str =
    "Installation failed. Check the server log, GitHub CLI and directory permissions.";
const MANUAL: &str = "This release changes compatibility requirements. Follow the release notes and use the installer.";

struct Offer<T> {
    version: String,
    newer: bool,
    patch: bool,
    package: Option<T>,
}

trait Source {
    type Package;

    async fn check(&self) -> anyhow::Result<Offer<Self::Package>>;
    async fn install(&self, package: Self::Package) -> anyhow::Result<()>;
}

impl Source for Updates {
    type Package = Release;

    async fn check(&self) -> anyhow::Result<Offer<Release>> {
        let release = Release::latest().await?;
        let newer = release.available()?;
        let compatible = newer && release.compatible(Component::Server).await?;
        Ok(Offer {
            version: release.version(),
            newer,
            patch: release.is_patch()?,
            package: compatible.then_some(release),
        })
    }

    async fn install(&self, package: Release) -> anyhow::Result<()> {
        let target = self
            .target
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("installation disabled"))?;
        package.install(target).await
    }
}

impl Updates {
    pub(in crate::workspace_http) async fn run(&self) {
        self.serve(self).await;
    }

    async fn serve(&self, source: &impl Source) {
        let mut daily = interval(DAY);
        daily.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            // A due tick remains pending when an explicit job owns the status.
            // Run that job first, then give the schedule its turn.
            tokio::select! {
                biased;
                _ = self.wake.notified() => self.execute(source, false).await,
                _ = daily.tick() => {
                    if !self.schedule() {
                        // A request can win the mutex just after the wake poll.
                        if self.lock().is_ok_and(|status| status.mode == Mode::Automatic
                            && matches!(status.state, Phase::Checking | Phase::Installing)) {
                            daily.reset_immediately();
                        }
                        continue;
                    }
                    self.execute(source, true).await;
                },
            }
        }
    }

    fn schedule(&self) -> bool {
        let Ok(mut status) = self.lock() else {
            return false;
        };
        status.mode == Mode::Automatic && status.start(Action::Check {}).is_ok()
    }

    fn failed(&self, reason: &'static str, error: anyhow::Error) {
        eprintln!("Server update failed: {error:#}");
        if let Ok(mut status) = self.lock() {
            status.fail(reason);
        }
    }

    async fn execute(&self, source: &impl Source, automatic: bool) {
        if let Some(target) = &self.target {
            match target.changed() {
                Ok(false) => {}
                Ok(true) => {
                    if let Ok(mut status) = self.lock() {
                        status.latest = None;
                        status.available = false;
                        status.state = Phase::RestartRequired;
                    }
                    return;
                }
                Err(error) => {
                    return self.failed(
                        "Cannot inspect the server executable. Check the installation on the host.",
                        error,
                    );
                }
            }
        }
        let offer = match source.check().await {
            Ok(offer) => offer,
            Err(error) => return self.failed(CHECK_ERROR, error),
        };
        let version = offer.version;
        let requester = {
            let Ok(mut status) = self.lock() else { return };
            if offer.newer && offer.package.is_none() {
                status.latest = Some(version);
                status.available = false;
                status.error = Some(MANUAL);
                status.state = Phase::Idle;
                return;
            }
            if !status.found(version.clone(), offer.newer, automatic && offer.patch) {
                return;
            }
            status
                .requester
                .map_or_else(|| "automatic".to_owned(), |id| format!("admin key {id}"))
        };
        let Some(package) = offer.package else { return };
        eprintln!("Installing CCP server {version} ({requester})");
        if let Err(error) = source.install(package).await {
            return self.failed(INSTALL_ERROR, error);
        }
        eprintln!("Installed CCP server {version} ({requester}). Restart required.");
        if let Ok(mut status) = self.lock() {
            status.available = false;
            status.state = Phase::RestartRequired;
        }
    }
}

#[cfg(test)]
mod tests;
