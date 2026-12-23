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
    Heartbeat {
        state: Activity,
    },
    Presence,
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

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Activity {
    Online,
    Working,
    Idle,
}

#[derive(Serialize, Deserialize)]
pub struct Agent {
    pub name: String,
    pub state: String,
    pub last_seen: Option<i64>,
    pub pending: i64,
    pub task: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dashboard {
    pub workspace_id: String,
    pub command: DashboardCommand,
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum DashboardCommand {
    List,
    Send {
        to: String,
        body: String,
        operation_id: String,
    },
}

#[derive(Serialize, Deserialize)]
pub struct Message {
    pub message_id: String,
    pub sender: String,
    pub sender_client_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender_admin_key_id: Option<String>,
    pub body: String,
    pub sent_at: i64,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum Result {
    Registered {
        client_id: String,
    },
    Presence {
        observed_at: i64,
        offline_after: i64,
        agents: Vec<Agent>,
    },
    Heartbeat {
        last_seen: i64,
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
