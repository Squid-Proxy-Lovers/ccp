"""Check both worker adapters without sending workspace data outside the fixture."""

import json
import os
import unittest
from pathlib import Path
from unittest.mock import patch
from uuid import uuid4

from tools import ccp_swarm_chat as chat


class ChatTest(unittest.TestCase):
    @patch.dict(os.environ, {"ANTHROPIC_API_KEY": "fixture"})
    def test_worker_scope_is_explicit(self):
        directory = Path.cwd()
        base = ["--directory", str(directory)]
        binary = directory / "claude"
        cli = [*base, "--claude", str(binary)]
        principal = str(uuid4())
        self.assertEqual(chat.worker_config(base), (directory / "messages-api.sock", None))
        self.assertEqual(
            chat.worker_config([*cli, "--principal", principal]),
            (directory / f"{principal}.sock", binary),
        )
        self.assertEqual(
            chat.worker_config([*cli, "--single-operator"]),
            (directory / "single-operator.sock", binary),
        )
        for invalid in (
            cli,
            [*cli, "--principal", principal, "--single-operator"],
            [*base, "--single-operator"],
            [*base, "--single-operator", "--claude", "relative"],
        ):
            with self.subTest(invalid=invalid), patch("sys.stderr"), self.assertRaises(SystemExit):
                chat.worker_config(invalid)

    def test_bounded_snapshot(self):
        snapshot = json.loads(
            chat.context(
                {
                    "turns": [],
                    "directory": {"agents": [{"name": "test", "inbox": "hidden"}]},
                    "board": {
                        "observed_at": 100,
                        "truncated": False,
                        "groups": [],
                        "events": ["hidden"],
                        "tasks": [
                            {"title": "done", "state": "completed", "updated_at": 30},
                            {
                                "title": "issue",
                                "state": "blocked",
                                "updated_at": 20,
                                "details": "x" * 900,
                            },
                        ],
                    },
                }
            )
        )["snapshot"]
        self.assertTrue(snapshot["partial"])
        self.assertNotIn("hidden", str(snapshot))
        self.assertEqual(snapshot["tasks"][0]["title"], "issue")
        self.assertLess(len(snapshot["tasks"][0]["details"]), 325)

    @patch.object(chat.subprocess, "run")
    def test_cli_is_read_only(self, run):
        run.return_value.stdout = '{"subtype":"success","result":"hello"}'
        self.assertEqual(chat.cli("/example/claude", "sonnet", "question"), ("hello", "sonnet"))
        argv = run.call_args.args[0]
        self.assertEqual(argv[argv.index("--tools") + 1], "")
        self.assertIn("--strict-mcp-config", argv)
        self.assertIn("--no-session-persistence", argv)
        self.assertIn("--safe-mode", argv)
        self.assertNotIn("question", argv)
        self.assertEqual(run.call_args.kwargs["input"], "question")
        self.assertNotIn("ANTHROPIC_AUTH_TOKEN", run.call_args.kwargs["env"])
        run.return_value.stdout = '{"is_error":true,"result":"private failure"}'
        with self.assertRaisesRegex(ValueError, "^Inference failed$"):
            chat.cli("/example/claude", "sonnet", "question")

    @patch.dict(os.environ, {"ANTHROPIC_API_KEY": "fixture"})
    @patch.object(chat.http.client, "HTTPSConnection")
    def test_shared_messages(self, http):
        response = http.return_value.getresponse.return_value
        response.status = 200
        response.read.return_value = b'{"content":[{"type":"text","text":"ok"}],"model":"test"}'
        self.assertEqual(chat.messages("haiku", "question"), ("ok", "test"))
        self.assertEqual(http.call_args.args[0], "api.anthropic.com")
        payload = json.loads(http.return_value.request.call_args.args[2])
        self.assertEqual(payload["model"], "claude-haiku-5-5")
        self.assertNotIn("tools", payload)
        self.assertNotIn("fixture", str(payload))
        http.return_value.close.assert_called_once()
