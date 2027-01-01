// Cephalopod Coordination Platform
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use uuid::Uuid;

pub(super) const IDLE_SECONDS: u64 = 24 * 60 * 60;
// Re-establish provider membership frequently without retaining access tokens.
const OAUTH_AGE: u64 = 15 * 60;
const TOTAL: usize = 1024;
const PER_KEY: usize = 32;
const PER_WORKSPACE: usize = 128;
const INSTANCE_RESERVE: usize = 64;
pub(super) type ProviderSession = (
    crate::foundation::oauth::LinkedAccess,
    Option<oauth::Profile>,
);
struct Record {
    profile: Option<oauth::Profile>,
    link: Option<crate::foundation::oauth::LinkedAccess>,
    key_id: Uuid,
    // A quota partition only; current scope always comes from the live key.
    workspace: Option<Uuid>,
    origin: String,
    deadline: Instant,
    expires_at: i64,
}

impl Record {
    fn active(&self, now: i64, at: Instant) -> bool {
        self.deadline > at && self.expires_at > now
    }

    fn renew(&mut self, now: i64, at: Instant) -> Result<i64, Error> {
        if !self.active(now, at) || self.link.is_some() {
            return Err(Error::Unauthorized);
        }
        let (expires_at, deadline) = deadlines(now, at, IDLE_SECONDS)?;
        self.expires_at = expires_at;
        self.deadline = deadline;
        Ok(expires_at)
    }
}

fn deadlines(now: i64, at: Instant, seconds: u64) -> Result<(i64, Instant), Error> {
    let expires_at = now
        .checked_add(i64::try_from(seconds).map_err(|_invalid| Error::Unavailable)?)
        .filter(|_| now >= 0)
        .ok_or(Error::Unavailable)?;
    let deadline = at
        .checked_add(Duration::from_secs(seconds))
        .ok_or(Error::Unavailable)?;
    Ok((expires_at, deadline))
}

pub(in crate::workspace_http) struct Sessions {
    pub(in crate::workspace_http) runtime: std::sync::OnceLock<super::Runtime>,
    pub(super) flows: oauth::Flows,
    pub(super) manager: Option<manager::Manager>,
    secret: [u8; 32],
    records: Mutex<HashMap<[u8; 32], Record>>,
}
pub(super) struct Resolved {
    pub profile: Option<oauth::Profile>,
    pub link: Option<crate::foundation::oauth::LinkedAccess>,
    pub key_id: Uuid,
    pub expires_at: i64,
    pub csrf: String,
}
impl Resolved {
    pub(super) fn actor(&self) -> Actor {
        match self.link {
            Some(access) => Actor::LinkedKey(self.key_id, access),
            None => Actor::AdminKey(self.key_id),
        }
    }
}
pub(super) struct Issued {
    pub token: String,
    pub age: u64,
    pub session: Resolved,
}

