// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{Client, Credential, WorkspaceTrust, client, crypto};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::time::{Duration, Instant};

// Admission starts a 120-second server deadline. Retire a busy transport
// well before that to leave room for the health check and the read (20s each).
const MAX_AGE: Duration = Duration::from_secs(60);

struct Transport {
    identity: [u8; 32],
    opened: Instant,
    http: Client,
}

impl Transport {
    fn matches(&self, identity: [u8; 32], now: Instant) -> bool {
        self.identity == identity && now.duration_since(self.opened) < MAX_AGE
    }
}

tokio::task_local! {
    // One transport per reader task. Nothing is shared across clients or workers.
    static TRANSPORT: RefCell<Option<Transport>>;
}

pub(in crate::workspace) async fn with_read_pool<T>(future: impl Future<Output = T>) -> T {
    TRANSPORT.scope(RefCell::new(None), future).await
}

/// The caller has already verified the current credential. Bind reuse to all
/// saved trust and credential fields, including the origins and key material.
/// Only cache the transport. Every read still checks health and authorization.
pub(in crate::workspace) fn read_client(
    trust: &WorkspaceTrust,
    material: &Credential,
) -> anyhow::Result<Client> {
    TRANSPORT
        .try_with(|slot| {
            let mut hash = Sha256::new();
            serde_json::to_writer(&mut hash, &(trust, material))?;
            let identity = hash.finalize().into();
            let now = Instant::now();
            if let Some(warm) = slot.borrow().as_ref().filter(|t| t.matches(identity, now)) {
                crypto::root_time(&trust.ca_pem, crypto::now()?)?;
                return Ok(warm.http.clone());
            }
            let http = client(trust, Some(material))?;
            slot.replace(Some(Transport {
                identity,
                opened: now,
                http: http.clone(),
            }));
            Ok(http)
        })
        .unwrap_or_else(|_outside_reader| client(trust, Some(material)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_transport_expires_even_without_any_idle_gap() {
        let opened = Instant::now();
        let transport = Transport {
            identity: [1; 32],
            opened,
            http: Client::builder().no_proxy().build().unwrap(),
        };
        assert!(transport.matches([1; 32], opened));
        assert!(!transport.matches([2; 32], opened));
        assert!(!transport.matches([1; 32], opened + MAX_AGE));
    }
}
