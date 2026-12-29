// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

#[cfg(unix)]
pub(super) fn trusted(path: &Path) -> Option<u32> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};

    // Reserve all pairing codes for the topic-only protocol. A symlink in
    // any component could otherwise redirect chat into a provider's socket.
    let name = path.file_name()?.as_encoded_bytes();
    if !path.is_absolute()
        || (name.len() == 32 && name.iter().all(u8::is_ascii_hexdigit))
        || path.canonicalize().ok()? != path
    {
        return None;
    }
    let directory = path.parent()?.symlink_metadata().ok()?;
    let socket = path.symlink_metadata().ok()?;
    if !directory.is_dir()
        || !socket.file_type().is_socket()
        || socket.nlink() != 1
        || directory.mode() & 0o7777 != 0o700
        || socket.mode() & 0o7777 != 0o600
        || directory.uid() != socket.uid()
    {
        return None;
    }
    // A local socket pair gives the server's own effective UID through the
    // same safe OS interface used to authenticate the peer before writing.
    let (local, _peer) = tokio::net::UnixStream::pair().ok()?;
    let uid = local.peer_cred().ok()?.uid();
    (uid == socket.uid()).then_some(uid)
}

#[cfg(unix)]
pub(super) fn exchange<T: serde::de::DeserializeOwned>(
    path: &Path,
    bytes: &[u8],
    limit: usize,
    seconds: u64,
) -> Result<T, Error> {
    let uid = trusted(path).ok_or(Error::Unavailable)?;
    transfer(path, bytes, Some(uid), limit, seconds)
}

#[cfg(unix)]
pub(super) fn transfer<T: serde::de::DeserializeOwned>(
    path: &Path,
    bytes: &[u8],
    uid: Option<u32>,
    limit: usize,
    seconds: u64,
) -> Result<T, Error> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    // Dispatch holds one manager slot, no database transaction. Dropping the
    // whole transfer on timeout closes the socket even for a trickling reply.
    let transfer = async {
        let mut stream = tokio::net::UnixStream::connect(path).await?;
        if let Some(uid) = uid
            && stream.peer_cred()?.uid() != uid
        {
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        stream.write_all(bytes).await?;
        stream.shutdown().await?;
        let mut reply = Vec::new();
        stream
            .take((limit + 1) as u64)
            .read_to_end(&mut reply)
            .await?;
        Ok::<_, std::io::Error>(reply)
    };
    let reply = tokio::runtime::Handle::current()
        .block_on(async {
            tokio::time::timeout(std::time::Duration::from_secs(seconds), transfer).await
        })
        .map_err(|_timeout| Error::Timeout)?
        .map_err(|_socket| Error::Unavailable)?;
    // All Manager replies are JSON objects. Reject positional forms before
    // Serde can interpret them as tagged variants.
    if reply.len() > limit || !reply.trim_ascii_start().starts_with(b"{") {
        return Err(Error::Unavailable);
    }
    serde_json::from_slice(&reply).map_err(|_reply| Error::Unavailable)
}

#[cfg(not(unix))]
pub(super) fn trusted(_: &Path) -> Option<u32> {
    None
}

#[cfg(not(unix))]
pub(super) fn exchange<T>(_: &Path, _: &[u8], _: usize, _: u64) -> Result<T, Error> {
    Err(Error::NotFound)
}
