# SPDX-License-Identifier: AGPL-3.0-or-later
"""Offline tests. Real provider traffic is never needed."""

import json
import socket
import unittest
from unittest.mock import Mock, patch

import connector


def answer(provider, text='{"plan":"invitations"}'):
    if provider == "claude":
        return {"stop_reason": "end_turn", "content": [{"type": "text", "text": text}]}
    return {
        "status": "completed",
        "output": [
            {"type": "reasoning"},
            {
                "type": "message",
                "role": "assistant",
                "content": [{"type": "output_text", "text": text}],
            },
        ],
    }


def send(session, operation, topics=None, **extra):
    frame = {"operation": operation, "provider": session.provider, "topics": topics or [], **extra}
    client, service = socket.socketpair()
    with client, service:
        client.sendall(json.dumps(frame).encode())
        client.shutdown(socket.SHUT_WR)
        keep = session.exchange(service)
        return keep, json.loads(client.recv(1024))


class Tests(unittest.TestCase):
    @patch("connector.http.client.HTTPSConnection")
    def test_both_providers_sign_in_then_classify_then_disconnect(self, https):
        for provider, (host, model, path) in connector.MODELS.items():
            with self.subTest(provider=provider):
                https.reset_mock()
                session = connector.Connector(provider, "fixture-private")
                connection = https.return_value
                response = connection.getresponse.return_value.__enter__.return_value
                response.status = 200
                response.read.side_effect = [
                    json.dumps({"id": model}),
                    json.dumps(answer(provider)),
                ]
                self.assertEqual(send(session, "connect"), (True, {"status": "connected"}))
                self.assertEqual(connection.request.call_args.args, ("GET", "/v1/models/" + model))
                topics = ["invitations", "open"]
                self.assertEqual(
                    send(session, "plan", topics),
                    (True, {"status": "planned", "plan": "invitations"}),
                )
                self.assertEqual(connection.request.call_args.args, ("POST", path))
                body = json.loads(connection.request.call_args.kwargs["body"])
                self.assertNotIn("tools", body)
                self.assertNotIn("fixture-private", json.dumps(body))
                self.assertEqual(body["model"], model)
                if provider == "codex":
                    self.assertEqual(model, "gpt-6.3-astra")
                    self.assertEqual(body["reasoning"], {"effort": "medium"})
                    self.assertFalse(body["store"])
                    self.assertTrue(body["text"]["format"]["strict"])
                else:
                    self.assertEqual(model, "claude-sonnet-5-6")
                    self.assertEqual(body["output_config"]["effort"], "medium")
                    self.assertEqual(body["output_config"]["format"]["schema"], connector.SCHEMA)
                self.assertEqual(
                    body.get("messages", body.get("input")),
                    [{"role": "user", "content": json.dumps(topics)}],
                )
                self.assertEqual(send(session, "disconnect"), (False, {"status": "disconnected"}))
                self.assertEqual(https.call_count, 2)
                https.assert_called_with(host, timeout=15)

    @patch("connector.api")
    def test_effort_is_per_plan_and_only_changes_provider_settings(self, api):
        topics = ["invitations", "open"]
        for session, settings in (
            (connector.Connector("claude", "private"), "output_config"),
            (connector.Connector("codex", "private"), "reasoning"),
            (connector.ChatGPT("private"), "reasoning"),
        ):
            session.connected = True
            api.return_value = answer(session.provider)
            expected = True, {"status": "planned", "plan": "invitations"}
            self.assertEqual(send(session, "plan", topics), expected)
            baseline = api.call_args.args[2]
            self.assertEqual(baseline[settings]["effort"], "medium")
            for options in ({"effort": "low"}, {"effort": "medium"}, {"effort": "high"}, {}):
                with self.subTest(provider=session.provider, options=options):
                    api.reset_mock()
                    self.assertEqual(send(session, "plan", topics, **options), expected)
                    api.assert_called_once()
                    config = {**baseline[settings], "effort": options.get("effort", "medium")}
                    self.assertEqual(api.call_args.args[2], {**baseline, settings: config})

    @patch("connector.api", side_effect=ValueError)
    def test_rejected_effort_is_not_retried_at_a_different_level(self, api):
        session = connector.ChatGPT("private")
        session.connected = True
        self.assertEqual(
            send(session, "plan", ["open"], effort="high"), (False, {"status": "unavailable"})
        )
        api.assert_called_once()
        self.assertEqual(api.call_args.args[2]["reasoning"], {"effort": "high"})

    @patch("connector.api")
    def test_effort_must_be_a_supported_plan_option(self, api):
        session = connector.Connector("codex", "private")
        rejected = False, {"status": "unavailable"}
        self.assertEqual(send(session, "connect", effort="low"), rejected)
        session.connected = True
        for effort in (None, "", "High", "max", "low ", 1, True, ["low"], {}):
            with self.subTest(effort=effort):
                self.assertEqual(send(session, "plan", ["open"], effort=effort), rejected)
        self.assertEqual(send(session, "plan", ["open"], effort="high", other=1), rejected)
        self.assertEqual(send(session, "disconnect", effort="medium"), rejected)
        self.assertTrue(session.connected)
        self.assertEqual(session.key, "private")
        api.assert_not_called()

    def test_sonnet_requires_one_text_answer_even_with_thinking(self):
        result = answer("claude")
        for kind in ("thinking", "redacted_thinking"):
            result["content"].insert(0, {"type": kind})
            self.assertEqual(connector.parse_plan("claude", result), "invitations")
        for extra in ({"type": "tool_use"}, {"type": "text", "text": "{}"}):
            with self.assertRaises(ValueError):
                connector.parse_plan("claude", {**result, "content": [*result["content"], extra]})

    @patch("connector.api")
    def test_noncanonical_input_never_crosses_connector(self, api):
        session = connector.Connector("codex", "private")
        rejected = False, {"status": "unavailable"}
        self.assertEqual(send(session, "plan", ["overview"]), rejected)
        session.connected = True
        self.assertEqual(send(session, "plan", ["overview"], key="private"), rejected)
        self.assertEqual(send(session, "plan", ["overview"], provider="claude"), rejected)
        self.assertEqual(send(session, "execute", ["overview"]), rejected)
        for topics in [
            [],
            ["unknown"],
            ["ccp_admin_private"],
            ["https://host/join#private"],
            ["open", "open"],
            ["setup", "design"],
            [None],
            ["overview"] * 200,
        ]:
            self.assertEqual(send(session, "plan", topics), rejected)
        api.assert_not_called()

    @patch("connector.api")
    def test_provider_errors_and_extra_output_are_never_echoed_or_retried(self, api):
        for provider in connector.MODELS:
            session = connector.Connector(provider, "private")
            api.side_effect = PermissionError("private")
            self.assertEqual(send(session, "connect"), (False, {"status": "denied"}))
            session.connected = True
            self.assertEqual(send(session, "plan", ["overview"]), (False, {"status": "denied"}))
            api.side_effect = None
            for reply in [
                answer(provider, '{"plan":"create_shelf","target":"private"}'),
                answer(provider, '{"plan":"execute"}'),
                answer(provider, "private"),
                {"stop_reason": "refusal", "status": "incomplete"},
            ]:
                api.return_value = reply
                count = api.call_count
                self.assertEqual(
                    send(session, "plan", ["overview"]), (False, {"status": "unavailable"})
                )
                self.assertEqual(api.call_count, count + 1)

    @patch("connector.http.client.HTTPSConnection")
    def test_no_redirect_and_no_retry(self, https):
        response = https.return_value.getresponse.return_value.__enter__.return_value
        for status in [302, 401, 403, 429, 500]:
            response.status = status
            count = https.call_count
            expected = "denied" if status in (401, 403) else "unavailable"
            self.assertEqual(
                send(connector.Connector("codex", "private"), "connect"),
                (False, {"status": expected}),
            )
            self.assertEqual(https.call_count, count + 1)
        response.read.assert_not_called()


