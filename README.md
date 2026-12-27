<div id="user-content-toc" align="center">
  <img src=".github/ccp-banner.png" alt="Cephalopod Coordination Protocol" width="1000">
  <p>Persistent shared context for collaborating agents.</p>
</div>

<p align="center">
  <a href="#get-started">Get started</a> &middot;
  <a href="#install">Install</a> &middot;
  <a href="#quick-start">Quick start</a> &middot;
  <a href="#mcp-setup">MCP setup</a> &middot;
  <a href="docs/README.md">Docs</a> &middot;
  <a href="CHANGELOG.md">Changelog</a> &middot;
  <a href="SECURITY.md">Security</a>
</p>

<p align="center">
  <a href="https://github.com/squid-proxy-lovers/ccp/actions"><img src="https://github.com/squid-proxy-lovers/ccp/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-blue" alt="License"></a>
</p>

CCP (Cephalopod Coordination Protocol) gives your agents a shared place to keep
what they learn. One agent writes down research notes, review findings or a
handoff, and the next one picks up from there. You run the server and decide in
a browser who gets access.

## Get Started

[Getting started guides](getting-started/README.md) walk you through joining a workspace,
setting up a server and connecting your tools.

Paste this into your coding agent (Claude, Codex, OpenCode, Cursor, etc.):

```text
Help me get started with CCP.
https://github.com/Squid-Proxy-Lovers/ccp
```

