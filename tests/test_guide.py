# SPDX-License-Identifier: AGPL-3.0-or-later
"""Development suggestions and examples must point to usable local checks."""

import contextlib
import io
import json
import re
import shlex
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from document_contracts import ROOT, anchors, documents
from markdown_it import MarkdownIt

from scripts import guide


def documented_commands(tokens):
    for token in tokens:
        if token.type == "fence" and token.info.strip() == "bash":
            yield from token.content.replace("\\\n", " ").splitlines()
        for child in token.children or ():
            if child.type == "code_inline":
                yield child.content


def make_goals(command):
    # Only inspect simple repository Make invocations. Never evaluate example text.
    if not command.lstrip().startswith("make "):
        return []
    lexer = shlex.shlex(command, posix=True, punctuation_chars=";&|<>")
    goals = []
    active = False
    start = True
    for word in lexer:
        if word in (";", "&&", "||", "|", "&"):
            start, active = True, False
        elif start:
            start, active = False, word == "make"
        elif active and word in ("-C", "--directory", "-f", "--file", "--makefile"):
            active = False
        elif active and word not in ("-j", "--jobs", "-s", "--silent"):
            if re.fullmatch(r"[a-zA-Z][a-zA-Z0-9_-]*", word):
                goals.append(word)
            elif not (word.isdigit() or "=" in word or re.fullmatch(r"-j[0-9]+", word)):
                active = False
    return goals


