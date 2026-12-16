// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Browser requests only queue work. No network or installation under a database job.
use super::{
    dispatch,
    request::Input,
    response::{self, Error, Reply},
};
use ccp_update::{CURRENT, Component, Release, Target};
use hyper::Method;
use serde::{Deserialize, Serialize};
use std::{sync::Mutex, time::Duration};
use tokio::{
    sync::Notify,
    time::{MissedTickBehavior, interval},
};

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
enum Mode {
    Disabled,
    Manual,
    Automatic,
}

#[derive(Serialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Idle,
    Checking,
    Installing,
    Failed,
    RestartRequired,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
enum Action {
    Check {},
    Install { version: String },
}

#[derive(Serialize)]
struct Status {
    current: &'static str,
    mode: Mode,
    latest: Option<String>,
    available: bool,
    state: Phase,
    error: Option<&'static str>,
}

impl Status {
    fn new(mode: Mode) -> Self {
        Self {
            current: CURRENT,
            mode,
            latest: None,
            available: false,
            state: Phase::Idle,
            error: None,
        }
    }

    fn start(&mut self, action: Action) -> Result<(), Error> {
        if !matches!(self.state, Phase::Idle | Phase::Failed) {
            return Err(Error::Conflict);
        }
        self.state = match action {
            Action::Check {} => {
                self.available = false;
                self.latest = None;
                Phase::Checking
            }
            Action::Install { version } => {
                if self.mode == Mode::Disabled {
                    return Err(Error::Forbidden);
                }
                if !self.available || self.latest.as_ref() != Some(&version) {
                    return Err(Error::Conflict);
                }
                Phase::Installing
            }
        };
        self.error = None;
        Ok(())
    }

    fn found(&mut self, version: String, available: bool, automatic_patch: bool) -> bool {
        let confirmed = self.state == Phase::Installing;
        if confirmed && (self.latest.as_ref() != Some(&version) || !available) {
            self.fail("The latest release changed. Check again before installing.");
            return false;
        }
        self.latest = Some(version);
        self.available = available;
        if available && (confirmed || (self.mode == Mode::Automatic && automatic_patch)) {
            self.state = Phase::Installing;
            true
        } else {
            self.state = Phase::Idle;
            false
        }
    }

    fn fail(&mut self, message: &'static str) {
        self.state = Phase::Failed;
        self.error = Some(message);
        self.available = false;
        self.latest = None;
    }
}

pub(super) struct Updates {
    status: Mutex<Status>,
    wake: Notify,
    target: Option<Target>,
}

impl Updates {
    pub(super) fn new() -> Self {
        let requested = match std::env::var("CCP_SERVER_UPDATES").as_deref() {
            Ok("automatic") => Mode::Automatic,
            Ok("manual") => Mode::Manual,
            _ => Mode::Disabled,
        };
        let target = if requested == Mode::Disabled {
            None
        } else {
            Target::current(Component::Server)
                .map_err(|error| {
                    eprintln!("Server update installation disabled: {error}");
                    error
                })
                .ok()
        };
        let mode = if target.is_some() {
            requested
        } else {
            Mode::Disabled
        };
        Self {
            status: Mutex::new(Status::new(mode)),
            wake: Notify::new(),
            target,
        }
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Status>, Error> {
        self.status.lock().map_err(|_poisoned| Error::Unavailable)
    }

    pub(super) fn request(&self, input: &Input) -> Result<Reply, Error> {
        let mut status = self.lock()?;
        if input.method == Method::POST {
            status.start(dispatch::decode(&input.body)?)?;
            self.wake.notify_one();
        }
        response::success(&*status)
    }

    pub(super) async fn run(&self) -> anyhow::Result<()> {
        let mut daily = interval(Duration::from_secs(86400));
        daily.set_missed_tick_behavior(MissedTickBehavior::Skip);
        loop {
            let automatic = tokio::select! {
                _ = self.wake.notified() => false,
                _ = daily.tick() => true,
            };
            if automatic {
                let Ok(mut status) = self.lock() else {
                    continue;
                };
                if status.mode != Mode::Automatic || status.start(Action::Check {}).is_err() {
                    continue;
                }
            }
            if let Err(error) = self.execute(automatic).await {
                eprintln!("Server update failed: {error}");
                if let Ok(mut status) = self.lock() {
                    let reason = if status.state == Phase::Installing {
                        "Installation failed. Check GitHub CLI, release compatibility and file permissions on the server."
                    } else {
                        "Could not check GitHub for a stable release. Try again later."
                    };
                    status.fail(reason);
                }
            }
        }
    }

    async fn execute(&self, automatic: bool) -> anyhow::Result<()> {
        let release = Release::latest().await?;
        let install = self
            .status
            .lock()
            .map_err(|_poisoned| anyhow::anyhow!("update state unavailable"))?
            .found(
                release.version(),
                release.available()?,
                automatic && release.is_patch()?,
            );
        if install {
            let target = self
                .target
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("installation disabled"))?;
            release.install(target).await?;
            if let Ok(mut status) = self.lock() {
                status.available = false;
                status.state = Phase::RestartRequired;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
