// SPDX-License-Identifier: AGPL-3.0-or-later

//! Browser-only classification, native reads, local chat and confirmed delegation.
//! Only a native read can send scope IDs to the paired terminal.
use super::*;
use crate::foundation::{AdminKeyIdentity, AdminKeyScope};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use uuid::Uuid;

mod chat;
mod chatgpt;
mod delegate;
mod history;
pub(super) use history::handle as history;
mod skill;
mod socket;
pub(super) use chat::handle as chat;
use skill::Skill;

pub(super) const PATH: &str = "/api/v1/admin/manager";
pub(super) const CHAT_PATH: &str = "/api/v1/admin/manager/chat";
pub(super) const HISTORY_PATH: &str = "/api/v1/admin/manager/history";

pub(super) struct Manager {
    directory: Option<PathBuf>,
    chat_socket: Option<PathBuf>,
    pub(super) chat_model: Option<String>,
    slots: tokio::sync::Semaphore,
}

impl Manager {
    pub(super) fn configured() -> Option<Self> {
        let mut manager = Self::parse(std::env::var_os("CCP_MANAGER")?.into())?;
        manager.chat_socket = std::env::var_os("CCP_MANAGER_CHAT_SOCKET")
            .map(PathBuf::from)
            .filter(|path| cfg!(unix) && path.is_absolute());
        manager.chat_model = std::env::var("CCP_MANAGER_CHAT_MODEL")
            .ok()
            .filter(|label| chat::model_label(label));
        Some(manager)
    }

    fn local_chat_path(&self) -> Option<&Path> {
        // The ChatGPT broker must never receive local chat history or context.
        self.chat_socket.as_deref().filter(|path| {
            self.directory
                .as_ref()
                .is_none_or(|directory| directory.join(chatgpt::SOCKET) != *path)
        })
    }

    pub(super) fn chat_enabled(&self) -> bool {
        self.local_chat_path().is_some_and(chat::private)
    }

    pub(super) fn chatgpt_enabled(&self, origin: &str) -> bool {
        chatgpt::panel_origin(origin)
            && self.directory.as_ref().is_some_and(|directory| {
                socket::trusted(&directory.join(chatgpt::SOCKET)).is_some()
            })
    }

    fn parse(setting: PathBuf) -> Option<Self> {
        let directory = if setting == Path::new("local") {
            None
        } else if cfg!(unix) && setting.is_absolute() {
            Some(setting)
        } else {
            return None;
        };
        Some(Self {
            directory,
            chat_socket: None,
            chat_model: None,
            slots: tokio::sync::Semaphore::new(2),
        })
    }

