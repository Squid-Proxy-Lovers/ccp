# Tests and verification

[Documentation index](../docs/README.md)

Start with [CONTRIBUTING.md](../CONTRIBUTING.md) to install Rust, the MCP package,
and the pinned quality tools. Each command runs against local isolated test data.

## Choose a first check

Use `make guide` to match your working tree to these checks. On a clean
checkout it shows the full map. Use the [development guide](../docs/development.md)
for explicit paths, comparison bases and JSON output.

| Changed behavior | First check | Follow through |
| --- | --- | --- |
| Examples, links or guide routing | `make check-guides` | Exercise changed commands in a disposable checkout |
| Python or tooling | `make check-quick` | `make quality-tests` for the complete quality suites |
| Native discovery or workspace tools | `make test-mcp` | `make mcp-smoke` with the release binaries |
| Panel state, forms or rendering | `make test-panel lint-panel` | Exercise the affected view and keyboard flow in a browser |
| Codec or carrier | `make test-protocol` | `make semver compat` and cross-version tests |
| Client or server | `make test-client` or `make test-server` | `make integration` and the relevant smoke suite |

For one symptom, select a test module and confirm that the runner actually
found cases. These commands exercise the bridge and client sides of status
validation from the repository root.

```bash
python -m unittest discover -s tests -p 'workspace_status_tests.py' -v
cargo test --locked -p client --test workspace status -- --test-threads=1
```

A quick pass omits expensive suites. Run `make check` before handoff and
record any additional CI-only or platform-specific verification still needed.

## Verify agent coordination

Run from the repository root with the workspace MCP dependencies installed
in your active Python environment. These checks start disposable local
servers and two enrolled MCP bridges. They do not use your configured
inboxes. The runner test substitutes a model response and incurs no
provider charge.

```bash
cargo build --locked -p server -p client
export CCP_SERVER_BIN="$PWD/target/debug/server"
export CCP_CLIENT_BIN="$PWD/target/debug/client"
export PYTHONPATH="$PWD/mcp/src"
python tests/workspace_mail_smoke.py
python tests/workspace_events_smoke.py
python tests/workspace_coordination_smoke.py
```

The first check exercises registration, presence, delivery and acknowledgment.
The second checks real-time delivery and reconnects. The third checks groups, broadcast replies, task handoffs, reservations,
usage and the archive lifecycle, including a conflicting schedule change.

Install this checkout in a virtual environment with `python -m pip install ./mcp`.
The generated host commands use isolated Python mode and ignore PYTHONPATH.
With the same client and server paths, run `python tests/workspace_hosts_smoke.py`
for cross-host registration, mail, assignment and the JSON subprocess harness.
Add `--all-hosts` on Python 3.11+ with PyYAML to parse every preset, launch its
command and discover a workspace. This tests the bridge independently of host UIs.

### Compare workspace read performance

Run the following from the repository root in the same Python environment.
The benchmark creates a disposable local instance, enrolls a temporary
client and compares one-shot and pooled mail polls. It also measures hook
startup and checks dashboard responses with both the old and new indexes.
Only the fixture database is modified.

```bash
cargo build --release --locked -p server -p client
export CCP_SERVER_BIN="$PWD/target/release/server"
export CCP_CLIENT_BIN="$PWD/target/release/client"
PYTHONPATH=mcp/src python tests/workspace_performance.py
```

The directory workload uses 32 agents, eight working tasks and 10,000
completed tasks. The overview uses 31,000 recent entry versions from one
writer. The script checks result equality and reports local median latency.
Compare repeated runs on the same machine under similar load. The hook
measurement includes starting Python and invoking the client.

## Admin panel tests

Run `node --test tests/*.mjs` with Node.js 24 or later. Install dependencies with
`npm ci --prefix crates/server/web --ignore-scripts` first. The App state-machine harness uses Node's native TypeScript erasure
and identity functions for rune fields; it exercises the actual imperative
methods, not Svelte reactivity or rendering. Browser checks cover those separately.

## Rust tests

```bash
make test
# List cases without running them:
cargo test --workspace --locked -- --list
```

The workspace contains server and client library tests plus the Rust integration
suite. Protocol and database compatibility are separate versioned contracts.
Tests that mutate process-global environment variables run serially.

Two integration load tests are excluded from normal CI. Run them explicitly:

```bash
cargo test -p ccp-tests --locked -- --ignored --test-threads=1
```

