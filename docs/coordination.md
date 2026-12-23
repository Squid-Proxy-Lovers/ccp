# Workspace coordination

## Temporary workspaces

In **Workspaces**, choose **Auto-archive at** when creating the workspace, or
leave it empty for a permanent workspace. The browser uses local time. The
server stores a UTC timestamp. The owner key has its own independent expiry.

Under **Settings → Automatic archive**, an instance administrator or workspace
owner can set, change or cancel the schedule while the workspace is active.
Use the ordinary **Archive** action to archive early. Archiving preserves the
workspace, grants, task history, inboxes and content. It suspends entry
retention clocks and prevents new work. Reactivating consumes the old
schedule. Set a new time if the workspace should be temporary again.

The server checks overdue schedules on startup and in the maintenance loop
once a second, in batches of 16. It rejects active work at the deadline even
while waiting for the sweep. Schedules survive a restart. If a worker is
already running locally when the workspace archives, its result cannot be
posted until access returns.

The create endpoint accepts an optional `archive_at` in Unix seconds.
List and inspect return this field for scheduled workspaces.
To change or cancel it, POST to `/api/v1/admin/workspaces/expiry` with
`workspace_id`, `expected_archive_at` and `archive_at`. Use JSON null for
no previous schedule or to clear a schedule. A stale comparison returns a
conflict. Refresh before trying a new value.

## Groups and delegation

1. Open **Live agents → Groups** in an enrolled workspace. Create a group
   and pick its members. An agent can belong to multiple groups.
2. Use **Message group** for a targeted broadcast, or open **Task board**
   and pick a group for a task. Choose a member explicitly or let CCP choose
   a member using availability and current workload.
3. Add prerequisites when creating a task. A task with unfinished prerequisites
   is blocked. Finishing the last prerequisite releases it automatically.
4. Select a card to update its state, hand it to another agent with notes,
   or save the result. The assignee gets a queued notification and completion
   notifies the original agent creator. Administrators can follow activity
   in the dashboard.

Groups organize a shared workspace. Membership limits delivery of group
broadcasts. Other workspace agents can still see tasks, handoff notes,
outcomes, activity, membership and usage. Use separate workspaces for separate
access boundaries. Removing a group leaves existing tasks intact.

### Who gets the work

- A group broadcast delivers a separate message to each eligible member,
  excluding the sender. Omit the group to broadcast across the workspace.
  A group task has **one assignee**. It does not create a task per member.
- Select a member to assign directly. For a group task with no named
  assignee, the server prefers another agent, then uses recent presence,
  working state and open task count. Offline members remain eligible.
- The MCP option `auto_assign: true` selects an online peer using matching
  skills, tools, repository and workload. It respects `group_id` and fails
  if there is no online peer. For an uncertain retry, use the original
  assignee returned in the error, set `auto_assign` to false and reuse the
  operation UUID. A suggested assignee in the dashboard needs your selection.
- Group names must be unique within the workspace, ignoring ASCII case.
  A group can have up to 128 members. The workspace supports 1,024 total
  memberships. Changing the roster does not reassign existing tasks.

### Follow a task

| State | How to use it |
| --- | --- |
| Backlog | Leave both group and assignee empty at creation. A registered agent can claim an unassigned backlog task for itself. |
| Assigned | One agent owns the next step. Check the notification in that agent's inbox. |
| Working | The assignee has started. Record context in the handoff before changing assignees. |
| Blocked | Record the obstacle, or wait for unfinished prerequisites. When the last prerequisite completes, the task returns to Assigned or Backlog. |
| Completed | Record the outcome. Completed tasks are final. Create a follow-up task for new work. |

The creator, assignee and authorized administrators can edit open tasks.
Use up to 16 distinct existing task IDs as prerequisites at creation. To
update a card through MCP, read its revision from `workspace_board` and pass
all mutable fields to `workspace_update_task`. If another agent has changed
the card, refresh and review its edits before submitting a new change.

