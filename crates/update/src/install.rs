// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::Component;
#[cfg(unix)]
use anyhow::Context;
use anyhow::{Result, ensure};
use std::{
    fs,
    path::{Path, PathBuf},
};
use tempfile::TempPath;

/// Capture the executable identity at startup, before waiting for a scheduled check.
#[derive(Clone)]
pub struct Target {
    pub(super) component: Component,
    #[cfg(unix)]
    path: PathBuf,
    #[cfg(unix)]
    identity: Identity,
}

#[cfg(unix)]
#[derive(Clone, PartialEq)]
struct Identity {
    device: u64,
    inode: u64,
    modified: std::time::SystemTime,
    mode: u32,
    owner: u32,
    group: u32,
}

#[cfg(unix)]
fn identity(metadata: fs::Metadata) -> Result<Identity> {
    use std::os::unix::fs::MetadataExt;
    ensure!(
        metadata.is_file() && metadata.nlink() == 1 && metadata.mode() & 0o6022 == 0,
        "expected a regular, single-link executable without special privileges or shared write access"
    );
    Ok(Identity {
        device: metadata.dev(),
        inode: metadata.ino(),
        modified: metadata.modified()?,
        mode: metadata.mode() & 0o777,
        owner: metadata.uid(),
        group: metadata.gid(),
    })
}

fn require_stable(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path.with_file_name("ccp-nightly.json")) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
        Ok(_) => anyhow::bail!("nightly install detected; use the nightly installer"),
    }
}

impl Component {
    pub(super) fn asset_name(&self) -> Result<String> {
        let os = match std::env::consts::OS {
            "linux" => "linux",
            "macos" => "darwin",
            _ => anyhow::bail!("unsupported update operating system"),
        };
        let arch = std::env::consts::ARCH;
        ensure!(
            matches!(arch, "aarch64" | "x86_64"),
            "unsupported update architecture"
        );
        Ok(format!("{}-{os}-{arch}", self.name()))
    }
}

impl Target {
    pub fn current(component: Component) -> Result<Self> {
        ensure!(
            option_env!("CCP_NIGHTLY_BUILD") != Some("true"),
            "nightly build detected; use the nightly installer"
        );
        Self::capture(component, fs::canonicalize(std::env::current_exe()?)?)
    }

    fn capture(component: Component, path: PathBuf) -> Result<Self> {
        ensure!(
            path.file_name().and_then(|n| n.to_str()) == Some(component.name()),
            "self-update requires a standalone {} install on Linux or macOS; use the original installer or manager",
            component.name()
        );
        require_stable(&path)?;
        #[cfg(unix)]
        let identity = identity(fs::symlink_metadata(&path)?)?;
        let target = Self {
            component,
            #[cfg(unix)]
            path,
            #[cfg(unix)]
            identity,
        };
        target.component.asset_name()?;
        target.preflight()?;
        Ok(target)
    }

    /// A running server may have been upgraded by a separate CLI process.
    pub fn changed(&self) -> Result<bool> {
        #[cfg(unix)]
        return Ok(identity(fs::symlink_metadata(&self.path)?)? != self.identity);
        #[cfg(not(unix))]
        anyhow::bail!("unsupported update operating system")
    }

    pub(super) fn preflight(&self) -> Result<()> {
        ensure!(
            !self.changed()?,
            "executable changed since launch; restart and check again"
        );
        #[cfg(unix)]
        {
            require_stable(&self.path)?;
            drop(self.temporary()?);
        }
        Ok(())
    }

    #[cfg(unix)]
    fn temporary(&self) -> Result<tempfile::NamedTempFile> {
        use std::os::unix::fs::MetadataExt;
        let dir = self.path.parent().context("missing binary directory")?;
        let staged = tempfile::NamedTempFile::new_in(dir)
            .context("cannot stage update beside executable; check directory permissions")?;
        let meta = staged.as_file().metadata()?;
        ensure!(
            meta.uid() == self.identity.owner && meta.gid() == self.identity.group,
            "update would change executable ownership"
        );
        Ok(staged)
    }

