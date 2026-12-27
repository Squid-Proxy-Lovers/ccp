# SPDX-License-Identifier: AGPL-3.0-or-later
"""Offline tests with an executable stand-in for the operator's ccp-client."""

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import admin_skills

INSTANCE = "11111111-1111-1111-1111-111111111111"
WORKSPACE = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"
SHELF = "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb"
ORIGIN = "https://example.invalid:8443"
TARGET = ["--workspace-id", WORKSPACE]
GLOBAL = {"scope": {"kind": "global"}, "text": "private text", "revision": 0}

CLIENT = """
import json, os, sys, time
from pathlib import Path

root = Path(__file__).parent
args = sys.argv[1:]
with (root / "calls").open("a") as stream:
    print(json.dumps(args), file=stream)
if "PROVIDER_ENV_MARKER" in os.environ or sys.stdin.buffer.read(1):
    sys.exit(1)
print("private error", file=sys.stderr)
response = (root / ("inspect" if "inspect" in args else "result")).read_text()
if response == "sleep":
    time.sleep(60)
if response == "oversize":
    print(" " * (2**20 + 1), flush=True)
    time.sleep(0.5)
    response = '{"api_version":1,"data":{"workspaces":[],"next_cursor":null}}'
print(response)
if (root / "failed").exists():
    sys.exit(1)
"""


class SkillTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.client = self.root / "ccp client"
        self.client.write_text(f"#!{sys.executable} -I\n" + CLIENT)
        self.client.chmod(0o700)
        self.result = self.root / "result"
        self.ca = self.root / "ca file"
        self.key = self.root / "private key"
        self.inspect()
        self.workspace = self.configure()
        self.instance = self.configure(workspace_id=None, shelf_id=None)

    def configure(self, **changes):
        args = dict(
            client=self.client,
            origin=ORIGIN,
            ca_file=self.ca,
            key_file=self.key,
            instance_id=INSTANCE,
            workspace_id=WORKSPACE,
            shelf_id=SHELF,
        )
        return admin_skills.AdminSkills(**{**args, **changes})

    def inspect(self, workspace=WORKSPACE, archived=False):
        info = {"id": workspace, "name": "private name", "archived": archived}
        self.respond({"workspace": info}, "inspect")

    def respond(self, data, name="result"):
        (self.root / name).write_text(json.dumps({"api_version": 1, "data": data}))

    def commands(self):
        prefix = [
            "admin",
            "--https-origin",
            ORIGIN,
            "--instance-id",
            INSTANCE,
            "--ca-file",
            str(self.ca),
            "--key-file",
            str(self.key),
        ]
        commands = []
        for line in (self.root / "calls").read_text().splitlines():
            args = json.loads(line)
            self.assertEqual(args[: len(prefix)], prefix)
            commands.append(args[len(prefix) :])
        return commands

    @patch.dict(os.environ, PROVIDER_ENV_MARKER="private")
    def test_fixed_reads_with_private_arguments_and_filtered_receipts(self):
        grants = [
            {"client_name": "private", "client_disabled": flag, "revoked_at": when}
            for flag in (True, False)
            for when in (None, 0)
        ]
        self.respond({"grants": grants, "next_cursor": "private cursor"})
        receipt = self.workspace.run("grants", INSTANCE, WORKSPACE)
        self.assertEqual(
            receipt,
            "First page contains 4 grants, 1 active, 2 with disabled clients, "
            "2 revoked (disabled and revoked can overlap). More results available.",
        )
        invitation = {"status": {"invitation_id": "private"}}
        self.respond({"invitations": [invitation] * 2, "next_cursor": None})
        self.assertEqual(
            self.workspace.run("invitations", INSTANCE, WORKSPACE),
            "First page contains 2 invitations. No further results.",
        )
        scope = {"kind": "workspace", "workspace_id": WORKSPACE}
        board = {"scope": scope, "text": "private text", "revision": 42}
        self.respond({"global": GLOBAL, "workspace": board})
        self.assertEqual(
            self.workspace.run("guidance", INSTANCE, WORKSPACE), "Workspace guidance revision 42."
        )
        self.respond(
            {"workspace_id": WORKSPACE, "shelf_id": SHELF, "revision": 8, "archived": True}
        )
        self.assertEqual(
            self.workspace.run("shelves", INSTANCE, WORKSPACE), "Shelf archived at revision 8."
        )
        self.respond({"global": GLOBAL, "workspace": None})
        self.assertEqual(
            self.instance.run("guidance", INSTANCE, None), "Global guidance revision 0."
        )
        self.respond({"workspaces": [{"name": "private"}] * 3, "next_cursor": None})
        self.assertEqual(
            self.instance.run("workspaces", INSTANCE, None),
            "First page contains 3 workspaces. No further results.",
        )
        self.assertEqual(
            self.commands(),
            [
                ["inspect", *TARGET],
                ["grants", *TARGET],
                ["inspect", *TARGET],
                ["invitations", "list", *TARGET],
                ["inspect", *TARGET],
                ["guidance", "get", *TARGET],
                ["inspect", *TARGET],
                ["shelves", "state", *TARGET, "--shelf-id", SHELF],
                ["guidance", "get", "--global"],
                ["workspaces"],
            ],
        )

    def test_rejects_bad_configuration_and_scope_before_spawn(self):
        for change in (
            {"instance_id": "invalid"},
            {"workspace_id": WORKSPACE.upper()},
            {"shelf_id": "bad"},
            {"workspace_id": None},
            {"key_file": "--key-stdin"},
            {"ca_file": "relative"},
            {"client": "ccp-client"},
            {"origin": "http://example.invalid"},
            {"origin": "https://user@example.invalid"},
            {"origin": ORIGIN + "/path"},
            {"origin": ORIGIN + "?secret"},
        ):
            with self.subTest(change=change), self.assertRaises(ValueError):
                self.configure(**change)
        for runner, skill, instance, workspace in (
            (self.workspace, "grants", SHELF, WORKSPACE),
            (self.workspace, "guidance", INSTANCE, SHELF),
            (self.workspace, "guidance", INSTANCE, None),
            (self.workspace, "workspaces", INSTANCE, WORKSPACE),
            (self.instance, "guidance", INSTANCE, WORKSPACE),
            (self.instance, "invitations", INSTANCE, None),
            (self.workspace, "invitations link --confirm", INSTANCE, WORKSPACE),
            (self.configure(shelf_id=None), "shelves", INSTANCE, WORKSPACE),
        ):
            with self.subTest(skill=skill), self.assertRaises(ValueError):
                runner.run(skill, instance, workspace)
        self.assertFalse((self.root / "calls").exists())

    def test_mismatch_or_archived_stops_after_inspect(self):
        for workspace, archived in ((SHELF, False), (WORKSPACE, True), (WORKSPACE, 0)):
            self.inspect(workspace, archived)
            with self.assertRaises(ValueError):
                self.workspace.run("grants", INSTANCE, WORKSPACE)
        self.assertEqual(self.commands(), [["inspect", *TARGET]] * 3)

    def test_invalid_receipts_never_switch_scope(self):
        wrong = {"scope": {"kind": "workspace", "workspace_id": SHELF}, "revision": 1}
        state = {"workspace_id": WORKSPACE, "shelf_id": INSTANCE, "revision": 8, "archived": False}
        for skill, data in (
            ("guidance", {"global": GLOBAL, "workspace": wrong}),
            ("guidance", {"global": GLOBAL, "workspace": None}),
            ("shelves", state),
            ("shelves", {**state, "workspace_id": SHELF, "shelf_id": SHELF}),
            ("shelves", {**state, "shelf_id": SHELF, "revision": True}),
            ("grants", {"grants": [{"client_disabled": "private"}], "next_cursor": None}),
        ):
            self.respond(data)
            with self.subTest(skill=skill), self.assertRaises(ValueError):
                self.workspace.run(skill, INSTANCE, WORKSPACE)
        self.assertFalse(any("--global" in command for command in self.commands()))

    def test_malformed_json_wrong_version_and_nonzero_exit_do_not_retry(self):
        for raw in (
            "private text",
            '{"api_version":true,"data":{"workspaces":[],"next_cursor":null}}',
            '{"api_version":2,"api_version":1,"data":{"workspaces":[],"next_cursor":null}}',
        ):
            self.result.write_text(raw)
            with self.assertRaisesRegex(ValueError, "^Admin read unavailable[.]$"):
                self.instance.run("workspaces", INSTANCE, None)
        self.respond({"workspaces": [], "next_cursor": None})
        (self.root / "failed").touch()
        with self.assertRaisesRegex(ValueError, "^Admin read unavailable[.]$"):
            self.instance.run("workspaces", INSTANCE, None)
        self.assertEqual(self.commands(), [["workspaces"]] * 4)

    def test_deadline_oversize_and_interrupt_kill_and_reap(self):
        children = []
        spawn = subprocess.Popen

        def record(*args, **kwargs):
            children.append(spawn(*args, **kwargs))
            return children[-1]

        with patch("admin_skills.subprocess.Popen", side_effect=record):
            self.result.write_text("sleep")
            with patch("admin_skills._TIMEOUT", 0.25), self.assertRaises(ValueError):
                self.instance.run("workspaces", INSTANCE, None)
            with (
                patch("admin_skills._capture", side_effect=KeyboardInterrupt),
                self.assertRaises(KeyboardInterrupt),
            ):
                self.instance.run("workspaces", INSTANCE, None)
            self.result.write_text("oversize")
            with self.assertRaises(ValueError):
                self.instance.run("workspaces", INSTANCE, None)
        self.assertEqual(len(children), 3)
        for process in children:
            self.assertLess(process.returncode, 0)
            self.assertTrue(process.stdout.closed)
