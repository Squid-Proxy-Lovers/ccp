# SPDX-License-Identifier: AGPL-3.0-or-later
"""Suggest starting points for a change, without executing any suggested checks."""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
from dataclasses import dataclass
from fnmatch import fnmatchcase
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


@dataclass(frozen=True)
class Area:
    title: str
    patterns: tuple[str, ...]
    guide: str
    entry: str
    checks: tuple[str, ...]
    platform_check: str | None = None

    def matches(self, path: str) -> bool:
        return any(fnmatchcase(path, pattern) for pattern in self.patterns)


# Patterns match complete repository-relative paths. A change can cross boundaries.
AGENT_AUTHORING = Area(
    "Agent authoring",
    (
        "docs/agent-authoring.md",
        "AGENTS.md",
        "*/AGENTS.md",
        "AGENTS.override.md",
        "*/AGENTS.override.md",
        "CLAUDE.md",
        "*/CLAUDE.md",
        "GEMINI.md",
        "*/GEMINI.md",
        "SKILL.md",
        "*/SKILL.md",
        "skills/*",
        ".agents/skills/*",
        ".codex/skills/*",
        ".claude/skills/*",
        ".github/skills/*",
        ".claude/settings.json",
        ".claude/agents/*.md",
        ".claude/commands/*.md",
        ".claude/rules/*.md",
        ".github/prompts/*.prompt.md",
        ".github/copilot-instructions.md",
        ".github/instructions/*.instructions.md",
        ".cursorrules",
        ".cursor/rules/*.mdc",
    ),
    "docs/agent-authoring.md#choose-where-the-rule-belongs",
    "AGENTS.md",
    ("check-guides",),
)
DOCUMENTATION = Area(
    "Documentation",
    ("*.md",),
    "docs/development.md#document-a-change",
    "tests/document_contracts.py",
    ("check-guides",),
)
AREAS = (
    AGENT_AUTHORING,
    DOCUMENTATION,
    Area(
        "Contracts and transport",
        ("crates/protocol/*", "crates/transport/*", "Cargo.*", "tests/dependency_compat.py"),
        "docs/development.md#choose-the-contract",
        "crates/protocol/src/lib.rs",
        ("test-protocol", "semver", "compat"),
    ),
    Area(
        "Client",
        ("crates/client/*", "tests/client_*"),
        "crates/client/README.md#trace-a-client-operation",
        "crates/client/src/main.rs",
        ("test-client", "integration"),
    ),
    Area(
        "Server",
        (
            "crates/server/src/*",
            "crates/server/tests/*",
            "crates/server/*.rs",
            "crates/server/Cargo.toml",
        ),
        "crates/server/README.md#find-the-owning-layer",
        "crates/server/src/main.rs",
        ("test-server", "integration"),
    ),
    Area(
        "Workspace templates",
        (
            "crates/client/src/workspace/cli/template.rs",
            "crates/client/src/workspace/cli/template/*",
            "crates/client/tests/workspace/content/template.rs",
            "mcp/src/ccp_mcp_server/workspace_template.py",
            "tests/workspace_template_tests.py",
            "tests/workspace_mcp_template_smoke.py",
            "templates/manifest.rs",
            "templates/builtins/*.json",
            "templates/*.schema.json",
        ),
        "templates/README.md#manifest-schema-version-1",
        "templates/manifest.rs",
        ("test-client", "test-server", "test-mcp", "mcp-smoke", "check-guides"),
    ),
    Area(
        "Status messages",
        (
            "*work_status*",
            "*workspace_status*",
            "tests/workspace_mcp_status_smoke.py",
            "*/workspace/status.rs",
            "*/workspace/status/*",
        ),
        "docs/workspace-status.md#current-core-operations",
        "crates/client/src/workspace/work_status.rs",
        ("test-mcp", "mcp-smoke"),
    ),
    Area(
        "Entry writes",
        (
            "*workspace_entry*",
            "tests/workspace_mcp_entry_smoke.py",
            "*/entries.rs",
            "*/entries/*",
            "*/content/mutation*",
            "*/workspace/content.rs",
        ),
        "docs/development.md#follow-a-workspace-write",
        "crates/client/src/workspace/content/mutation.rs",
        ("test-mcp", "mcp-smoke"),
    ),
    Area(
        "Native MCP",
        ("mcp/src/ccp_mcp_server/server.py", "tests/mcp_smoke.py", "mcp/pyproject.toml"),
        "mcp/README.md#change-a-tool",
        "mcp/src/ccp_mcp_server/server.py",
        ("lint-python", "lint-types", "test-mcp", "mcp-smoke"),
    ),
    Area(
        "Workspace MCP",
        (
            "mcp/src/ccp_mcp_server/workspace*.py",
            "mcp/pyproject.toml",
            "tests/workspace_*.py",
            "tests/test_workspace_mcp.py",
        ),
        "mcp/README.md#change-a-tool",
        "mcp/src/ccp_mcp_server/workspace.py",
        ("lint-python", "lint-types", "test-mcp", "mcp-smoke"),
    ),
    Area(
        "Admin panel",
        (
            "crates/server/web/*",
            "tests/*.mjs",
            "*/workspace_browser/*",
            "crates/server/src/workspace_http/browser.rs",
            "crates/server/src/workspace_http/browser/*",
        ),
        "docs/development.md#change-the-panel",
        "crates/server/web/src/lib/app.svelte.ts",
        ("test-panel", "lint-panel"),
    ),
    Area(
        "Standalone updates",
        (
            "crates/update/*",
            "crates/server/src/workspace_http/updates.rs",
            "crates/server/src/workspace_http/updates/*",
            "crates/server/web/src/views/Updates.svelte",
            "crates/server/web/src/views/updates/*",
            "crates/server/web/src/lib/serverUpdates.js",
            "tests/server_updates_panel.mjs",
        ),
        "docs/development.md#check-distribution-changes",
        "crates/update/src/lib.rs",
        ("test-update", "test-panel", "lint-panel"),
    ),
    Area(
        "Distribution",
        (
            "install.sh",
            "crates/update/*",
            "docker/*",
            "Dockerfile",
            "docker-compose.yml",
            "*nightly*",
            "*managed_*",
            "mcp/src/ccp_mcp_server/managed.py",
            "*release_*",
            "tests/docker_install.py",
        ),
        "docs/development.md#check-distribution-changes",
        "mcp/src/ccp_mcp_server/release_contract.py",
        ("nightly-tests", "installer-tests"),
    ),
    Area(
        "Windows installer",
        ("install.ps1", "tests/windows_install.ps1"),
        "docs/development.md#check-distribution-changes",
        "tests/windows_install.ps1",
        ("lint-text",),
        "Windows CI runs tests/windows_install.ps1 in PowerShell 7 and Windows PowerShell 5.1.",
    ),
    Area(
        "First boot in Docker",
        ("tests/docker_first_boot.py", "Dockerfile", "docker/server-entrypoint.sh"),
        "tests/README.md#first-boot-onboarding",
        "tests/docker_first_boot.py",
        ("lint-python",),
        "Build a disposable image and run tests/docker_first_boot.py with --image.",
    ),
    Area(
        "Enrollment prompt",
        ("tests/client_link_prompt.py", "crates/client/src/workspace/links/*"),
        "tests/README.md#first-boot-onboarding",
        "tests/client_link_prompt.py",
        ("build",),
        "On Unix run python3 tests/client_link_prompt.py --client target/release/client.",
    ),
    Area(
        "Workflows",
        (".github/workflows/*",),
        "CONTRIBUTING.md#quality-policy",
        ".github/workflows/ci.yml",
        ("lint-workflows",),
    ),
    Area(
        "Quality gates",
        (
            "Makefile",
            ".github/*",
            ".githooks/*",
            "scripts/*",
            "tools/*",
            "tests/test_*.py",
            "tests/document_contracts.py",
            "requirements-lint.txt",
            "*.toml",
        ),
        "CONTRIBUTING.md#quality-policy",
        "Makefile",
        ("lint-fast", "quality-tests"),
    ),
    Area(
        "Integration",
        ("tests/run.sh", "tests/helpers/*", "tests/src/*", "tests/tests/*"),
        "tests/README.md#cli-integration",
        "tests/run.sh",
        ("test", "integration"),
    ),
)


