# Read workspace context through MCP

For generated host configurations, connection checks and a one-shot JSON
interface, see [coding agents and custom harnesses](agent-hosts.md).

This stdio bridge connects an agent host to configured workspace
client profiles. It exposes current workspace metadata and explicit caller
selections, shelves, books, entries and revision history, plus shelf/book creation.
It also exposes durable entry mutations and guarded outcome controls.
Relevant guidance is returned automatically with successful addressed tool calls
and can also be refreshed explicitly. Explicit client-owned status tools are
available below. For agent registration, presence and delivery, see
[agent inboxes](agent-mail.md). For delegated tasks, group messaging, file
reservations and usage, see [coordination tools](coordination.md#mcp-tools).
A separate
[desktop panel](workspace-browser-session.md#use-the-desktop-panel) supports
human administration and context editing. The supported native
`ccp-mcp-server` entry point stays available.

[Documentation index](README.md) · [Workspace client](workspace-client.md) ·
[Selection contract](workspace-selection.md)

## Configure the local bridge

Create and enroll or recover the private client profiles first. Use matching
workspace client and MCP builds. From a development checkout, install the package
with `python -m pip install -e ./mcp`; it provides `ccp-workspace-mcp` alongside the
native command.

Create an owner-only JSON configuration file. Use absolute paths and aliases
containing letters, numbers, underscores or hyphens:

```json
{
  "format": 1,
  "profiles": {
    "office": "/absolute/path/to/private/original-profile",
    "office-recovered": "/absolute/path/to/private/recovered-profile"
  }
}
```

On Unix, set the configuration file to mode `0600`. It must be a regular file,
not a symlink, at most 64 KiB, with one to 32 aliases. Duplicate or unknown JSON
fields and unsupported formats are refused. The profile paths remain local and
are never returned by tools.

Configure only profiles this MCP host may use. Every participant using this local
bridge can invoke its configured aliases; selection handles do not create
separate permission roles.

Configure your MCP host with the installed command and two explicit environment
variables. Replace every example path with its actual absolute path:

```json
{
  "mcpServers": {
    "ccp-workspace": {
      "command": "/absolute/path/to/ccp-workspace-mcp",
      "env": {
        "CCP_WORKSPACE_CONFIG": "/absolute/path/to/workspace-mcp.json",
        "CCP_CLIENT_BIN": "/absolute/path/to/ccp-client"
      }
    }
  }
}
```

Claude reads this from `~/.claude.json` and Cursor from `~/.cursor/mcp.json`; add
the entry to the existing configuration. For Codex, add the equivalent tables to
`~/.codex/config.toml`:

```toml
[mcp_servers.ccp-workspace]
command = "/absolute/path/to/ccp-workspace-mcp"

[mcp_servers.ccp-workspace.env]
CCP_WORKSPACE_CONFIG = "/absolute/path/to/workspace-mcp.json"
CCP_CLIENT_BIN = "/absolute/path/to/ccp-client"
```

On Windows, use the [installed generation's bridge and client](client.md#register-the-workspace-bridge-on-windows),
double the backslashes in JSON paths and restrict the configuration file's ACL to
your user. Restart the host after changing its configuration.

The bridge runs over local stdio. It has no HTTP MCP listener, automatic binary
discovery, source build, enrollment or administrative tools. Tool arguments cannot
choose local paths or executables. The Rust client uses the profile's pinned
CA/name/instance and actual mTLS credential; it never falls back to native access.

### Change aliases without restarting

This requires the v0.2.2 bridge or later. On v0.2.1, restart the bridge
after editing its profile configuration.

To add, remove or redirect an alias, update the file named by
`CCP_WORKSPACE_CONFIG`. Write a complete private file beside the original,
then rename it into place. Call `workspace_profiles` to confirm the aliases.
The bridge validates the file before each tool call. Changing the config
location or `CCP_CLIENT_BIN` still requires a restart.

Each call uses one mapping through completion, including automatic guidance.
Unchanged aliases retain their selections. When the bridge observes an
alias removal or redirection, it resets that alias's selections and guidance
stamps. If you plan to reuse a name, confirm its removal with
`workspace_profiles` before adding it back. Edits between calls can go
unobserved. Select a target again before using a default. Complete pending
writes on the original profile before redirecting an alias.

If a replacement is missing, unreadable or invalid, `workspace_profiles`
reports a reload error. **Other tools continue using the last valid mappings.**
Repair the file and call `workspace_profiles` again. To revoke access, use
the server's grant controls. Removing a config file does not revoke access.

### Let the Linux and macOS installer register it

Use the [pinned Unix installer](install.md#macos-and-linux) with
`--workspace-mcp`, or run this command from the current checkout.

```bash
bash ./install.sh --client --workspace-mcp
```

It installs the MCP package and adds `ccp-workspace` beside the native `ccp`
entry in detected Claude (`~/.claude.json`), Cursor (`~/.cursor/mcp.json`)
and Codex (`~/.codex/config.toml`) configurations. The entry runs
`~/.ccp-mcp/venv/bin/ccp-workspace-mcp` with `CCP_CLIENT_BIN` set to the installed
client and `CCP_WORKSPACE_CONFIG` set to `~/.ccp-client/workspace-mcp.json`, or
`$CCP_CLIENT_HOME/workspace-mcp.json` when `CCP_CLIENT_HOME` is set. Use an
absolute path for `CCP_CLIENT_HOME`. The installer warns and skips workspace
registration for a relative path. Without the flag, the installer configures
only the native `ccp` entry.

The installer never creates, edits or replaces `workspace-mcp.json`. After
`ccp enroll` prints `Profile: <path>`, add that path to the private JSON file
shown above. Restart the host if the bridge failed to start, or
[check the live aliases](#change-aliases-without-restarting). The bridge requires at least one alias
to start. With the flag, the installer checks an existing file and warns
if it is not a regular file or has group or other permission bits.

Quit Claude Code and Cursor before installation. The installer adds missing JSON
entries together, saves one backup of each existing config it changes and keeps
any existing `ccp` and `ccp-workspace` entries. If it detects a concurrent edit
or a linked JSON config, it prints the entries for manual setup. Add only the
missing entries under `mcpServers`.

From the same checkout, `bash ./install.sh --uninstall` removes the
`ccp-workspace` entry from Claude and Cursor only when its command points to
the installer's `ccp-workspace-mcp`. It keeps `workspace-mcp.json` and your
profiles. Remove the matching Codex `[mcp_servers.ccp-workspace]` table and
its environment table by hand.

### Let the Windows installer register it

Pass `-WorkspaceMcp` to the v0.2.2 Windows installer or run
`.\install.ps1 -WorkspaceMcp` from a checkout to register
`ccp-workspace` alongside `ccp` in detected Claude, Cursor and Codex
configurations. The entry uses the installed generation's
`ccp-workspace-mcp.exe` and client, and points to `workspace-mcp.json`
in the client home. The installer never creates or edits that file. Create it as above, listing only the profiles the host may use, and
limit its ACL to your user. Without the switch, a new install registers only
`ccp`. Upgrades also refresh previously managed workspace entries. See
[Register the workspace bridge on Windows](client.md#register-the-workspace-bridge-on-windows)
for upgrades, rollback and uninstall.

## Keep an explicit selection handle

Call `workspace_selection_open` with no arguments. It returns a new random
`selection_id`. Retain that ID for subsequent selection calls. Each agent can
open an independent handle even when the host shares one MCP connection; sharing
a handle deliberately shares its preferences. The ID identifies local choices,
not a person, agent, registered client or server permission.

Selections begin empty for each handle/profile alias. They do not import saved
CLI choices, pick a default at enrollment, or add newly granted workspaces.
Calling `workspace_list` discovers access without changing any choices.

| Tool | Arguments and result |
| --- | --- |
| `workspace_profiles` | No arguments. Lists aliases without paths or [reports a reload error](#change-aliases-without-restarting) |
| `workspace_profile` | `profile`; returns public local trust/identity/expiry metadata, not current authority |
| `workspace_list` | `profile`, optional `limit` (1–500) and `after`; returns current accessible metadata and cursor |
| `workspace_selection_open` | No arguments; returns a new `selection_id` |
| `workspace_selection` | `profile`, `selection_id`; returns choices and their revision, initially 0 |
| `workspace_select` | `profile`, `selection_id`, `choice`; replaces the whole set/default after current discovery |
| `workspace_resolve` | `profile`, `selection_id`; returns all selected targets or an error |
| `workspace_target` | `profile` and either explicit `workspace_id` or `selection_id` for its default; returns one current target |

For `workspace_select`, the nested choice has this shape. Replace the workspace
UUIDs with accessible IDs, use the handle issued by the bridge, and inspect the
current revision before updating:

```json
{
  "profile": "office",
  "selection_id": "00000000-0000-4000-8000-000000000001",
  "choice": {
    "workspace_ids": ["00000000-0000-4000-8000-000000000002"],
    "default_workspace_id": "00000000-0000-4000-8000-000000000002",
    "expected_revision": 0
  }
}
```

A default must be in the selected set; omitting it leaves it unset. A successful
update increments the revision. A stale revision fails instead of overwriting
newer choices. An empty set clears preferences locally. An explicit target does
not need a selection handle and never changes any handle's choices.

## Refresh guidance explicitly

Call `workspace_guidance` with a configured profile alias. Omit `scope` for global
guidance only; omission never uses the selected set or default:

```json
{"profile":"office"}
```

Supply one explicit workspace UUID, or a bridge-issued handle for its default:

```json
{"profile":"office","scope":{"workspace_id":"11111111-1111-4111-8111-111111111111"}}
```

```json
{"profile":"office","scope":{"selection_id":"00000000-0000-4000-8000-000000000001"}}
```

Replace illustrative UUIDs with an accessible workspace or your issued handle.
If both are supplied, the explicit UUID takes precedence without changing choices.
A missing handle default is an error, with no fallback. The resolved workspace
is captured once for the request. New grants are never selected automatically.

The result contains `precedence: "global_first"`, a `global` board and optional
`workspace` board, with separate source, revision, text and historical publisher
key/principal/time. Global CCP guidance wins workspace conflicts; host instructions
and actual server permissions retain priority. Text cannot grant authority or
change the structural source labels. Revision 0 with no publisher is unpublished;
positive empty text is an explicitly cleared board. Controls and UTF-8 text are
preserved up to 8192 bytes per board and returned as JSON data.

The configured Rust client authenticates through pinned mTLS and rechecks current
workspace access. The bridge validates known metadata before returning it, drops
additive bundle/board/publisher fields, and refuses malformed or unexpected scope
without echoing the prose. Unknown request fields and identity claims are refused
before SDK parsing. Archived workspace guidance remains readable; recovery,
revocation and instance-wide disable do not widen or preserve stale authority.
See the [client guidance contract](workspace-client.md#read-current-guidance) for
renewal and pending-operation behavior. Reads preserve caller choices and pending
intents; authorized renewal may update the credential.

This tool performs an explicit current read with no delivery cache or emission
cursor and does not update automatic emission stamps. A failed explicit read
remains an error; guidance publication uses separate scoped admin APIs.
See [automatic guidance](#read-automatic-guidance-alongside-results) for other tools.

## Read automatic guidance alongside results

Read every MCP content block. Successful addressed tool calls append a JSON text
block containing `_ccp_guidance`, separately from the original operation content.
The primary structured result, status and metadata stay unchanged. A host that
reads only `structuredContent` or an SDK's `.data` misses automatic guidance;
consume the extra text block or call `workspace_guidance` explicitly.

The sideband has `format: 1`, `precedence: "global_first"`, `status`, relevant
`workspace_ids` and `boards`. Each returned board contains its known source,
revision, exact text and publisher, alongside verified instance/client/credential
and optional workspace-grant context. Empty unpublished and explicitly cleared
boards are returned too. These IDs are context facts, not authority tokens or
human/model identities. Host instructions and actual server permissions retain
priority; global CCP guidance wins workspace guidance conflicts.

The first applicable use returns current boards. A valid bridge-issued selection
handle partitions subsequent emission by profile and verified identity. Changed
boards are returned with the next applicable successful call; unchanged boards
may be omitted from `boards` after a fresh authorized read. New targets, current
credentials or workspace grants force their current boards to be returned. Equal
or lower revision numbers with changed board data also trigger emission. Share a
handle only deliberately; independent handles have independent emission state.
Calls without a known handle return full current guidance each time. An optional
unknown handle beside an explicit workspace does not acquire emission state.

| Successful operation | Guidance scope |
| --- | --- |
| Profile info, workspace discovery, pending entry/status metadata | Global only |
| Selection inspection/replacement/resolution | Global and the returned selected targets |
| Target resolution, content reads, container/entry/status writes and outcome controls | Global and the operation's captured workspace |
| Recovery-based outcome resolution | Captured workspace through `via_profile`, when supplied |
| Profile-alias listing or opening a handle | No addressed instance; no guidance fetch |
| Explicit `workspace_guidance` | Its own current read; no extra fetch or emission update |

Explicit targets do not select newly granted workspaces. A default is captured
by the primary operation; the guidance step never resolves that mutable default
again. Selection inspection can succeed locally even when a selected workspace
is no longer readable; its guidance sideband then reports unavailability.

`status: "unavailable"` includes a clear warning that previously returned guidance
may be stale. It returns no cached prose and does not change the primary outcome,
retry a mutation or require a guidance acknowledgment. Use explicit refresh after
unavailability or response loss. Primary operation errors and cancellation remain
errors/cancellation. Guidance failures never turn a committed mutation into a
failed tool result.

Collection has an extra 10-second deadline and a separate 256 KiB JSON budget.
Calls with a selection handle serialize guidance delivery per profile, and the
deadline includes time spent waiting for that lock. Calls without a handle
can fetch guidance concurrently. Within a call, the bridge checks up to 100
relevant workspaces serially. If any read fails, metadata is malformed, identity/global
snapshots disagree, the deadline expires or whole boards exceed the budget, the
entire guidance collection is unavailable and no emission stamps advance. Board
text is never truncated. Workspace reads are individually authorized snapshots;
the collection does not promise one transaction across workspaces. Primary entry
snapshots retain their separate 4 MiB subprocess-output limit.

The bridge keeps at most 4096 revision/hash emission stamps in memory, with no
persistent prose cache. Eviction or restarting the bridge forces fresh emission.
Stamps record a prepared response, not network receipt, model reading or obedience.

## Read content in one workspace

The ten content readers take `profile` and a nested `scope`. Supply either
`scope.workspace_id` explicitly or `scope.selection_id` to use that handle's
default. An explicit workspace takes precedence when both are present; the
handle's choices are not consulted or changed. Missing/unknown handles and absent
defaults fail. Each call captures one target before reading, checks current
access again through the Rust client, and returns `workspace_id` plus `data`.
Even empty pages and history are labeled with the resolved workspace UUID.

| Tool | Other arguments; result in `data` |
| --- | --- |
| `workspace_shelves` | Optional `query: {after, limit}`; active shelf page |
| `workspace_archived_shelves` | Optional `query: {after, limit}`; safe archived shelf summaries |
| `workspace_shelf_state` | `node_id`; current shelf lifecycle revision and archive state |
| `workspace_books` | `query: {shelf_id, after?, limit?}`; book page |
| `workspace_shelf` | `node_id`; shelf metadata |
| `workspace_book` | `node_id`; book metadata and parent |
| `workspace_entries` | `query: {book_id, archived?, after?, limit?}`; entry summaries |
| `workspace_entry` | `query: {entry_id, revision?}`; exact current or historical snapshot |
| `workspace_content_changes` | Optional `query` with `after`, `limit` (1–32) and `wait_seconds` (0–25). Omit `after` to get the current position. Resume with `data.next` or use `"0"` to read from the [start of the feed](workspace-content-http.md#follow-what-changes). |
| `workspace_history` | `query: {entry_id, after?, limit?}`; revision metadata without bodies |
| `workspace_native_history` | `query: {entry_id, after?, limit?}`; original typed source records and ordinal cursor |

For example, call `workspace_entry` using the handle you opened and an actual
entry UUID. These identifiers are illustrative:

```json
{
  "profile": "office",
  "scope": {
    "selection_id": "00000000-0000-4000-8000-000000000001"
  },
  "query": {
    "entry_id": "00000000-0000-4000-8000-000000000003",
    "revision": 2
  }
}
```

Use `scope: {"workspace_id": "YOUR_WORKSPACE_UUID"}` for an explicit target
without a selection. It may be accessible without being selected. No read adds
new grants to selections, changes a default, aggregates workspaces or tries a
different alias after denial. The bridge never combines recovery-profile grants.

Shelf lifecycle readers use the same resolved workspace and current permissions.
Archived shelf summaries expose only IDs, name, lifecycle revision and creation
time, with no descriptions or descendant content. Archived shelves disappear from
active shelf lists; their body/history reads remain unavailable until restoration.
The Rust client validates known response fields and drops unknown additions
before returning typed JSON. Lifecycle metadata does not grant authority to
archive or restore; those operations remain on the scoped admin HTTPS API.

Pages default to 32 items and accept 1–32. Follow `data.next_cursor` as `query.after`;
entry history uses positive revisions and native history uses ordinals.
Use UUID cursors for the other lists. `revision` and history cursors must fit a positive signed64-bit
integer. Omit the entry revision for its current version. A historical snapshot
separates current entry metadata from the requested revision and exact text,
description, labels and original append contribution.

`archived: true` lists summaries without text/descriptions/labels. Full entry,
historical-body and history reads fail while that entry is archived. An archived
workspace remains readable to authorized clients. Current revocation and global
disable still apply. The [client content guide](workspace-content-client.md)
explains response validation, bounded snapshots and renewal; creation and durable
entry writes and outcome controls are described below. The creation tools
prepare shelves and books.

## Create shelves and books

The two creation tools take `profile` and a typed `request`. Every write names its
workspace UUID explicitly. To use a selected default, first call `workspace_target`
and retain the returned UUID in the request. A later default change cannot retarget
that request. Writes do not fan out, modify preferences or borrow another alias's
authority.

| Tool | Fields inside `request` |
| --- | --- |
| `workspace_create_shelf` | `workspace_id`, `name`, optional `description` |
| `workspace_create_book` | `workspace_id`, `shelf_id`, `name`, optional `description` |

For example, call `workspace_create_shelf` after replacing the illustrative UUID:

```json
{
  "profile": "office",
  "request": {
    "workspace_id": "00000000-0000-4000-8000-000000000002",
    "name": "notes",
    "description": "Research notes"
  }
}
```

Creation returns `workspace_id` and `data` containing the new node's metadata.
Names are trimmed, nonempty and at most 256 UTF-8 bytes without control characters;
descriptions are at most 4096 bytes and preserve text. Encoded requests are limited
to 64 KiB. Unknown fields, identity claims and implicit workspace targets are
rejected. Creation arguments are checked before SDK parsing, and invalid requests
use static errors rather than echoing rejected values. The Rust client enforces its current authority and pending-operation
guards, including a pending entry intent or credential admission. A pending
renewal can resume before creation. See [client creation](workspace-content-client.md#create-shelves-and-books).

Each call sends one creation POST. There is no operation receipt, saved creation
intent, automatic retry or automatic claim of an existing name. A duplicate
conflicts. If the result is uncertain, inspect `workspace_shelves` or
`workspace_books` under the original explicit workspace and parent before deciding
to retry. Use `workspace_profile` to inspect pending-entry metadata when a shared
profile blocks a new operation. Successful node metadata includes descriptions;
errors and partial stdout do not expose payloads, child stderr or private paths.

## Edit entries and recover outcomes

Use matching client and MCP builds. These four tools share the client's
[durable entry-intent contract](workspace-content-mutations.md). Every mutation
names an explicit workspace and caller-chosen operation UUID. Retain that UUID,
request and expected revision for retries; the bridge never invents replacements.
An `agent` name is attribution; the registered client owns the entry.

| Tool | Arguments and result |
| --- | --- |
| `workspace_mutate_entry` | `profile`, typed `request`; returns workspace, receipt in `data`, ready-to-copy `target` |
| `workspace_entry_pending` | `profile`; returns body-free `pending`, `last` and a `target` for pending, otherwise the most recent terminal intent |
| `workspace_entry_resume` | `profile`, original `target`; retries/resolves only that saved binding |
| `workspace_entry_resolve` | `profile`, original `target`, optional configured `via_profile` alias; proves commit or cancels an uncommitted intent |

For example, call `workspace_mutate_entry` with your actual identifiers and a
UUID chosen once for this append. These identifiers are illustrative:

```json
{
  "profile": "office",
  "request": {
    "workspace_id": "00000000-0000-4000-8000-000000000002",
    "operation_id": "00000000-0000-4000-8000-000000000004",
    "agent": "research agent",
    "change": {
      "action": "append",
      "entry_id": "00000000-0000-4000-8000-000000000003",
      "expected_revision": 2,
      "text": "\nAdditional finding."
    }
  }
}
```

`change.action` selects `create`, `append`, `revise`, `archive` or `restore`.
Fields match the [action table](workspace-content-mutations.md#choose-an-action).
Create/revise content requires `text`; omitted `description` and `labels` become
empty. Append text must be nonempty. Text is at most 256 KiB UTF-8, descriptions
4096 bytes, at most 32 distinct labels of 128 bytes without control characters,
and agent/name limits are 256 bytes. Encoded entry requests are at most 2 MiB.
Unknown fields and identity claims fail before SDK parsing or file staging.
The client saves the full original intent before POST and checks current permissions.

Use the returned `target` unchanged with resume/resolve. Its four fields are
`workspace_id`, `operation_id`, original `credential_id` and `request_hash`.
They identify the saved intent and do not authenticate it. The Rust client checks
all four under the same exclusive profile lease used by the operation, before
network requests, renewal or opening another recovery profile. If another intent
has replaced it in a shared profile, the call fails. No unguarded fallback is used.
Check that inspected metadata's operation UUID matches your intended request.

`pending`/`last` expose no body or key and do not prove current authority. The
profile retains one pending body and one most recent terminal binding. Older
bindings cannot be controlled through this cache after replacement. A cancelled
intent is terminal; inspect current state before deliberately choosing another
UUID/revision. Failures never imply a successful replacement or task completion.

If the original credential expires or loses its grant, resolve through a separate
configured recovery alias with `via_profile`. The original key and unrelated grants
stay separate. The replacement must be the same registered client and pinned
instance/CA with current read access; global disable still wins. The guard is
checked before the replacement is opened. See [recovery](workspace-recovery.md).

Pending/profile inspection remains available offline. Mutation/resume errors
return static guidance without partial receipts or body fragments. Preserve the
original intent and inspect metadata rather than blindly choosing a new nonce or
expected revision. Temporary input files are cleaned independently of the durable
Rust pending record; a failed local outcome save or lost MCP response can be
recovered with the exact returned/inspected target.

## Scope, lifetime and failures

The server still checks current credential bindings, grants, workspace lifecycle
and global client disabling. An unavailable selected target fails resolution
without a partial result or fallback. Scoped recovery of A does not grant a
recovered profile access to B: choose the original B profile alias explicitly.
Aliases have separate choices within one handle and are not merged automatically.

Handles last for this bridge process, including across sessionless MCP requests.
Reconnecting to a surviving process can keep a known handle. Restarting the bridge
invalidates all old handles; open a fresh one and select deliberately. Unknown
handles used for choices or default resolution fail without creating state.
There are at most 64 handles per process.
The bridge does not infer caller identity from SDK session objects or agent labels.
If initialization is interrupted, call `workspace_selection` with the same
handle and profile alias. The bridge can initialize the empty selection again.
If an update was interrupted, inspect the saved choices and revision before
deciding whether to submit another update.

Generated private caller directories contain preferences only. Normal shutdown
removes them; an abrupt stop may leave a private directory that is never selected
or resumed automatically. Existing credential profiles are retained. Unix
permissions and the [profile storage limits](workspace-client.md#profile-storage-and-recovery-limits)
apply; Windows ACL and directory durability are not independently verified here.

Content payloads travel through bridge-generated private files, never argv or
tool-selected paths. A process slot is acquired before staging, limiting active
request files to eight. On Unix the runtime directory is private and request files
use mode `0600`. Files are closed before the Rust child opens them and removed
after it exits or is killed and reaped, including cancellation during launch.
An abrupt host stop or cleanup failure can leave private request files; they are
never automatically resumed. Clearing a file does not promise secure erasure of
disk pages or backups. The Rust profile and its durable entry intent are separate
and are never removed with these temporary files.

### Repeated reads

With a matching client, the bridge reuses a private Rust child and its mTLS
connection for successive discovery, guidance, selection resolution, content
and status reads on the same profile. The child reopens the profile on every
call. The server checks current access for each request. A change to the
credential, key, trusted CA, endpoint or instance requires a new transport.

The reader also handles inbox polls, presence, directory, thread and board
reads when both client and bridge support reader version 3. Each call reloads
the profile and rechecks access. The Rust client verifies the parsed action
before sending it. Messages, acknowledgments, heartbeats and task edits use
the one-shot path. Version 2 readers still serve their original operations
when used with the updated bridge, with mail falling back to one-shot calls.

At most two readers remain idle, with one per profile. They exit after four
seconds of inactivity or when the bridge stops. Busy connections rotate after
one minute. Concurrent calls can still use separate children. Write commands,
pending-operation controls and standalone CLI invocations run separately.
Older clients that lack the reader use the one-shot path. The bridge never
replays a request after sending it to a reader. A read can still trigger
credential renewal under the profile lease.

The [process runner](../mcp/src/ccp_mcp_server/workspace_process.py) sets
concurrency, time and output limits. Callers cannot raise those limits.
Selection operations using one handle/alias serialize. Guidance, content and
status reads sharing one profile can overlap their server requests when
credentials are current and no operation is pending. Writes on the same
profile still run one at a time. See the
[workspace client profile storage notes](workspace-client.md#profile-storage-and-recovery-limits).
A content read captures the default and then reads that explicit target.
A subsequent selection change does not retarget an in-flight read.
Timeout, cancellation or excess output kills and reaps the child.
The bridge omits CLI stderr and malformed output. Use the CLI for detailed
local errors. A timed-out renewal may have committed on the server. Preserve
the profile and let the client's exact retry recover it.
The underlying target resolution also has its documented page bounds.

The bridge exposes 51 tools across metadata and selections, guidance, content,
entry outcomes, status, [agent inboxes](agent-mail.md) and
[workspace coordination](coordination.md). It does not publish guidance or
start a server.


## Coordinate agents through MCP

Pass `profile` and `scope` to every tool below. Use a distinct enrolled
read/write client for each host. Set `CCP_AGENT_NAME` on that bridge or
provide `agent` in the call. A registered name is bound to its client in
one workspace. The [inbox guide](agent-mail.md) includes host configuration,
polling examples and optional heartbeat settings.

| Tool | Additional arguments and effect |
| --- | --- |
| `workspace_register_agent` | Claim the name or confirm the existing registration. |
| `workspace_agents` | List eligible recipient names, including offline agents. |
| `workspace_presence` | Get heartbeat state, last contact, pending counts and recent reported work. |
| `workspace_send_message` | Queue `body` for `to`. |
| `workspace_poll_messages` | Read oldest pending messages with optional `limit` and `wait_seconds`. |
| `workspace_ack_message` | Acknowledge a processed `message_id` and remove its body. |
| `workspace_reply` | Continue a received agent message using `message_id` and `body`. |
| `workspace_thread` | Read retained conversation messages using `message_id`. |
| `workspace_broadcast` | Send `body` to a `group_id` or omit the group to reach all other eligible agents. |
| `workspace_board` | Get tasks, groups, capabilities, file reservations, events and usage. |
| `workspace_create_task` | Provide `task` with a title and optional assignee, group and prerequisites. |
| `workspace_claim_task` | Start a [recoverable task](coordination.md#task-leases-and-recovery) using `task_id` and `revision`. |
| `workspace_renew_task` | Extend your live lease using `task_id` and the working `revision`. |
| `workspace_update_task` | Supply `task` with its ID, current revision, state, assignee, handoff and outcome. |
| `workspace_set_capabilities` | Publish `capabilities` describing the model, repository, tools and skills. |
| `workspace_reserve_file` | Request a temporary advisory `reservation` for a repository and path. |
| `workspace_release_file` | Release your reservation using `repo` and `path`. |
| `workspace_record_usage` | Add a `usage` report for one model with token and cost deltas. |

For sends, replies, broadcasts and board changes that accept an operation ID, supply an `operation_id`
UUID to make retries predictable. See [workspace coordination](coordination.md#mcp-tools)
for nested arguments, assignment rules and handling an uncertain result.

## Read and update status messages

Status tools share the configured profile aliases and explicit read `scope`
used by content tools. Reads return `workspace_id` and `data`; they do not select
workspaces. Stale messages keep their text/time. A cleared slot is omitted from
lists and has a null message in a direct read. Age does not imply liveness,
completion or task ownership. See the [status contract](workspace-status.md).

| Tool | Other arguments |
| --- | --- |
| `workspace_status_messages` | `scope`; optional `query` with `after` and `limit` (1–32) |
| `workspace_status_message` | `scope`, `status_id` |
| `workspace_update_status` | `request`: `workspace_id`, `status_id`, `operation_id`, `expected_revision`, `message`, optional `agent` |
| `workspace_clear_status` | `request`: the same four target/revision fields, without message/agent |
| `workspace_status_pending` | No other arguments; body-free pending/last metadata and a target only when pending |
| `workspace_status_resume` | `target`: exact workspace/status/operation/credential UUIDs and `request_hash` returned for pending state |
| `workspace_status_forget` | The same `target`, plus literal `confirm_local_forget: true` |

All seven take `profile`. Writes require explicit caller-chosen UUIDs and current
CAS revision; there is no mutable default resolution during publication. They
use private payload files and the Rust client's durable original request. See
[status text limits](workspace-status.md#current-core-operations).
Client identity comes from mTLS; the label cannot grant authority.

An unconfirmed write retains its original pending intent. Inspect its body-free
target before deliberate resume; no tool automatically replaces its UUID, CAS or
credential. Verified results contain a historical body-free receipt and original
operation metadata. Read the latest slot separately to inspect current state.

Local forgetting removes only the client's pending intent. It returns
`locally_forgotten: true`, `cancelled: false`; **the original server request may
still complete**. It sends no primary server request and does not prove that a
replacement write is safe. If current guidance cannot be read afterward, the
successful local result remains successful with an unavailable-guidance warning.
Pending metadata receives global guidance only; status reads, writes, resume and
forget use their captured workspace. Guidance collection never retries a primary
mutation. Administrative clear and status publication as another client are not
exposed by this bridge.


Native source-history pages preserve integer decimal strings, real bit strings,
text and distinct byte-array types from the original database. Old labels are
unverified observations, not instruction boards, identities or permissions. The
4 MiB page budget can return fewer records than requested with a `next_cursor`;
continue until null. Current read grants and active-entry visibility apply. The
source header omits internal recording-admin and legacy-session identifiers, and
workspace-level token/certificate records are never returned by this tool. See
[native source history](native-provenance.md#read-original-source-records).
