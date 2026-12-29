// SPDX-License-Identifier: AGPL-3.0-or-later

//! This protocol has no provider, path, model, plan or action field. All
//! conversation text is untrusted, including history with role "assistant".
use super::*;

const MAX_INPUT: usize = 32 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Question {
    // Required even for instance scope, where the value may be null.
    #[serde(deserialize_with = "Option::deserialize")]
    workspace_id: Option<String>,
    question: String,
    history: Vec<Message>,
    #[serde(default)]
    response_style: ResponseStyle,
    #[serde(default = "include_workspace")]
    include_workspace: bool,
}

fn include_workspace() -> bool {
    true
}

// Only fixed server instructions can reach the adapter's system context.
#[derive(Default)]
struct ResponseStyle(&'static str);

impl<'de> Deserialize<'de> for ResponseStyle {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        match String::deserialize(deserializer)?.as_str() {
            "balanced" => Ok(Self::default()),
            "concise" => Ok(Self("Answer directly in one short sentence. No examples.")),
            "detailed" => Ok(Self(
                "Give a direct answer, then explain it with a practical example. \
                 Use three to five short sentences, at most 90 words.",
            )),
            _ => Err(serde::de::Error::custom("invalid response style")),
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "role", rename_all = "snake_case", deny_unknown_fields)]
enum Message {
    User { content: String },
    Assistant { content: String },
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
enum Answer {
    Answered { answer: String },
    Unavailable {},
}

fn plain(value: &str) -> bool {
    value.chars().count() <= 2000 && plain_text(value)
}

// Local chat counts characters. Delegation applies distinct UTF-8 byte
// limits to the brief and answer before using the same text filter.
pub(super) fn plain_text(value: &str) -> bool {
    if value.trim().is_empty() {
        return false;
    }
    if value.chars().any(|c| {
        (c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
            || matches!(
                c,
                '<' | '>' | '{' | '}' | '`' | '\u{200b}'..='\u{200f}'
                    | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}'
            )
    }) {
        return false;
    }
    let compact: String = value
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let sensitive = [
        "ccp_",
        "ccp:",
        "://",
        "www.",
        "join#",
        "recover#",
        "/api/v1/",
        "bearer",
        "authorization:",
        "cookie:",
        "csrf",
        "-----begin",
        "password=",
        "password:",
        "token=",
        "token:",
        "secret=",
        "secret:",
        "key=",
        "key:",
        "api_key",
        "api-key",
        "sk-",
        "%2f",
        "%5f",
    ];
    if sensitive.iter().any(|&marker| compact.contains(marker)) {
        return false;
    }
    // UUIDs (with or without hyphens), raw cookie/CSRF values and key material.
    !compact
        .split(|c: char| !(c.is_ascii_hexdigit() || c == '-'))
        .any(|word| word.bytes().filter(u8::is_ascii_hexdigit).count() >= 32)
}

pub(super) fn model_label(label: &str) -> bool {
    // Allow decimal versions and sizes, but no domains, paths or opaque long tokens.
    label.len() <= 48
        && label == label.trim()
        && label.bytes().any(|c| c.is_ascii_alphabetic())
        && plain(label)
        && label.split([' ', '(', ')']).all(|word| {
            word.len() <= 16
                && word.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'.')
                && word.split_once('.').is_none_or(|(left, right)| {
                    left.ends_with(|c: char| c.is_ascii_digit())
                        && right.starts_with(|c: char| c.is_ascii_digit())
                        && !right.contains('.')
                })
                && !matches!(
                    word.to_ascii_lowercase().as_str(),
                    "token" | "secret" | "password" | "apikey" | "authorization"
                )
        })
}

impl Question {
    fn parse(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() > MAX_INPUT {
            return Err(Error::TooLarge);
        }
        if !bytes.trim_ascii_start().starts_with(b"{") {
            return Err(Error::BadRequest);
        }
        let request: Self = dispatch::decode(bytes)?;
        if request.history.len() > 6
            || !plain(&request.question)
            || request.history.iter().any(|message| match message {
                Message::User { content } | Message::Assistant { content } => !plain(content),
            })
        {
            return Err(Error::BadRequest);
        }
        Ok(request)
    }

    fn frame(
        &self,
        authority: &Authority,
        store: &mut AccessStore<'_>,
        now: i64,
    ) -> Result<Vec<u8>, Error> {
        let (mut context, history): (String, &[Message]) = if self.include_workspace {
            (authority.summary(store, now)?, self.history.as_slice())
        } else {
            // Earlier replies can repeat facts from a previous summary.
            (
                "No workspace facts are available. Give only general CCP guidance.".to_owned(),
                &[],
            )
        };
        if !self.response_style.0.is_empty() {
            context.push('\n');
            context.push_str(self.response_style.0);
        }
        if context.len() > 1024 {
            return Err(Error::Unavailable);
        }
        let bytes = serde_json::to_vec(&serde_json::json!({
            "operation": "chat", "question": self.question,
            "context": context, "history": history
        }))
        .map_err(|_encoding| Error::Unavailable)?;
        if bytes.len() > MAX_INPUT {
            return Err(Error::TooLarge);
        }
        Ok(bytes)
    }
}

impl Authority {
    fn unchanged(&self, other: &Self) -> bool {
        self.csrf == other.csrf
            && self.selected == other.selected
            && self.archived == other.archived
            && self.identity.key_id == other.identity.key_id
            && self.identity.principal_id == other.identity.principal_id
            && self.identity.scope == other.identity.scope
            && self.identity.is_owner == other.identity.is_owner
            && self.identity.key_restricted == other.identity.key_restricted
            && self.identity.permissions == other.identity.permissions
    }

    fn summary(&self, store: &mut AccessStore<'_>, now: i64) -> Result<String, Error> {
        let actor = self.actor;
        let Some(id) = self.selected else {
            let page = store
                .visible_workspaces_page(actor, None, 100, now)
                .map_err(|error| response::operation(error, Error::Forbidden))?;
            let count = if page.next_cursor.is_some() {
                "more than 100".to_owned()
            } else {
                page.workspaces.len().to_string()
            };
            return Ok(format!(
                "Role: instance admin. No workspace selected. Visible workspaces: {count}."
            ));
        };
        let role = match self.identity.scope {
            AdminKeyScope::Workspace(_) if self.identity.is_owner => "workspace owner",
            AdminKeyScope::Workspace(_) => "workspace admin",
            AdminKeyScope::Instance => "instance admin",
        };
        if self.archived {
            return Ok(format!("Role: {role}. Workspace: archived."));
        }
        let overview = store
            .workspace_overview(actor, id, 1, now)
            .map_err(|error| response::operation(error, Error::Forbidden))?;
        let can = |name| {
            if self
                .identity
                .permissions
                .as_ref()
                .is_some_and(|p| p.includes(name))
            {
                "yes"
            } else {
                "no"
            }
        };
        Ok(format!(
            "Role: {role}. Workspace: active. Active shelves: {}. Books: {}. \
             Active entries: {}. Archived entries: {}. Active clients: {}. \
             Credentials expiring within 7 days: {}. Open invitations: {}. \
             Can create shelves: {}. Can invite readers: {}. Can invite writers: {}.",
            overview.totals.shelves,
            overview.totals.books,
            overview.totals.entries,
            overview.totals.archived_entries,
            overview.access.active_clients,
            overview.access.credentials_expiring_within_7d,
            overview.access.pending_invitations,
            can("create_shelf"),
            can("invite_read"),
            can("invite_write")
        ))
    }
}

pub(super) fn private(path: &Path) -> bool {
    socket::trusted(path).is_some()
}

pub(in crate::workspace_http::browser) fn handle(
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
    let path = manager.local_chat_path().ok_or(Error::NotFound)?;
    let request = Question::parse(&input.body)?;
    let selection = request.workspace_id.as_deref();
    let before = authority(state, store, input, selection, now)?;
    let _slot = manager
        .slots
        .try_acquire()
        .map_err(|_busy| Error::Unavailable)?;
    let bytes = request.frame(&before, store, now)?;
    let answer = socket::exchange::<Answer>(path, &bytes, 12 * 1024, 22);
    let now = crate::instance_tls::now().map_err(|_clock| Error::Unavailable)?;
    let current = authority(state, store, input, selection, now)?;
    if !before.unchanged(&current) {
        return Err(Error::Forbidden);
    }
    match answer? {
        value @ Answer::Unavailable {} => response::success(value),
        Answer::Answered { answer } if plain(&answer) => {
            response::success(Answer::Answered { answer })
        }
        _ => Err(Error::Unavailable),
    }
}
