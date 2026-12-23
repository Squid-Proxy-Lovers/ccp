// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bounded server-sent invalidations. A subscriber attaches before its first
//! snapshot. Reconnection and lag both request reconciliation from durable state.
use super::{
    State, Surface, browser, dispatch, request::Input, response::Error, session, work_status,
};
use crate::foundation::AccessStore;
use http_body_util::{BodyExt, StreamBody, combinators::UnsyncBoxBody};
use hyper::{
    Method,
    body::{Bytes, Frame},
};
use rusqlite::{Connection, OpenFlags};
use std::{convert::Infallible, sync::Arc, time::Duration};
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore, broadcast},
    time::Instant,
};
use uuid::Uuid;

pub(super) type Response = hyper::Response<UnsyncBoxBody<Bytes, Infallible>>;
pub(super) fn handles(path: &str) -> bool {
    matches!(path, "/api/v1/events" | "/api/v1/admin/events")
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Kind {
    Messages,
    Tasks,
    Status,
    Board,
}

pub(super) struct Hub {
    tx: broadcast::Sender<(Uuid, Kind)>,
    slots: Arc<Semaphore>,
}
impl Hub {
    pub(super) fn new() -> Self {
        let slots =
            session::parse_admission_slots(std::env::var("CCP_MAX_CONNECTIONS").ok().as_deref());
        Self {
            tx: broadcast::channel(512).0,
            slots: Arc::new(Semaphore::new(usize::from(slots / 2))),
        }
    }
    pub(super) fn publish(&self, workspace: Uuid, kind: Kind) {
        // There need not be a subscriber. The durable transaction is complete.
        let _receivers = self.tx.send((workspace, kind));
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    workspace_id: String,
    agent: Option<String>,
    topic: Option<Kind>,
}

struct Subscription {
    context: Arc<session::Context>,
    input: Input,
    workspace: Uuid,
    agent: Option<String>,
    topic: Option<Kind>,
    _slot: OwnedSemaphorePermit,
}

impl Subscription {
    fn check(&self) -> Result<(i64, i64), Error> {
        let state: &State = &self.context.state;
        let mut connection =
            Connection::open_with_flags(&state.database, OpenFlags::SQLITE_OPEN_READ_WRITE)
                .map_err(|_error| Error::Unavailable)?;
        connection
            .busy_timeout(Duration::from_secs(2))
            .map_err(|_error| Error::Unavailable)?;
        let mut store = AccessStore::new(&mut connection).map_err(|_error| Error::Unavailable)?;
        let now = crate::instance_tls::now().map_err(|_error| Error::Unavailable)?;
        let actor = match (&self.context.surface, self.input.path.as_str()) {
            (Surface::Client, "/api/v1/events") if self.input.authorization.is_none() => {
                let peer = self
                    .context
                    .peer
                    .as_ref()
                    .ok_or(Error::Forbidden)?
                    .verify(&state.identity, now)
                    .map_err(|_error| Error::Forbidden)?;
                store
                    .authenticate_peer(&peer, now)
                    .map_err(|_error| Error::Forbidden)?
            }
            (Surface::Https, "/api/v1/admin/events") => {
                browser::authenticate(state, &mut store, &self.input, now)?
            }
            _ => return Err(Error::NotFound),
        };
        store
            .event_access(actor, self.workspace, self.agent.as_deref(), now)
            .map_err(work_status::operation)
    }

    async fn snapshot(self: &Arc<Self>) -> Result<(i64, i64), Error> {
        let sub = self.clone();
        tokio::task::spawn_blocking(move || sub.check())
            .await
            .map_err(|_error| Error::Unavailable)?
    }
}

struct Feed {
    sub: Arc<Subscription>,
    rx: broadcast::Receiver<(Uuid, Kind)>,
    mailbox: (i64, i64),
    ready: bool,
    keepalive: Instant,
    end: Instant,
}
impl Feed {
    async fn next(&mut self) -> Option<&'static str> {
        if !self.ready {
            self.ready = true;
            return Some("sync");
        }
        loop {
            let change = tokio::select! {
                biased;
                _=tokio::time::sleep_until(self.end)=>return None,
                _=tokio::time::sleep_until(self.keepalive)=>None,
                notice=self.rx.recv()=>match notice{
                    Ok((workspace,kind))=>{
                        let wants=self.sub.topic;
                        if workspace!=self.sub.workspace || (wants.is_some() && wants!=Some(kind) && !(kind==Kind::Tasks && wants==Some(Kind::Messages))) {continue}
                        Some(kind)
                    }
                    Err(broadcast::error::RecvError::Lagged(_))=>{
                        self.mailbox=self.sub.snapshot().await.ok()?;
                        return Some("sync")
                    }
                    Err(broadcast::error::RecvError::Closed)=>return None
                }
            };
            let current = self.sub.snapshot().await.ok()?;
            let Some(kind) = change else {
                self.keepalive = Instant::now() + Duration::from_secs(15);
                return Some("ping");
            };
            if kind == Kind::Messages || self.sub.topic == Some(Kind::Messages) {
                if self.sub.agent.is_some() && current == self.mailbox {
                    continue;
                }
                self.mailbox = current;
                return Some("messages");
            }
            return Some(match kind {
                Kind::Tasks => "tasks",
                Kind::Board => "board",
                Kind::Status => "status",
                Kind::Messages => "messages",
            });
        }
    }
}

pub(super) async fn subscribe(
    context: Arc<session::Context>,
    input: Input,
) -> Result<Response, Error> {
    if input.method != Method::POST || input.query.is_some() {
        return Err(Error::BadRequest);
    }
    let request: Request = dispatch::decode(&input.body)?;
    let workspace = dispatch::id(&request.workspace_id)?;
    let hub = &context.state.events;
    let slot = hub
        .slots
        .clone()
        .try_acquire_owned()
        .map_err(|_error| Error::Unavailable)?;
    let rx = hub.tx.subscribe();
    let sub = Arc::new(Subscription {
        context,
        input,
        workspace,
        agent: request.agent,
        topic: request.topic,
        _slot: slot,
    });
    let mailbox = sub.snapshot().await?;
    let now = Instant::now();
    let feed = Feed {
        sub,
        rx,
        mailbox,
        ready: false,
        keepalive: now + Duration::from_secs(15),
        end: now + Duration::from_secs(100),
    };
    let stream = futures_util::stream::unfold(feed, |mut feed| async move {
        let kind = feed.next().await?;
        let bytes = Bytes::from(format!("data: {{\"kind\":\"{kind}\"}}\n\n"));
        Some((Ok::<_, Infallible>(Frame::data(bytes)), feed))
    });
    hyper::Response::builder()
        .header("content-type", "text/event-stream")
        .header("cache-control", "no-store, no-transform")
        .header("x-accel-buffering", "no")
        .header("x-content-type-options", "nosniff")
        .header("connection", "close")
        .body(StreamBody::new(stream).boxed_unsync())
        .map_err(|_error| Error::Unavailable)
}
