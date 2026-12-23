# Use workspace content with the client

Use an enrolled [workspace profile](workspace-client.md) and an explicit workspace
UUID to read shelves, books, entries, history and shelf lifecycle metadata. These unreleased commands
use the authenticated [content HTTPS API](workspace-content-http.md). Entry
mutations have their own [client guide](workspace-content-mutations.md).
The client also creates shelves and books. The [workspace MCP bridge](workspace-mcp.md)
exposes hierarchy/revision reads, shelf/book creation and guarded entry mutations
with explicit scopes. The separate `workspace_native_history` tool reads original typed records.

[Documentation index](README.md) · [Caller selections](workspace-selection.md) ·
[Content ownership and revisions](workspace-content.md)

## Create shelves and books

Use an installed client or `target/release/client` from a checkout. Save a private
UTF-8 JSON request file and specify its path. UUIDs here are illustrative: replace
them with your accessible workspace and the shelf UUID returned by creation.

```bash
umask 077
cat > shelf.json <<'JSON'
{
  "workspace_id": "11111111-1111-4111-8111-111111111111",
  "name": "notes",
  "description": "Project notes"
}
JSON
ccp-client workspace content --profile ./my-profile create-shelf \
  --request-file ./shelf.json

cat > book.json <<'JSON'
{
  "workspace_id": "11111111-1111-4111-8111-111111111111",
  "shelf_id": "22222222-2222-4222-8222-222222222222",
  "name": "findings",
  "description": "Research findings"
}
JSON
ccp-client workspace content --profile ./my-profile create-book \
  --request-file ./book.json
```

Each command returns the created node's UUID, explicit workspace and parent,
normalized name, exact description and creation time. Names are trimmed, nonempty,
at most 256 UTF-8 bytes and contain no control characters. Descriptions preserve
text up to 4096 bytes. The encoded request and file are limited to 64 KiB; unknown
fields, nonprivate Unix files and symlinks fail. No client/admin identity claims
are accepted. Use the book UUID with [entry mutations](workspace-content-mutations.md).

Creation sends one POST and has no operation receipt, saved intent or automatic
retry. If a reply is lost, refused or inconsistent, inspect `shelves` in the
explicit workspace or `books` under the explicit shelf before deciding to retry.
A duplicate name conflicts and never overwrites or claims an existing node.
Failure emits no partial JSON and no remote body fragments. This workflow is
separate from durable entry mutation/resume controls.

The client rejects creation while an entry intent or admission/recovery operation
is pending. A pending renewal resumes first. An authorized parent read can perform
routine due renewal before creation; a denied read never starts it. A read-only
or archived workspace can pass the read preflight and still refuse the creation
POST. The server checks current write permissions, revocation and disable at
creation. Selections and recovery-profile authority stay separate. All formats
and dependency versions remain unchanged by these creation commands.

## Browse a workspace

Run these commands from an installed client or replace `ccp-client` with
`target/release/client` in a checkout. Replace the illustrative UUIDs with your
own. Choose a currently accessible workspace from `workspace workspaces`; a
new grant never changes any caller's selection automatically.

```bash
ccp-client workspace content --profile ./my-profile shelves \
  --workspace-id 11111111-1111-4111-8111-111111111111

ccp-client workspace content --profile ./my-profile books \
  --workspace-id 11111111-1111-4111-8111-111111111111 \
  --shelf-id 22222222-2222-4222-8222-222222222222

ccp-client workspace content --profile ./my-profile entries \
  --workspace-id 11111111-1111-4111-8111-111111111111 \
  --book-id 33333333-3333-4333-8333-333333333333
```

All content read commands require `--workspace-id`; none falls back to a saved or
shared default, edits a selection, or discovers another target after failure.
They return the underlying typed JSON data without the HTTP envelope.

| Command | Required target flags | Other flags |
| --- | --- | --- |
| `shelves` | Workspace | `--after UUID`, `--limit N` |
| `archived-shelves` | Workspace | `--after UUID`, `--limit N` |
| `shelf-state` | Workspace, `--node-id UUID` | None |
| `books` | Workspace, `--shelf-id UUID` | `--after UUID`, `--limit N` |
| `shelf`, `book` | Workspace, `--node-id UUID` | None |
| `entries` | Workspace, `--book-id UUID` | `--archived`, `--after UUID`, `--limit N` |
| `entry` | Workspace, `--entry-id UUID` | `--revision N` |
| `history` | Workspace, `--entry-id UUID` | `--after REVISION`, `--limit N` |
| `native-history` | Workspace, `--entry-id UUID` | `--after ORDINAL`, `--limit N` |
| `changes` | Workspace | `--after POSITION`, `--limit N`, `--wait-seconds N` |

