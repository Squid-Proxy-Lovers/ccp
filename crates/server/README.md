# Server crate

Rust server with HTTP enrollment, client-certificate-authenticated TLS, SQLite,
and a mutation journal. See the [server guide](../../docs/server.md) for deployment,
configuration defaults, token issuance, health checks, and architecture.

## Build

From the repository root:

```bash
cargo build --release --locked -p server
./target/release/server my-session
```

Installed binaries are named `ccp-server`; Cargo builds `target/release/server`.
For tests and contribution requirements, see [CONTRIBUTING.md](../../CONTRIBUTING.md).

[Documentation index](../../docs/README.md) · [Wire protocol](../protocol/README.md)

## Find the owning layer

For native sessions, [message dispatch](src/message.rs) maps a wire request
to [server state](src/state.rs). Follow [journal writes](src/journal.rs)
and [checkpointing](src/native_checkpoint.rs) when a change must survive
restart. A read from the live process alone cannot demonstrate persistence.

For workspace requests, start with [dispatch](src/workspace_http/dispatch.rs)
and follow the route into the [foundation](src/foundation/mod.rs).
The adapter constructs the actor from the authenticated caller. The store
checks current permissions inside the operation. A workspace UUID in the
request identifies the target. It cannot establish the caller's role.

Pair a [store test](src/foundation/tests) for transaction outcomes with a
[listener test](tests/workspace_http.rs) for HTTP behavior. For a migration,
also reopen a database created by the previous schema and exercise rollback
on failure. Run `make test-server` from the repository root.
