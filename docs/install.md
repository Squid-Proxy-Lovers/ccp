# Install, upgrade and remove CCP

Install the server, client and MCP bridge, verify release assets, upgrade from
0.1.x, or remove an installation. The [quick start](../README.md#quick-start)
covers first-boot setup after installation.

[Documentation index](README.md) · [Workspace MCP](workspace-mcp.md) ·
[Nightly builds](nightly-builds.md)

- [macOS and Linux](#macos-and-linux)
  - [Local web setup](#local-web-setup)
  - [Linux binaries](#linux-binaries)
- [Windows client](#windows-client)
- [Docker server](#docker-server)
- [Build from source](#build-from-source)
- [Verify release assets](#verify-release-assets)
- [Update standalone binaries](#update-standalone-binaries)
- [Upgrade from 0.1.x](#upgrade-from-01x)
- [Uninstall](#uninstall)

## macOS and Linux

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
The installer provides `ccp` as an alias for `ccp-client` when that name is
available. Client mode needs Python 3.10+ and configures the native `ccp` bridge
for detected hosts. To register the workspace bridge alongside it, add
`--workspace-mcp`:

```bash
curl -fsSL https://raw.githubusercontent.com/squid-proxy-lovers/ccp/6075961a750c1c82007c92e2f5000e4770672be2/install.sh | bash -s -- --client --workspace-mcp
```

The installer adds missing entries and keeps existing ones. It backs
up Claude and Cursor JSON files before replacing them atomically. Quit both
apps first. A simultaneous save can still be lost after the final check for
changes. The installer leaves files with more than 256 levels of JSON
nesting untouched. If a file is skipped, follow the printed instructions for
manual setup. You still need to
[list the profiles the host may use](workspace-mcp.md#configure-the-local-bridge).

From a source checkout, run `bash ./install.sh --client --workspace-mcp --from-source`
to build the client and install the bridge locally. For preview builds and exact
nightly pins, see [nightly builds](nightly-builds.md).

### Local web setup

From this checkout, run `bash install.sh --local --from-source` to build and
start the panel. The pinned installer above predates `--local`. To use release
binaries with this checkout’s installer, run `bash install.sh --local`. It
checks for `ccp-server up` support before replacing the binaries.

On a first interactive install, accept the local setup prompt to start CCP
without configuring MCP. Updates and unattended installs require an explicit
`--local` to start the server. Use `--workspace-mcp` separately for bridge
registration. It skips the setup prompt and cannot be combined with `--local`.

Keep the terminal open while using the panel. Follow the
[first-boot steps](workspace-foundation.md#start-an-instance-in-one-command)
before sharing the server. Press **Ctrl+C** to stop. The printed restart
command reuses `~/.ccp-server/workspace`, including the workspace identity.
On a supported desktop the new server can open the browser automatically:

```bash
"$HOME/.local/bin/ccp-server" up --data-dir "$HOME/.ccp-server/workspace" --open
```

Omit `--open` on older servers and use the printed URL.

### Linux binaries

The v0.2.0 Linux binaries require glibc 2.38 or newer. For Ubuntu 22.04
and WSL, use a static musl build from v0.2.1 or later, a matching nightly, or
build from source. The x86_64 and ARM64 asset names stay the same.
Static musl uses DNS and `/etc/hosts` for name resolution. If
your network relies on glibc Name Service Switch (NSS) modules, use
`--from-source` on a glibc system.

## Windows client

On x86_64 Windows, use PowerShell 5.1+, Python 3.10+ (`python` on PATH), and a
recent GitHub CLI with attestation verification. Check that v0.2.2 appears in
the [release list](https://github.com/Squid-Proxy-Lovers/ccp/releases)
before using this URL. You can also run `.\install.ps1` from this checkout
to install the latest stable assets.

```powershell
irm https://raw.githubusercontent.com/squid-proxy-lovers/ccp/v0.2.2/install.ps1 | iex
```

The bootstrap is pinned to the v0.2.2 tag, signed and immutable by project policy.
It selects the latest stable release, verifies its assets against an authenticated
manifest, installs under `%LOCALAPPDATA%\ccp\bin`, updates the user PATH and
configures MCP with backups. The server is not supported on Windows. See the
[Windows guide](client.md#windows-installation) for options and trust details.

By default the installer registers the native bridge. To add the workspace
bridge too, pass `-WorkspaceMcp` as described in the Windows guide.
Re-run the same installer to update. See
[workspace registration on Windows](client.md#register-the-workspace-bridge-on-windows)
for profile permissions and how to keep managed entries current on upgrades.

## Docker server

```bash
docker run --name ccp -p 127.0.0.1:8443:8443 -p 127.0.0.1:8444:8444 \
  -v ccp-data:/var/lib/ccp/server ghcr.io/squid-proxy-lovers/ccp:latest
```

To pin v0.2.2 after publication, use `ghcr.io/squid-proxy-lovers/ccp:v0.2.2`.

The default command starts browser setup. Keep the volume and read the setup
link in the container log. Stable builds publish `:latest` and the full commit
SHA. The workflow also publishes version tags for stable releases after
v0.2.0. Release candidates use their own tag, such as `:v0.2.0-rc.2`, and
leave `:latest` unchanged. See [Docker and remote names](workspace-foundation.md#docker).

## Build from source

The following example builds the v0.2.2 tag after publication. It requires Rust 1.89+,
Node.js 24 and npm for the embedded panel.

```bash
git clone --branch v0.2.2 https://github.com/squid-proxy-lovers/ccp.git
cd ccp
npm ci --prefix crates/server/web --ignore-scripts
cargo build --workspace --release --locked
./target/release/server up --data-dir ./ccp-data
```

Rustup selects the pinned development compiler. Cargo names the binaries
`server` and `client`; installed binaries are `ccp-server` and `ccp-client`.
Installed servers embed the panel and do not need Node.js. See
[contributing](../CONTRIBUTING.md) for Python setup and required checks.

## Verify release assets

[Release assets](https://github.com/Squid-Proxy-Lovers/ccp/releases)
include `SHA256SUMS`. Check downloaded bytes against it; checksums alone do not
authenticate the publisher. With the downloaded manifest and provenance bundle,
GitHub CLI can verify the manifest's attestation:

```bash
gh attestation verify ccp-release.json --bundle ccp-provenance.json \
  --repo Squid-Proxy-Lovers/ccp
```

For the full workflow identity, source commit and artifact size/hash policy,
follow [release bundle verification](client-release-bundles.md). The
[managed client](managed-client.md) and Windows installer enforce that policy.
The fetched bootstrap script itself is trusted before its verification runs.

## Update standalone binaries

These commands are unreleased. Older binaries need a one-time upgrade using
the installer. On macOS and Linux, check for a newer stable version or install
it on the machine running the command:

```bash
ccp update --check
ccp-server update --check
ccp update
ccp-server update
```

Each command updates only its own executable. The Unix installer normally
creates a relative symlink from `ccp` to `ccp-client`. Updating through the
alias keeps the link. If the alias is unavailable, use `ccp-client update`.
To start a native session named `update`, run `ccp-server -- update`.

Checks compare GitHub's latest stable release with the 100 most recent
release entries by version. They prefer the highest newer patch in the
running major and minor series, then the highest stable version found.
The client refuses upgrades across series because the installed MCP
bridge may depend on the current CLI. Rerun the matching installer with
`--client` to update the client and installer-managed MCP bridge together.
Keep `--workspace-mcp` if you used it originally.

Checks inspect release metadata. Installation also needs a recent GitHub CLI (`gh`)
with access to its verification cache and a writable binary directory. Run as
the binary owner. Keep a backup of the existing binary and server data before
upgrading. CCP verifies the official stable tag, workflow attestation, release
contracts, platform, binary length and SHA-256 before replacing the executable
in its directory. It refuses contract changes that could require migration.
See [release verification](client-release-bundles.md) for the publisher policy.

Only standalone files named `ccp-client` and `ccp-server` qualify. Keep using
the [managed updater](managed-client.md) for a paired client and MCP environment,
the [nightly installer](nightly-builds.md) for nightlies, and PowerShell on
Windows. For Docker, pull and recreate the container with its existing volume.
The standalone commands leave MCP packages, profiles and databases untouched.
Restart running processes yourself after installation.

### Server updates in the admin panel

Sign in with an instance admin key and open **Server updates**. Choose
the mode for this instance in the panel. The setting persists across
restarts. Only the CCP server executable on the host can be replaced.

- **Check only** is the default. Check for a release here and install it
  on the host.
- **Manual** lets an instance admin confirm installation of the displayed
  version. If the release changes, check and confirm again.
- **Automatic** checks at startup and every 24 hours. It installs only
  compatible stable patches in the current major and minor series.

Installation requires a supported standalone binary, a writable directory
and a working GitHub CLI for release verification. On an unsupported host,
check the saved mode before moving the installation to an eligible host.
If saving the mode cannot be confirmed, check it again after restart.
These preferences do not affect the standalone CLI.

After an installation, restart the server to load the new executable and
the embedded panel. If a check fails, inspect the server log before retrying.

### When an update is refused

Check the host log for the failed step. For verification errors, confirm
that the account running CCP can use the
[required GitHub CLI flags](client-release-bundles.md#understand-publisher-verification)
and its trust cache. Never bypass a failed signature check.

If the panel reports **Manual upgrade required**, read the target
[release notes](https://github.com/Squid-Proxy-Lovers/ccp/releases) for
migration steps. Stop the server cleanly, back up the complete data directory
and matching executable, then follow the release's installation and migration
instructions. Preserve client profiles and update matching MCP packages.
If there is no supported migration path, keep the current version.

If the executable changed on disk, check which version the host operator
installed before restarting. The panel cannot determine the replacement's
version until the server starts again.

## Upgrade from 0.1.x

Back up the complete data directory after a clean shutdown and keep its matching
binary. Native mode retains wire protocol version 1 and its session-based CLI.
Workspace mode uses schema 27 and a separate HTTPS/mTLS interface; it does not
adopt native contents in place.

To move a complete native schema-2 instance, stop it and follow the
[offline conversion guide](native-conversion.md): `ccp-server legacy-inspect`
checks the source and `ccp-server legacy-convert` creates a fresh instance at a new
destination. Source files remain intact. Provision its new TLS identity and
**enroll every client again**; old native tokens and certificates grant no access.
Unreleased HTTP schemas 3/4 and mixed databases cannot be converted.

See the [0.2.0 changelog](../CHANGELOG.md#020---2026-11-12) for changes and upgrade limits.

## Uninstall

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
server data and Docker volumes. See [Windows uninstall](client.md#uninstall-on-windows)
and [Docker removal](server.md#remove-a-docker-server).
