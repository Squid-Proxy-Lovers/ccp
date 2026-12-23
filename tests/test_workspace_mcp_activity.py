"""Local lifecycle markers share no prompt content and compose across host sessions."""

import json
import os
import tempfile
import time
import unittest
from pathlib import Path

from ccp_mcp_server.activity import MAX_EVENT, current, record


class ActivityTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name).resolve()

    def emit(self, kind, session="session1"):
        record(
            self.root,
            json.dumps(
                dict(
                    hook_event_name=kind,
                    session_id=session,
                    prompt="private prompt",
                    tool_input="private input",
                )
            ).encode(),
        )

    def test_multiple_sessions_share_only_coarse_state(self):
        self.assertEqual(current(self.root), "online")
        self.emit("SessionStart")
        self.emit("UserPromptSubmit")
        item = next(self.root.iterdir())
        self.assertNotIn("session1", item.name)
        self.assertEqual(item.read_bytes(), b"working")
        self.emit("PreToolUse", "session2")
        self.emit("Stop")
        self.assertEqual(current(self.root), "working")
        self.emit("Interrupt", "session2")
        self.assertEqual(current(self.root), "idle")
        self.emit("SessionEnd", "session2")
        self.emit("SessionEnd")
        self.assertFalse(list(self.root.iterdir()))

    def test_abandoned_turn_and_markers_expire(self):
        self.emit("UserPromptSubmit")
        item = next(self.root.iterdir())
        for seconds, expected in ((901, "idle"), (86401, "online")):
            past = time.time() - seconds
            os.utime(item, (past, past))
            self.assertEqual(current(self.root), expected)
        self.assertFalse(item.exists())

    def test_invalid_or_unknown_events_do_nothing(self):
        for event in [b"null", b"{}", b"x" * (MAX_EVENT + 1)]:
            record(self.root, event)
        self.emit("Unrelated")
        self.assertFalse(list(self.root.iterdir()))
