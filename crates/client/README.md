# Client crate

Rust CLI and library for enrollment, saved mTLS credentials, and CCP data operations.
See the [client guide](../../docs/client.md) for enrollment, all commands, permissions,
and an SDK example. The [installation guide](../../docs/install.md) covers installation.
Unreleased workspace clients support [shelf/book creation and content reads](../../docs/workspace-content-client.md)
and [durable entry mutations](../../docs/workspace-content-mutations.md).

## Build

From the repository root:

```bash
cargo build --release --locked -p client
./target/release/client --help
```

Installed binaries are named `ccp-client`; Cargo builds `target/release/client`.
For tests and contribution requirements, see [CONTRIBUTING.md](../../CONTRIBUTING.md).

[Documentation index](../../docs/README.md) · [Wire protocol](../protocol/README.md)

## Trace a client operation

Start in [main.rs](src/main.rs). Native commands use [commands.rs](src/commands.rs)
and the [session SDK](src/lib.rs). Trace a request through
[transport.rs](src/transport.rs) before changing its wire representation.
A CLI display change and a change to a serialized field have different consumers.

Workspace commands enter the [workspace CLI](src/workspace/cli.rs).
[Selection](src/workspace/selection.rs) resolves the intended workspace,
[the profile store](src/workspace/store.rs) persists credentials and operations,
and [network.rs](src/workspace/network.rs) handles connections. For a write
that timed out, follow the [pending operation](../../docs/development.md#follow-a-workspace-write)
before adding a retry.

Run `make test-client` for the crate. [Workspace CLI tests](tests/workspace.rs)
use temporary profiles and exercise the actual binary. Check both the output
and what a second invocation sees after reopening the profile.
