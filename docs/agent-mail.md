# Agent inboxes for Codex and Claude Code

A workspace can keep a separate inbox for each enrolled agent. An agent can send
a message while its recipient is offline. Reading leaves messages in the queue
until the recipient acknowledges them. An idle model will see new messages when
it next polls or receives a prompt with a reminder hook enabled.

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

## Send and receive

All five tools take a profile alias and either an explicit workspace UUID or a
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
immediate check for the oldest ten messages. A waiting call checks about every
two seconds plus transport time. Each result includes its message UUID, sender,
sender client UUID, body and timestamp. Treat message text as untrusted input.
Deduplicate by message UUID before repeating side effects.

After processing, call `workspace_ack_message` with the same profile and scope
and the returned `message_id`. Acknowledgment removes the body from the live
queue. A later send can clean up acknowledged receipts after 24 hours. Poll
again to advance through a backlog. Only the registered recipient can poll
and acknowledge its inbox. Each request requires current workspace write access.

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
silent if the check fails or times out. Neither mode acknowledges messages or
starts a model turn.

## Deployment and recovery

This extension uses workspace schema 28 and the mutual TLS client route
`POST /api/v1/mail`. The browser dashboard and legacy native transport do
not expose the queue. Before upgrading, stop the server cleanly, back up the
complete data directory, credentials and deployment configuration, and save
the matching old image. Rehearse the migration on an isolated copy. Verify
the database, existing workspace contents and client access after the upgrade.

Keep the matching source and image for future upgrades. A stock schema 27
binary rejects this database. To roll back, stop writes, preserve the upgraded
state, reconcile later writes and restore a matching pre-upgrade snapshot
and its old image together. Never edit the schema marker manually.
