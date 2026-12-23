# Install, upgrade and remove CCP

Install the server, client and MCP bridge, verify release assets, upgrade from
0.1.x, or remove an installation. The [quick start](../README.md#quick-start)
covers first-boot setup after installation.

[Documentation index](README.md) · [Workspace MCP](workspace-mcp.md) ·
[Nightly builds](nightly-builds.md)

- [Hosted workspace client](#hosted-workspace-client)
- [macOS and Linux](#macos-and-linux)
  - [Linux binaries](#linux-binaries)
- [Windows client](#windows-client)
- [Docker server](#docker-server)
- [Build from source](#build-from-source)
- [Verify release assets](#verify-release-assets)
- [Upgrade from 0.1.x](#upgrade-from-01x)
- [Uninstall](#uninstall)

## Hosted workspace client

For the `ccp.spl.team` workspace service on macOS or Linux (ARM64 or x86_64),
install or upgrade the CLI with:

```sh
curl -fsSL https://ccp.spl.team/setup-client.sh | sh
export PATH="$HOME/.local/bin:$PATH"
ccp-client remote-sessions
```

On a new machine, run `ccp-client enroll`, paste the enrollment link at the
hidden prompt, then retry `remote-sessions`. This command lists authorized
workspaces as JSON using the only managed profile. For multiple identities
or a custom profile, pass `--profile /path/to/profile`. It uses the same
`--limit` and `--after` pagination as `workspace workspaces`. Archived
HTTP subscription keys cannot grant workspace access.

The hosted script checks the installed executable against the embedded
SHA-256 and skips the binary download when it matches. For upgrades, it
verifies the download, checks for workspace support in the client help and
backs up the existing binary before replacing
`~/.local/bin/ccp-client`. It leaves profiles, MCP configuration and the
server untouched. It trusts the HTTPS host for both the script and its hashes.

To package a new build, place the four release binaries named
`ccp-client-{darwin,linux}-{aarch64,x86_64}` in a directory and run
`scripts/package-hosted-client.sh BUILD_ID BINARY_DIR NEW_OUTPUT_DIR`.
Use a unique revision as the build ID. Publish the generated
`downloads/BUILD_ID/` directory before replacing `setup-client.sh`.
Serve only those public files and disable caching of the setup script.
Keep previous download directories available for in-flight installs.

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
