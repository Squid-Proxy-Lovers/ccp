# MCP bridge

Use [ccp-agents](../docs/agent-hosts.md) to configure a workspace host or
connect a subprocess harness.

Use CCP from Claude, Cursor, Codex, or another MCP-compatible host. The Python
FastMCP bridge invokes the Rust client for data operations.

This guide covers the supported native `ccp-mcp-server` entry point. The separate
[workspace MCP bridge](../docs/workspace-mcp.md) exposes workspace
discovery, explicit caller selections, content reads (including shelf lifecycle
state and archived summaries), shelf/book creation and
durable entry mutations with guarded outcome recovery and
[explicit status messages](../docs/workspace-status.md) through
`ccp-workspace-mcp`. The workspace bridge also supports
[agent inboxes and live presence](../docs/agent-mail.md) and
[tasks, groups and handoffs](../docs/coordination.md). The optional
`ccp-inbox`, `ccp-activity` and `ccp-runner` commands use the same package.

[Documentation index](../docs/README.md) · [Tool-call reference](../docs/tool-call-api.md)

## Install

Requires Python 3.10+ and FastMCP 2.14.7 through 4.x. From a repository checkout:

```bash
bash install.sh --client
```

The installer adds the client binary, creates a Python environment, and configures
supported hosts with the native `ccp` entry. The current checkout can also
register `ccp-workspace-mcp` as `ccp-workspace`. Use
[`--workspace-mcp` on Linux and macOS](../docs/workspace-mcp.md#let-the-linux-and-macos-installer-register-it)
or [`-WorkspaceMcp` on Windows](../docs/client.md#register-the-workspace-bridge-on-windows).
For installation without a checkout or for nightlies, see
[the installation guide](../docs/install.md) and [nightly guide](../docs/nightly-builds.md).
Enroll with the server using the [client instructions](../docs/client.md#enroll-and-select-a-session).

## Tools and resources

The [tool-call reference](../docs/tool-call-api.md) documents all arguments and
response shapes. `ccp://sessions` lists this client's enrolled sessions;
`ccp://help` supplies usage guidance.

Delete, delete-shelf, restore, import, revoke-cert, and server lifecycle operations
remain CLI-only. See the [client reference](../docs/client.md#cli-reference).

## Environment variables

| Variable | Purpose |
| --- | --- |
| `CCP_CLIENT_BIN` | Path to the client binary |
| `CCP_SERVER_BIN` | Path to the server binary for local diagnostics |
| `CCP_CLIENT_HOME` | Client enrollment storage directory |

`server_status` resolves both binaries. `server_health` runs a local server command
and needs access to the server's stored data. Installing a client for a remote server does not provide that data directory.

## Development verification

Use [CONTRIBUTING.md](../CONTRIBUTING.md) from the repository root. `make lint-python`
checks the bridge and smoke scripts; `make mcp-smoke` exercises actual tools through
the CLI and a temporary TLS server. CI repeats the smoke across supported
Python/FastMCP combinations.

## Change a tool

The native bridge registers functions in [server.py](src/ccp_mcp_server/server.py).
For workspace work, follow one tool from [build_server](src/ccp_mcp_server/workspace.py)
to the adapter and its [runtime](src/ccp_mcp_server/workspace_runtime.py).
A configured alias chooses a profile. A selection handle separates caller
preferences within that runtime. Never treat a handle as permission to read.

For a new workspace argument, check four places.

1. Match the public name and optionality in the SDK schema. Check the
   [raw argument middleware](src/ccp_mcp_server/workspace_validation.py) for
   input that must be refused before conversion.
2. Check the serialized request sent through the
   [process adapter](src/ccp_mcp_server/workspace_process.py). Assert invalid
   input launches no child and private text stays out of error messages.
3. Check returned values against the requested target. Include a mismatched
   response and test the exact accepted value independently of the input object.
4. Review [guidance delivery](src/ccp_mcp_server/workspace_delivery.py). After
   a successful write, a guidance failure should leave the primary receipt
   intact. Refresh guidance explicitly instead of replaying the write.

Run `make test-mcp` while editing and `make check-guides` after changing tool
names or examples. Then run `make mcp-smoke` to cross the real process boundary.
