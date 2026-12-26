// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Only ciphertext goes into SQLite, including its WAL and backups.
//! The independent wrapping key is created on first opt-in.
use anyhow::{Result, anyhow, ensure};
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Read, Write},
    path::Path,
};

fn key(directory: &Path, create: bool) -> Result<LessSafeKey> {
    let path = directory.join("ccp-discord.key");
    let mut bytes = [0u8; 32];
    match fs::symlink_metadata(&path) {
        Ok(metadata) => ensure!(metadata.is_file()),
        Err(error) if create && error.kind() == ErrorKind::NotFound => {
            random(&mut bytes)?;
            let mut staged = tempfile::NamedTempFile::new_in(directory)?;
            staged.write_all(&bytes)?;
            staged.as_file().sync_all()?;
            staged.persist_noclobber(&path)?;
            #[cfg(unix)]
            fs::File::open(directory)?.sync_all()?;
        }
        Err(error) => return Err(error.into()),
    }
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let mut file = options.open(path)?;
    let meta = file.metadata()?;
    ensure!(meta.is_file() && meta.len() == 32);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        ensure!(meta.permissions().mode() & 0o077 == 0);
    }
    file.read_exact(&mut bytes)?;
    Ok(LessSafeKey::new(
        UnboundKey::new(&AES_256_GCM, &bytes)
            .map_err(|_crypto_error| anyhow!("invalid storage key"))?,
    ))
}

fn random(bytes: &mut [u8]) -> Result<()> {
    getrandom::getrandom(bytes).map_err(|_crypto_error| anyhow!("entropy unavailable"))
}

pub(super) fn seal(directory: &Path, binding: &str, url: &str) -> Result<Vec<u8>> {
    let mut nonce = [0; 12];
    random(&mut nonce)?;
    let mut bytes = url.as_bytes().to_vec();
    key(directory, true)?
        .seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(binding.as_bytes()),
            &mut bytes,
        )
        .map_err(|_crypto_error| anyhow!("cannot protect webhook"))?;
    bytes.extend(nonce);
    Ok(bytes)
}

pub(super) fn open(directory: &Path, binding: &str, mut bytes: Vec<u8>) -> Result<String> {
    ensure!((28..=512).contains(&bytes.len()));
    let length = bytes.len() - 12;
    let (ciphertext, nonce) = bytes.split_at_mut(length);
    let nonce = Nonce::try_assume_unique_for_key(nonce)
        .map_err(|_crypto_error| anyhow!("invalid nonce"))?;
    let url = key(directory, false)?
        .open_in_place(nonce, Aad::from(binding.as_bytes()), ciphertext)
        .map_err(|_crypto_error| anyhow!("cannot open webhook"))?;
    Ok(std::str::from_utf8(url)?.to_owned())
}