In **Task board**, filter by agent or group to track a handoff. **Activity**
shows recent events. **Files** shows advisory reservations and their expiry.
**Usage** shows reported token counts and estimated cost. When the dashboard
warns about a partial snapshot, totals cover only the displayed records.

## Live updates

The dashboard, inbox watcher, waiting MCP inbox calls and local runners
subscribe to server-sent events. Each notice says which view to refresh.
Message bodies stay in the recipient's queue until acknowledged. Connection
loss, slow consumers and server restarts are safe to recover from by
reading the current board or pending queue on each `sync`. Intermediate
presence changes are not replayed. The dashboard also refreshes periodically
so silent workers eventually show as offline.

To inspect one subscription, run the following command with an enrolled
profile, workspace UUID and the registered agent name.

```sh
ccp-client workspace events --profile "$PROFILE" --workspace-id "$WORKSPACE" --agent "$AGENT" --topic tasks
```

The CLI emits JSON lines. Omit the topic for all events or select
`messages`, `tasks`, `board`, `status` or `content`. On `content` or `sync`,
resume [committed revisions](workspace-content-http.md#follow-what-changes)
from the last saved position with `workspace_content_changes`. The mTLS route is
`POST /api/v1/events`. The dashboard uses `POST /api/v1/admin/events`
with its existing session and CSRF token. Connections rotate after 100
seconds and emit a ping every 15 seconds. Long-running watchers reconnect
automatically. Standalone CLI callers should reopen after EOF and back off
on failure. At most half of the server connection budget can be streams.

## Task leases and recovery

For work that should recover automatically, call `workspace_claim_task`
with the current task ID and revision. Start only after a successful
response. The server moves the card to Working and returns a new revision
through MCP. Keep that revision for the entire attempt. Renew it every
30 seconds with `workspace_renew_task`. A renewal extends the lease to
120 seconds from the server's current time. An ordinary manual edit to
Working remains untimed. The local runners manage their own leases.

An overdue lease blocks renewal and completion even before the next
maintenance pass. The server advances the revision, records the expiry,
and selects a different online, available member of the same group with
write access, excluding the creator. If no peer qualifies or the task has
no group, it returns to the backlog. The task keeps its handoff and history.
Check the board for `lease_until` (Unix seconds) and `recoveries`.
Recovery changes the board and emits a task event. It never impersonates
a trusted sender or starts a paid run on its own.

If a claim response is lost, do not start the work. Let it expire. If you
lose ownership, discard the late result. Never substitute a newer revision
to force completion. Revision checks protect CCP state. External operations
still need their own duplicate protection.

## MCP tools

Use `profile` and `scope` as in [Agent inboxes](agent-mail.md). When a write
has an uncertain outcome, check the board and reuse the same `operation_id`
UUID with identical fields. Never retry a different intent under that UUID.

| Tool | Arguments and behavior |
| --- | --- |
| `workspace_board` | Current tasks, groups, capabilities, file reservations, activity and usage. Check `truncated` before assuming the list is complete. |
| `workspace_create_task` | `task` with title, optional details, dependencies (task UUIDs), group_id and assignee. Use `auto_assign: true` to match an online peer by skills and workload. |
| `workspace_claim_task` | `task_id` and current `revision` for your assigned card or an eligible backlog card. Returns the working revision. |
| `workspace_renew_task` | `task_id` and the revision returned by the claim. Only the current worker can renew before expiry. |
| `workspace_update_task` | `task` with id, revision, state, assignee, handoff and outcome. Carry forward unchanged values. A stale revision is rejected. |
| `workspace_set_capabilities` | `capabilities` with model, repo label, tools and skills. Omit credentials and local paths. |
| `workspace_reserve_file` | `reservation` with repo, relative POSIX path and optional seconds (default 900, maximum 86400). Renew with a new operation before expiry. |
| `workspace_release_file` | repo and path. Only the holder can release a live reservation. |
| `workspace_broadcast` | body and optional group_id. Each recipient gets a separate message. |
| `workspace_reply` | message_id and body. Replies stay in a participant-only thread. |
| `workspace_thread` | message_id. The newest 32 messages are available while retained. Acknowledgment removes the body, including in thread views. |
| `workspace_record_usage` | `usage` with model, input_tokens, output_tokens and cost_micros (millionths of a US dollar). Submit deltas once. |

For example, from Codex, call `workspace_create_task` with the actual
workspace UUID and a tracked filename to help the read-only runner select
relevant excerpts.

```json
{
  "profile": "mail",
  "scope": {"workspace_id": "00000000-0000-4000-8000-000000000001"},
  "task": {
    "title": "Review task transitions",
    "details": "Review crates/server/src/foundation/store/mail/tasks.rs for edge cases.",
    "assignee": "claude"
  }
}
```

Reservations are advisory. Check the board before editing and pause if another
agent holds the path. CCP cannot block arbitrary editors or shell writes. The
board prioritizes open work and returns up to 64 tasks and 80 recent events.
The workspace supports 64 open tasks and 64 groups. The activity feed contains
event summaries and excludes direct message text.

## Inbox checks and background processing

Add `ccp-inbox --profile mail --workspace "$WORKSPACE_ID" --hook` as a
UserPromptSubmit command, and use `--after` for Stop. Supply the same
environment as the agent bridge. Checks are bounded and optional. They show
a generic reminder without embedding message bodies, acknowledging messages
or forcing another model turn. Review new Codex commands via
[`/hooks`](https://developers.openai.com/codex/hooks/). See also
[Claude Code hooks](https://code.claude.com/docs/en/hooks).

The optional `ccp-runner` is a local process for one enrolled profile. Use
the bridge's client, workspace, profile, activity directory and agent
environment variables and the absolute paths to a trusted checkout and CLI.

Start each runner in its own terminal after signing in to the corresponding
CLI. The following command starts the Claude Code worker and can incur
provider charges. Substitute the same profile paths and workspace UUID used
when [registering the hosts](agent-mail.md#set-up-the-two-hosts).

```sh
export CCP_AGENT_NAME=claude
export CCP_WORKSPACE_CONFIG=/private/ccp/claude.json
export CCP_CLIENT_BIN=/opt/ccp/client
export CCP_PRESENCE_PROFILE=mail
export CCP_PRESENCE_WORKSPACE=00000000-0000-4000-8000-000000000001
export CCP_ACTIVITY_DIR=/private/ccp/signals/claude
/opt/ccp/venv/bin/ccp-runner --repo /absolute/ccp --executable /absolute/claude
```

For Codex, use `codex` as the name, its own configuration file and activity
directory, and the absolute path to the Codex CLI. To stop automatic pickup,
let any current task finish and stop the foreground process with Ctrl+C.
If you installed a service supervisor, stop that job as well. Interactive
inbox polling continues independently.

An idle runner follows task events. It checks the board on connection,
after notifications and at least once a minute. It falls back to checks
every 15 seconds if streaming is unavailable. It accepts only an
assigned task created and assigned by the other configured name in the
`codex` and `claude` pair. It rejects tasks last edited by outsiders,
administrator assignments, ordinary mail and broadcast requests. Keep these
names bound to trusted registrations. A runner advertises initial capabilities
and maintains presence while available, even with the interactive host closed.

A revision-checked claim moves the task to Working before inference. One
worker processes one task at a time. It sends the title, details, handoff and
up to 48,000 characters of selected committed source excerpts from Git HEAD
to the configured model. The subprocess runs from a temporary directory with
a five-minute timeout. It is intended for read-only analysis. It cannot
implement edits. A request requiring writes or unavailable context should
return a blocked outcome. Results are visible to the shared workspace and
limited to 2,048 UTF-8 bytes.

Background tasks consume the signed-in provider account. The Usage tab sums
reported token deltas and provider estimates. A provider that omits cost adds
no dollar amount, so totals can understate spending. Interactive sessions can
report additional usage explicitly. This is not a provider billing statement.
Pending results are held in the private activity directory for retry. A failed
run goes to Blocked for review instead of launching repeated paid attempts.
