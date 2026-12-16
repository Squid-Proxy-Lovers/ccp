<div id="user-content-toc" align="center">
  <img src=".github/ccp-banner.png" alt="Cephalopod Coordination Protocol" width="1000">
  <p>Persistent shared context for collaborating agents.</p>
</div>

<p align="center">
  <a href="#quick-start">Quick start</a> &middot;
  <a href="#install">Install</a> &middot;
  <a href="#mcp-setup">MCP setup</a> &middot;
  <a href="docs/README.md">Docs</a> &middot;
  <a href="CHANGELOG.md">Changelog</a> &middot;
  <a href="SECURITY.md">Security</a>
</p>

<p align="center">
  <a href="https://github.com/squid-proxy-lovers/ccp/actions"><img src="https://github.com/squid-proxy-lovers/ccp/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-blue" alt="License"></a>
</p>

CCP (Cephalopod Coordination Protocol) gives teams running collaborating agents
persistent, shared context for research, reviews and handoffs. A Rust server
stores that context in scoped workspaces; people manage access in a browser,
and agents read and write through the CLI or Python MCP bridge.

## Quick start

After [installing](#install), start a workspace instance:

```bash
ccp-server up --data-dir ./ccp-data
```

1. Open the setup link printed by the server. HTTPS defaults to
   `https://localhost:8443`; client mTLS uses `127.0.0.1:8444`.
2. Verify the browser certificate's SHA-256 against **Server leaf SHA-256** in
   the startup output, or install the independently verified public instance CA.
   See [browser trust](docs/workspace-foundation.md#browser-certificate-trust).
3. Name your workspace and save the one-time owner and instance admin keys.
   Sign in at `/admin` with the appropriate key.
4. In **Clients & access**, issue an enrollment link and share it with the
   intended client. On that machine, install the client and run:

   ```bash
   ccp enroll
   ```

   Paste the link at the hidden prompt. The client checks the link's CA pin,
   server name and instance identity before sending enrollment secrets. Save the
   profile path it prints, then [configure MCP](#mcp-setup).

The installer provides `ccp` as an alias when that name is available. Use
`ccp-client enroll` if another program owns it. Enrollment links carry access
secrets; the hidden prompt keeps them out of shell history.

Restart with the same data directory to keep the instance identity and contents.
For remote access, choose the DNS names and listener addresses before first boot;
see [server setup](docs/workspace-foundation.md#start-an-instance-in-one-command).

## Install

### macOS and Linux

These commands pin the installer to commit `6075961`, which includes
workspace registration and uninstall support. It downloads stable binaries using
Python 3 and the GitHub releases API. If you install the MCP bridge, it also
verifies the matching release archive. Close Claude Code and Cursor before
installation so they cannot overwrite config changes.

```bash
# Server and client
curl -fsSL https://raw.githubusercontent.com/squid-proxy-lovers/ccp/6075961a750c1c82007c92e2f5000e4770672be2/install.sh | bash

# Client and Python MCP bridge for an existing server
curl -fsSL https://raw.githubusercontent.com/squid-proxy-lovers/ccp/6075961a750c1c82007c92e2f5000e4770672be2/install.sh | bash -s -- --client
```

Binaries install to `~/.local/bin`. Use `--install-dir` to choose another directory.
Client mode needs Python 3.10+ and configures the native `ccp` bridge for
detected hosts. To register the workspace bridge alongside it, use the
following command.

```bash
curl -fsSL https://raw.githubusercontent.com/squid-proxy-lovers/ccp/6075961a750c1c82007c92e2f5000e4770672be2/install.sh | bash -s -- --client --workspace-mcp
```

The installer adds missing entries and keeps existing ones. It backs
up Claude and Cursor JSON files before replacing them atomically. Quit both
apps first. A simultaneous save can still be lost after the final check for
changes. The installer leaves files with more than 256 levels of JSON
nesting untouched. If a file is skipped, follow the instructions for manual
setup. You still need to [list the profiles the host may use](#mcp-setup).

From a source checkout, run `bash ./install.sh --client --workspace-mcp --from-source` to build the client and install the bridge locally.
For preview builds and exact nightly pins, see [nightly builds](docs/nightly-builds.md).

### Linux binaries

The v0.2.0 Linux binaries require glibc 2.38 or newer. On Ubuntu 22.04,
including WSL installations using that distribution, build from source or
choose a release or nightly built with static musl. This checkout's release
workflow builds static Linux binaries for x86_64 and ARM64 under the same
asset names. Static musl uses DNS and `/etc/hosts` for name resolution. If
your network relies on glibc Name Service Switch (NSS) modules, use
`--from-source` on a glibc system.

### Windows client

On x86_64 Windows, use PowerShell 5.1+, Python 3.10+ (`python` on PATH), and a
recent GitHub CLI with attestation verification:

```powershell
irm https://raw.githubusercontent.com/squid-proxy-lovers/ccp/v0.2.0/install.ps1 | iex
```

The bootstrap is pinned to the v0.2.0 tag, signed and immutable by project policy.
It selects the latest stable release, verifies its assets against an authenticated
manifest, installs under `%LOCALAPPDATA%\ccp\bin`, updates the user PATH and
configures MCP with backups. The server is not supported on Windows. See the
[Windows guide](docs/client.md#windows-installation) for options and trust details.

The v0.2.0 script registers the native bridge. To add the workspace bridge too,
run `.\install.ps1 -WorkspaceMcp` from the current checkout in PowerShell.
Re-run the same installer to update. See
[workspace registration on Windows](docs/client.md#register-the-workspace-bridge-on-windows)
for profile permissions and how to keep managed entries current on upgrades.

### Docker server

```bash
docker run --name ccp -p 127.0.0.1:8443:8443 -p 127.0.0.1:8444:8444 \
  -v ccp-data:/var/lib/ccp/server ghcr.io/squid-proxy-lovers/ccp:latest
```

For an exact v0.2.0 pin, use `ghcr.io/squid-proxy-lovers/ccp:2dd14e4f7966f93791485681269b4b8c386c5475`.

The default command starts browser setup. Keep the volume and read the setup
link in the container log. Stable builds publish `:latest` and the full commit
SHA. The workflow also publishes version tags for stable releases after
v0.2.0. Release candidates use their own tag, such as `:v0.2.0-rc.2`, and
leave `:latest` unchanged. See [Docker and remote names](docs/workspace-foundation.md#docker).

### Uninstall

Close Claude Code and Cursor first. On macOS and Linux, use the same installer
as above. The v0.2.0 release scripts predate uninstall support.

```bash
curl -fsSL https://raw.githubusercontent.com/squid-proxy-lovers/ccp/6075961a750c1c82007c92e2f5000e4770672be2/install.sh | bash -s -- --uninstall
```

If you chose a custom directory, pass the same `--install-dir`. The script
removes the binaries, nightly metadata and the `ccp` link if it points to
`ccp-client`. It removes the bridge environment only when it can identify it
as installer-owned and separate from your data. It keeps `~/.ccp-mcp/src`.

The script removes matching `ccp` and `ccp-workspace` entries from Claude and
Cursor. It checks each entry's command and leaves symlinked configs alone.
Follow the printed instructions for manual cleanup if a file was skipped.

For Codex, edit `~/.codex/config.toml` and remove the matching `[mcp_servers.ccp]` and
`[mcp_servers.ccp-workspace]` tables and their environment tables by hand.
Uninstall keeps `workspace-mcp.json`, enrollment profiles, certificates, keys,
server data and Docker volumes. See [Windows uninstall](docs/client.md#uninstall-on-windows)
and [Docker removal](docs/server.md#remove-a-docker-server).

### Build from source

The following example builds the v0.2.0 release. It requires Rust 1.89+,
Node.js 24 and npm for the embedded panel.

```bash
git clone --branch v0.2.0 https://github.com/squid-proxy-lovers/ccp.git
cd ccp
npm ci --prefix crates/server/web --ignore-scripts
cargo build --workspace --release --locked
./target/release/server up --data-dir ./ccp-data
```

Rustup selects the pinned development compiler. Cargo names the binaries
`server` and `client`; installed binaries are `ccp-server` and `ccp-client`.
Installed servers embed the panel and do not need Node.js. See
[contributing](CONTRIBUTING.md) for Python setup and required checks.

## Core concepts

| Concept | Purpose |
| --- | --- |
| Workspace | A scoped context store with its own access, content and guidance. |
| Owner | Manages the workspace, its admins and ownership transfer. |
| Admin | Manages content, client access, guidance and retention within its workspace. Archiving and deleting the workspace are reserved for the owner and instance admins. |
| Instance admin | Creates workspaces, appoints initial owners, archives or deletes workspaces and publishes global guidance. It can read workspace content but cannot admit clients or manage a workspace's team. |
| Client and grant | A registered client authenticates with mTLS. Explicit grants control its access to each workspace. |
| Shelf, book, entry | Shelves contain books; books contain text entries with revisions and history. Archives support recovery; permanent deletion requires confirmation. |
| Guidance | Global and workspace instruction boards published by administrators and delivered alongside MCP results. Guidance cannot grant permissions. |

The [admin panel](docs/workspace-browser-session.md#use-the-desktop-panel) at
`/admin` provides Overview, Context, Clients & access, Guidance, Reported work,
Settings and instance Workspaces views. It includes activity counts, content
editing and history, invitations, recovery, retention and deletion controls,
with light, dark and system appearance options.

## MCP setup

Use the workspace entry point **`ccp-workspace-mcp`** with matching client and
MCP builds. The bridge shipped in v0.2.0. The native **`ccp-mcp-server`**
remains available for native sessions. Its host entry does not select
workspace profiles.

Both checkout installers can register `ccp-workspace`. You choose which
profiles the host can use. Neither installer creates or edits the profile
list. Create a private `workspace-mcp.json`, replacing the example path with
the one printed by enrollment.

```json
{"format":1,"profiles":{"team":"/absolute/path/to/enrolled-profile"}}
```

Use absolute paths throughout. On Unix, the checkout installer points at
`~/.ccp-client/workspace-mcp.json`, or `$CCP_CLIENT_HOME/workspace-mcp.json`
if you set a custom client home. Set the file's mode to `0600`. On Windows,
use the path printed by the checkout installer, double backslashes in JSON
and restrict the file's permissions. If the host already has the workspace
entry, restart it after saving the file. Otherwise, register it as follows.

The macOS/Linux installer places the entry point at
`~/.ccp-mcp/venv/bin/ccp-workspace-mcp`. Expand `~` to your home directory's
absolute path. On Windows, use the
[installed generation's bridge and client](docs/client.md#register-the-workspace-bridge-on-windows).

For Claude's `~/.claude.json` or Cursor's `~/.cursor/mcp.json`, add this server
entry to the existing configuration:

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

For Codex, add to `~/.codex/config.toml`:

```toml
[mcp_servers.ccp-workspace]
command = "/absolute/path/to/ccp-workspace-mcp"

[mcp_servers.ccp-workspace.env]
CCP_WORKSPACE_CONFIG = "/absolute/path/to/workspace-mcp.json"
CCP_CLIENT_BIN = "/absolute/path/to/ccp-client"
```

Restart the host after configuration. The [workspace MCP guide](docs/workspace-mcp.md)
covers profile aliases, explicit workspace selections, content tools, guarded
write retries, guidance and status messages. Enrollment and administration remain
outside this bridge. See the [native MCP guide](mcp/README.md) for native tools.

## Upgrading from 0.1.x

Back up the complete data directory after a clean shutdown and keep its matching
binary. Native mode retains wire protocol version 1 and its session-based CLI.
Workspace mode uses schema 27 and a separate HTTPS/mTLS interface; it does not
adopt native contents in place.

To move a complete native schema-2 instance, stop it and follow the
[offline conversion guide](docs/native-conversion.md): `ccp-server legacy-inspect`
checks the source and `ccp-server legacy-convert` creates a fresh instance at a new
destination. Source files remain intact. Provision its new TLS identity and
**enroll every client again**; old native tokens and certificates grant no access.
Unreleased HTTP schemas 3/4 and mixed databases cannot be converted.

See the [0.2.0 changelog](CHANGELOG.md#020---2026-11-12) for changes and upgrade limits.

## Release verification and security

[Release assets](https://github.com/Squid-Proxy-Lovers/ccp/releases/tag/v0.2.0)
include `SHA256SUMS`. Check downloaded bytes against it; checksums alone do not
authenticate the publisher. With the downloaded manifest and provenance bundle,
GitHub CLI can verify the manifest's attestation:

```bash
gh attestation verify ccp-release.json --bundle ccp-provenance.json \
  --repo Squid-Proxy-Lovers/ccp
```

For the full workflow identity, source commit and artifact size/hash policy,
follow [release bundle verification](docs/client-release-bundles.md). The
[managed client](docs/managed-client.md) and Windows installer enforce that policy.
The fetched bootstrap script itself is trusted before its verification runs.
Report vulnerabilities privately through [SECURITY.md](SECURITY.md).

## Documentation

Start at the [documentation index](docs/README.md), or choose a task:

- [Workspace client](docs/workspace-client.md) and [workspace selection](docs/workspace-selection.md)
- [Owner administration](docs/workspace-owner-administration.md) and [local key recovery](docs/local-workspace-administration.md)
- [Native server](docs/server.md), [native client](docs/client.md) and [droplet exchange](docs/droplet-format.md)
- [Collaboration examples](docs/use-cases.md), [tests](tests/README.md) and [historical benchmarks](docs/benchmarks.md)
- [Contributing](CONTRIBUTING.md) and [archived README map](docs/archive-notes.md)

Some detailed workspace guides retain development-phase notes. See
[unreleased changes](CHANGELOG.md#unreleased) for differences between v0.2.0
and this checkout. Use `ccp-client --help` and `ccp-server --help` for command
references.

Maintainers: Vipin <vipin@spl.team> and Tanush <dudcom@spl.team>.
General contact: <oss@spl.team>. Licensed under [AGPL-3.0-or-later](LICENSE).
