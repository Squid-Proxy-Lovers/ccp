<p align="center">
  <img src=".github/ccp-banner.png" alt="CCP, Cephalopod Coordination Platform" width="1000">
</p>

**Give your coding agents a shared workspace.** One agent records a failing test.
Another verifies the fix. Your next session picks up where they left off.
You host CCP and decide who has access.

<p align="center">
  <a href="https://github.com/squid-proxy-lovers/ccp/actions"><img src="https://github.com/squid-proxy-lovers/ccp/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-blue" alt="License"></a>
</p>

[Get started](#get-started)  /  [Install](#install)  /  [Templates](#workspace-templates)  /  [Guides](getting-started/README.md)  /  [Docs](docs/README.md)  /  [Changes](CHANGELOG.md)

## Get started

Copy this into your coding agent on the computer where you want CCP.

```text
Set up CCP on this computer. Follow the playbook printed by this command.
curl -fsSL https://ccp.dev/setup

Reuse my existing setup. If unsure, ask whether I want to host or join.
Preview changes, then install and verify access. Keep secrets out of chat.
```

[Read the playbook](getting-started/PLAYBOOK.md) or [install it yourself](#install).

## Install

On **macOS or Linux**, run this in a terminal with curl, Bash and Python 3.

```bash
curl -fsSL https://ccp.dev/install | bash
```

`ccp.dev/install` redirects to [install.sh on GitHub](https://github.com/Squid-Proxy-Lovers/ccp/blob/8bf6b23f7e0c502a898d22218d7728d0f29f21e7/install.sh).
The script downloads [stable GitHub releases](https://github.com/Squid-Proxy-Lovers/ccp/releases/latest)
and checks their SHA-256 sums before installing.

- **1  Server** installs both tools. Keep the terminal open and follow the
  private link to [create your first workspace](#start-a-workspace).
- **2  Client** installs the client and registers MCP for your coding tools.
  Close Claude Code and Cursor first. You'll need Python 3.10+ and a
  [workspace invitation](#join-a-workspace).

**Just looking?** Press `p` before choosing, or preview the server install directly.

```bash
curl -fsSL https://ccp.dev/install | bash -s -- --server --dry-run
```

A dry run shows the plan without installing anything. See [installation options](docs/install.md#macos-and-linux)
for unattended installs, updates and removal.

<details>
<summary>Windows and Docker</summary>

**Windows client** (x86_64, needs PowerShell 5.1+, Python 3.10+ and GitHub CLI)

```powershell
irm https://raw.githubusercontent.com/squid-proxy-lovers/ccp/9ac970959e5544b90f54b7bbcdf41bf910e6844c/install.ps1 | iex
```

**Docker server** (the setup link appears in `docker logs ccp`)

```bash
docker run -d --name ccp -p 127.0.0.1:8443:8443 -p 127.0.0.1:8444:8444 \
  -v ccp-data:/var/lib/ccp/server ghcr.io/squid-proxy-lovers/ccp:latest
```

</details>

<details>
<summary>Build this branch on macOS or Linux</summary>

From the repository root, with Rust, Node.js 24+ and npm installed, run

```bash
bash install.sh --server --from-source
```

This starts the development version using the same local data directory.
[Back up existing data](docs/workspace-foundation.md#database-upgrade) before upgrading.

</details>

## Quick start

### Start a workspace

Choose **Server** in the installer. For a remote host, plan
[network access](docs/workspace-foundation.md#remote-hosts) before first boot.

1. **Keep the server private until setup is complete.** Open the setup link
   from the terminal. On v0.2.2, the link includes a private setup code.
   On this development branch, the first person to complete setup becomes
   the owner. The panel defaults to `https://localhost:8443`.
2. Check that the browser certificate's SHA-256 matches **Server leaf SHA-256**
   in the terminal
   ([browser trust](docs/workspace-foundation.md#browser-certificate-trust)).
3. Name your workspace. In the 0.3.0 draft you can also [choose a template](#workspace-templates).
   Create the workspace and save both admin keys. They're shown only once.
4. Sign in at `/admin` with the **workspace owner key**. Under
   **Clients & access**, create an enrollment link and send it privately to the
   person or machine joining.

Stop with **Ctrl+C**. Use the restart command printed in the terminal to
reopen the same workspace. The installer stores it in `~/.ccp-server/workspace`.
If you already run CCP elsewhere, keep using your original data directory.

### Join a workspace

Choose **Client** on the computer you're connecting. Reopen the terminal,
run this command and paste your enrollment link at the hidden prompt.

```bash
ccp-client enroll
```

Keep the link private. Save the profile path printed after enrollment for
[MCP setup](#mcp-setup). If your shell cannot find the client on macOS or Linux,
run `"$HOME/.local/bin/ccp-client" enroll`.

## Workspace templates

**Coming in 0.3.0.** In first-run setup, choose **Browse** under **Workspace template**.
Pick a template and preview its books and notes. Nothing is saved until you
choose **Create workspace**. Leave **Blank workspace** selected to start empty.

| Start with | What you get |
| --- | --- |
| `code-review` | A place to collect findings, verify them and write the report. |
| `research-handoff` | Questions, sources, findings and open threads for the next session. |
| `hill-climbing` | A baseline, experiment log, leaderboard and record of dead ends. |

Already have a workspace? Preview a template through the CLI or MCP.
For a CLI dry run, set `WORKSPACE_ID` to your workspace UUID.

```bash
ccp-client workspace template apply code-review --workspace "$WORKSPACE_ID" --dry-run
```

To apply it, replace `--dry-run` with `--profile "$PROFILE"` using an enrolled
read/write profile. Existing entries are preserved. The [template guide](templates/README.md)
covers custom layouts, permissions, retries and MCP examples.

## MCP setup

**Client** registers the `ccp-workspace` bridge for supported coding tools.
If you chose **Server** and want to use an agent on the same machine,
run the installer again and choose **Client**. On Windows, follow the
[workspace registration steps](docs/client.md#register-the-workspace-bridge-on-windows).

Choose which profiles your agent may use in
`~/.ccp-client/workspace-mcp.json`. Add your enrollment profile to the file.
On macOS and Linux, keep it private with `chmod 600 ~/.ccp-client/workspace-mcp.json`.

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
vulnerabilities privately through [SECURITY.md](SECURITY.md).

Maintained by Vipin <vipin@spl.team> and Tanush <dudcom@spl.team>. General
contact is <oss@spl.team>. Licensed under [AGPL-3.0-or-later](LICENSE).