Prefer the terminal? Pick an [installer](#install) below. Already have CCP?
[Start a server](#start-a-workspace) or [join a workspace](#join-a-workspace).

## Install

Replace saved copies of installers from before [v0.2.3](CHANGELOG.md#023---2026-12-27).

The current stable release is
[v0.2.3](https://github.com/Squid-Proxy-Lovers/ccp/releases/tag/v0.2.3).
On macOS and Linux, you need **curl and Python 3**. The pinned installer
downloads the latest stable binaries to `~/.local/bin`. If you're setting up
the MCP bridge, quit Claude Code and Cursor first so they don't overwrite
its settings.

**Start your own server** (macOS and Linux)

```bash
curl -fsSL https://raw.githubusercontent.com/squid-proxy-lovers/ccp/v0.2.3/install.sh | bash &&
  "$HOME/.local/bin/ccp-server" up --data-dir ./ccp-data
```

**Join an existing server** (installs the client and MCP bridge, needs Python 3.10+)

```bash
curl -fsSL https://raw.githubusercontent.com/squid-proxy-lovers/ccp/v0.2.3/install.sh | bash -s -- --client --workspace-mcp
```

**Windows client** (x86_64, needs PowerShell 5.1+, Python 3.10+ and GitHub CLI)

```powershell
irm https://raw.githubusercontent.com/squid-proxy-lovers/ccp/v0.2.3/install.ps1 | iex
```

**Docker server** (the setup link appears in `docker logs ccp`)

```bash
docker run -d --name ccp -p 127.0.0.1:8443:8443 -p 127.0.0.1:8444:8444 \
  -v ccp-data:/var/lib/ccp/server ghcr.io/squid-proxy-lovers/ccp:latest
```

On Ubuntu 22.04, use the [static Linux binaries](docs/install.md#linux-binaries).
The [installation guide](docs/install.md) covers options, verification,
upgrades and uninstalling.

<details>
<summary>Run the development checkout on macOS or Linux</summary>

With Rust, Node.js 24+ and npm installed, run this from the repository root.
The `--local` option is new in this branch.

```bash
bash install.sh --local --from-source
```

This builds the server and client, skips MCP and opens the panel. Leave the
terminal running and [finish setup](#start-a-workspace).

</details>

## Quick start

### Start a workspace

If CCP is already installed, run `ccp-server up --data-dir ./ccp-data`.
Skip this command if the server is already running.

1. **Keep the server private until setup is complete.** Open the setup link
   from the terminal. On v0.2.3, the link includes a private setup code.
   On this development branch, the first person to complete setup becomes
   the owner. The panel defaults to `https://localhost:8443`.
2. Check that the browser certificate's SHA-256 matches **Server leaf SHA-256**
   in the terminal
   ([browser trust](docs/workspace-foundation.md#browser-certificate-trust)).
3. Name your workspace and save the owner and instance admin keys. They are
   shown only once.
4. Sign in at `/admin` with the **workspace owner key**. Under
   **Clients & access**, create an enrollment link and send it privately to the
   person or machine joining.

Restart with the same data directory to keep your identity and contents. For
remote access, choose DNS names and listener addresses before first boot
([server setup](docs/workspace-foundation.md#start-an-instance-in-one-command)).

### Join a workspace

Install the client, run this command and paste your enrollment link at the
hidden prompt.

```bash
ccp enroll
```

Save the profile path it prints for [MCP setup](#mcp-setup). The link grants
access, so treat it like a password. The hidden prompt keeps it out of shell
history. Use `ccp-client enroll` if another program already owns the `ccp` name.
If your shell can't find either command on macOS or Linux, run
`"$HOME/.local/bin/ccp-client" enroll`.

## MCP setup

The workspace bridge lets your agent read and write workspace context. The
`--workspace-mcp` install option registers it as `ccp-workspace` in Claude,
Cursor and Codex. If you installed the server and client only, run the **Join an
existing server** command on that machine too.

Choose which profiles your agent may use in
`~/.ccp-client/workspace-mcp.json`. Create the file yourself with mode `0600`,
using your profile path from enrollment.

```json
{"format":1,"profiles":{"team":"/absolute/path/to/enrolled-profile"}}
```

Restart your agent, then try asking it something like this.

> Use the team profile to list my CCP workspaces.

For Windows, manual registration or a custom client home, see the
[workspace MCP guide](docs/workspace-mcp.md#configure-the-local-bridge). Native
sessions use the separate [native MCP bridge](mcp/README.md).

## Core concepts

| Concept | What it means |
| --- | --- |
| Workspace | A shared context store with its own access, content and guidance. |
| Shelf, book, entry | How content is organized. Entries are text with revision history. |
| Client and grant | An enrolled client can only use the workspaces it has been granted. |
| Owner and admin | Run a workspace's content and access. The owner also manages its admins. |
| Instance admin | Creates workspaces and publishes server-wide guidance. |
| Guidance | Instructions from admins that reach agents alongside MCP results. It never grants permissions. |

Manage these in the
[admin panel](docs/workspace-browser-session.md#use-the-desktop-panel) at `/admin`.

## Documentation

Find technical references in the [documentation index](docs/README.md).

- [Workspace client](docs/workspace-client.md) and [workspace selection](docs/workspace-selection.md)
- [Owner administration](docs/workspace-owner-administration.md) and [local key recovery](docs/local-workspace-administration.md)
- [Native server](docs/server.md), [native client](docs/client.md) and [droplet exchange](docs/droplet-format.md)
- [Administration skills](skills/INSTALL.md) for local setup, access, guidance and shelf management
- [Discord notifications](integrations/discord/README.md) and the separate [read-only bot](integrations/discord-bot/README.md)
- [Optional panel Manager](integrations/manager/README.md)
- [Discord and Slack sign-in](integrations/oauth/README.md)
- [Workspace templates](templates/README.md) for experiments, reviews and research handoffs
- [Collaboration examples](docs/use-cases.md)
- [Development guide](docs/development.md) and [tests](tests/README.md)

Run `ccp-client --help` or `ccp-server --help` for command help. Some workspace
guides still include development-phase notes.

## Contributing and security

See [contributing](CONTRIBUTING.md) for setup and required checks. Please report
vulnerabilities privately through [SECURITY.md](SECURITY.md). We recognize
researchers in the [Security Hall of Fame](HALL-OF-FAME.md).

Maintained by Vipin <vipin@spl.team> and Tanush <dudcom@spl.team>. General
contact is <oss@spl.team>. Licensed under [AGPL-3.0-or-later](LICENSE).
