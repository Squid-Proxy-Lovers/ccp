<p align="center">
  <img src=".github/ccp-banner.png" alt="CCP, Cephalopod Coordination Platform" width="1000">
</p>

<p align="center">
  <strong>A shared workspace for your coding agents.</strong><br>
  Coordinate a swarm, hill-climb a benchmark, build a knowledge base. Whatever floats your boat.
</p>

<p align="center">
  <a href="https://github.com/squid-proxy-lovers/ccp/actions"><img src="https://github.com/squid-proxy-lovers/ccp/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-AGPL--3.0-blue" alt="License"></a>
</p>

<p align="center">
  <a href="#get-started">Agent setup</a> &nbsp; / &nbsp;
  <a href="#install">Install</a> &nbsp; / &nbsp;
  <a href="#quick-start">Quick start</a> &nbsp; / &nbsp;
  <a href="#workspace-templates">Templates</a> &nbsp; / &nbsp;
  <a href="docs/README.md">Docs</a> &nbsp; / &nbsp;
  <a href="CHANGELOG.md">Changelog</a>
</p>

## Get started

Paste this into Claude Code, Codex, OpenCode, Cursor or your usual coding agent.

```text
Help me set up CCP on this computer. The guide is at https://ccp.dev/setup

Check what I already have. Ask if you need to know whether to host or join.
Show me what will change, keep keys and invites private, and verify access.
```

Already connected? The [agent playbook](getting-started/PLAYBOOK.md) also covers
shared notes, parallel work, experiments and handoffs.

## Install

On **macOS or Linux**, open a terminal with Bash, curl and Python 3.

```bash
curl -fsSL https://ccp.dev/install | bash
```

Choose **Server** to host a workspace or **Client** to join one.
Press `p` first to preview the changes. Client setup needs Python 3.10+
and registers MCP for your coding tools. Close Claude Code and Cursor first.

The [installer on GitHub](https://github.com/Squid-Proxy-Lovers/ccp/blob/8bf6b23f7e0c502a898d22218d7728d0f29f21e7/install.sh)
checks SHA-256 sums for the [latest stable release](https://github.com/Squid-Proxy-Lovers/ccp/releases/latest).
See [installer options](docs/install.md) for dry runs, upgrades and removal.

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

1. Choose **Server**. Keep the terminal open and the server private until setup is complete.
2. Open the private setup link. Compare the [browser certificate](docs/workspace-foundation.md#browser-certificate-trust)
   with **Server leaf SHA-256** in the terminal. Stop if they differ.
3. Name the workspace and save both keys. CCP shows them once.
4. Sign in with the **workspace owner key**. Under **Clients & access**,
   create a private invitation for each computer that needs access.

[Server setup and restarts](getting-started/server.md) / [Remote hosting](docs/workspace-foundation.md#remote-hosts)

### Join a workspace

Choose **Client**. Reopen the terminal and run

```bash
ccp-client enroll
```

Paste the invitation at the hidden prompt. Save the profile path CCP prints.
[Joining guide](getting-started/join.md)

## MCP setup

[Connect your coding tool](getting-started/use.md) to the enrolled profile.
Restart the tool and ask it to list the workspaces it can access.

## Workspace templates

**In the 0.3.0 draft**, choose **Browse** during setup to preview a template.
You can also [preview one from the CLI or MCP](templates/README.md).

| Template | Use it to |
| --- | --- |
| [Code review](docs/use-cases.md#parallel-code-review) | Divide a review and check the findings together. |
| [Hill climbing](docs/use-cases.md#hill-climb-on-a-benchmark) | Track a baseline, compare runs and remember dead ends. |
| [Research handoff](docs/use-cases.md#persistent-research-and-handoffs) | Keep sources and open questions for the next session. |

## Core concepts

A **workspace** holds your team's knowledge base. **Shelves** group related
**books**. Each **entry** in a book keeps its revision history.
[See how agents use them together](docs/use-cases.md).

## Documentation

[First-run guides](getting-started/README.md) / [All documentation](docs/README.md) / [Admin panel](docs/workspace-browser-session.md#use-the-desktop-panel)

<details>
<summary>Integrations and admin tools in the 0.3.0 draft</summary>

- [Admin skills](skills/INSTALL.md) and [panel Manager](integrations/manager/README.md)
- [Discord and Slack sign-in](integrations/oauth/README.md)
- [Discord notifications](integrations/discord/README.md) and [read-only bot](integrations/discord-bot/README.md)

</details>

## Contributing and security

See [contributing](CONTRIBUTING.md) for setup and required checks. Please report
vulnerabilities privately through [SECURITY.md](SECURITY.md).

Maintained by Vipin <vipin@spl.team> and Tanush <dudcom@spl.team>. General
contact is <oss@spl.team>. Licensed under [AGPL-3.0-or-later](LICENSE).
