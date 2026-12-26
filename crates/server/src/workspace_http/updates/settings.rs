// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! The workspace lease and updater lock serialize changes for one instance.
use super::Mode;
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Read, Write},
    path::{Path, PathBuf},
};

const FILE_NAME: &str = "server-updates.json";
const MAX_BYTES: u64 = 1024;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Record {
    instance_id: String,
    mode: Mode,
}

pub(super) struct Settings {
    directory: PathBuf,
    instance_id: String,
    #[cfg(unix)]
    sync_parent: fn(&fs::File) -> std::io::Result<()>,
}

/// Once renamed, the file is visible even if syncing its directory fails.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Publication {
    Complete,
    SyncPending,
}

fn regular_file_exists(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            ensure!(meta.is_file(), "update settings must be a regular file");
            Ok(true)
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

impl Settings {
    pub(super) fn new(directory: &Path, instance_id: &str) -> Self {
        Self {
            directory: directory.into(),
            instance_id: instance_id.into(),
            #[cfg(unix)]
            sync_parent: fs::File::sync_all,
        }
    }

    pub(super) fn load(&self) -> Result<Mode> {
        let path = self.directory.join(FILE_NAME);
        if !regular_file_exists(&path)? {
            return Ok(Mode::Disabled);
        }
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        let file = options.open(path)?;
        ensure!(file.metadata()?.is_file(), "invalid update settings file");
        let mut bytes = Vec::new();
        file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
        ensure!(
            u64::try_from(bytes.len())? <= MAX_BYTES,
            "update settings too large"
        );
        let record: Record = serde_json::from_slice(&bytes)?;
        ensure!(
            record.instance_id == self.instance_id,
            "update settings belong to another instance"
        );
        Ok(record.mode)
    }

    pub(super) fn save(&self, mode: Mode) -> Result<Publication> {
        let path = self.directory.join(FILE_NAME);
        // An explicit save may repair malformed settings, but never replace a link.
        regular_file_exists(&path)?;
        let bytes = serde_json::to_vec(&Record {
            instance_id: self.instance_id.clone(),
            mode,
        })?;
        ensure!(
            u64::try_from(bytes.len())? <= MAX_BYTES,
            "update settings too large"
        );
        #[cfg(unix)]
        let directory = fs::File::open(&self.directory)?;
        let mut staged = tempfile::NamedTempFile::new_in(&self.directory)?;
        staged.write_all(&bytes)?;
        staged.as_file().sync_all()?;
        staged.persist(path)?;
        #[cfg(unix)]
        if let Err(error) = (self.sync_parent)(&directory) {
            eprintln!("Server update mode published but directory sync failed: {error}");
            return Ok(Publication::SyncPending);
        }
        Ok(Publication::Complete)
    }
}

#[cfg(test)]
mod tests;
