.DEFAULT_GOAL := help
CARGO ?= cargo
PYTHON ?= python3
LINT_BIN ?= .lint-tools/bin
BASE ?= origin/main
export RANGE
export PATH := $(abspath $(LINT_BIN)):$(PATH)

.PHONY: guide test-workspace-mcp check-quick check-guides test-protocol test-client test-server test-update test-mcp test-panel lint-panel
.PHONY: check nightly-tests installer-tests quality-tests tools build test integration mcp-smoke compat coverage semver test-integrity lint lint-fast lint-text lint-attribution lint-rust lint-docs lint-deps lint-python lint-types lint-deadcode lint-shell lint-workflows lint-secrets security fmt hooks help

guide: ## Suggest relevant guides and checks for local changes without running them.
	$(PYTHON) scripts/guide.py

check-quick: lint-python lint-types lint-text check-guides ## Check tooling, Python and documentation without building Rust.

check-guides: ## Verify guide links, examples, MCP references and repository guidance.
	$(PYTHON) -m unittest discover -s tests -p 'test_repo_hygiene.py' -v
	$(PYTHON) -m unittest discover -s tests -p 'test_guide.py' -v

test-protocol: ## Run protocol and transport tests.
	$(CARGO) test --locked -p protocol -p ccp-transport

test-client: ## Run client unit and integration tests.
	$(CARGO) test --locked -p client -- --test-threads=1

test-server: ## Run server unit and integration tests.
	$(CARGO) test --locked -p server -- --test-threads=1

test-update: ## Check standalone release verification, installation and server update decisions.
	$(CARGO) test --locked -p ccp-update
	$(CARGO) test --locked -p server --lib workspace_http::updates::
	$(CARGO) test --locked -p server --test workspace_http server_update

lint-panel: ## Type-check the Svelte panel with warnings treated as errors.
	npm --prefix crates/server/web run check

check: lint-fast lint-panel quality-tests coverage integration test-integrity semver ## Run the offline gates a pull request must pass.

nightly-tests: ## Check nightly packaging, failure recovery, and channel installation.
	$(PYTHON) -m unittest discover -s tests -p 'test_nightly.py' -v

installer-tests: ## Run isolated local and Docker installer regressions.
	$(PYTHON) tests/test_local_installer.py
	$(PYTHON) tests/docker_install.py

quality-tests: check-guides test-workspace-mcp test-panel test-manager ## Run quality-tool, bridge, panel and CLI-accounting regressions.
	$(PYTHON) -m unittest discover -s tests -p 'test_quality.py' -v
	$(PYTHON) -m unittest discover -s tests -p 'test_attribution.py' -v

test-mcp: test-workspace-mcp ## Check native discovery and workspace tools without release binaries.
	$(PYTHON) -m unittest discover -s tests -p 'test_quality.py' -k Native -v

test-workspace-mcp: ## Check the workspace bridge in process.
	$(PYTHON) -m unittest discover -s tests -p 'test_workspace_mcp.py' -v

.PHONY: test-manager
test-manager: ## Exercise offline Manager provider, admin skill and local model adapters on Unix.
	$(PYTHON) -m unittest discover -s integrations/manager -v
	$(PYTHON) -m unittest discover -s integrations/manager/optional_local -v

test-panel: ## Run Node panel, onboarding, enrollment and dependency regressions.
	node --test tests/workspace_panel.mjs tests/onboarding_panel.mjs tests/enrollment_link.mjs tests/frontend_dependency.mjs

tools: ## Install pinned quality tools in the active venv and .lint-tools/bin.
	$(PYTHON) -m pip install -r requirements-lint.txt
	$(PYTHON) scripts/install-lint-tools.py --bin-dir "$(LINT_BIN)"

build: ## Build locked release binaries.
	$(CARGO) build --workspace --release --locked

test: ## Run all Rust tests except the two opt-in load tests.
	$(CARGO) test --workspace --locked -- --test-threads=1

