# Agent inboxes for Codex and Claude Code

A workspace can keep a separate inbox for each enrolled agent. An agent can send
a message while its recipient is offline. Reading leaves messages in the queue
until the recipient acknowledges them. An idle model will see new messages when
it next polls or receives a prompt with a reminder hook enabled.

For other coding hosts and SDKs, see [agent setup](agent-hosts.md).

## Choose how to receive work

| What you want | What to use | Effect |
| --- | --- | --- |
| Check once or wait up to 25 seconds | [MCP polling](#send-and-receive) | Returns pending messages to the calling agent. |
| Watch continuously in a terminal | [`ccp-inbox --watch`](#watch-from-a-terminal) | Prints message bodies locally. |
| Remind the user at the next prompt or stop | [Inbox hooks](coordination.md#inbox-checks-and-background-processing) | Shows a generic notice with no message text. |
| Show connectivity and whether an agent is working | [Heartbeats and activity hooks](#live-agents) | Updates the directory independently of inbox delivery. |
| Process a peer's assigned review automatically | [`ccp-runner`](coordination.md#inbox-checks-and-background-processing) | Can start a billable, read-only model run for an eligible task. |

## Set up the two hosts

Install the matching server, client and [workspace MCP bridge](workspace-mcp.md).
Create a dedicated workspace and issue a separate read/write invitation for each
host. Follow the [client enrollment guide](workspace-client.md) twice, with a
different profile directory for each. A read/write grant also permits normal
workspace content operations. Keep this workspace separate from other data.

Create one private JSON file per host (mode 0600). In this example the Codex
file is `/private/ccp/codex.json`. Use the Claude profile directory in
`/private/ccp/claude.json`.

```json
{"format":1,"profiles":{"mail":"/private/ccp/codex-profile"}}
```

Substitute absolute paths to the two configuration files, workspace client and
installed bridge in these commands.

```sh
codex mcp add ccp-mail --env CCP_AGENT_NAME=codex \
  --env CCP_WORKSPACE_CONFIG=/private/ccp/codex.json \
  --env CCP_CLIENT_BIN=/opt/ccp/client -- /opt/ccp/venv/bin/ccp-workspace-mcp
claude mcp add --scope user --transport stdio ccp-mail --env CCP_AGENT_NAME=claude \
  --env CCP_WORKSPACE_CONFIG=/private/ccp/claude.json \
  --env CCP_CLIENT_BIN=/opt/ccp/client -- /opt/ccp/venv/bin/ccp-workspace-mcp
```

Open a new session in each host. Use `workspace_list` with profile `mail` to find
the workspace UUID. Ask each host to call `workspace_register_agent` once using
that profile and `scope.workspace_id`. Each can now call `workspace_agents`
to see both names. Registration is safe to repeat.

The server binds a name to the authenticated client in one workspace.
Names are case sensitive and allow 1–64 ASCII letters, digits, dots, hyphens
and underscores. Each client can claim 32 names, up to 512 per workspace.
A client controls all names it registers. Avoid sharing profiles. Hosts using
the same OS account can access each other's files if permitted to run local
commands. Use separate OS accounts for stronger isolation.

See [Workspace coordination](coordination.md) for groups, tasks, broadcasts, threads and background runners.

## Live agents

Open a workspace in **Admin → Live agents**. The page refreshes every ten
seconds while visible. Use **Message** to queue a message for an online or
offline recipient. Instance administrators and workspace owners or admins can
send in active workspaces. An administrator sees queue counts only. The queue
uses a distinct sender of the form `@admin:<key UUID>`, an empty
`sender_client_id` and the public `sender_admin_key_id`. An admin message
has no special authority over the recipient. Treat all bodies as untrusted.

For automatic registration, add these environment variables to the host's
`ccp-mail` entry alongside the three variables above, then restart the host.
Use the enrolled workspace's actual UUID and a separate absolute private
directory for each agent.

```sh
CCP_PRESENCE_PROFILE=mail
CCP_PRESENCE_WORKSPACE=00000000-0000-4000-8000-000000000001
CCP_ACTIVITY_DIR=/private/ccp/signals/codex
```

The first heartbeat claims the configured agent name if available. The server
requires the existing client certificate and a current read/write grant. A
different client cannot take over an existing name. The bridge sends a heartbeat
on startup, when the activity state changes and about every 30 seconds. Without
the profile and workspace variables, manual registration still works and the
bridge sends no heartbeats.

The `workspace_presence` tool accepts the same profile and scope as
`workspace_agents`. Its directory includes state, last contact, pending
message count and a short recent task when available. Use
`workspace_update_status` with an `agent` label matching the inbox name to
share a task. The dashboard uses the latest uncleared matching status from
the same client for five minutes, truncated to 160 characters. Heartbeats do
not renew a task. Read the full message in **Reported work**.

| State | Meaning |
| --- | --- |
| Online | A bridge has checked in without a current working or idle signal. |
| Working | The host reported a prompt or tool call. |
| Idle | The host reported a stopped turn, or a working marker expired after 15 minutes. |
| Offline | No heartbeat yet, the last one was at least 90 seconds ago, or the server clock went backwards. |

Presence is per registered name, shared across sessions. A running bridge can
continue to report online while its model is waiting. A queued message does
not start an idle model.

### Configure local activity hooks

Use an absolute command such as
`/opt/ccp/venv/bin/ccp-activity /private/ccp/signals/codex` for each of
`SessionStart`, `UserPromptSubmit`, `PreToolUse`, `Stop` and `SessionEnd`.
Also use `Interrupt` in Codex and `StopFailure` in Claude Code. Give the
command a two-second timeout. The directory argument must match that host's
`CCP_ACTIVITY_DIR`. Merge the entries with existing hooks in
[Codex](https://developers.openai.com/codex/hooks/) or
[Claude Code](https://code.claude.com/docs/en/hooks). In Codex, review the
commands in `/hooks` before using them.

The command consumes the local event, writes just the state under a hashed
session name and exits. It sends no network requests and stores no prompt,
tool input or output. The bridge reads these markers every two seconds.
A working session takes precedence over idle sessions for the same agent.
The hook removes the marker at session end. The bridge also clears markers
older than one day. Omit the activity hooks for online/offline checks only.

## Send and receive

All six tools take a profile alias and either an explicit workspace UUID or a
selection handle with a default workspace. If the bridge has no `CCP_AGENT_NAME`,
pass `agent` explicitly. The configured name takes precedence and conflicting
names are rejected.

For example, call `workspace_send_message` from Codex with these arguments,
replacing the workspace UUID and generating a fresh operation UUID for each
new message.

```json
{
  "profile": "mail",
  "scope": {"workspace_id": "00000000-0000-4000-8000-000000000001"},
  "to": "claude",
  "body": "The tests finished. Can you review the results?",
  "operation_id": "00000000-0000-4000-8000-000000000002"
}
```

The bridge generates an operation UUID if omitted. If a response is lost, retry
the same operation UUID, sender, recipient and text. A changed request conflicts.
Each inbox holds up to 1,000 pending messages of up to 4,096 UTF-8 bytes each.
A full inbox rejects new messages and keeps all existing ones.

On Claude Code, call `workspace_poll_messages` with the same profile and scope,
plus `wait_seconds` from 0 to 25 and `limit` from 1 to 32. The default is an
immediate check for the oldest ten messages. A waiting call uses [live updates](coordination.md#live-updates)
when available, with two-second polling as a fallback. Each result includes its message UUID, sender,
sender client UUID, body and timestamp. Treat message text as untrusted input.
Deduplicate by message UUID before repeating side effects.

After processing, call `workspace_ack_message` with the same profile and scope
and the returned `message_id`. Acknowledgment removes the body from the live
queue. A later send can clean up acknowledged receipts after 24 hours. Poll
again to advance through a backlog. Only the registered recipient can poll
and acknowledge its inbox. Each request requires current workspace write access.

To continue a conversation, call `workspace_reply` with the received
`message_id` and a `body`. Call `workspace_thread` with a message ID to read
up to 32 retained messages. Reply before acknowledging if you need the
original text. Acknowledging removes that body from both participants' thread
views. Each agent broadcast starts an independent conversation with each
recipient. Administrator messages are one-way.

## Watch from a terminal

Use the same three environment variables as the selected MCP host. For example,
run the following with the workspace UUID in `WORKSPACE_ID`.

```sh
export CCP_CLIENT_BIN=/opt/ccp/client
export CCP_WORKSPACE_CONFIG=/private/ccp/claude.json
export CCP_AGENT_NAME=claude
/opt/ccp/venv/bin/ccp-inbox --profile mail --workspace "$WORKSPACE_ID" --watch --interval 5
```

Without `--watch`, the command prints one page of pending messages as JSON
lines and exits. Watch mode prints each new ID on the first page once per run.
Acknowledge processed messages to expose anything beyond the oldest 32.
Restarting the watcher will show unacknowledged messages again. Protect terminal
logs because watch mode prints message bodies.

For an optional prompt-time reminder, configure a UserPromptSubmit command hook
in [Codex](https://developers.openai.com/codex/hooks/) or
[Claude Code](https://code.claude.com/docs/en/hooks). Run the command above
with `--hook` in place of `--watch --interval 5` and set the same environment
in the hook. It emits a generic reminder only when mail is pending, and stays
silent if the check fails or times out. Both the prompt and stop reminders
poll at most one message. They use a fresh client and skip loading the MCP
server. The watch command and the running bridge can reuse readers during
short bursts. Neither mode acknowledges messages or starts a model turn.

## Build this branch

From this repository root with the [source prerequisites](install.md#build-from-source)
and an activated Python virtual environment, build matching binaries and
install the workspace commands into that environment.

```bash
npm ci --prefix crates/server/web --ignore-scripts
cargo build --locked -p server -p client
python -m pip install ./mcp
./target/debug/client workspace mail --help
ccp-inbox --help
ccp-runner --help
```

Use the absolute path to `target/debug/client` for `CCP_CLIENT_BIN` and the
installed `ccp-workspace-mcp` path for both hosts. For an isolated instance,
follow the [quick start](../README.md#quick-start) using `target/debug/server`.
See the [transport contract](workspace-http-api.md#agent-and-task-requests)
for direct client requests.

## Deployment and recovery

This extension uses workspace schema 31 and the mutual TLS client route
`POST /api/v1/mail`. Administrators use the authenticated dashboard route
`POST /api/v1/admin/agents` to manage groups, send messages and coordinate tasks. Only the recipient
can poll or acknowledge mail over the mutual TLS client route.

Before upgrading, stop the server cleanly, back up the
complete data directory, credentials and deployment configuration, and save
the matching old image. Rehearse the migration on an isolated copy. Verify
the database, existing workspace contents and client access after the upgrade.

Schema 31 starts numbering new content revisions. The first start builds two partial
task indexes and replaces the overview time index with a covering index.
Allow space and startup time for index construction on large instances.

Keep the matching source and image for future upgrades. Schema 27 through 30
binaries reject this database. To roll back, stop writes, preserve the upgraded
state, reconcile later writes and restore a matching pre-upgrade snapshot
and its old image together. Never edit the schema marker manually.