Lists default to 32 items and accept 1–32; the client rejects other `--limit`
values before contacting the server. Use `next_cursor` as `--after` until
it is null. History cursors are revision numbers; native source-history cursors are ordinals;
hierarchy cursors are UUIDs. [Native source history](native-provenance.md#read-original-source-records)
returns original typed observations separately from workspace revisions.
Request UUIDs must use the canonical lowercase hyphenated form.

## Wait for changes

`changes` lists [committed revisions](workspace-content-http.md#follow-what-changes) in
order. The first call has no `--after` and returns only `next`, the position to continue
from:

```bash
ccp-client workspace content --profile ./my-profile changes \
  --workspace-id 11111111-1111-4111-8111-111111111111 \
  --after 41-5f0c9a7be1d2430c --wait-seconds 25
```

The command returns as soon as there is something after that position, or an empty list
when the time is up. It does not keep the profile from other commands while it waits.

An empty list may come early. This happens when too many clients wait at the server, and when
the command needs the profile's lease, for example for a renewal or while a write is pending.
Pause before the next call in that case.

An error with `HTTP 409` means that the server was restored from a backup and the position is
not valid any more. Start again without `--after`, then list the entries.

## Inspect an archived shelf

Use `shelf-state` for a current shelf lifecycle revision and archive state;
`archived-shelves` lists safe archived-shelf summaries. UUIDs are illustrative:

```bash
ccp-client workspace content --profile ./my-profile shelf-state \
  --workspace-id 11111111-1111-4111-8111-111111111111 \
  --node-id 22222222-2222-4222-8222-222222222222

ccp-client workspace content --profile ./my-profile archived-shelves \
  --workspace-id 11111111-1111-4111-8111-111111111111 --limit 32
```

State contains shelf ID, workspace ID, lifecycle revision and `archived`.
Summaries contain ID, workspace, name, lifecycle revision and creation time;
there are no descriptions or descendant bodies. Current readers can inspect
these within their workspace, including while the workspace is archived.
An archived shelf disappears from active `shelves` output; its descendant
body/history reads fail until restoration. Restoring the parent preserves entry
ownership/history and leaves individually archived entries archived.

These commands do not archive, restore or purge. Use the separate
[scoped admin HTTPS operation](workspace-content-http.md#archive-or-restore-a-shelf)
for transitions. Lifecycle revisions belong to shelves, independently of entry
revisions. A historical transition receipt is different from current shelf state.
Selections, profile credentials and pending intents are not changed by these reads,
except the existing authorized automatic renewal when due.

## Read an entry or earlier version

```bash
ccp-client workspace content --profile ./my-profile entry \
  --workspace-id 11111111-1111-4111-8111-111111111111 \
  --entry-id 44444444-4444-4444-8444-444444444444 --revision 2
```

Omit `--revision` for the current version. The response separates current
`entry` metadata from the requested `revision`, `content` and original
`appended_text`. A historical version can therefore have a lower revision than
the current entry head. Revision history lists contain attribution and timestamps,
with no bodies. Original ownership and contributions survive later revisions.

Use `entries --archived` for archived summaries. These contain IDs, name, owner,
revision, status and times; no text, descriptions or labels. Full entry, version
and history reads fail while the entry is archived, for all roles. Workspace
archival still permits authorized reads. Revoked grants and disabled clients
cannot use remembered IDs or prior ownership to bypass current authorization.

## Trust, validation and renewal

See [profile storage and recovery limits](workspace-client.md#profile-storage-and-recovery-limits).
The client verifies the
saved credential, pinned CA, hostname and intended instance before posting the
content target. Reads use current mTLS authority; there are no admin keys,
proxy identities, plaintext transport or native fallback in this namespace.

Responses are checked for canonical IDs, echoed target and parent fields,
metadata bounds, archive state, revision/attribution consistency and page order.
History responses carry revision metadata and a cursor without echoed target
IDs; their workspace/entry association comes from the verified TLS request.
Shelf lifecycle responses require their known fields and types. Unknown additive
response fields are tolerated and dropped through typed projection before CLI
output, so unexpected descriptions or bodies are not forwarded in summaries.
Native source-history DTOs instead reject unknown structural fields; original
column names and values remain in their explicit source-row arrays.
Snapshot and native source-history reads allow up to 4 MiB of encoded JSON for
escaped snapshots and original source records. Other content responses and all existing
client response paths keep their 1 MiB limit. Invalid, oversized, truncated,
encoded or incompatible responses fail without printing remote body fragments.

A pending renewal resumes before an ordinary content request. An authorized,
validated read can trigger routine renewal when due, then repeats the read with
the new credential. Empty authorized pages count; denied requests do not start
renewal. A different pending operation suppresses automatic renewal and retains
its state. If renewal fails, the read fails and preserves the pending request
for resumption; it does not silently enroll another identity. See
[client lifecycle and recovery](workspace-client.md).

Caller-selection format 1 and native command behavior are unchanged. The client
uses [profile format 5](workspace-client.md#profile-storage-and-recovery-limits).
Pending content mutations pause automatic renewal while authorized reads remain
usable. Reads do not cache content or merge authority across recovery profiles.
Use the profile that still has access to the explicit target workspace. Command
failures return no partial content on stdout; HTTP refusals report their status.
These are localhost TLS-tested client commands, with no throughput, deployment,
Windows ACL or power-loss guarantee.
