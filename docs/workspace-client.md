# Enroll a workspace client

The client supports trusted workspace profiles, initial enrollment
and paged workspace discovery over HTTPS/mTLS, same-registration joining,
credential renewal and recovery into a separate profile. It also accepts a fresh
targeted readmission invitation into an unenrolled profile. Explicit
[caller workspace selection](workspace-selection.md) is available separately.
The [workspace MCP bridge](workspace-mcp.md) connects discovery and caller choices;
the [normal client content commands](workspace-content-client.md) now support
reads, shelf/book creation and [entry mutations](workspace-content-mutations.md).
The workspace MCP bridge exposes content reads, shelf/book creation and guarded
entry mutations and [explicit status messages](workspace-status.md). Existing
native commands and their saved session files keep their current behavior.

[Documentation index](README.md) · [Server HTTPS setup](workspace-http-api.md) ·
[Enrollment contract](workspace-enrollment.md)

Use `workspace software-info` to read package/wire/API/profile software contracts
without opening a profile or contacting a server. The
[managed launcher](managed-client.md) uses this check before activation.

## Enroll from a link

Use a matching CCP client build from the official release/source distribution.
The installer adds `ccp` as an alias of `ccp-client`; it preserves any existing
tool named `ccp`. In that case, use `ccp-client` in the commands below.

```bash
ccp enroll
```

Paste the complete enrollment link at the hidden prompt. The client first fetches
only the public CA, checks its DER SHA-256 against the link's independently
received pin, then verifies normal TLS/name and instance UUID before sending an
invitation or CSR. No OS/browser trust is installed. A malformed link, pin, TLS hostname
or instance mismatch creates no profile and sends no invitation.

For noninteractive input, use a private file or stdin:

```bash
ccp enroll - < ./private-enrollment-link.txt
```

Use stdin for unusually long links: terminal line limits can truncate hidden
paste. If interrupting a paste leaves terminal echo disabled, run `stty echo`.

A positional link is also supported: `ccp enroll '<link>'`. This may expose the
secret through shell history and process listings. The quoted form is for POSIX
sh/bash/zsh; use hidden paste in other shells. Parsing errors do not echo links.

A new managed profile is created under `~/.ccp-client/workspaces/<workspace-slug>`
(or `CCP_CLIENT_HOME/workspaces`). If that name already belongs to a different
instance, an instance-UUID prefix is appended. `--profile /absolute/private/path`
overrides it.
If exactly one managed profile has the same pinned instance, the command reuses
its registration when joining another workspace. Its saved endpoints and caller
selections stay unchanged. Multiple matching identities require `--profile`;
disabled clients, trust mismatches and pending operations never cause a fallback
to a fresh identity. Custom profiles outside this managed directory must be
selected explicitly on later commands.

Existing files, symlinks and unsupported/private-permission failures are refused
rather than overwritten. Keep the original link and profile if enrollment loses
its response or local activation fails: retrying resumes the exact request UUID,
key and CSR. A completed local invitation is not sent again as a new admission.
The command verifies current workspace access before reporting success. A stale
display-name hint produces a warning; it never grants access to another UUID.
If access verification fails after enrollment commits, the saved registration
remains available for inspection or recovery.

A refused first enrollment retains its pending request. A different invitation
cannot replace that request: retry the original link, or ask an administrator to
confirm it was never accepted before moving the profile directory aside. Using
a new explicit `--profile` preserves both profiles; later links then need an
explicit profile to choose between those identities.

The summary prints the verified workspace, client identity and profile path,
followed by the [workspace MCP setup](workspace-mcp.md) next step. Joining does not
select the new workspace for existing callers. Targeted readmission and recovery
retain their separate commands and identity-proof rules below; there is no
automatic recovery/new-identity fallback on a denied join.

This link mode currently uses direct HTTPS/mTLS endpoints. Client WSS transport
and real Cloudflare acceptance are separate work.

## Inspect update compatibility without changing a profile

Run this command with the candidate client executable and an existing absolute
profile directory:

```bash
ccp-client workspace update-preflight --profile "$HOME/.ccp-client/workspaces/office"
```

The command reads the existing profile through a read-only SQLite snapshot, closes
it, and requests software metadata over the profile's pinned HTTPS connection.
It verifies the server instance, native wire and workspace API contracts. The
JSON result contains `format: 1`, `profile_format`, `migration_required`, `pending`
and public `server` metadata. It returns no credential, key or pending-request body.
The library equivalent is `client::workspace::update_preflight(&absolute_path)`.

