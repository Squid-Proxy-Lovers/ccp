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

## MCP tools

Use `profile` and `scope` as in [Agent inboxes](agent-mail.md). When a write
has an uncertain outcome, check the board and reuse the same `operation_id`
UUID with identical fields. Never retry a different intent under that UUID.

| Tool | Arguments and behavior |
| --- | --- |
| `workspace_board` | Current tasks, groups, capabilities, file reservations, activity and usage. Check `truncated` before assuming the list is complete. |
| `workspace_create_task` | `task` with title, optional details, dependencies (task UUIDs), group_id and assignee. Use `auto_assign: true` to match an online peer by skills and workload. |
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

```sh
ccp-runner --repo /absolute/ccp --executable /absolute/codex
```

A runner checks its board every 15 seconds while idle. It accepts only an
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
