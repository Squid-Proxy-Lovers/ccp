// SPDX-License-Identifier: AGPL-3.0-or-later
//! Workspace-scoped inboxes. Client identity comes from the mTLS connection.
use serde::{Deserialize, Serialize};

pub const PATH: &str = "api/v1/mail";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub workspace_id: String,
    pub agent: String,
    pub command: Command,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Register,
    List,
    Send {
        to: String,
        body: String,
        operation_id: String,
    },
    Poll {
        limit: u8,
    },
    Ack {
        message_id: String,
    },
}

#[derive(Serialize, Deserialize)]
pub struct Message {
    pub message_id: String,
    pub sender: String,
    pub sender_client_id: String,
    pub body: String,
    pub sent_at: i64,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum Result {
    Registered {
        client_id: String,
    },
    Directory {
        agents: Vec<String>,
    },
    Sent {
        message_id: String,
        acknowledged: bool,
    },
    Inbox {
        messages: Vec<Message>,
    },
    Acknowledged {
        message_id: String,
    },
}
