// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Holding a request until there is something to answer.
//!
//! A waiting request is an async task with one admission slot. It holds no
//! thread, database connection or transaction. Every look at the database is a
//! request of its own, so access that was revoked meanwhile is noticed.
use super::response::Reply;
use std::{sync::Arc, time::Duration};
use tokio::{
    sync::{Semaphore, broadcast},
    time::{Instant, timeout_at},
};
use uuid::Uuid;

/// Set on the reply of a write: this workspace has a new version.
#[derive(Clone, Copy)]
pub(super) struct Changed(pub Uuid);

/// Set on a reply that has nothing to tell and may be held.
#[derive(Clone, Copy)]
pub(super) struct Idle {
    pub workspace: Uuid,
    pub wait: Duration,
}

/// A write wakes every waiting request at once. If all of them looked at the
/// database together, they would slow down everybody else.
const LOOKS_AT_ONCE: usize = 2;

pub(super) struct Signals {
    changes: broadcast::Sender<Uuid>,
    looks: Semaphore,
    waiters: Arc<Semaphore>,
}

impl Signals {
    /// At most half of the admission slots may wait, so that waiting clients
    /// never keep others from being served.
    pub fn new(slots: u16) -> Self {
        Self {
            changes: broadcast::Sender::new(256),
            looks: Semaphore::new(LOOKS_AT_ONCE),
            waiters: Arc::new(Semaphore::new(usize::from(slots / 2))),
        }
    }

    // Streams and long polls must leave the same half of all slots for
    // ordinary requests, including writes that unblock waiting readers.
    pub(super) fn try_wait(&self) -> Option<tokio::sync::OwnedSemaphorePermit> {
        self.waiters.clone().try_acquire_owned().ok()
    }

    pub fn announce(&self, reply: &Reply) {
        if let Some(Changed(workspace)) = reply.extensions().get() {
            // No receiver means that nobody waits.
            drop(self.changes.send(*workspace));
        }
    }

    /// Repeat `look` after each change in its workspace until it has something
    /// to tell or the time is up. Without room to wait, the first reply is final.
    pub async fn hold<F>(&self, look: impl Fn() -> F) -> Reply
    where
        F: Future<Output = Reply>,
    {
        // Before the first look: a change that this one misses is then heard.
        let mut changes = self.changes.subscribe();
        let mut waiting = None;
        loop {
            let turn = self.looks.acquire().await;
            let reply = look().await;
            drop(turn);
            let Some(Idle { workspace, wait }) = reply.extensions().get().copied() else {
                return reply;
            };
            if waiting.is_none() {
                let place = self.try_wait();
                waiting = place.map(|place| (place, Instant::now() + wait));
            }
            match &waiting {
                Some((_, deadline)) if changed(&mut changes, workspace, *deadline).await => {}
                _ => return reply,
            }
        }
    }
}

