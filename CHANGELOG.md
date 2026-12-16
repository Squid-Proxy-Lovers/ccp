# Changelog

## [Unreleased]

### Added

- `install.sh --workspace-mcp` registers the workspace bridge alongside
  the native bridge for detected Claude, Cursor and Codex hosts. It leaves
  profile configuration to the user.
- `install.ps1 -WorkspaceMcp` registers the workspace bridge as `ccp-workspace`,
  next to `ccp`, in detected Claude, Cursor and Codex configurations, matching
  `install.sh --workspace-mcp`. It checks permissions without changing
  `workspace-mcp.json`. Upgrades refresh managed entries and roll them back
  on failure. Uninstall removes matching Claude and Cursor entries and
  prints instructions for manual Codex cleanup.

### Changed

- The workspace server now queues a new HTTPS or mTLS connection for up to five
  seconds when every connection slot is busy, instead of closing it at once. The
  slot count stays 64 by default and can be set with `CCP_MAX_CONNECTIONS`
  (16 to 4096).

### Fixed

- `--limit` on workspace listing commands is now checked when arguments are
  parsed, with an error such as `--limit must be between 1 and 32`, instead of
  failing later with `invalid or mismatched workspace content response`. Content
  lists (`shelves`, `archived-shelves`, `books`, `entries`, `history`,
  `native-history`) and `workspace status list` accept 1-32;
  `workspace workspaces` accepts 1-500. The workspace MCP tools advertise the
  same bounds in their input schemas. (#53)
- Concurrent workspace client calls that share one profile, such as several
  agents behind one MCP bridge, now wait for the profile lease for up to 30
  seconds instead of failing with `database is locked` after 2 seconds. Set
  `CCP_WORKSPACE_LEASE_WAIT_MS` to change the wait.
- Read-only workspace commands (`workspaces`, `guidance`, content reads and
  `status get`/`list`) no longer hold the profile lease during their network
  request, so reads that share one profile run concurrently. They keep the
  lease, as before, while an intent is pending or renewal is due. Writes,
  renewals and pending-intent recovery still hold the lease throughout.
- The Unix installer now handles quotes and backslashes in MCP paths and
  prints valid JSON for manual setup. It backs up Claude and Cursor configs,
  checks for concurrent edits before replacing them atomically and reports
  skipped files. Close both apps first to avoid a simultaneous save.
- Linux release binaries (`ccp-client-linux-*` and `ccp-server-linux-*`) are
  now fully static musl builds, so they no longer require GLIBC_2.38 and run on
  Ubuntu 22.04, default WSL, and other older or non-glibc distributions. Asset
  names are unchanged. CI rejects a Linux release binary that needs a dynamic
  loader, shared libraries, or versioned glibc symbols.

## [0.2.0] - 2026-11-12

### Added

- Scoped workspaces with registered clients, explicit grants, and owner, admin,
  and instance-admin roles.
- Transactional workspace, shelf, book, and entry storage with revisions,
  history, archive and restore, retention, and confirmed deletion.
- A desktop admin panel at `/admin`.
- `ccp-server up` with browser-based first-run setup, and enrollment links
  redeemed with `ccp enroll`.
- A separate workspace MCP entry point, with guidance delivery and status
  messages.
- Managed client installs and updates that verify release provenance.
- Offline conversion of native instances with `server legacy-convert`.
- A Windows client (`ccp-client-windows-x86_64.exe`) and a PowerShell installer.
  The installer verifies the release's checksum and provenance before it
  installs anything, installs per user, configures MCP hosts with backups, and
  rolls back a failed upgrade. Re-run it to update. The server is not supported
  on Windows.
- An optional WebSocket server carrier, off by default. Client support is not
  included, so treat it as experimental.

### Changed

- Native-mode startup loads stored sessions in near-linear time. A session with
  26,000 entries and an 80,000-record journal now starts in under a second
  instead of several minutes.
- Docker images are published only for release tags. `:latest` now always
  points to the newest stable release, not to the latest push to `main`, and
  release candidates get only their own tag, such as `:v0.2.0-rc.2`.

### Release candidates

- RC publication marks GitHub releases as prereleases and keeps stable downloads
  and the Docker `:latest` tag unchanged. Docker publishing requires successful
  version validation and provenance verification.
- Testers can install matching verified client/MCP assets or pin an exact RC
  Docker image; see [RC installation](docs/client-release-bundles.md#install-a-release-candidate).

### Security

- Includes the 0.1.1 certificate revocation fix. Native-mode revoke, import,
  restore and delete are also hardened against concurrent requests:
  - revoking no longer makes other requests wait while it saves;
  - a failed import restores the original values even when a bundle lists a
    path twice.
- Bundled SQLite is now 3.54.1 (rusqlite 0.41.1), fixing RUSTSEC-2026-0459.

### Upgrading from 0.1.x

Building from source now needs Rust 1.89 or later; 0.1.x needed 1.88.

The native wire protocol stays at version 1, so existing native deployments
keep working. Workspaces use a new database schema (27) and do not adopt native
data in place.

To move a native instance to workspaces, stop it and run
`server legacy-convert` into a new location, following
[the conversion guide](docs/native-conversion.md). Conversion leaves the source
files unchanged. The new instance has its own TLS identity and administration,
so old client certificates do not work on it. Enroll each client again.

Only complete native schema 2 data can be converted. Data from the unreleased
shared-HTTP drafts and mixed workspace data cannot.

## [0.1.1] - 2026-11-11

### Security

**Revoked client certificates could regain access (native mode).** Severity: Medium, CVSS 4.0 `CVSS:4.0/AV:N/AC:L/AT:P/PR:L/UI:N/VC:L/VI:L/VA:N/SC:N/SI:N/SA:N`. Affects 0.1.0 and earlier. Fixed in 0.1.1 and 0.2.0. No CVE was requested.

- **Cause.** The revoke handler marked a certificate as revoked before it checked that the certificate still had a grant. If it found no grant, it removed the mark again.
- **Impact.** Any of the following could leave a revoked certificate accepted in memory, with its previous read or write access, until the server restarted:
  - a repeated revoke;
  - two concurrent revokes;
  - a client sending concurrent revoke requests for its own certificate. This one needs no admin rights, and afterwards no admin revoke worked until a restart.

  The database kept the revocation, so a restart re-applied it.
- **Fix.** The handler now checks the grant while holding the grant lock, marks the certificate revoked only after that check, and undoes only a mark it added itself. Native mutations are serialized, so a rollback can no longer undo another client's concurrent write.
- **Workaround for 0.1.0.** Restart the server after revoking a certificate. A `revoke-cert` that reports "not found" for a certificate whose `revoked_at` is set in the database means the in-memory revocation may have been lost until the next restart.
- **Credit.** Reported by [kta1kri](https://github.com/kta1kri).

### Fixed

- A failed database write during an import, restore or delete could roll back another client's concurrent change. A deleted entry could reappear until restart, or an acknowledged append could be lost.
- Revoking a certificate no longer makes every other request wait while the revocation is saved.
- Checkpoints no longer drop acknowledged writes that were only in the journal, such as new entries, appends or newly issued certificates.
- A failed import of a bundle that lists the same path twice now restores the original value.
- Docker images are published again for release tags (`ghcr.io/squid-proxy-lovers/ccp:latest` and `:v0.1.1`). The image name was not lower case, so every publish since 0.1.0 had failed.

### Known issues

- In rare crash or concurrency windows, native-mode journal recovery can replay a write twice or restore a just-deleted entry. Version 0.2.0 replaces the journal recovery design.
