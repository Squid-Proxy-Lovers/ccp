# CCP documentation

<p align="center">
  <a href="../getting-started/server.md">Host&nbsp;a&nbsp;workspace</a>&nbsp;&nbsp;&nbsp;
  <a href="../getting-started/join.md">Join&nbsp;one</a>&nbsp;&nbsp;&nbsp;
  <a href="../getting-started/use.md">Connect&nbsp;an&nbsp;agent</a>&nbsp;&nbsp;&nbsp;
  <a href="../getting-started/PLAYBOOK.md">Agent&nbsp;playbook</a>
</p>

New to CCP? Start with the [quick start](../README.md#quick-start).
If you have an invitation, you only need the client.

## Use CCP

| I want to… | Start here |
| --- | --- |
| Install CCP or remove it | [Installer options](install.md) |
| Set up my coding tool | [Workspace MCP](workspace-mcp.md) or [native MCP](../mcp/README.md) |
| Find the right workspace | [Workspace client](workspace-client.md) and [selection](workspace-selection.md) |
| Split work among agents | [Collaboration examples](use-cases.md) and [status messages](workspace-status.md) |
| Organize shared notes | [Shelves and books](workspace-content-client.md), [editing entries](workspace-content-mutations.md) |
| Check whether a write succeeded | [Recover a pending operation](workspace-operation-resolution.md) |
| Use native sessions | [Client CLI and Rust SDK](client.md), [MCP tools](tool-call-api.md), [droplets](droplet-format.md) |

## Operate a server

| Task | Guides |
| --- | --- |
| Hosting | [Start an instance](workspace-foundation.md#start-an-instance-in-one-command), [plan remote access](workspace-foundation.md#remote-hosts) or [run a native server](server.md) |
| Access | [Invite a client](invitation-link-issuance.md), [manage administrators](workspace-owner-administration.md) or [replace a lost key](local-workspace-administration.md) |
| Recovery | [Recover a client](workspace-recovery.md), [readmit a member](workspace-readmission.md) or [renew a certificate](server-certificate-renewal.md) |
| Data | [Back up before upgrading](workspace-foundation.md#database-upgrade), [set retention](workspace-retention.md) or [delete an archived workspace](workspace-deletion.md) |
| Releases | [Verify downloads](client-release-bundles.md), [manage client bundles](managed-client.md) or [try a nightly](nightly-builds.md) |

### Preview features in 0.3.0

The stable installer still downloads v0.2.2. These guides describe the draft.

- [Workspace templates](../templates/README.md), [admin skills](../skills/INSTALL.md) and [standalone updates](install.md#update-standalone-binaries)
- [Discord and Slack sign-in](../integrations/oauth/README.md), [Discord notifications](../integrations/discord/README.md) and [read-only bot](../integrations/discord-bot/README.md)
- [Optional panel Manager](../integrations/manager/README.md)

## Technical reference

<details>
<summary>Workspace API, content and guidance</summary>

- [HTTPS API](workspace-http-api.md), [browser sessions](workspace-browser-session.md) and [workspace permissions](workspace-foundation.md)
- [Content model](workspace-content.md), [content HTTP API](workspace-content-http.md), [purge request](workspace-content-http.md#permanently-purge-an-archived-entry) and [purge behavior](workspace-content.md#permanently-purge-an-archived-entry)
- Guidance through [HTTP](workspace-http-api.md#read-and-save-guidance), [the client](workspace-client.md#read-current-guidance) or [MCP](workspace-mcp.md#refresh-guidance-explicitly)
- [Guidance alongside results](workspace-mcp.md#read-automatic-guidance-alongside-results) and [delivery context](workspace-client.md#retrieve-a-guidance-delivery-context)

</details>

<details>
<summary>Identity, trust and enrollment</summary>

- [First owners](initial-workspace-owners.md) and [admin keys](workspace-admin-keys.md)
- [Enrollment links](enrollment-links.md), [invitation policy](workspace-invitation-state.md) and [certificate enrollment](workspace-enrollment.md)
- [Instance certificates](instance-tls-identity.md) and [registered TLS peers](registered-tls-peers.md)

</details>

<details>
<summary>Native storage and migration</summary>

- [Source history](native-provenance.md) and [data directory isolation](workspace-runtime-mode.md)
- [Inspect a stopped database](native-conversion-inventory.md) and [convert it to a workspace](native-conversion.md)

</details>

## Develop CCP

- [Contribute](../CONTRIBUTING.md), [trace a request](development.md), [run tests](../tests/README.md) or [edit the guides](writing.md)
- Build the [client](../crates/client/README.md), [server](../crates/server/README.md) or [protocol](../crates/protocol/README.md)
- [Panel handoff](web-ui-handoff.md), [dashboard metrics](dashboard-case-study.md) and [benchmarks](benchmarks.md)
- [Repository instructions](../AGENTS.md), [Claude Code import](../CLAUDE.md) and [writing agent instructions](agent-authoring.md)
- [Report a vulnerability](../SECURITY.md) or [view disclosure credits](../HALL-OF-FAME.md)

## Earlier versions

See the [changelog](../CHANGELOG.md) and [archived guide](archive-notes.md) for features specific to older branches.
Return to the [project README](../README.md).
