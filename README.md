<div id="user-content-toc" align="center">
  <img src=".github/ccp-banner.png" alt="Cephalopod Coordination Protocol" width="1000">
  <p>A Rust-based client-server coordination protocol for agentic systems.</p>
</div>

<p align="center">
  <a href="#install">Install</a> &middot;
  <a href="#nightly-builds">Nightlies</a> &middot;
  <a href="#quick-start">Quick Start</a> &middot;
  <a href="#droplets">Droplets</a> &middot;
  <a href="docs/README.md">Docs</a> &middot;
  <a href="SECURITY.md">Security</a>
</p>

<p align="center">
  <a href="https://github.com/squid-proxy-lovers/ccp/actions"><img src="https://github.com/squid-proxy-lovers/ccp/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-blue" alt="License"></a>
</p>

## What CCP does

CCP gives collaborating agents shared, persistent context for research, parallel
reviews, and handoffs. A Rust server stores text and append history in a
`session → shelf → book → entry` hierarchy. Agents create, search, and exchange
context through the CLI or Python MCP bridge.

Client traffic uses mTLS with individual certificates and server-enforced
permissions. SQLite and a journal preserve state across clean restarts.

## Install

Stable native installs require `python3` and access to the GitHub releases API.
The installer requires the release's checksum-verified MCP archive and fails if
it is unavailable. Use `--from-source` to install from a source checkout instead.

```bash
# Server and client
curl -fsSL https://raw.githubusercontent.com/squid-proxy-lovers/ccp/main/install.sh | bash

# Client and MCP bridge for an existing server
curl -fsSL https://raw.githubusercontent.com/squid-proxy-lovers/ccp/main/install.sh | bash -s -- --client

# Also register the workspace MCP bridge (ccp-workspace) for `ccp enroll` profiles
curl -fsSL https://raw.githubusercontent.com/squid-proxy-lovers/ccp/main/install.sh | bash -s -- --client --workspace-mcp

# Docker server from the published GHCR image
curl -fsSL https://raw.githubusercontent.com/squid-proxy-lovers/ccp/main/install.sh | bash -s -- --docker --session my-session
```