def git(root: Path, *args: str) -> bytes:
    executable = shutil.which("git")
    if not executable:
        raise ValueError("Git is required for change discovery. Supply paths instead.")
    # Arguments are separate and revisions are resolved before diffing.
    return subprocess.check_output([executable, *args], cwd=root)  # noqa: S603


def changed_paths(root: Path, base: str) -> list[str]:
    revision = git(root, "rev-parse", "--verify", "--end-of-options", f"{base}^{{commit}}")
    # Include both sides of a rename, tracked deletions and non-ignored new files.
    # An unstaged edit may undo a staged change. Inspect both sides of the index.
    flags = ("diff", "--name-only", "--no-renames", "-z")
    staged = git(root, *flags, "--cached", revision.decode().strip(), "--")
    unstaged = git(root, *flags, "--")
    new = git(root, "ls-files", "--others", "--exclude-standard", "-z")
    return sorted({os.fsdecode(p) for p in (staged + unstaged + new).split(b"\0") if p})


def suggest(paths: list[str]) -> list[Area]:
    if not paths:
        return list(AREAS)
    selected = set()
    for path in paths:
        # Keep prose-only edits under a crate from suggesting a full rebuild.
        if DOCUMENTATION.matches(path):
            selected.add(AGENT_AUTHORING if AGENT_AUTHORING.matches(path) else DOCUMENTATION)
        else:
            selected.update(area for area in AREAS if area.matches(path))
    return [area for area in AREAS if area in selected]