impl Sessions {
    pub(in crate::workspace_http) fn new() -> Result<Self, Error> {
        Ok(Self {
            runtime: std::sync::OnceLock::new(),
            flows: oauth::Flows::default(),
            manager: manager::Manager::configured(),
            secret: random()?,
            records: Mutex::new(HashMap::new()),
        })
    }
    pub(super) fn issue(
        &self,
        key_id: Uuid,
        workspace: Option<Uuid>,
        origin: &str,
        previous: Option<&str>,
        now: i64,
    ) -> Result<Issued, Error> {
        self.issue_bound(key_id, workspace, origin, previous, now, None)
    }
    pub(super) fn issue_bound(
        &self,
        key_id: Uuid,
        workspace: Option<Uuid>,
        origin: &str,
        previous: Option<&str>,
        now: i64,
        provider: Option<ProviderSession>,
    ) -> Result<Issued, Error> {
        let (link, profile) = provider.unzip();
        let profile = profile.flatten();
        let age = link.map_or(IDLE_SECONDS, |access| {
            OAUTH_AGE.min(u64::from(access.minutes) * 60)
        });
        let token = hex(&random()?);
        let digest = hash(&token);
        let at = Instant::now();
        let (expires_at, deadline) = deadlines(now, at, age)?;
        let mut records = self
            .records
            .lock()
            .map_err(|_poisoned| Error::Unavailable)?;
        records.retain(|_, r| r.active(now, at));
        let old = previous
            .map(hash)
            .filter(|h| records.get(h).is_some_and(|r| r.origin == origin));
        let count = records
            .iter()
            .filter(|(h, r)| r.key_id == key_id && Some(**h) != old)
            .count();
        let size = records.len().saturating_sub(usize::from(old.is_some()));
        let scoped = records
            .iter()
            .filter(|(h, r)| r.workspace == workspace && Some(**h) != old)
            .count();
        if size >= TOTAL
            || count >= PER_KEY
            // Leave room for direct key recovery even after many provider logins.
            || (link.is_some() && count >= PER_KEY - 1)
            || records.contains_key(&digest)
            || (workspace.is_some()
                && (size >= TOTAL - INSTANCE_RESERVE || scoped >= PER_WORKSPACE))
        {
            return Err(Error::Unavailable);
        }
        let csrf = self.csrf(&token)?;
        if let Some(old) = old {
            records.remove(&old);
        }
        records.insert(
            digest,
            Record {
                profile: profile.clone(),
                link,
                key_id,
                workspace,
                origin: origin.to_owned(),
                deadline,
                expires_at,
            },
        );
        Ok(Issued {
            age,
            token,
            session: Resolved {
                profile,
                link,
                key_id,
                expires_at,
                csrf,
            },
        })
    }
    pub(super) fn resolve(
        &self,
        token: &str,
        origin: &str,
        proof: Option<&str>,
    ) -> Result<Resolved, Error> {
        valid(token)?;
        let now = crate::instance_tls::now().map_err(|_clock| Error::Unavailable)?;
        if let Some(proof) = proof {
            self.mac(token)?
                .verify_slice(&decode(proof)?)
                .map_err(|_mismatch| Error::Forbidden)?;
        }
        let mut records = self
            .records
            .lock()
            .map_err(|_poisoned| Error::Unavailable)?;
        let at = Instant::now();
        records.retain(|_, r| r.active(now, at));
        let record = records
            .get(&hash(token))
            .filter(|r| r.origin == origin)
            .ok_or(Error::Unauthorized)?;
        Ok(Resolved {
            profile: record.profile.clone(),
            link: record.link,
            key_id: record.key_id,
            expires_at: record.expires_at,
            csrf: self.csrf(token)?,
        })
    }
    // The caller has verified the cookie, proof and live key. Look up the
    // same session again under the lock: logout or expiry may have won.
    pub(super) fn renew(&self, token: &str, origin: &str) -> Result<i64, Error> {
        let mut records = self
            .records
            .lock()
            .map_err(|_poisoned| Error::Unavailable)?;
        let record = records
            .get_mut(&hash(token))
            .filter(|record| record.origin == origin)
            .ok_or(Error::Unauthorized)?;
        let now = crate::instance_tls::now().map_err(|_clock| Error::Unavailable)?;
        record.renew(now, Instant::now())
    }

    pub(super) fn remove(&self, token: &str) -> Result<(), Error> {
        self.records
            .lock()
            .map_err(|_poisoned| Error::Unavailable)?
            .remove(&hash(token));
        Ok(())
    }
    fn mac(&self, token: &str) -> Result<Hmac<Sha256>, Error> {
        let mut mac =
            Hmac::<Sha256>::new_from_slice(&self.secret).map_err(|_invalid| Error::Unavailable)?;
        mac.update(b"ccp-browser-csrf-v1\0");
        mac.update(token.as_bytes());
        Ok(mac)
    }
    fn csrf(&self, token: &str) -> Result<String, Error> {
        Ok(hex(&self.mac(token)?.finalize().into_bytes()))
    }
}
fn hash(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}
fn random() -> Result<[u8; 32], Error> {
    let mut bytes = [0; 32];
    getrandom::getrandom(&mut bytes).map_err(|_entropy| Error::Unavailable)?;
    Ok(bytes)
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn valid(token: &str) -> Result<(), Error> {
    if token.len() != 64
        || !token
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(Error::Unauthorized);
    }
    Ok(())
}
fn decode(proof: &str) -> Result<Vec<u8>, Error> {
    valid(proof).map_err(|_invalid| Error::Forbidden)?;
    proof
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let pair = std::str::from_utf8(pair).map_err(|_encoding| Error::Forbidden)?;
            u8::from_str_radix(pair, 16).map_err(|_hex| Error::Forbidden)
        })
        .collect()
}

#[cfg(test)]
mod tests;