Binaries install to `~/.local/bin` by default; use `--install-dir` to change it.
The client installer configures MCP for supported Claude, Cursor, and Codex hosts.
It registers the native `ccp` bridge. Add `--workspace-mcp` to also register the
[workspace bridge](docs/workspace-mcp.md#let-the-linux-and-macos-installer-register-it)
as `ccp-workspace`; it reads the profiles you list in `~/.ccp-client/workspace-mcp.json`.
Quit Claude Code and Cursor first. They rewrite `~/.claude.json` and
`~/.cursor/mcp.json` while they run. The installer keeps existing entries, adds
missing entries together, saves the original as `<config>.backup.<time>.<random>`,
and replaces the file atomically. The installer checks for changes just before
replacement, but a simultaneous save can still be lost. If it detects a change,
a linked or read-only file, or malformed JSON, it prints the entries for manual setup.
See the [MCP guide](mcp/README.md) for agent setup and the
[server deployment guide](docs/server.md#deployment) for Docker, source builds,
and remote enrollment.

### Linux binaries

The 0.2.0 Linux binaries require glibc 2.38 or newer. On Ubuntu 22.04,
use a release or nightly built with static musl, or build from source.
Static musl binaries resolve hostnames through DNS and `/etc/hosts`. If
your network relies on glibc Name Service Switch (NSS) modules, use
`--from-source` on a glibc system.

### Windows client

On x86_64 Windows, use PowerShell 5.1 or newer with Python 3.10+ (`python` on
PATH) and a recent GitHub CLI (`gh`) that supports attestation verification:

```powershell
irm https://raw.githubusercontent.com/squid-proxy-lovers/ccp/v0.2.0/install.ps1 | iex
```

This URL pins the bootstrap to a release tag, signed and immutable by project
policy. The bootstrap script is trusted when fetched; its own execution precedes
attestation checks.
Everything it installs is verified against the authenticated release manifest.
Review a new release before changing the pinned URL.

The installer requires an official release containing the Windows client and
signed manifest. It refuses older releases without those assets. The authenticated
release includes the client-only `windows-x86_64` platform.

The installer verifies provenance and SHA-256, installs under
`%LOCALAPPDATA%\ccp\bin`, adds the user PATH, and sets up the MCP bridge. Re-run the
same command to update. Use `ccp-client` if another program owns `ccp`. See the
[Windows installation guide](docs/client.md#windows-installation) for nightlies,
MCP configuration, and credential storage. The native Windows package is client-only.

### Nightly builds

Standard installs use stable releases. To preview changes merged into `main`,
install the latest available nightly:

```bash
curl -fsSL https://raw.githubusercontent.com/squid-proxy-lovers/ccp/main/install.sh | bash -s -- --channel nightly
```

Add `--client` for the client and matching MCP bridge, or
`--docker --session my-session` for a Docker server. Nightly binary installs
require Python 3 and verify download checksums. The
[nightly guide](docs/nightly-builds.md) covers all modes and version pinning;
[prereleases](https://github.com/Squid-Proxy-Lovers/ccp/releases) list available builds.

### Uninstall

Uninstall needs an installer from a release that includes it, which is the
release after 0.2.0. Until then, run `install.sh` from a checkout of `main`.
Once released:

```bash
curl -fsSL https://raw.githubusercontent.com/squid-proxy-lovers/ccp/main/install.sh | bash -s -- --uninstall
```

Add `--install-dir` if you installed somewhere other than `~/.local/bin`. It
accepts no other option. This removes `ccp-client`, `ccp-server` and
`ccp-nightly.json` from that directory, the `ccp` link if it points at
`ccp-client`, the MCP bridge virtual environment `~/.ccp-mcp/venv` (and `~/.ccp-mcp`
itself if that leaves it empty), and the `ccp` and `ccp-workspace` entries
in `~/.claude.json` and `~/.cursor/mcp.json` when they run the bridge.
Other settings and servers in those files stay. Close Claude Code and Cursor
first so they do not rewrite the file. A config is not edited if `$HOME` or any
component down to the file is a symlink, or if it is not a regular file; remove its
`ccp` entry by hand. Uninstall never removes `~/.ccp-mcp/src`: a release install does
not create it, and it may be your own checkout or hold server data. Uninstall removes
the CCP environment only when its contents match what the installer creates. It
removes `venv` only if it is not a symlink, has a `pyvenv.cfg` and the
`.ccp-installer` marker (written only when the installer itself creates the
environment, never added to one it reused), holds only standard virtual
environment entries of the right type (real directories and regular files, with
only the usual `lib64` link to `lib` allowed), can be listed, and holds none of
your client state or server data (`CCP_CLIENT_HOME`, `CCP_SERVER_DATA_DIR`,
`CCP_SERVER_HOME`, or their defaults). Data locations are compared by file
identity, not spelling, so a symlink or different letter case does not hide them.
Anything else is kept for manual review, with the command to remove it yourself. It rejects an
`--install-dir` that resolves to `/`, and `--session` or `--install-dir` without a
value. For Codex,
remove the `[mcp_servers.ccp]` table from `~/.codex/config.toml` by hand; uninstall
never edits TOML.

Uninstall never deletes enrollment profiles, certificates, keys, server data or
Docker volumes, and it never asks a question. It prints where they are and the
commands to delete them yourself. Client state is in `~/.ccp-client`
(`%USERPROFILE%\.ccp-client` on Windows when `HOME` is not set), or in
`CCP_CLIENT_HOME`. Running uninstall again is safe. On Windows, run the
bootstrap with `-Uninstall`; see the [Windows guide](docs/client.md#uninstall-on-windows).
To stop a `--docker` server, see [Docker](docs/server.md#remove-a-docker-server).

## Quick start

Start a local server and save the enrollment tokens printed on its first run:

```bash
ccp-server my-session
```

In another terminal, replace `YOUR_WRITE_TOKEN` with a `read_write` token:

```bash
ccp-client enroll --redeem-url http://127.0.0.1:1337/auth/redeem --token YOUR_WRITE_TOKEN
```

Create an entry, append a finding, and search it:

```bash
ccp-client add-shelf my-session notes "project notes"
ccp-client add-book my-session --shelf notes findings "research findings"
ccp-client add-entry my-session --shelf notes --book findings day1 "first findings" "initial context"
ccp-client append my-session day1 --shelf notes --book findings "follow-up context"
ccp-client search-context my-session "follow-up"
ccp-client get my-session day1 --shelf notes --book findings
```

Entry names are unique within their shelf/book path. Enrollment is saved for
later calls; see the [client guide](docs/client.md) for credentials and permissions
and the [server guide](docs/server.md#local-admin-controls) for issuing more tokens.

For agents, the [MCP bridge](mcp/README.md) provides tools and a `ccp://help`
resource. Destructive operations and server lifecycle management remain CLI-only.

## Droplets

Droplets are JSON bundles for moving context between enrolled CCP sessions:

```bash
ccp-client export my-session --shelf notes --output notes.droplet
ccp-client import another-session notes.droplet
```

Import fails on conflicts by default. See the [droplet guide](docs/droplet-format.md)
for selectors, history, and conflict policies. Its checksum detects changed entry
data; it does not authenticate the sender.

## Documentation

The [documentation index](docs/README.md) links every guide, crate README, and
policy. It also includes [collaboration examples](docs/use-cases.md) and a
[map of the archived README](docs/archive-notes.md).

| Guide | Covers |
| --- | --- |
| [Server](docs/server.md) | Deployment, enrollment, mTLS, and persistence |
| [Client](docs/client.md) | Credentials, permissions, and CLI selection |
| [MCP](mcp/README.md) | Agent-host setup, tools, and resources |
| [Tool-call API](docs/tool-call-api.md) | MCP arguments and response shapes |
| [Nightly builds](docs/nightly-builds.md) | Installation, pinning, and release process |
| [Droplet format](docs/droplet-format.md) | Import/export contracts |
| [Contributing](CONTRIBUTING.md) | Development setup, quality checks, and PR requirements |
| [Tests](tests/README.md) | Verification suites and benchmark commands |
| [Recorded benchmarks](docs/benchmarks.md) | Historical machine-specific measurements |

Use `ccp-client --help` and `ccp-server --help` for command references.

## Contributing and security

See [CONTRIBUTING.md](CONTRIBUTING.md) to submit a reviewed pull request.
Report vulnerabilities privately through [SECURITY.md](SECURITY.md).

Maintainers: Vipin <vipin@spl.team> and Tanush <dudcom@spl.team>.
General contact: <oss@spl.team>.

Licensed under [AGPL-3.0-or-later](LICENSE).
