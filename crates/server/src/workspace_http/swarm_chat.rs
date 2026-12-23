// Cephalopod Coordination Protocol
// Copyright (C) 2026 Squid Proxy Lovers
// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{
    State, browser, dispatch,
    request::Input,
    response::{self, Error, Reply},
    work_status,
};
use crate::foundation::{AccessStore, Actor};
use hyper::Method;
use protocol::workspace::mail::DashboardCommand;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::path::{Path, PathBuf};
use uuid::Uuid;

pub(super) const PATH: &str = "/api/v1/admin/swarm-chat";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Question {
    workspace_id: String,
    model: String,
    turns: Vec<Turn>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Turn {
    role: String,
    text: String,
}

impl Question {
    fn validate(&self) -> Result<Uuid, Error> {
        if !matches!(self.model.as_str(), "claude-opus-5-6" | "sonnet" | "haiku")
            || self.turns.len() > 9
            || (!self.turns.is_empty() && self.turns.len().is_multiple_of(2))
        {
            return Err(Error::BadRequest);
        }
        for (i, turn) in self.turns.iter().enumerate() {
            let (role, limit) = if i % 2 == 0 {
                ("user", 4096)
            } else {
                ("assistant", 8192)
            };
            if turn.role != role || turn.text.trim().is_empty() || turn.text.len() > limit {
                return Err(Error::BadRequest);
            }
        }
        dispatch::id(&self.workspace_id)
    }
}

fn authorize(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    now: i64,
) -> Result<(Actor, Uuid), Error> {
    if input.authorization.is_some() {
        return Err(Error::Forbidden);
    }
    let actor = browser::authenticate(state, store, input, now)?;
    let Actor::AdminKey(key) = actor else {
        return Err(Error::Forbidden);
    };
    let identity = store
        .browser_admin_key(key, now)
        .map_err(|error| response::operation(error, Error::Unauthorized))?
        .ok_or(Error::Unauthorized)?;
    Ok((actor, identity.principal_id))
}

fn worker_socket(directory: &Path, principal: Uuid) -> Option<PathBuf> {
    if !cfg!(unix) || !directory.is_absolute() {
        return None;
    }
    // Only a worker in the private server directory can opt in to instance-wide
    // routing. The browser identity is still used for every workspace operation.
    [
        "messages-api.sock",
        "single-operator.sock",
        &format!("{principal}.sock"),
    ]
    .into_iter()
    .map(|name| directory.join(name))
    .find(|path| path.exists())
}

pub(super) fn dispatch(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    if input.method != Method::POST {
        return Err(Error::Method);
    }
    let (actor, principal) = authorize(state, store, input, now)?;
    let question: Question = dispatch::decode(&input.body)?;
    let workspace = question.validate()?;
    let directory = store
        .agent_dashboard(actor, workspace, &DashboardCommand::List, now)
        .map_err(work_status::operation)?;
    let path = std::env::var_os("CCP_CHAT_DIR")
        .and_then(|directory| worker_socket(Path::new(&directory), principal));
    let Some(socket) = path else {
        return response::success(json!({"available":false}));
    };
    if question.turns.is_empty() {
        return response::success(json!({"available":true}));
    }
    let board = store
        .agent_dashboard(actor, workspace, &DashboardCommand::Board, now)
        .map_err(work_status::operation)?;
    let answer = ask(
        &socket,
        &json!({"model":question.model,"turns":question.turns,"directory":directory,"board":board}),
    )?;
    // No transaction stays open during inference. Recheck the session and workspace afterwards.
    let now = crate::instance_tls::now().map_err(|_clock_error| Error::Unavailable)?;
    let (actor, current) = authorize(state, store, input, now)?;
    if current != principal {
        return Err(Error::Unauthorized);
    }
    store
        .agent_dashboard(actor, workspace, &DashboardCommand::List, now)
        .map_err(work_status::operation)?;
    response::success(answer)
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    model: String,
    text: String,
    truncated: bool,
}

#[cfg(unix)]
fn ask(socket: &std::path::Path, data: &serde_json::Value) -> Result<Answer, Error> {
    use std::{
        io::{Read, Write},
        net::Shutdown,
        os::unix::net::UnixStream,
        time::Duration,
    };
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
    let _slot = SLOTS.try_acquire().map_err(|_busy| Error::Unavailable)?;
    let mut stream = UnixStream::connect(socket).map_err(|_connect_error| Error::Unavailable)?;
    let mut bytes = Vec::new();
    let exchange = || -> std::io::Result<()> {
        stream.set_write_timeout(Some(Duration::from_secs(3)))?;
        stream.set_read_timeout(Some(Duration::from_secs(48)))?;
        stream.write_all(data.to_string().as_bytes())?;
        stream.shutdown(Shutdown::Write)?;
        stream.take(65537).read_to_end(&mut bytes)?;
        Ok(())
    };
    exchange().map_err(|_io_error| Error::Unavailable)?;
    let answer: Answer =
        serde_json::from_slice(&bytes).map_err(|_invalid_answer| Error::Unavailable)?;
    if answer.text.trim().is_empty() || answer.text.len() > 8192 || answer.model.len() > 100 {
        return Err(Error::Unavailable);
    }
    Ok(answer)
}

#[cfg(not(unix))]
fn ask(_: &std::path::Path, _: &serde_json::Value) -> Result<Answer, Error> {
    Err(Error::Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn single_operator_serves_distinct_logins_only_when_configured() -> std::io::Result<()> {
        use std::os::unix::net::UnixListener;

        let owner = Uuid::new_v4();
        let other = Uuid::new_v4();
        let dir = std::env::temp_dir().join(format!("ccp-{}", std::process::id()));
        std::fs::create_dir(&dir)?;
        let personal = dir.join(format!("{owner}.sock"));
        let operator = dir.join("single-operator.sock");
        let api = dir.join("messages-api.sock");
        let _personal = UnixListener::bind(&personal)?;
        assert_eq!(worker_socket(&dir, owner).as_ref(), Some(&personal));
        assert_eq!(worker_socket(&dir, other), None);
        let _operator = UnixListener::bind(&operator)?;
        assert_eq!(worker_socket(&dir, owner).as_ref(), Some(&operator));
        assert_eq!(worker_socket(&dir, other).as_ref(), Some(&operator));
        let _api = UnixListener::bind(&api)?;
        assert_eq!(worker_socket(&dir, other).as_ref(), Some(&api));
        std::fs::remove_dir_all(dir)
    }

    #[test]
    fn constrain_chat_input() -> Result<(), Error> {
        let mut q = Question {
            workspace_id: Uuid::nil().to_string(),
            model: "claude-opus-5-6".into(),
            turns: vec![],
        };
        q.validate()?;
        q.turns.push(Turn {
            role: "user".into(),
            text: "status?".into(),
        });
        q.validate()?;
        q.model = "--tools".into();
        assert!(q.validate().is_err());
        q.model = "haiku".into();
        q.turns[0].role = "system".into();
        assert!(q.validate().is_err());
        q.turns[0].role = "user".into();
        q.turns[0].text = "🚀".repeat(1025);
        assert!(q.validate().is_err());
        Ok(())
    }
}