## Frontend build dependency security

`node --test tests/frontend_dependency.mjs` checks the merge package actually
resolved by the Svelte plugin, including CJS and UMD artifacts. It covers poisoned
source/target shapes, nested placeholders, array cloning, adjacent keys and normal
configuration semantics. `make quality-tests` and the frontend audit job run it;
these runtime assertions complement the complete `npm audit` policy.

## First-boot onboarding

`cargo test -p server --test first_boot --locked` exercises actual HTTPS setup,
current code authorization, concurrent claims, error handling and restart safety.
`node --test tests/onboarding_panel.mjs` checks fragment handling, request privacy
and uncertain claim responses. The normal quality suite includes these Node cases.

`cargo test -p client --test workspace tests::links --locked` exercises link
enrollment, actual TLS secret-send boundaries, profile reuse and durable recovery.
`python3 tests/client_link_prompt.py --client target/release/client` verifies hidden
paste with a real isolated Unix terminal; CI runs it after building the binaries.

After building an image, run:

```bash
docker build -t ccp-onboarding-test .
python3 tests/docker_first_boot.py --image ccp-onboarding-test
```

This uses the image's default command and named volume, completes setup over
CA-pinned HTTPS, refuses a repeated claim and verifies the saved owner key after
restarting on the same volume. Host ports are ephemeral so an existing server
can stay running. Only the test's unique container and volume are removed.

## CLI integration

```bash
make integration
# Reuse already-built release binaries:
bash tests/run.sh --skip-build
```

The script starts a real TLS server, issues tokens, enrolls clients, and checks
library CRUD, append/history, searches, deletion/restoration, droplets, briefing,
temporal reads, access control, revocation, health, permissions, and shutdown.
Command checks update counters in the parent shell and retain raw output for
content assertions. The script exits unsuccessfully if any assertion fails.
Run library tests separately through `make test`.

## MCP and dependency compatibility

```bash
make mcp-smoke
make compat
```

The [native](mcp_smoke.py) and [workspace](workspace_mcp_smoke.py) suites use
FastMCP transport, CLI processes and TLS servers.

The compatibility smoke enrolls clients, verifies the existing wire codec,
reads/appends context, and reopens persisted data. For a dependency update, test
both revisions:

```bash
python tests/dependency_compat.py \
  --server target/release/server --client target/release/client \
  --old-server /path/to/base/server --old-client /path/to/base/client
```

CI builds the PR base and performs this cross-version check when protocol and
schema versions match. A deliberate migration needs its own migration tests.

## Quality and security

`make installer-tests` runs the hosted CLI and Docker installer checks.
Use `sh tests/hosted_client.sh` for just the offline CLI tests. They cover
all four platforms, repeat installations, restrictive build permissions,
bad packages and preservation of the existing executable on failure.

The nightly packaging and installer suite (`make nightly-tests`) requires
Python 3.11+ for its `tomllib` assertions. Use the repository's Python 3.13
development environment, also pinned by the source-lint CI job. The separate
Python 3.10 compatibility matrix tests the MCP package; it does not run this
suite. On Python 3.10, the installer leaves Codex configuration unchanged and
explains that automatic configuration requires Python 3.11+.

```bash
make lint-fast
make installer-tests
make nightly-tests
make security
PATH="$PWD/.lint-tools/bin:$PATH" python -m unittest discover -s tests -p 'test_quality.py' -v
```

Count executable test cases separately from CLI assertions, smoke suites, and
lint rules. Matrix repetitions validate compatibility environments; they do not
create new unique test cases. See test output for the current count.

## Benchmarks

```bash
cargo run --release -p ccp-tests --locked --bin benchmark -- --mode suite
cargo run --release -p ccp-tests --locked --bin benchmark -- --mode append --clients 16 --requests-per-client 1000
```

Supported modes: `list`, `get`, `search-entries-simple`, `search-entries-complex`,
`search-entries-miss`, `search-context-simple`, `search-context-complex`,
`search-context-miss`, `append`, `mixed`, `suite`, and `full-suite`.
Results go to `tests/benchmark-results/`. Historical published results are retained
in [recorded benchmarks](../docs/benchmarks.md).

Report machine, revision, build settings, concurrency, and workload when sharing
results. Interpret throughput using those run settings. Benchmarks and the opt-in
load tests are outside the quick quality gate.