class NativeTests(unittest.TestCase):
    @patch("builtins.print")
    def test_provider_can_only_suggest_a_skill_and_never_gets_the_receipt(self, terminal):
        for provider in connector.NATIVE:
            agent, reader = Mock(), Mock()
            agent.plan.return_value = "guidance"
            reader.run.return_value = "Workspace guidance revision 4."
            session = connector.Native(provider, agent, reader)
            request = {"skill": "guidance", "instance_id": "instance", "workspace_id": "workspace"}
            self.assertEqual(send(session, "skill", **request), (False, {"status": "unavailable"}))
            self.assertEqual(send(session, "connect"), (True, {"status": "connected"}))
            self.assertEqual(
                send(session, "plan", ["guidance"]),
                (True, {"status": "planned", "plan": "guidance"}),
            )
            agent.verify.assert_called_once_with()
            agent.plan.assert_called_once_with(["guidance"], effort="medium")
            reader.run.assert_not_called()
            self.assertEqual(send(session, "skill", **request), (True, {"status": "ran"}))
            reader.run.assert_called_once_with("guidance", "instance", "workspace")
            terminal.assert_called_with("Workspace guidance revision 4.", flush=True)
            agent.plan.assert_called_once_with(["guidance"], effort="medium")
            self.assertEqual(send(session, "disconnect"), (False, {"status": "disconnected"}))
            self.assertFalse(send(session, "skill", **request)[0])
            reader.run.assert_called_once()

    def test_explicit_opt_in_and_strict_read_contract(self):
        agent, reader = Mock(), Mock()
        session = connector.Native("codex_cli", agent)
        send(session, "connect")
        request = {"skill": "grants", "instance_id": "instance", "workspace_id": "workspace"}
        self.assertEqual(send(session, "skill", **request), (True, {"status": "disabled"}))
        session.skills = reader
        reader.shelf_id = None
        no_shelf = {**request, "skill": "shelves"}
        self.assertEqual(send(session, "skill", **no_shelf), (True, {"status": "disabled"}))
        self.assertTrue(session.connected)
        for extra in (
            {"provider": "codex"},
            {"skill": "delete"},
            {"target": "other"},
            {"topics": ["guidance"]},
            {"effort": "high"},
            {"argv": ["--confirm"]},
        ):
            self.assertEqual(
                send(session, "skill", **{**request, **extra}), (False, {"status": "unavailable"})
            )
        reader.run.assert_not_called()
        reader.run.side_effect = ValueError("private")
        self.assertEqual(send(session, "skill", **request), (False, {"status": "unavailable"}))
        reader.run.assert_called_once()
        agent.plan.assert_not_called()


if __name__ == "__main__":
    unittest.main()