def report(paths: list[str], *, as_json: bool) -> str:
    selected = suggest(paths)
    checks = list(dict.fromkeys(target for area in selected for target in area.checks))
    if as_json:
        return json.dumps(
            {
                "overview": not paths,
                "areas": [
                    {
                        "title": a.title,
                        "guide": a.guide,
                        "entry": a.entry,
                        "targets": a.checks,
                        "platform_check": a.platform_check,
                    }
                    for a in selected
                ],
                "suggested_targets": checks,
                "final_target": "check",
            }
        )
    heading = "Suggested checks for this change" if paths else "CCP development map"
    lines = [f"### {heading}", ""]
    for area in selected:
        lines.append(
            f"- **{area.title}** · `make {' '.join(area.checks)}`\n  - `{area.guide}` · `{area.entry}`"
        )
        if area.platform_check:
            lines.append(f"  - {area.platform_check}")
    if not selected:
        lines.append("No specific match. Start with `docs/development.md`.")
    lines.extend(["", "These are suggestions. Run `make check` before handoff."])
    return "\n".join(lines)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("paths", nargs="*", help="repository-relative paths to plan for")
    parser.add_argument("--base", help="compare the working tree to this revision (default HEAD)")
    parser.add_argument("--json", action="store_true", help="emit one machine-readable object")
    args = parser.parse_args()
    if args.base == "":
        parser.error("--base needs a revision")
    if args.paths and args.base:
        parser.error("choose either explicit paths or --base")
    try:
        paths = [Path(p).as_posix() for p in args.paths] or changed_paths(ROOT, args.base or "HEAD")
    except (OSError, ValueError, subprocess.CalledProcessError) as exc:
        parser.exit(1, f"Cannot inspect changes: {exc}\n")
    print(report(paths, as_json=args.json))


if __name__ == "__main__":
    main()