This inspection creates no profile, backup or caller selection, performs no
migration, and sends no enrollment, recovery or renewal request. It does not check
workspace grants or credential validity. `migration_required: true` or `pending:
true` reports a reason for a later updater to defer activation. A successful
inspection alone does not approve an update or reserve the profile against other
processes.

Missing or busy profiles and unsupported or malformed compatibility metadata are
refused. WAL profiles and
existing journal sidecars are refused before SQLite opens them, without repair or
cleanup. An older server without the software endpoint, unavailable metadata or a
TLS/instance/contract mismatch also refuses inspection. The
[managed updater](managed-client.md#configure-official-updates) uses this check for
all explicitly configured profiles before selecting different software. This
command itself never activates software or updates the server.

## Establish server trust first

Obtain the instance UUID and public CA certificate from the host operator through
a trusted channel. Verify the CA file's SHA-256 fingerprint against the operator's
public trust output before sending an invitation. Do not trust an unverified
downloaded CA; the link command above accepts fetched bytes only after checking
the independent pin. Do not install that CA as an OS/browser root for CLI use.
The operator must already have started the workspace HTTPS and mTLS listeners.

Choose an explicit private profile directory. Replace the UUID and origins below
with the operator's actual values:

```bash
ccp-client workspace trust \
  --profile "$HOME/.ccp-client/workspaces/office" \
  --instance-id 00000000-0000-4000-8000-000000000001 \
  --https-origin https://ccp.example:8443 \
  --mtls-origin https://ccp.example:8444 \
  --ca-file ./ccp-ca.pem
```

The origins must use HTTPS, with no credentials, non-root path, query or fragment.
The client uses only the supplied root, verifies the server name and checks the
intended instance UUID through API version 1 health before publishing the profile.
It disables proxies, redirects, early data and plaintext fallback. HTTP/1.1 is
explicit. On Unix a new profile directory is 0700 and its SQLite file is 0600;
an existing directory/file with group or other access is refused. Windows uses
inherited ACLs: choose a local directory accessible only to your account. This
implementation does not inspect or install Windows ACLs.

Trust setup prints public profile metadata, including `ca_sha256`. An existing
profile is never replaced, even when setup is repeated with different settings.
The manual `workspace` commands require an explicit profile. Link enrollment
uses its managed-directory rules above; neither mode falls back to a native session.
`CCP_CLIENT_HOME` does not override the explicit workspace profile path.

## Redeem an invitation

Ask the workspace owner/admin for a current initial or individual invitation.
Store it in an owner-only regular file using a private editor or secure transfer;
do not put the bearer value in command-line arguments. On Unix, create an empty
private file before entering the invitation:

```bash
install -m 600 /dev/null ./workspace-invitation.txt
```

After saving the invitation in that file:

```bash
ccp-client workspace enroll \
  --profile "$HOME/.ccp-client/workspaces/office" \
  --invitation-file ./workspace-invitation.txt
```

The client durably saves a fresh request UUID, private key and signed CSR before
sending the enrollment request. It stores an invitation hash, not the bearer
value. It rechecks HTTPS health and the intended instance before sending that
value or CSR. The response must match the pinned CA, instance UUID, pending key,
client/credential UUID URI identities, serial, validity and ClientAuth-only
certificate profile. Only then does the client atomically activate it and clear
the pending request. No private key or invitation is printed in metadata/errors.

After a command error, inspect `workspace info` first. If a client UUID is already
present, activation committed and the saved profile can be used. Otherwise, if
a response was lost or activation failed, retain the profile and original
invitation file and run the same enrollment command again. The same UUID, CSR
and key retrieve the original committed public certificate without another
registration or quota use. A different invitation cannot silently replace a
pending request. If that invitation is no longer usable, keep the directory and
ask the administrator to inspect the admission; do not discard its pending key
on the assumption that enrollment failed at the server.

An enrolled profile refuses another initial enrollment. Reuse its registration
for later workspace access; do not create another registration merely to join a
second workspace on the same instance. Use `workspace join` below for a new workspace grant.
A separately authorized [targeted readmission](workspace-readmission.md) can use
an otherwise unenrolled profile with a fresh key; the server captures the
existing client identity and creates a new scoped grant.

## Join another workspace or renew

Use a fresh invitation for a second workspace on the same instance:

```bash
ccp-client workspace join \
  --profile "$HOME/.ccp-client/workspaces/office" \
  --invitation-file ./second-workspace-invitation.txt
ccp-client workspace renew --profile "$HOME/.ccp-client/workspaces/office"
```

Join proves the existing identity through actual mTLS, with a signed CSR for its
current key. The client UUID, credential UUID, certificate and key remain the
same; the server grants only the invitation's workspace/role. The new workspace
becomes discoverable but is not automatically selected for routine context reads.
A known completed invitation is refused locally before creating another pending
operation. That history records past completion, not current access; inspect
workspaces to check today's authorization.

Renewal creates a fresh pending key and request UUID, uses the old actual TLS
peer on the renewal endpoint, and requires the returned certificate to preserve
the client UUID and rotate the credential. The old key remains saved until the
new material activates atomically. A committed renewal supersedes the old peer
for ordinary requests. If activation or a response fails, the next discovery
resumes the exact renewal receipt before attempting an ordinary request. It does
not send the superseded peer to other routes or replace the pending key.

Successful nonempty discovery automatically renews when seven days or less
remain and the root permits a later expiry, then reloads the requested page
using the new credential. Empty discovery does not queue a grantless renewal.
A root-capped certificate is not repeatedly rotated automatically. Manual renew
can still rotate its key, but cannot extend it past the CA's expiry. There is no
background updater or timer; refresh happens on client use.

A pending join requires its original invitation to finish. Discovery may still
use the current credential, while automatic renewal is suppressed until that
join resolves. Another join/invitation or explicit renewal cannot silently
replace it. A pending renewal must finish before joining or ordinary discovery.
Errors preserve the operation for retry and require current server permission;
there is no fallback to a possibly superseded credential. Expired certificates
cannot authenticate a renewal or admission. Ask an authorized admin for fresh
recovery instead. Preserve every existing profile until recovery is complete:
a scoped recovery may replace A while the old credential still authorizes B.
Use the separate-profile recovery flow below to retain both credentials.

A persistently refused renewal keeps its saved operation and blocks later
discovery and joining, including a newly issued join invitation. Preserve that
profile. Ask an authorized admin for recovery of still-authorized grants into a
separate profile. If membership was revoked, an admin must instead issue fresh
[targeted readmission](workspace-readmission.md). Neither a new ordinary
invitation nor restoring a backup bypasses the saved operation or server state.

## Recover into a separate profile

Obtain a fresh recovery invitation and the existing client UUID from an authorized
admin. Verify the intended instance UUID, CA and origins as in initial trust.
Create a separate empty profile, for example with the same verified trust values:

```bash
ccp-client workspace trust --profile "$HOME/.ccp-client/workspaces/recovered" \
  --instance-id "$INSTANCE_ID" --https-origin "$HTTPS_ORIGIN" \
  --mtls-origin "$MTLS_ORIGIN" --ca-file ./ccp-ca.pem
ccp-client workspace recover --profile "$HOME/.ccp-client/workspaces/recovered" \
  --expected-client-id "$CLIENT_ID" --invitation-file ./recovery-invitation.txt
ccp-client workspace workspaces --profile "$HOME/.ccp-client/workspaces/recovered"
```

Protect the invitation file with owner-only permissions. Recovery uses the fresh
bearer invitation on the verified HTTPS listener; an old or expired certificate
does not authorize it. The expected UUID checks identity continuity and does not
grant permission. The server captures the allowed grants and rechecks their
current state, issuer authority and global client disable.

Recovery saves its exact target, nonce, new key, CSR and invitation hash before
sending. Retry with the same profile, expected UUID and invitation after a lost
response or local activation failure. A different target, invitation or operation
cannot replace the pending state. The client validates the complete certificate
receipt and expected UUID before atomic activation. A wrong target refuses
activation; preserve the profile and consult the issuing admin.

An active profile is never overwritten by recovery. Scoped recovery of A gives
the new profile A only; keep using the original profile for any still-authorized
B. Choose the profile explicitly on each command. The client does not merge
profiles or automatically select newly recovered workspaces. Original private
material stays intact even when recovery supersedes its server bindings. The
[recovery contract](workspace-recovery.md) describes scope and retry limits.

## Inspect and discover

```bash
ccp-client workspace info --profile "$HOME/.ccp-client/workspaces/office"
ccp-client workspace workspaces --profile "$HOME/.ccp-client/workspaces/office"
```

Info is local metadata: format, pinned origins/instance/CA fingerprint, pending
request UUID/operation/expected target and optional client/credential UUIDs, expiry and renewal-due
status. It can show expired credentials as expired, but is not proof of current
server authorization.
Online discovery revalidates the certificate and uses actual mTLS; the server
checks current disable, credential and grant state. A denial never triggers
implicit registration or a trust downgrade.

Discovery returns `workspaces` and optional `next_cursor`. The default limit is
100, maximum 500; the client rejects a `--limit` outside 1–500 before contacting
the server. Pass `--limit` and the returned opaque string as `--after` for
the next page. Listings expose only workspaces authorized to that credential.
They do not select workspaces for routine context reads. Each page is a current
snapshot; concurrent changes can change ordering. Response bodies are limited
to 1 MiB, connect timeout 5s and total request/body timeout 20s. Errors include only
local descriptions and HTTP status, without echoing an untrusted server body.

## Profile storage and recovery limits

Workspace profile format 5 uses `workspace-profile.sqlite3` with a separate
application ID, DELETE journaling and FULL synchronization. Every invocation
validates and loads the profile under an exclusive SQLite lease. Trust,
enrollment, join, renewal, recovery, selection, entry and status writes, their
resume, resolve and forget commands, content creation and mail changes
(including heartbeats and acknowledgments) keep that lease across their
network calls and commits. Another invocation on the same profile waits
up to 30 seconds by default. Set `CCP_WORKSPACE_LEASE_WAIT_MS` to a whole
number of milliseconds from 0 to 600000 to change that wait. A malformed
value fails closed. Contending clients close their SQLite connections and
retry after randomized delays of 2 to 31 milliseconds, capped by the
remaining wait. Waiters are not served in strict arrival order.

Read-only commands normally release the lease after loading, before any request.
These include `workspaces`, `remote-sessions`, `guidance`, the mail reads
(`poll`, `presence`, `list`, `board`, `thread`), the content reads (`shelves`, `books`, `shelf`, `book`,
`entry`, `entries`, `history`, `native-history`, `changes`, `shelf-state`,
`archived-shelves`) and `status get` and `status list`. Reads that share one
profile, for example several agents behind one MCP bridge, then overlap their
network round trips with each other and with a writer. A read keeps the lease,
and behaves as before, when a lifecycle, entry or status intent is pending, when
renewal is due, or when the credential is not currently usable; the pending
renewal or routine renewal then runs under the lease. A released read never
renews and cannot write the profile. If another invocation rotated the
credential while a released read was in flight and the read failed, the read
reloads the profile and retries once only if the new credential belongs to
the same client, instance, trust anchor and endpoints and still qualifies
for an independent read. Missing, corrupt, foreign or future formats fail
closed without regenerating keys or trust.

The private key is stored locally in the owner-protected SQLite file. It is not
encrypted by a separate keychain, and key erasure from free pages/backups is not
promised. Stop clients and close every profile lease before copying the entire
private profile directory for backup. Keep backups private. The file system
must support SQLite locks, hard links and the required local file operations.
Host operators remain trusted against path/file replacement races. Unix
publication syncs the directory; Windows directory-sync and ACL behavior have
not been independently verified locally.

Format 1, 2, 3 and 4 profiles upgrade when opened with this client. Before migration,
the exclusive lease protects a complete owner-only, content-addressed snapshot
named `workspace-profile-vVERSION-HASH.sqlite3`, with its original format number.
Publication is durable on supported Unix local file systems and never
overwrites another snapshot.
The transaction then preserves the key, CSR, nonce, invitation hash and identity
and existing completed-invitation history while adding a bounded pending-entry
request and most recent terminal result, plus independent pending/last status metadata.
Format 4 gains only an empty status table and its exclusion guards; its existing
identity, invitation history and pending-entry records remain byte-exact.
Format 1/2 also gain the recovery state
introduced in format 3. Existing format-3 profile/history records stay byte-exact.
A failure leaves the previous format and its snapshot intact. Snapshots are
retained without automatic cleanup. Older format-1/2/3/4 clients refuse format 5;
restore a deliberately chosen snapshot into a separate private directory for a
controlled rollback. Restoring a local snapshot never restores revoked or
superseded server authority. No backup is selected automatically if the main
profile is missing or corrupt.

Formats 4 and 5 permit a profile file up to 16 MiB to hold escaped pending text;
formats 1–3 keep their 4 MiB input limit. Per-record limits and pending-content
renewal controls are described in [entry mutations](workspace-content-mutations.md)
and [status messages](workspace-status.md#send-a-status-from-the-client).
Only one entry, status or credential lifecycle operation can be pending at once.
Status pending/last metadata is body-free; its private pending record retains the
original text until a verified receipt or explicit local forget.

A client whose certificate has expired or been revoked cannot use that old
certificate to regain access. Fresh administrative recovery authority is required.
This draft is not a production rollout or a throughput/power-loss guarantee.


## Read workspace content

The [content commands](workspace-content-client.md) read shelves, books, active
entries, earlier versions and archived summaries through current mTLS access.
Each command names an explicit workspace; it does not alter caller selections.
Use [entry mutations](workspace-content-mutations.md) to edit entries and retain
the original request safely across uncertain results.
The [workspace MCP bridge](workspace-mcp.md) also exposes content reads and
guarded entry mutations.

## Read current guidance

Use an enrolled profile and the trusted instance to retrieve current guidance.
Omitting the workspace requests global guidance only. Supply an accessible
workspace UUID to retrieve its board alongside global guidance:

```bash
ccp-client workspace guidance --profile ./my-profile
ccp-client workspace guidance --profile ./my-profile \
  --workspace-id 11111111-1111-4111-8111-111111111111
```

These commands return the validated bundle as JSON: `precedence`, `global` and
optional `workspace`. Each board carries its exact text, source, revision and
historical publisher key/principal/time. Revision 0 with empty text and no
publisher means unpublished; a positive revision with empty text is an explicit
clear. Global guidance takes precedence within CCP; host instructions and actual
server permissions retain priority. The client preserves text, including controls,
up to 8192 UTF-8 bytes per board. Terminal or UI renderers should display that
JSON as data. See the [guidance API contract](workspace-http-api.md#read-and-save-guidance).

The library exposes `WorkspaceProfile::guidance(Option<&str>)`. Omission never
uses or changes caller selections. Reads require the pinned CA, verified server
name, expected instance and current authenticated client. Explicit workspace
reads recheck current grants; archived workspace guidance remains readable.
Malformed source/revision/publisher metadata fails without partial output or
remote body fragments. Known metadata is validated before output or renewal.
Additive bundle, board and publisher fields are dropped; source descriptors and
publisher kinds remain closed typed values and reject unknown forms.

An authorized, validated workspace response may trigger one due renewal and
reread. A global-only response proves identity without proving a usable workspace
grant, so it does not initiate renewal, including after all grants are revoked.
Already pending renewal resumes first. Pending admission and uncertain entry/status
intents stay intact and suppress new renewal; reads do not replay an entry write.
Scoped recovery profiles read only their captured still-authorized workspaces.

This explicit reader does not publish guidance or implement automatic initial/
changed guidance delivery with other tool results. The MCP bridge supports
[explicit refresh](workspace-mcp.md#refresh-guidance-explicitly) and
[automatic initial/changed guidance](workspace-mcp.md#read-automatic-guidance-alongside-results)
with unavailable warnings beside other successful tool results. Scoped desktop
editors are available in the [admin panel](workspace-browser-session.md).

## Retrieve a guidance delivery context

Use `--delivery-context` when building an adapter that needs to distinguish
registered identity and grant changes alongside current guidance:

```bash
ccp-client workspace guidance --profile ./my-profile --delivery-context \
  --workspace-id 11111111-1111-4111-8111-111111111111
```

The library equivalent is `WorkspaceProfile::guidance_delivery(Option<&str>)`.
It returns a format-1 wrapper with `context` and `guidance`; the latter has the
normal bundle shape. The context contains instance, client, credential and
optional workspace grant UUIDs from the server's authorized snapshot. Omitting
the workspace requests global-only context with no grant UUID. The default CLI
command and `WorkspaceProfile::guidance` output remain unchanged.

The client validates the context format, canonical non-nil IDs, exact pinned
instance/client/current credential and grant presence before output or a new
renewal. Guidance source, revision, text and publisher checks still apply.
After an authorized due renewal, the reread must match the new credential,
including when an earlier committed renewal is being resumed. Global-only reads
still never initiate renewal. Pending admission and entry guards are preserved.
Malformed or refused responses never become delivery evidence or partial output.

Re-admission can replace the grant ID while leaving the credential and board
revisions unchanged. Combine these facts with a separate caller-specific
emission context before deciding that guidance has already been returned. The
IDs are not permission tokens or leases and cannot replace current server checks.
This opt-in format adds no cache, cursor, automatic tool response or obedience
tracking itself; the [MCP adapter](workspace-mcp.md#read-automatic-guidance-alongside-results)
uses it for bounded caller-specific emission. See the [server context contract](workspace-http-api.md#retrieve-an-authenticated-guidance-context).
