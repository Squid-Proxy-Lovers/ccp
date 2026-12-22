// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Mode changes are local. Release checks and installs run on the update worker.
use super::{
    dispatch,
    request::Input,
    response::{self, Error, Reply},
};
use ccp_update::{CURRENT, Component, Release, Target};
use hyper::Method;
use uuid::Uuid;

mod settings;
mod worker;
use serde::{Deserialize, Serialize};
use settings::Settings;
use std::{path::Path, sync::Mutex, time::Duration};
use tokio::{
    sync::Notify,
    time::{MissedTickBehavior, interval},
};

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq, Debug)]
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
    SetMode { mode: Mode, expected_mode: Mode },
}

#[derive(Serialize)]
struct Status {
    #[serde(skip)]
    requester: Option<Uuid>,
    current: &'static str,
    mode: Mode,
    mode_editable: bool,
    latest: Option<String>,
    available: bool,
    state: Phase,
    error: Option<&'static str>,
}

impl Status {
    fn new(mode: Mode, mode_editable: bool) -> Self {
        Self {
            requester: None,
            current: CURRENT,
            mode,
            mode_editable,
            latest: None,
            available: false,
            state: Phase::Idle,
            error: None,
        }
    }

    fn ensure_idle(&self) -> Result<(), Error> {
        if matches!(self.state, Phase::Idle | Phase::Failed) {
            Ok(())
        } else {
            Err(Error::Conflict)
        }
    }

    fn check(&mut self) -> Result<(), Error> {
        self.ensure_idle()?;
        self.available = false;
        self.latest = None;
        self.state = Phase::Checking;
        self.requester = None;
        self.error = None;
        Ok(())
    }

    fn install(&mut self, version: &str) -> Result<(), Error> {
        self.ensure_idle()?;
        if self.mode == Mode::Disabled {
            return Err(Error::Forbidden);
        }
        if !self.available || self.latest.as_deref() != Some(version) {
            return Err(Error::Conflict);
        }
        self.state = Phase::Installing;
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
    settings: Settings,
}

impl Updates {
    pub(super) fn new(directory: &Path, instance_id: &str) -> Self {
        let settings = Settings::new(directory, instance_id);
        let requested = settings.load().unwrap_or_else(|error| {
            eprintln!("Cannot load update mode, using check only: {error:#}");
            Mode::Disabled
        });
        // Capture the executable at startup even in check-only mode. A later
        // mode change must not silently adopt a replacement executable.
        let target = Target::current(Component::Server)
            .inspect_err(|error| {
                if requested != Mode::Disabled {
                    eprintln!("Server update installation disabled: {error}");
                }
            })
            .ok();
        let mode = if target.is_some() {
            requested
        } else {
            Mode::Disabled
        };
        Self {
            status: Mutex::new(Status::new(mode, target.is_some())),
            wake: Notify::new(),
            target,
            settings,
        }
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Status>, Error> {
        self.status.lock().map_err(|_poisoned| Error::Unavailable)
    }

    fn set_mode(
        &self,
        status: &mut Status,
        mode: Mode,
        expected: Mode,
        requester: Uuid,
    ) -> Result<(), Error> {
        status.ensure_idle()?;
        if status.mode != expected {
            return Err(Error::Conflict);
        }
        if status.mode == mode {
            return Ok(());
        }
        if !status.mode_editable && mode != Mode::Disabled {
            return Err(Error::Forbidden);
        }
        // Serialize the compare, durable write and publication with the
        // scheduler, without queuing a check or disturbing the current offer.
        self.settings.save(mode).map_err(|error| {
            eprintln!("Cannot save server update mode: {error:#}");
            Error::Unavailable
        })?;
        status.mode = mode;
        eprintln!(
            "Changed server update mode from {expected:?} to {mode:?} (admin key {requester})"
        );
        Ok(())
    }

    pub(super) fn request(&self, input: &Input, requester: Uuid) -> Result<Reply, Error> {
        let mut status = self.lock()?;
        if input.method == Method::POST {
            match dispatch::decode(&input.body)? {
                Action::SetMode {
                    mode,
                    expected_mode,
                } => {
                    self.set_mode(&mut status, mode, expected_mode, requester)?;
                    return response::success(&*status);
                }
                Action::Check {} => status.check()?,
                Action::Install { version } => status.install(&version)?,
            }
            status.requester = Some(requester);
            self.wake.notify_one();
        }
        response::success(&*status)
    }
}

#[cfg(test)]
mod tests;
