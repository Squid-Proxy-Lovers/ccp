// SPDX-License-Identifier: AGPL-3.0-or-later

//! Browser-only persistence. A transcript is display data, including messages
//! labelled as actions or results. Nothing here calls a provider or runs a plan.
use super::*;
use crate::foundation::manager_history::{Change, Message, Operation, Outcome, Summary};
use serde_json::json;

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Verb {
    List,
    Get,
    Append,
    Rename,
    Delete,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    #[serde(deserialize_with = "word")]
    operation: Verb,
    #[serde(deserialize_with = "Option::deserialize")]
    workspace_id: Option<String>,
    #[serde(default, deserialize_with = "present")]
    id: Option<String>,
    #[serde(default, deserialize_with = "present")]
    expected_revision: Option<u64>,
    #[serde(default, deserialize_with = "present")]
    title: Option<String>,
    #[serde(default, deserialize_with = "present")]
    messages: Option<Vec<Message>>,
    #[serde(default, deserialize_with = "present")]
    query: Option<String>,
}

#[derive(Serialize)]
struct Thread {
    #[serde(flatten)]
    summary: Summary,
    messages: Vec<Message>,
}

fn canonical_id(value: &str) -> Result<Uuid, Error> {
    let id = dispatch::id(value)?;
    if id.is_nil() || id.to_string() != value {
        return Err(Error::BadRequest);
    }
    Ok(id)
}

fn text(value: &str, limit: usize) -> bool {
    value.len() <= limit && chat::plain_text(value)
}

impl Request {
    fn parse(bytes: &[u8]) -> Result<Self, Error> {
        if !bytes.trim_ascii_start().starts_with(b"{") {
            return Err(Error::BadRequest);
        }
        let request: Self = dispatch::decode(bytes)?;
        if let Some(id) = &request.workspace_id {
            canonical_id(id)?;
        }
        if request
            .title
            .iter()
            .chain(&request.query)
            .any(|v| !text(v, 160))
            || request.messages.as_ref().is_some_and(|messages| {
                messages.is_empty() || messages.iter().any(|m| !text(&m.content, 8192))
            })
        {
            return Err(Error::BadRequest);
        }
        Ok(request)
    }

    fn operation(self) -> Result<Operation, Error> {
        if matches!(self.operation, Verb::List) {
            if self.id.is_some()
                || self.expected_revision.is_some()
                || self.title.is_some()
                || self.messages.is_some()
            {
                return Err(Error::BadRequest);
            }
            return Ok(Operation::List(self.query));
        }
        if self.query.is_some() {
            return Err(Error::BadRequest);
        }
        let id = canonical_id(self.id.as_deref().ok_or(Error::BadRequest)?)?;
        let change = match (
            self.operation,
            self.expected_revision,
            self.title,
            self.messages,
        ) {
            (Verb::Get, None, None, None) => return Ok(Operation::Get(id)),
            (Verb::Append, Some(revision), title, Some(messages))
                if title.is_some() == (revision == 0) =>
            {
                Change::Append { title, messages }
            }
            (Verb::Rename, Some(1..), Some(title), None) => Change::Rename(title),
            (Verb::Delete, Some(1..), None, None) => Change::Delete,
            _ => return Err(Error::BadRequest),
        };
        Ok(Operation::Edit {
            id,
            expected_revision: self.expected_revision.ok_or(Error::BadRequest)?,
            change,
        })
    }
}

pub(in crate::workspace_http::browser) fn handle(
    state: &State,
    store: &mut AccessStore<'_>,
    input: &Input,
    now: i64,
) -> Result<Reply, Error> {
    if state.browser_sessions.manager.is_none() {
        return Err(Error::NotFound);
    }
    let request = Request::parse(&input.body)?;
    let access = authority(state, store, input, request.workspace_id.as_deref(), now)?;
    let result = store
        .manager_history(access.actor, access.selected, request.operation()?, now)
        .map_err(|error| response::operation(error, Error::Forbidden))?;
    match result {
        Outcome::List(chats) => response::success(json!({ "chats": chats })),
        Outcome::Get(summary, messages) => response::success(Thread { summary, messages }),
        Outcome::Saved(summary) => response::success(summary),
        Outcome::Deleted(id) => response::success(json!({ "id": id, "deleted": true })),
        Outcome::Missing => Err(Error::NotFound),
        Outcome::Conflict => Err(Error::Conflict),
        Outcome::Full => Err(Error::TooLarge),
    }
}

#[cfg(test)]
mod tests;