class GuideTests(unittest.TestCase):
    def test_contract_change_crosses_layers_and_deduplicates_checks(self):
        paths = [
            "crates/protocol/src/workspace/work_status.rs",
            "mcp/src/ccp_mcp_server/workspace_status_request.py",
            "tests/workspace_status_tests.py",
        ]
        result = json.loads(guide.report(paths, as_json=True))
        self.assertFalse(result["overview"])
        self.assertEqual(result["final_target"], "check")
        checks = result["suggested_targets"]
        self.assertTrue({"test-protocol", "test-mcp", "mcp-smoke", "semver"} <= set(checks))
        self.assertEqual(len(set(checks)), len(checks))
        self.assertEqual(guide.suggest(paths), guide.suggest(paths[::-1]))

    def test_related_adapters_and_fixtures_reach_their_specialty_checks(self):
        for path, expected in (
            ("crates/server/src/workspace_http/browser.rs", "Admin panel"),
            ("crates/server/src/workspace_http/browser/handlers.rs", "Admin panel"),
            ("tests/workspace_mcp_status_smoke.py", "Status messages"),
            ("tests/workspace_mcp_entry_smoke.py", "Entry writes"),
            ("mcp/src/ccp_mcp_server/managed.py", "Distribution"),
            ("crates/update/src/manifest/metadata.rs", "Distribution"),
            ("crates/update/src/install.rs", "Standalone updates"),
            ("crates/server/src/workspace_http/updates.rs", "Standalone updates"),
            ("crates/server/web/src/views/Updates.svelte", "Standalone updates"),
            ("tests/server_updates_panel.mjs", "Standalone updates"),
            ("docker/server-entrypoint.sh", "First boot in Docker"),
        ):
            with self.subTest(path=path):
                self.assertIn(expected, {area.title for area in guide.suggest([path])})

    def test_native_and_workspace_entry_points_are_distinct(self):
        for file in ("server.py", "workspace.py"):
            path = f"mcp/src/ccp_mcp_server/{file}"
            self.assertEqual([area.entry for area in guide.suggest([path])], [path])

    def test_platform_fixtures_name_their_own_checks(self):
        for path in [
            "tests/windows_install.ps1",
            "tests/docker_first_boot.py",
            "tests/client_link_prompt.py",
        ]:
            with self.subTest(path=path):
                plan = json.loads(guide.report([path], as_json=True))
                area = next(a for a in plan["areas"] if a["entry"] == path)
                self.assertIn(path, area["platform_check"])
                self.assertIn(area["platform_check"], guide.report([path], as_json=False))
                self.assertLessEqual(set(area["targets"]), set(plan["suggested_targets"]))

    def test_unknown_path_and_overview_are_distinct_and_hide_path_text(self):
        path = "unknown/\n## fake workflow heading"
        self.assertEqual(guide.suggest([path]), [])
        self.assertEqual(guide.suggest([]), list(guide.AREAS))
        self.assertNotIn("fake workflow", guide.report([path], as_json=False))
        self.assertIn("make check", guide.report([path], as_json=False))
        self.assertIn(
            "Admin panel", guide.report(["crates/server/web/src/App.svelte"], as_json=False)
        )

    def test_markdown_in_a_crate_does_not_suggest_a_rebuild(self):
        plan = json.loads(guide.report(["crates/client/README.md", "mcp/README.md"], as_json=True))
        self.assertEqual(plan["suggested_targets"], ["check-guides"])
        self.assertTrue(all("entry" in area for area in plan["areas"]))

    def test_instruction_paths_route_to_authoring_without_a_rebuild(self):
        for path in (
            "AGENTS.md",
            "CLAUDE.md",
            "crates/server/AGENTS.md",
            "mcp/CLAUDE.md",
            "crates/client/AGENTS.override.md",
            "GEMINI.md",
            "mcp/GEMINI.md",
            "SKILL.md",
            "skills/package/reference.md",
            ".agents/skills/check/reference.md",
            ".codex/skills/check/notes.md",
            ".claude/skills/package/scripts/run.py",
            ".github/skills/package/reference.md",
            ".claude/settings.json",
            ".claude/agents/review.md",
            ".claude/commands/review.md",
            ".github/prompts/review.prompt.md",
            ".agents/skills/review/SKILL.md",
            ".claude/skills/package/SKILL.md",
            ".claude/rules/tests.md",
            ".github/skills/check/SKILL.md",
            ".github/copilot-instructions.md",
            ".github/instructions/python.instructions.md",
            ".cursor/rules/client/read.mdc",
            ".cursorrules",
            "docs/agent-authoring.md",
        ):
            with self.subTest(path=path):
                plan = json.loads(guide.report([path], as_json=True))
                self.assertEqual([a["title"] for a in plan["areas"]], ["Agent authoring"])
                self.assertEqual(plan["suggested_targets"], ["check-guides"])
                self.assertIn("docs/agent-authoring.md#", guide.report([path], as_json=False))

    def test_similar_filenames_keep_the_ordinary_documentation_route(self):
        for path in (
            "docs/MYAGENTS.md",
            "mcp/skills.md",
            "docs/skills/README.md",
            ".github/instructions/notes.md",
        ):
            with self.subTest(path=path):
                self.assertEqual(guide.suggest([path]), [guide.DOCUMENTATION])

    def test_skill_helpers_preserve_other_matching_checks(self):
        paths = [".github/skills/check/scripts/verify.py", "crates/client/src/main.rs"]
        plan = json.loads(guide.report(paths, as_json=True))
        self.assertCountEqual(
            [area["title"] for area in plan["areas"]],
            ["Agent authoring", "Client", "Quality gates"],
        )
        self.assertTrue(
            {"test-client", "quality-tests", "check-guides"} <= set(plan["suggested_targets"])
        )

    def test_authoring_and_source_changes_keep_distinct_checks(self):
        paths = ["AGENTS.md", "docs/writing.md", "crates/client/src/main.rs", "mcp/SKILL.md"]
        plan = json.loads(guide.report(paths, as_json=True))
        self.assertCountEqual(
            [a["title"] for a in plan["areas"]], ["Agent authoring", "Documentation", "Client"]
        )
        self.assertCountEqual(
            plan["suggested_targets"], ["check-guides", "test-client", "integration"]
        )

    def test_each_source_entry_routes_back_to_its_area(self):
        for area in guide.AREAS:
            if area is not guide.DOCUMENTATION:
                with self.subTest(title=area.title):
                    self.assertIn(area, guide.suggest([area.entry]))

    def test_invalid_comparisons_do_not_fall_back_to_head(self):
        for args in (["--base", ""], ["--base", "HEAD", "mcp/README.md"]):
            with (
                self.subTest(args=args),
                patch.object(sys, "argv", ["guide", *args]),
                contextlib.redirect_stderr(io.StringIO()),
                self.assertRaises(SystemExit) as failure,
            ):
                guide.main()
            self.assertEqual(failure.exception.code, 2)

    def test_explicit_paths_do_not_need_git(self):
        with (
            patch.object(sys, "argv", ["guide", "--json", "./docs/server.md"]),
            patch.object(guide, "git", side_effect=AssertionError("unexpected Git access")),
            contextlib.redirect_stdout(io.StringIO()) as output,
        ):
            guide.main()
        self.assertEqual(json.loads(output.getvalue())["suggested_targets"], ["check-guides"])

    def test_worktree_includes_staged_unstaged_renamed_and_new_paths(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            guide.git(root, "init", "-q")
            guide.git(root, "config", "core.hooksPath", "/dev/null")
            (root / ".gitignore").write_text("ignored/\n")
            (root / "old name").write_text("before")
            (root / "modified").write_text("before")
            guide.git(root, "add", ".")
            guide.git(
                root,
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.com",
                "commit",
                "--no-gpg-sign",
                "-qm",
                "test: prepare fixture",
            )
            self.assertEqual(guide.changed_paths(root, "HEAD"), [])
            base = guide.git(root, "rev-parse", "HEAD").decode().strip()
            (root / "committed").touch()
            guide.git(root, "add", "committed")
            guide.git(
                root,
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=fixture@example.com",
                "commit",
                "--no-gpg-sign",
                "-qm",
                "test: exercise base comparison",
            )
            self.assertEqual(guide.changed_paths(root, base), ["committed"])
            (root / "committed").write_text("staged only")
            guide.git(root, "add", "committed")
            (root / "committed").write_text("")
            self.assertEqual(guide.changed_paths(root, "HEAD"), ["committed"])
            guide.git(root, "add", "committed")
            guide.git(root, "mv", "old name", "new name")
            (root / "modified").write_text("after")
            (root / "added\nfile").touch()
            (root / "ignored").mkdir()
            (root / "ignored/out").touch()
            self.assertCountEqual(
                guide.changed_paths(root, "HEAD"),
                ["old name", "new name", "modified", "added\nfile"],
            )


class DevelopmentReferenceTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        makefile = (ROOT / "Makefile").read_text()
        cls.commands = set(re.findall(r"^([\w-]+):.*?## ", makefile, re.M))
        cls.parser = MarkdownIt().enable("table")

    def test_area_routes_have_real_headings_and_public_make_targets(self):
        for area in guide.AREAS:
            with self.subTest(area=area.title):
                file, fragment = area.guide.split("#")
                tokens = self.parser.parse((ROOT / file).read_text())
                self.assertIn(fragment, anchors(tokens))
                self.assertTrue((ROOT / area.entry).is_file())
                self.assertTrue(area.checks)
                self.assertLessEqual(set(area.checks), self.commands)

    def test_documented_make_goals_appear_in_help(self):
        for path in documents():
            for command in documented_commands(self.parser.parse(path.read_text())):
                if goals := make_goals(command):
                    with self.subTest(file=path.relative_to(ROOT), command=command):
                        self.assertLessEqual(set(goals), self.commands)

    def test_command_extraction_checks_multiple_targets_and_ignores_comments(self):
        self.assertEqual(make_goals("make -s fmt lint-rust BASE=main # hint"), ["fmt", "lint-rust"])
        self.assertEqual(make_goals("echo make fmt"), [])
        self.assertEqual(make_goals("make -j 4 fmt && make lint-python"), ["fmt", "lint-python"])
        self.assertEqual(make_goals("make -C elsewhere build"), [])
        self.assertEqual(make_goals("make fmt > output"), ["fmt"])
        fenced = "```bash\nmake fmt " + chr(92) + "\n  lint-rust\n```"
        commands = list(documented_commands(self.parser.parse(fenced)))
        self.assertEqual([make_goals(line) for line in commands], [["fmt", "lint-rust"]])
        self.assertNotIn("typo", self.commands)
        self.assertEqual(make_goals("make typo"), ["typo"])

    def test_instruction_import_reuses_the_canonical_root(self):
        self.assertEqual((ROOT / "CLAUDE.md").read_text().strip(), "@AGENTS.md")
        self.assertTrue((ROOT / "AGENTS.md").read_text().strip())
