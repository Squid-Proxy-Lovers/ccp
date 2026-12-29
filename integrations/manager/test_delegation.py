# SPDX-License-Identifier: AGPL-3.0-or-later
"""Simulated ChatGPT assignment exchanges. No provider traffic or credentials."""

import io
import json
import unittest
from unittest.mock import patch

import browser_login
import connector
import delegation
from test_chatgpt import completed
from test_connector import answer, send

TASK = {"role": "researcher", "brief": "Compare the evidence.", "confirmed": True}


class DelegationTests(unittest.TestCase):
    @patch("connector.api")
    def test_terminal_connectors_never_accept_assignments(self, api):
        for session in (
            connector.Connector("claude", "fixture"),
            connector.Connector("codex", "fixture"),
            connector.ChatGPT("fixture"),
            connector.Native("codex_cli", None),
        ):
            session.connected = True
            self.assertEqual(
                send(session, "delegate", task=TASK), (False, {"status": "unavailable"})
            )
        api.assert_not_called()

    def test_text_checks_on_both_sides_of_the_model(self):
        for value in (
            None,
            1,
            ["hello"],
            "",
            " \t\n",
            "hello\0",
            "hidden\u202e",
            "<html>",
            "C C P_key",
            "join#access",
            "https://example.test",
            "cookie: abc",
            "S k -test",
            "Bearer value",
            "password = test",
            "-----BEGIN PRIVATE KEY",
            "12345678-1234-1234-1234-123456789012",
            "d" * 32,
        ):
            with self.subTest(value=value):
                with self.assertRaises(ValueError):
                    delegation.request({**TASK, "brief": value}, "medium")
                with self.assertRaises(ValueError):
                    delegation.parse(answer("codex", json.dumps({"answer": value})))

    def test_byte_limits_and_duplicate_fields(self):
        task = {**TASK, "brief": "é" * 1000}
        raw = json.dumps({"operation": "delegate", "task": task}).encode()
        self.assertGreater(len(raw), 2048)
        frame = browser_login.read_frame(io.BytesIO(raw))
        body = delegation.request(frame["task"], "medium")
        self.assertEqual(body["input"][0]["content"], task["brief"])
        for invalid in (
            raw + b" " * browser_login.MAX_REQUEST_BYTES,
            b'{"operation":"plan"}' + b" " * 2048,
            b'{"operation":"delegate","task":{"confirmed":false,"confirmed":true}}',
        ):
            with self.assertRaises(ValueError):
                browser_login.read_frame(io.BytesIO(invalid))
        text = "é" * 3000
        self.assertEqual(delegation.parse(answer("codex", json.dumps({"answer": text}))), text)
        with self.assertRaises(ValueError):
            delegation.parse(answer("codex", json.dumps({"answer": text + "a"})))

    def test_only_one_strict_completed_answer(self):
        valid = answer("codex", '{"answer":"Check the sample."}')
        message = valid["output"][-1]
        for output in (
            [message, message],
            [message, {"type": "function_call"}],
            [{**message, "status": "incomplete"}],
            [{**message, "role": "user"}],
            [{**message, "content": message["content"] * 2}],
            [{**message, "content": [{"type": "refusal"}]}],
        ):
            with self.assertRaises(ValueError):
                delegation.parse({**valid, "output": output})
        for text in (
            '{"answer":"ok","command":"run"}',
            '{"answer":"one","answer":"two"}',
            '{"plan":"workspaces"}',
            '["answer"]',
            "not JSON",
        ):
            with self.assertRaises(ValueError):
                delegation.parse(answer("codex", text))

    @patch("connector.http.client.HTTPSConnection")
    def test_bounded_stream_uses_only_completion_and_never_retries(self, https):
        session = connector.ChatGPT("fixture")
        session.connected = True
        response = https.return_value.getresponse.return_value.__enter__.return_value
        response.status = 200
        delta = b'data: {"type":"response.output_text.delta","delta":"ignored"}\n'
        finish = completed('{"answer":"  Check the sample.  "}')
        response.read.return_value = delta * 1200 + finish
        self.assertGreater(len(response.read.return_value), 65536)
        self.assertEqual(
            delegation.run(session, TASK, "low"),
            {"status": "completed", "answer": "Check the sample."},
        )
        https.assert_called_once_with("api.openai.com", timeout=15)
        self.assertEqual(https.return_value.request.call_args.args, ("POST", "/v1/responses"))
        response.read.assert_called_once_with(2_097_153)
        for data in (
            delta,
            b'data: {"type":"response.incomplete"}\n' + finish,
            b'data: {"type":"response.output_item.added","item":{"type":"function_call"}}\n'
            + finish,
            finish + finish,
            b" " * 2_097_153,
        ):
            https.reset_mock()
            response.read.return_value = data
            with self.assertRaises(ValueError):
                delegation.run(session, TASK, "high")
            https.assert_called_once()