/// Whether the workspace changed before the deadline.
async fn changed(
    changes: &mut broadcast::Receiver<Uuid>,
    workspace: Uuid,
    deadline: Instant,
) -> bool {
    loop {
        match timeout_at(deadline, changes.recv()).await {
            Ok(Ok(other)) if other != workspace => {}
            // A receiver that fell behind may have missed its own workspace.
            Ok(Ok(_) | Err(broadcast::error::RecvError::Lagged(_))) => return true,
            Ok(Err(broadcast::error::RecvError::Closed)) | Err(_) => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use tokio::time::{sleep, timeout};

    const OURS: Uuid = Uuid::from_u128(1);
    const OTHER: Uuid = Uuid::from_u128(2);
    const WAIT: Duration = Duration::from_secs(25);

    fn reply() -> Reply {
        super::super::response::success(()).unwrap()
    }

    fn idle() -> Reply {
        let mut reply = reply();
        reply.extensions_mut().insert(Idle {
            workspace: OURS,
            wait: WAIT,
        });
        reply
    }

    fn write(signals: &Signals, workspace: Uuid) {
        let mut reply = reply();
        reply.extensions_mut().insert(Changed(workspace));
        signals.announce(&reply);
    }

    /// Hold a request that never has anything to tell. Return how often it
    /// looked, and how long it was held.
    async fn looks(signals: &Signals, during_first: impl Fn()) -> (u32, Duration) {
        let (began, count) = (Instant::now(), Cell::new(0));
        signals
            .hold(async || {
                count.set(count.get() + 1);
                if count.get() == 1 {
                    during_first();
                }
                idle()
            })
            .await;
        (count.get(), began.elapsed())
    }

    #[tokio::test(start_paused = true)]
    async fn only_a_change_in_the_same_workspace_leads_to_another_look() {
        let signals = Signals::new(4);
        let writes = async {
            for workspace in [OTHER, OURS, OTHER] {
                sleep(Duration::from_secs(1)).await;
                write(&signals, workspace);
            }
            signals.announce(&reply());
        };
        let (held, ()) = tokio::join!(looks(&signals, || {}), writes);
        assert_eq!(held, (2, WAIT));
    }

    #[tokio::test(start_paused = true)]
    async fn an_answer_ends_the_wait() {
        let signals = Signals::new(4);
        let (began, ready) = (Instant::now(), Cell::new(false));
        let held = signals.hold(async || if ready.get() { reply() } else { idle() });
        let writes = async {
            sleep(Duration::from_secs(3)).await;
            ready.set(true);
            write(&signals, OURS);
        };
        let (answer, ()) = tokio::join!(held, writes);
        assert!(answer.extensions().get::<Idle>().is_none());
        assert_eq!(began.elapsed(), Duration::from_secs(3));
    }

    #[tokio::test(start_paused = true)]
    async fn a_change_during_the_first_look_is_not_lost() {
        let signals = Signals::new(4);
        let held = looks(&signals, || write(&signals, OURS)).await;
        assert_eq!(held, (2, WAIT));
        // One that fell behind cannot know, so it looks again.
        let flood = || (0..1000).for_each(|_| write(&signals, OTHER));
        assert_eq!(looks(&signals, flood).await, (2, WAIT));
    }

    #[tokio::test(start_paused = true)]
    async fn further_changes_do_not_extend_the_wait() {
        let signals = Signals::new(4);
        let writes = async {
            for _ in 0..4 {
                sleep(Duration::from_secs(10)).await;
                write(&signals, OURS);
            }
        };
        let (held, ()) = tokio::join!(looks(&signals, || {}), writes);
        assert_eq!(held, (3, WAIT));
    }

    #[tokio::test(start_paused = true)]
    async fn half_of_the_slots_may_wait_and_a_dropped_request_gives_its_place_back() {
        let signals = Signals::new(4);
        let second = async {
            let mut first = Box::pin(looks(&signals, || {}));
            let second = timeout(WAIT / 2, async {
                tokio::join!(&mut first, looks(&signals, || {}))
            });
            assert!(second.await.is_err(), "both wait");
            drop(first);
        };
        let third = async {
            sleep(Duration::from_secs(1)).await;
            let refused = looks(&signals, || {}).await;
            sleep(WAIT / 2).await;
            (refused, looks(&signals, || {}).await)
        };
        let ((), third) = tokio::join!(second, third);
        assert_eq!(third, ((1, Duration::ZERO), (1, WAIT)));
    }

    #[tokio::test(start_paused = true)]
    async fn streams_and_changes_share_one_reservation_limit() {
        let signals = Signals::new(4);
        let stream = signals.try_wait().unwrap();
        let mut poll = Box::pin(looks(&signals, || {}));
        assert!(timeout(WAIT / 2, &mut poll).await.is_err());
        assert!(signals.try_wait().is_none());
        assert_eq!(looks(&signals, || {}).await, (1, Duration::ZERO));
        drop(stream);
        assert!(signals.try_wait().is_some());
        drop(poll);
        let _first = signals.try_wait().unwrap();
        let _second = signals.try_wait().unwrap();
    }

    #[tokio::test(start_paused = true)]
    async fn woken_requests_look_in_turn() {
        let signals = Signals::new(16);
        let (now, most) = (Cell::new(0), Cell::new(0));
        let held = || {
            signals.hold(async || {
                now.set(now.get() + 1);
                most.set(most.get().max(now.get()));
                sleep(Duration::from_millis(5)).await;
                now.set(now.get() - 1);
                idle()
            })
        };
        let writes = async {
            sleep(Duration::from_secs(1)).await;
            write(&signals, OURS);
        };
        tokio::join!(held(), held(), held(), held(), held(), writes);
        assert_eq!(most.get(), LOOKS_AT_ONCE);
    }
}