    pub(super) fn mode(&self) -> &'static str {
        if self.directory.is_some() {
            "connector"
        } else {
            "local"
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Provider {
    Claude,
    Codex,
    CodexCli,
    Chatgpt,
}

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Operation {
    Prepare,
    Connect,
    Plan,
    Delegate,
    Skill,
    Disconnect,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Effort {
    Low,
    Medium,
    High,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    #[serde(deserialize_with = "word")]
    provider: Provider,
    #[serde(deserialize_with = "word")]
    operation: Operation,
    workspace_id: Option<String>,
    nonce: String,
    topics: Vec<String>,
    #[serde(default, deserialize_with = "optional_word")]
    effort: Option<Effort>,
    #[serde(default, deserialize_with = "optional_word")]
    skill: Option<Skill>,
    #[serde(default, deserialize_with = "delegate::task")]
    task: Option<delegate::Task>,
    #[serde(default, deserialize_with = "present")]
    proof: Option<String>,
}

// Optional wire fields can be absent, but never explicitly null.
fn present<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    de: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(de).map(Some)
}

// Require string names, excluding Serde's alternate object form for unit variants.
fn word<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned>(
    de: D,
) -> Result<T, D::Error> {
    use serde::de::IntoDeserializer;
    T::deserialize(String::deserialize(de)?.into_deserializer())
}

fn optional_word<'de, D: serde::Deserializer<'de>, T: serde::de::DeserializeOwned>(
    de: D,
) -> Result<Option<T>, D::Error> {
    word(de).map(Some)
}

// This is the entire classifier vocabulary. Canonical order and uniqueness
// prevent a question, identifier or pasted capability becoming a free-text channel.
const TOPICS: &[&str] = &[
    "access",
    "active",
    "archived",
    "books",
    "clients",
    "create",
    "design",
    "entries",
    "expiring",
    "grants",
    "guidance",
    "instance",
    "invitations",
    "list",
    "open",
    "overview",
    "pending",
    "reviews",
    "setup",
    "shelves",
    "workspaces",
];

impl Request {
    fn validate(&self) -> Result<(), Error> {
        let linking =
            matches!(self.provider, Provider::Chatgpt) && self.operation == Operation::Connect;
        if dispatch::id(&self.nonce)?.to_string() != self.nonce
            || self.proof.is_some() != linking
            || self
                .proof
                .as_deref()
                .is_some_and(|proof| !chatgpt::proof(proof))
            || self.skill.is_some() != (self.operation == Operation::Skill)
            || (self.skill.is_some() && !matches!(self.provider, Provider::CodexCli))
            || self.task.is_some() != (self.operation == Operation::Delegate)
            || self
                .task
                .as_ref()
                .is_some_and(|task| !matches!(self.provider, Provider::Chatgpt) || !task.valid())
            || (self.effort.is_some()
                && !matches!(self.operation, Operation::Plan | Operation::Delegate))
            || self.topics.is_empty() == (self.operation == Operation::Plan)
            || self.topics.len() > TOPICS.len()
            || !self.topics.iter().is_sorted_by(|a, b| a < b)
            || self
                .topics
                .iter()
                .any(|word| !TOPICS.contains(&word.as_str()))
        {
            return Err(Error::BadRequest);
        }
        Ok(())
    }

    fn encode_frame(&self, mut frame: serde_json::Value) -> Result<Vec<u8>, Error> {
        // Preserve the original frame when the caller leaves effort to the connector.
        if let Some(effort) = &self.effort {
            frame
                .as_object_mut()
                .ok_or(Error::Unavailable)?
                .insert("effort".into(), serde_json::json!(effort));
        }
        serde_json::to_vec(&frame).map_err(|_encoding| Error::Unavailable)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Plan {
    Overview,
    Invitations,
    Grants,
    Guidance,
    Shelves,
    Workspaces,
    CreateShelf,
    CreateWorkspace,
    Unknown,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
enum Outcome {
    Authorize {
        url: String,
    },
    Connected {
        #[serde(
            default,
            deserialize_with = "present",
            skip_serializing_if = "Option::is_none"
        )]
        first: Option<bool>,
    },
    Completed {
        answer: String,
    },
    Disconnected {},
    Denied {},
    Unavailable {},
    Ran {},
    Disabled {},
    Planned {
        #[serde(deserialize_with = "word")]
        plan: Plan,
    },
}

struct Binding {
    code: String,
    identity: AdminKeyIdentity,
    selected: Option<Uuid>,
}

impl Binding {
    fn permits(&self, plan: &Plan) -> bool {
        let workspace =
            matches!(self.identity.scope, AdminKeyScope::Workspace(_)) && self.selected.is_some();
        let instance = self.identity.scope == AdminKeyScope::Instance && self.selected.is_none();
        match plan {
            Plan::Unknown => true,
            Plan::Overview => self.selected.is_some(),
            Plan::Invitations | Plan::Grants | Plan::Shelves => workspace,
            Plan::Guidance => workspace || instance,
            Plan::CreateShelf => {
                workspace
                    && self
                        .identity
                        .permissions
                        .as_ref()
                        .is_some_and(|p| p.includes("create_shelf"))
            }
            Plan::Workspaces | Plan::CreateWorkspace => instance,
        }
    }
}

struct Authority {
    actor: Actor,
    csrf: String,
    identity: AdminKeyIdentity,
    selected: Option<Uuid>,
    archived: bool,
}

fn authority(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    workspace_id: Option<&str>,
    now: i64,
) -> Result<Authority, Error> {
    let session = resolve(state, store, input)?;
    let mut identity = handlers::identity(store, session.key_id, now)?;
    if let Some(access) = session.link {
        access.filter(&mut identity);
    }
    let selected = workspace_id.map(dispatch::id).transpose()?;
    if let AdminKeyScope::Workspace(id) = identity.scope
        && selected != Some(id)
    {
        return Err(Error::Forbidden);
    }
    let archived = if let Some(id) = selected {
        store
            .workspace_administration(session.actor(), id, now)
            .map_err(|error| response::operation(error, Error::Forbidden))?
            .workspace
            .archived
    } else {
        false
    };
    Ok(Authority {
        actor: session.actor(),
        csrf: session.csrf,
        identity,
        selected,
        archived,
    })
}

fn bind(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    request: &Request,
    now: i64,
) -> Result<Binding, Error> {
    let Authority {
        actor: _,
        csrf,
        identity,
        selected,
        archived,
    } = authority(state, store, input, request.workspace_id.as_deref(), now)?;
    let workspace = matches!(identity.scope, AdminKeyScope::Workspace(_));
    // A workspace key already has to match the selection in authority().
    // Instance admins can delegate only from the instance view.
    if request.operation == Operation::Delegate && (archived || workspace != selected.is_some()) {
        return Err(Error::Forbidden);
    }
    // A socket name is useful only to this browser session and this tab's
    // fresh pairing nonce. The connector never gets a CCP credential.
    let context = serde_json::to_vec(&(
        "ccp-manager-v1",
        csrf,
        &request.nonce,
        &request.provider,
        workspace,
        &request.workspace_id,
        archived,
        identity.is_owner,
        identity.key_restricted,
        &identity.permissions,
    ))
    .map_err(|_encoding| Error::Unavailable)?;
    let digest = Sha256::digest(context);
    let code = digest
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let binding = Binding {
        code,
        identity,
        selected,
    };
    if let Some(skill) = request.skill
        && (archived || !binding.permits(&skill.plan()))
    {
        return Err(Error::Forbidden);
    }
    Ok(binding)
}

pub(super) fn handle(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    let manager = state
        .browser_sessions
        .manager
        .as_ref()
        .ok_or(Error::NotFound)?;
    let directory = manager.directory.as_deref().ok_or(Error::NotFound)?;
    if !input.body.trim_ascii_start().starts_with(b"{") {
        return Err(Error::BadRequest);
    }
    let request: Request = dispatch::decode(&input.body)?;
    request.validate()?;
    let before = bind(state, store, input, &request, now)?;
    let chatgpt = matches!(request.provider, Provider::Chatgpt);
    if !chatgpt && request.operation == Operation::Prepare {
        return response::success(serde_json::json!({"pairing": before.code}));
    }
    let _slot = manager
        .slots
        .try_acquire()
        .map_err(|_busy| Error::Unavailable)?;
    let outcome = if chatgpt {
        chatgpt::exchange(directory, state, &request, &before, &input.target_origin)?
    } else {
        let frame = request.frame(state, &before)?;
        exchange(directory, &before.code, &frame)?
    };
    let now = crate::instance_tls::now().map_err(|_clock| Error::Unavailable)?;
    let current = bind(state, store, input, &request, now)?;
    if current.code != before.code
        || current.identity.key_id != before.identity.key_id
        || current.identity.principal_id != before.identity.principal_id
    {
        return Err(Error::Forbidden);
    }
    match (&request.operation, outcome) {
        (Operation::Prepare, Outcome::Authorize { url })
            if chatgpt && chatgpt::authorize_url(&url) =>
        {
            response::success(Outcome::Authorize { url })
        }
        (Operation::Connect, Outcome::Connected { first }) if first.is_some() == chatgpt => {
            response::success(Outcome::Connected { first })
        }
        (Operation::Delegate, Outcome::Completed { answer })
            if chatgpt && delegate::valid_answer(&answer) =>
        {
            response::success(Outcome::Completed { answer })
        }
        (Operation::Skill, Outcome::Denied {}) => Err(Error::Unavailable),
        (Operation::Plan, Outcome::Planned { plan }) if !current.permits(&plan) => {
            response::success(Outcome::Planned {
                plan: Plan::Unknown,
            })
        }
        (Operation::Plan, value @ Outcome::Planned { .. })
        | (Operation::Skill, value @ (Outcome::Ran {} | Outcome::Disabled {}))
        | (Operation::Disconnect, value @ Outcome::Disconnected {})
        | (_, value @ (Outcome::Denied {} | Outcome::Unavailable {})) => response::success(value),
        _ => Err(Error::Unavailable),
    }
}

#[cfg(unix)]
fn exchange(directory: &Path, code: &str, bytes: &[u8]) -> Result<Outcome, Error> {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    let path = directory.join(code);
    let dir = directory
        .symlink_metadata()
        .map_err(|_missing| Error::Unavailable)?;
    let socket = path
        .symlink_metadata()
        .map_err(|_missing| Error::Unavailable)?;
    if !dir.is_dir()
        || !socket.file_type().is_socket()
        || dir.uid() != socket.uid()
        || dir.mode() & 0o077 != 0
        || socket.mode() & 0o077 != 0
    {
        return Err(Error::Unavailable);
    }
    socket::transfer(&path, bytes, None, 256, 25)
}

#[cfg(not(unix))]
fn exchange(_directory: &Path, _code: &str, _bytes: &[u8]) -> Result<Outcome, Error> {
    Err(Error::NotFound)
}

#[cfg(test)]
mod tests;