integration: build ## Run real CLI assertions against an isolated TLS server.
	bash tests/run.sh --skip-build

mcp-smoke: build ## Exercise real FastMCP tools through the CLI and TLS server.
	$(PYTHON) tests/mcp_smoke.py
	$(PYTHON) tests/workspace_mcp_smoke.py
	$(PYTHON) tests/getting_started_smoke.py

compat: build ## Check TLS enrollment, client requests, and persistence reopening.
	$(PYTHON) tests/dependency_compat.py --server target/release/server --client target/release/client

coverage: ## Run Rust tests with coverage and fail below tools/coverage-baseline.json.
	$(CARGO) llvm-cov --workspace --locked --json --summary-only --output-path target/coverage-summary.json -- --test-threads=1
	$(PYTHON) scripts/check-coverage.py target/coverage-summary.json

semver: ## Check the protocol crate's public API against main.
	$(CARGO) semver-checks --package protocol --baseline-rev $(BASE)

test-integrity: ## Fail if tests or assertions were removed, or tests skipped, since main.
	$(PYTHON) scripts/check-test-integrity.py --base $(BASE)

lint: lint-fast ## Alias for the complete offline source checks.

lint-fast: fmt lint-rust lint-docs lint-deps lint-python lint-types lint-deadcode lint-shell lint-workflows lint-secrets lint-text ## Run all offline source checks; Cargo needs cached dependencies.

lint-text: ## Check tracked text, frozen release notes, and Svelte suppression reasons.
	$(PYTHON) scripts/check-repo-hygiene.py

lint-attribution: ## Check commit metadata in RANGE=base..head for tool attribution.
	$(PYTHON) scripts/check-attribution.py --range "$$RANGE"

fmt: ## Check Rust formatting.
	$(CARGO) fmt --all -- --check

lint-rust: ## Check all Rust targets with warnings treated as errors.
	$(CARGO) clippy --workspace --all-targets --locked -- -D warnings

lint-docs: ## Build Rust API docs with warnings treated as errors.
	RUSTDOCFLAGS="-D warnings" $(CARGO) doc --workspace --no-deps --locked

lint-deps: ## Reject Cargo dependencies that no crate uses.
	"$(abspath $(LINT_BIN))/cargo-machete" --skip-target-dir

lint-python: ## Check Python correctness/security rules and formatting.
	$(PYTHON) -m ruff check mcp tests scripts
	$(PYTHON) -m ruff format --check mcp tests scripts

lint-types: ## Type-check the MCP package and scripts strictly; needs the MCP package installed.
	$(PYTHON) -m mypy --strict mcp/src scripts

lint-deadcode: ## Reject unused Python code; record intentional exceptions in tools/vulture_allowlist.py.
	$(PYTHON) -m vulture mcp/src scripts tests tools/vulture_allowlist.py --min-confidence 60 --ignore-decorators "@mcp.tool,@mcp.resource"

lint-shell: ## Check every Git-visible Bash/POSIX shell script.
	$(PYTHON) scripts/check-source.py shell

lint-workflows: ## Check Actions syntax, expressions, shell snippets, and security.
	"$(abspath $(LINT_BIN))/actionlint" -pyflakes ''
	zizmor --offline --persona regular --strict-collection .github/workflows

lint-secrets: ## Scan Git-visible working files, including uncommitted changes.
	$(PYTHON) scripts/check-source.py secrets

security: ## Audit Rust policy/advisories and the installed Python environment (network required).
	$(CARGO) deny --locked check advisories licenses bans sources --hide-inclusion-graph
	$(PYTHON) scripts/audit-python.py

hooks: ## Run formatting, Python, and secret checks before each local commit.
	git config core.hooksPath .githooks

help: ## Show available checks.
	@awk 'BEGIN {FS = ":.*##"} /^[a-zA-Z_-]+:.*##/ {printf "%-18s %s\n", $$1, $$2}' $(MAKEFILE_LIST)
