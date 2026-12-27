// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{Result, args::Key};
use reqwest::header::HeaderValue;
use std::{
    fs::File,
    io::{self, IsTerminal, Read},
    path::Path,
};

fn bounded(input: impl Read, limit: u64) -> io::Result<String> {
    let mut text = String::new();
    if input.take(limit + 1).read_to_string(&mut text)? as u64 > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(text)
}

pub(super) fn read(path: &Path, limit: u64) -> io::Result<String> {
    if !path.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    bounded(File::open(path)?, limit)
}

#[cfg(unix)]
fn private(path: &Path) -> Result<File> {
    use std::os::unix::fs::MetadataExt;
    let error = "expected_private_key_file";
    let before = path.symlink_metadata().map_err(|_error| error)?;
    if !before.is_file() || before.mode() & 0o077 != 0 {
        return Err(error);
    }
    let file = File::open(path).map_err(|_error| error)?;
    let metadata = file.metadata().map_err(|_error| error)?;
    if !metadata.is_file()
        || metadata.mode() & 0o077 != 0
        || metadata.dev() != before.dev()
        || metadata.ino() != before.ino()
    {
        return Err(error);
    }
    Ok(file)
}

#[cfg(unix)]
pub(super) fn reserve(path: &Path) -> Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    File::options()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
        .map_err(|_error| "cannot_create_private_link_file")
}

// Fail closed on platforms where mode bits cannot enforce private access.
#[cfg(not(unix))]
fn private(_: &Path) -> Result<File> {
    Err("use_key_stdin")
}
#[cfg(not(unix))]
pub(super) fn reserve(_: &Path) -> Result<File> {
    Err("private_export_unsupported")
}

pub(super) fn authorization(source: Key) -> Result<HeaderValue> {
    let text = match source.key_file {
        Some(path) => bounded(private(&path)?, 128),
        None if io::stdin().is_terminal() => return Err("pipe_key_through_stdin"),
        None => bounded(io::stdin().lock(), 128),
    }
    .map_err(|_error| "cannot_read_key")?;
    let key = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(&text);
    if !key
        .strip_prefix("ccp_admin_")
        .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err("invalid_admin_key");
    }
    let mut header =
        HeaderValue::from_str(&format!("Bearer {key}")).map_err(|_error| "invalid_admin_key")?;
    header.set_sensitive(true);
    Ok(header)
}