    #[cfg(unix)]
    pub(super) fn stage(&self, bytes: &[u8]) -> Result<TempPath> {
        use std::{io::Write, os::unix::fs::PermissionsExt};
        let mut staged = self.temporary()?;
        staged.write_all(bytes)?;
        staged
            .as_file()
            .set_permissions(fs::Permissions::from_mode(self.identity.mode))?;
        staged.as_file().sync_all()?;
        Ok(staged.into_temp_path())
    }

    #[cfg(unix)]
    pub(super) fn publish(&self, staged: TempPath) -> Result<()> {
        ensure!(
            identity(fs::symlink_metadata(&self.path)?)? == self.identity,
            "executable changed since launch; restart and check again"
        );
        let original = fs::File::open(&self.path)?;
        original
            .try_lock()
            .context("another update is in progress")?;
        ensure!(
            identity(original.metadata()?)? == self.identity
                && identity(fs::symlink_metadata(&self.path)?)? == self.identity,
            "executable changed since launch; restart and check again"
        );
        require_stable(&self.path)?;
        staged
            .persist(&self.path)
            .context("could not replace executable")?;
        Ok(())
    }

    #[cfg(not(unix))]
    pub(super) fn stage(&self, _bytes: &[u8]) -> Result<TempPath> {
        anyhow::bail!("self-update requires Linux or macOS")
    }

    #[cfg(not(unix))]
    pub(super) fn publish(&self, _staged: TempPath) -> Result<()> {
        anyhow::bail!("self-update requires Linux or macOS")
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    impl Target {
        fn replace(&self, bytes: &[u8]) -> Result<()> {
            self.publish(self.stage(bytes)?)
        }
    }

    #[test]
    fn cancelled_staging_leaves_the_running_executable_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ccp-server");
        fs::write(&path, b"original").unwrap();
        let target = Target::capture(Component::Server, path.clone()).unwrap();
        let staged = target.stage(b"new").unwrap();
        assert_eq!(fs::read(&staged).unwrap(), b"new");
        drop(staged);
        assert_eq!(fs::read(path).unwrap(), b"original");
        assert_eq!(dir.path().read_dir().unwrap().count(), 1);
    }

    #[test]
    fn preserves_alias_and_permissions_and_refuses_stale_writer() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ccp-client");
        let alias = dir.path().join("ccp");
        fs::write(&path, b"original").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o751)).unwrap();
        symlink("ccp-client", &alias).unwrap();
        let target = Target::capture(Component::Client, fs::canonicalize(&alias).unwrap()).unwrap();
        let lock = fs::File::open(&path).unwrap();
        lock.try_lock().unwrap();
        assert!(target.replace(b"busy").is_err());
        drop(lock);
        assert_eq!(fs::read(&alias).unwrap(), b"original");
        assert!(!target.changed().unwrap());
        target.replace(b"new").unwrap();
        assert!(target.changed().unwrap());
        assert!(target.preflight().is_err());
        assert!(alias.is_symlink());
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o751
        );
        assert!(target.replace(b"stale").is_err());
        assert_eq!(fs::read(&alias).unwrap(), b"new");
        assert_eq!(dir.path().read_dir().unwrap().count(), 2);
    }

    #[test]
    fn nightly_marker_created_after_startup_blocks_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ccp-server");
        fs::write(&path, b"original").unwrap();
        let target = Target::capture(Component::Server, path.clone()).unwrap();
        let marker = dir.path().join("ccp-nightly.json");
        fs::write(&marker, b"{}").unwrap();
        assert!(target.replace(b"changed").is_err());
        assert_eq!(fs::read(&path).unwrap(), b"original");
        fs::remove_file(&marker).unwrap();
        symlink("missing", &marker).unwrap();
        assert!(Target::capture(Component::Server, path).is_err());
    }

    #[test]
    fn rejects_unmanaged_names_multiple_links_and_nightly() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ccp-server");
        fs::write(&path, b"original").unwrap();
        assert!(Target::capture(Component::Client, path.clone()).is_err());
        let other = dir.path().join("server");
        fs::hard_link(&path, &other).unwrap();
        assert!(Target::capture(Component::Server, path.clone()).is_err());
        fs::remove_file(other).unwrap();
        fs::write(dir.path().join("ccp-nightly.json"), b"{}").unwrap();
        assert!(Target::capture(Component::Server, path).is_err());
    }
}
