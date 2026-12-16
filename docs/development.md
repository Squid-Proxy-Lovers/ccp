# Trace a change through CCP

[Documentation index](README.md) · [Setup](../CONTRIBUTING.md#setup) · [Test selection](../tests/README.md#choose-a-first-check)

Use this page to find the code that owns a behavior. Start with a failing
example and identify the caller, the operation and what persisted after it ran.
Use temporary profiles and data directories for reproduction.

## Plan a small change

With Python 3.13 and Git, run these from the checkout root. The guide reads
filenames and prints suggestions. It never runs a suggested check.

```bash
# Before editing, pass one or more paths, including paths you plan to create.
python3 scripts/guide.py crates/server/src/foundation/store/entries.rs
# After editing, include the index, working tree and new non-ignored files.
make guide
# Include committed work since the branch point. An automation can read the JSON.
python3 scripts/guide.py --json --base "$(git merge-base HEAD origin/main)"
```

A clean tree shows every area. An unmatched path still needs review. In JSON,
`overview` distinguishes these cases. Each item in `areas` provides a guide,
a source entry point, `targets` and an optional `platform_check` for a separate
runner. The combined `suggested_targets` list removes duplicates.
`final_target` names the full local gate. Review prerequisites before running a target. Some suites
build release binaries or need Docker. A PR's source-lint job shows the same
suggestions for its diff against the base commit. They never select which
required checks run.

## Coordinate a change and an independent review

1. **Plan before editing.** Pass the intended paths to `scripts/guide.py --json`.
   Use one owner per changed file. Assign a second reader the caller or
   persistence boundary most likely to break. Give each worker just the
   relevant guide section and a concrete acceptance case.
2. **Verify in isolation.** Use separate clean checkouts for concurrent edits.
   Reproduce the failure first. For Python work, sort imports and format only
   the owned files, then inspect the diff and run `make lint-python`.
   Keep platform checks visible even when a local runner cannot execute them.
3. **Review the result.** Give the reviewer the task, diff and built artifact.
   Ask for a failing case or a file and line for each finding. For a blind
   comparison, withhold author, branch, commit, transcripts and scores until
   the reviewer records a decision.
4. **Integrate once.** Recompute the guide from the combined diff. Run distinct
   focused checks, then `make check`. Record failures and untested environments.
   A targeted pass cannot establish compatibility across the whole change.

For example, on an isolated change to the workspace entry adapter, run the
following at the repository root. The first two commands edit the listed files.

```bash
python -m ruff check --select I --fix mcp/src/ccp_mcp_server/workspace_entry.py tests/workspace_entry_tests.py
python -m ruff format mcp/src/ccp_mcp_server/workspace_entry.py tests/workspace_entry_tests.py
git diff --check
make lint-python test-mcp
```

## Choose the contract

| What you see | Start here | Check another layer |
| --- | --- | --- |
| Native session selector, entry name or binary handshake | [Client SDK](../crates/client/src/lib.rs) and [codec](../crates/protocol/src/lib.rs) | [Native dispatch](../crates/server/src/message.rs) and [state](../crates/server/src/state.rs) |
| Workspace UUID and JSON request | [API types](../crates/protocol/src/workspace.rs) and [HTTP dispatch](../crates/server/src/workspace_http/dispatch.rs) | [AccessStore](../crates/server/src/foundation/store.rs) and [profile](../crates/client/src/workspace.rs) |
| WebSocket carrier | [Byte stream](../crates/transport/src/stream.rs) | [Tunnel adapter](../crates/server/src/workspace_http/tunnel.rs) and [client networking](../crates/client/src/workspace/network.rs) |
| MCP tool call | [Native bridge](../mcp/src/ccp_mcp_server/server.py) or [workspace registration](../mcp/src/ccp_mcp_server/workspace.py) | [Process adapter](../mcp/src/ccp_mcp_server/workspace_process.py) and the corresponding Rust CLI |
| Database open or upgrade | [Initializer](../crates/server/src/init.rs) and [mode leases](../crates/server/src/directory_mode.rs) | [Upgrade and rollback](workspace-foundation.md#database-upgrade) and [native conversion](native-conversion.md) |

A **native session** uses the Bincode wire version. A **workspace** has a
separate JSON API version. The WebSocket carrier transports bytes for an inner
TLS connection. Neither transport chooses the SQLite schema or the local
profile format. Before changing a stored or transmitted value, identify its
reader and writer in both the current and previous release. See the
[compatibility checks](../tests/README.md#mcp-and-dependency-compatibility).

## Follow a workspace write

Suppose a caller appended text, lost the response and now sees the entry twice.
Trace the same operation UUID through these steps. A second UUID is evidence
of a second intent. A second connection alone tells you little.

1. **Tool boundary.** [Input validation](../mcp/src/ccp_mcp_server/workspace_validation.py)
   checks sensitive arguments before SDK coercion. The [entry adapter](../mcp/src/ccp_mcp_server/workspace_entry.py)
   checks the returned operation and revision. Look for an unexpected child
   launch on invalid input or an error that includes the private body.
2. **Client profile.** In [mutate_entry](../crates/client/src/workspace/content/mutation.rs),
   find the saved binding and the call to `prepare_content`. The client
   persists the intended request before sending it. The [disk adapter](../crates/client/src/workspace/content/mutation/disk.rs)
   also has to record the outcome after the server responds.
3. **HTTP and storage.** The [entry route](../crates/server/src/workspace_http/content/entries.rs)
   translates JSON to the internal change. In [the store](../crates/server/src/foundation/store/entries.rs),
   check current permission and cancellation before replay. A new change updates
   content, retention state, the operation receipt and audit in one transaction.
4. **Uncertain result.** Inspect local pending metadata first. Resuming sends
   the saved intent. A send error automatically triggers resolution.
   [Resolving](../crates/server/src/foundation/store/entries/resolution.rs)
   can record cancellation if the original has not committed, preventing a
   delayed request from applying. Treat resolution as a state change.

A useful regression commits one append, loses its reply, resumes, then checks
both the receipt revision and independently read history. Also try a changed
payload under the old UUID and a retry after access changes. The
[client recovery tests](../crates/client/tests/workspace/content/mutation)
and [MCP smoke cases](../tests/workspace_mcp_entry_smoke.py) cover different
parts of this sequence.

Status messages have a [separate request](../crates/protocol/src/workspace/work_status.rs)
and [pending record](../crates/client/src/workspace/work_status.rs). Forgetting
a local status intent cannot cancel a server operation. See the
[status recovery tests](../crates/client/tests/workspace/status/controls.rs)
for how a lost response affects the next invocation.

## Change the panel

Start at [App.svelte](../crates/server/web/src/App.svelte) for composition or
[app.svelte.ts](../crates/server/web/src/lib/app.svelte.ts) for navigation,
session replacement and pending work. Trace a request through
[sessionRequests.js](../crates/server/web/src/lib/sessionRequests.js) to the
[browser adapter](../crates/server/src/workspace_http/browser.rs).

When changing asynchronous views, make the old request finish after a workspace
switch. Confirm it cannot overwrite the new view or release another action's
busy state. Run `make test-panel lint-panel`. For markup or focus changes, also
exercise a built panel in a browser. Node model tests cannot verify rendering.
The [server build](../crates/server/build.rs) embeds the bundle, so rebuild the
server when verifying a change through its HTTPS listener.

## Check distribution changes

For [standalone updates](install.md#update-standalone-binaries), trace the
[shared updater](../crates/update/src/lib.rs) through the
[server worker](../crates/server/src/workspace_http/updates.rs) and the
[panel](../crates/server/web/src/views/Updates.svelte). Run
`make test-update test-panel lint-panel` from the checkout root. Verify a
real install only with a disposable copy named `ccp-client` or `ccp-server`.
Keep the running process separate from the replacement file when checking
which version serves requests before and after restart.

Trace platform and artifact selection through the
[release contract](../mcp/src/ccp_mcp_server/release_contract.py), the
[packaging workflow](../.github/workflows/ci.yml) and the affected installer.
Run `make nightly-tests` for publication and recovery fixtures and
`make installer-tests` for simulated Docker and Git commands. To exercise the
actual container entrypoint, run the [Docker first-boot test](../tests/README.md#first-boot-onboarding)
on a Docker host. Windows installation has
[separate PowerShell fixtures](../tests/windows_install.ps1). A passing
Unix installer test does not establish Windows coverage.

## Document a change

For instructions, rules and skills, follow the [agent authoring guide](agent-authoring.md).
See [the writing guide](writing.md) for examples and check selection.
Link to the source of a limit or type, then explain the caller's decision and
how to recover from failure. A public guide needs a link from the
[documentation index](README.md). Use a shell-safe placeholder such as
`YOUR_PROFILE` in executable examples and identify where to run them.

Run `make check-guides`. It checks local links, guide routes, Make targets,
Bash syntax, JSON examples and MCP discovery. It never sends an example request.
For changed CLI flags, verify the example against the built binary's help and
run the operation on a disposable fixture. For public Rust examples use doctests
so the compiler checks their imports and return types.
