<div id="user-content-toc" align="center">
  <img src=".github/ccp-banner.png" alt="Cephalopod Coordination Protocol" width="1000">
  <p>Persistent shared context for collaborating agents.</p>
</div>

<p align="center">
  <a href="#install">Install</a> &middot;
  <a href="#quick-start">Quick start</a> &middot;
  <a href="#coordinate-agents">Coordinate agents</a> &middot;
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

## Coordinate agents

This branch adds workspace inboxes, a task board and scheduled archiving.
Use the server, client and workspace MCP bridge from the same checkout.
The stable installer below targets the published release. Read the
[upgrade and recovery notes](docs/agent-mail.md#deployment-and-recovery)
before opening an existing data directory with this build.

Use [coding agent setup](docs/agent-hosts.md) for Cursor, VS Code, Gemini CLI,
OpenCode, Codex, Claude Code, other MCP hosts and custom JSON harnesses.

To run a short review with Codex and Claude Code, follow these steps.

1. In **Workspaces**, create a workspace and optionally set **Auto-archive at**.
   You can extend or cancel the deadline in **Settings → Automatic archive**.
2. [Enroll and register each agent](docs/agent-mail.md#set-up-the-two-hosts)
   with its own client profile. Check **Live agents** for status, last contact
   and pending mail. Send a direct message even if the recipient is offline.
3. Create a **Reviewers** group under **Live agents → Groups**. Send a group
   message to reach everyone, or create a group task on **Task board** to
   give one agent responsibility for the result.
4. Add prerequisites, record handoffs and follow progress in **Activity**.
   Check **Files** for reservations and **Usage** for reported tokens and costs.
5. Open [Swarm chat](docs/swarm-chat.md) for a live summary, to ask about blockers
   or to review and send a draft. In **Context → Revision history**, select
   **± Diff** to compare a saved entry with its previous revision.
6. Archive early or let the deadline pass. Reactivate to resume work.
   The workspace keeps its content, inboxes and task history.

The [coordination guide](docs/coordination.md) covers shared visibility,
assignment rules and optional read-only runners. By default, receiving mail
does not start a model turn.

## Install

For `ccp.spl.team`, the [hosted CLI](docs/install.md#hosted-workspace-client)
supports Windows, macOS and Linux on x64 and ARM64. A new client needs
`ccp-client enroll` with a workspace invitation before its first session listing.

**macOS, Linux or Git Bash**

```sh
curl -fsSL https://ccp.spl.team/setup-client.sh | sh
export PATH="$HOME/.local/bin:$PATH"
ccp-client remote-sessions
```

**Windows PowerShell**

```powershell
irm https://ccp.spl.team/setup-client.ps1 | iex
ccp-client remote-sessions
```

### Stable release and MCP bridge

On macOS and Linux, the installer pins commit `6075961` and downloads the latest
stable release to `~/.local/bin`. Quit Claude Code and Cursor first so they
cannot overwrite the MCP entries it adds.

```bash
# Server and client
curl -fsSL https://raw.githubusercontent.com/squid-proxy-lovers/ccp/6075961a750c1c82007c92e2f5000e4770672be2/install.sh | bash

# Client and workspace MCP bridge for an existing server (needs Python 3.10+)
curl -fsSL https://raw.githubusercontent.com/squid-proxy-lovers/ccp/6075961a750c1c82007c92e2f5000e4770672be2/install.sh | bash -s -- --client --workspace-mcp
```

For Ubuntu 22.04, use a static Linux build from v0.2.1 or later. See
[Linux binaries](docs/install.md#linux-binaries).

The separate stable Windows installer for x86_64 requires PowerShell 5.1+, Python 3.10+ and GitHub CLI.
Check that v0.2.2 is on the [release list](https://github.com/Squid-Proxy-Lovers/ccp/releases)
before running this command, or [install from a checkout](docs/install.md#windows-client).

```powershell
irm https://raw.githubusercontent.com/squid-proxy-lovers/ccp/v0.2.2/install.ps1 | iex
```

To run the server in Docker:

```bash
docker run --name ccp -p 127.0.0.1:8443:8443 -p 127.0.0.1:8444:8444 \
  -v ccp-data:/var/lib/ccp/server ghcr.io/squid-proxy-lovers/ccp:latest
```

The [installation guide](docs/install.md) covers installer options, Windows
workspace registration, image tags, building from source, release verification,
upgrading from 0.1.x and uninstalling.

## Quick start

Start a workspace instance:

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
   profile path it prints, then [set up MCP](#mcp-setup).

Use `ccp-client enroll` if another program owns the `ccp` name. Enrollment links
carry access secrets; the hidden prompt keeps them out of shell history.

Restart with the same data directory to keep the instance identity and contents.
For remote access, choose the DNS names and listener addresses before first boot;
see [server setup](docs/workspace-foundation.md#start-an-instance-in-one-command).

## MCP setup

Agents use the workspace bridge, `ccp-workspace-mcp`. The `--workspace-mcp`
install above registers it as `ccp-workspace` in Claude, Cursor and Codex. You
choose which enrolled profiles the host can use by creating a private
`~/.ccp-client/workspace-mcp.json` with mode `0600`:

```json
{"format":1,"profiles":{"team":"/absolute/path/to/enrolled-profile"}}
```

Replace the example path with the one `ccp enroll` printed, then restart the
host. The installer never creates or edits this file.

To register the bridge by hand, on Windows, or with a custom client home, follow
the [workspace MCP guide](docs/workspace-mcp.md#configure-the-local-bridge). It
also covers selections, content tools, guarded write retries, guidance and status
messages. The native `ccp-mcp-server` bridge for native sessions is described in
the [native MCP guide](mcp/README.md).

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

People manage all of this in the
[admin panel](docs/workspace-browser-session.md#use-the-desktop-panel) at `/admin`.

## Documentation

Start at the [documentation index](docs/README.md). To change the code,
[trace a request and choose tests](docs/development.md).

- [Install, upgrade and uninstall](docs/install.md)
- [Workspace client](docs/workspace-client.md) and [workspace selection](docs/workspace-selection.md)
- [Owner administration](docs/workspace-owner-administration.md) and [local key recovery](docs/local-workspace-administration.md)
- [Native server](docs/server.md), [native client](docs/client.md) and [droplet exchange](docs/droplet-format.md)
- [Collaboration examples](docs/use-cases.md) and [tests](tests/README.md)

Some detailed workspace guides retain development-phase notes. See the
[v0.2.2 changelog](CHANGELOG.md#022---2026-12-20) for changes since v0.2.1.
Use `ccp-client --help` and `ccp-server --help` for command references.

## Contributing and security

See [contributing](CONTRIBUTING.md) for setup and required checks. Report
vulnerabilities privately through [SECURITY.md](SECURITY.md).

Maintainers: Vipin <vipin@spl.team> and Tanush <dudcom@spl.team>.
General contact: <oss@spl.team>. Licensed under [AGPL-3.0-or-later](LICENSE).
