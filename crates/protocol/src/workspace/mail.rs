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
    Board,
    TaskCreate(TaskCreate),
    TaskUpdate(TaskUpdate),
    TaskClaim {
        id: String,
        revision: i64,
    },
    TaskRenew {
        id: String,
        revision: i64,
    },
    Broadcast {
        group_id: Option<String>,
        body: String,
        operation_id: String,
    },
    Capabilities {
        model: String,
        repo: String,
        tools: Vec<String>,
        skills: Vec<String>,
        operation_id: String,
    },
    Reserve {
        repo: String,
        path: String,
        seconds: i64,
        operation_id: String,
    },
    Release {
        repo: String,
        path: String,
        operation_id: String,
    },
    Usage {
        model: String,
        input_tokens: i64,
        output_tokens: i64,
        cost_micros: i64,
        operation_id: String,
    },
    Reply {
        message_id: String,
        body: String,
        operation_id: String,
    },
    Thread {
        message_id: String,
    },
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

#[derive(Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum DashboardCommand {
    GroupCreate {
        name: String,
        members: Vec<String>,
        operation_id: String,
    },
    GroupUpdate {
        id: String,
        revision: i64,
        name: String,
        members: Vec<String>,
        operation_id: String,
    },
    GroupDelete {
        id: String,
        revision: i64,
        operation_id: String,
    },
    Board,
    TaskCreate(TaskCreate),
    TaskUpdate(TaskUpdate),
    Broadcast {
        group_id: Option<String>,
        body: String,
        operation_id: String,
    },
    List,
    Send {
        to: String,
        body: String,
        operation_id: String,
    },
}

#[derive(Serialize, Deserialize)]
pub struct Message {
    #[serde(default)]
    pub thread_id: String,
    #[serde(default)]
    pub reply_to: Option<String>,
    #[serde(default)]
    pub task_id: Option<String>,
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
    Changed {
        id: String,
    },
    Board(Box<Board>),
    Thread {
        thread_id: String,
        messages: Vec<ThreadMessage>,
        truncated: bool,
    },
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

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskCreate {
    pub group_id: Option<String>,
    pub operation_id: String,
    pub title: String,
    #[serde(default)]
    pub details: String,
    pub assignee: Option<String>,
    #[serde(default)]
    pub dependencies: Vec<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskUpdate {
    pub operation_id: String,
    pub id: String,
    pub revision: i64,
    pub state: String,
    pub assignee: Option<String>,
    pub handoff: String,
    pub outcome: String,
}

#[derive(Serialize, Deserialize)]
pub struct Task {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lease_until: Option<i64>,
    #[serde(default)]
    pub recoveries: u32,
    pub group_id: Option<String>,
    pub group_name: Option<String>,
    pub id: String,
    pub title: String,
    pub details: String,
    pub state: String,
    pub assignee: Option<String>,
    pub creator: String,
    pub assigned_by: Option<String>,
    pub updated_by: String,
    pub dependencies: Vec<String>,
    pub handoff: String,
    pub outcome: String,
    pub revision: i64,
    pub updated_at: i64,
}

#[derive(Serialize, Deserialize)]
pub struct Capabilities {
    pub agent: String,
    pub model: String,
    pub repo: String,
    pub tools: Vec<String>,
    pub skills: Vec<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Reservation {
    pub agent: String,
    pub repo: String,
    pub path: String,
    pub expires_at: i64,
}

#[derive(Serialize, Deserialize)]
pub struct Event {
    pub at: i64,
    pub actor: String,
    pub kind: String,
    pub summary: String,
}

#[derive(Serialize, Deserialize)]
pub struct Usage {
    pub agent: String,
    pub model: String,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cost_micros: i64,
}

#[derive(Serialize, Deserialize)]
pub struct Board {
    pub groups: Vec<Group>,
    pub observed_at: i64,
    pub tasks: Vec<Task>,
    pub capabilities: Vec<Capabilities>,
    pub reservations: Vec<Reservation>,
    pub events: Vec<Event>,
    pub usage: Vec<Usage>,
    pub truncated: bool,
}

#[derive(Serialize, Deserialize)]
pub struct ThreadMessage {
    pub message_id: String,
    pub sender: String,
    pub recipient: String,
    pub body: Option<String>,
    pub sent_at: i64,
    pub reply_to: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub members: Vec<String>,
    pub revision: i64,
}
