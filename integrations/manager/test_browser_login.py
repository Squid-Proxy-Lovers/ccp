# SPDX-License-Identifier: AGPL-3.0-or-later
"""Exercise Manager's loopback callback with simulated consent and provider responses."""

import http.client
import io
import json
import re
import socket
import sys
import tempfile
import time
import unittest
import uuid
from contextlib import ExitStack, redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import Mock, patch
from urllib.parse import parse_qsl, urlencode, urlsplit

import browser_login as b
from test_chatgpt import grant
from test_connector import answer

ORIGIN = "https://127.0.0.1:8443"


class BrowserLoginTests(unittest.TestCase):
    def setUp(self):
        stack = ExitStack()
        self.addCleanup(stack.close)
        enter = stack.enter_context
        self.directory = Path(enter(tempfile.TemporaryDirectory()))
        self.logs = enter(redirect_stdout(io.StringIO()))
        enter(redirect_stderr(self.logs))
        enter(patch.dict(sys.modules, {"jwt": Mock()}))
        enter(patch("http.client.HTTPSConnection", side_effect=AssertionError("Unexpected HTTPS")))
        enter(patch.object(b.login, "discover", return_value="/revoke"))
        self.redeem = enter(patch.object(b.login, "redeem", side_effect=lambda *_: grant()))
        self.identity = enter(patch.object(b.login, "verify_identity", return_value="c" * 64))
        self.revoke = enter(patch.object(b.login, "sign_out"))
        self.api = enter(patch.object(b.connector, "api"))
        self.api.return_value = {
            "models": [{"slug": b.connector.MODELS["codex"][1], "visibility": "list"}]
        }
        self.frame = {
            "provider": "chatgpt",
            "topics": [],
            "account": "a" * 64,
            "binding": "b" * 32,
            "nonce": str(uuid.uuid4()),
            "origin": ORIGIN,
            "proof": None,
        }
        self.broker = enter(b.Broker(self.directory, ORIGIN, 0))

    def request(self, operation, **changes):
        result = self.broker.handle({**self.frame, "operation": operation, **changes})
        self.assertNotIn("simulated-", json.dumps(result))
        return result

    def reject(self, operation, **changes):
        with self.assertRaises((ValueError, PermissionError)):
            self.request(operation, **changes)

    def prepare(self):
        result = self.request("prepare")
        self.assertEqual(set(result), {"status", "url"})
        self.assertEqual(result["status"], "authorize")
        url = urlsplit(result["url"])
        self.assertEqual(url._replace(query="").geturl(), b.login.ISSUER + b.login.AUTHORIZE)
        self.query = dict(parse_qsl(url.query, strict_parsing=True))
        self.redirect = urlsplit(self.query["redirect_uri"])
        self.assertEqual(self.redirect.scheme, "http")
        self.assertEqual(self.redirect.hostname, "127.0.0.1")
        self.assertEqual(self.redirect.path, "/auth/callback")
        self.assertNotIn("code_verifier", self.query)
        self.assertEqual(self.query["code_challenge_method"], "S256")
        for field in ("account", "binding", "nonce"):
            self.assertNotIn(self.frame[field], result["url"])

    def callback(self, **params):
        peer = http.client.HTTPConnection("127.0.0.1", self.redirect.port, timeout=3)
        try:
            query = urlencode({"state": self.query["state"], **params})
            peer.request("GET", self.redirect.path + "?" + query)
            with peer.getresponse() as response:
                body = response.read()
                self.assertEqual(response.getheader("Cache-Control"), "no-store")
                self.assertEqual(response.getheader("Referrer-Policy"), "no-referrer")
                self.assertNotIn(b"simulated-", body)
                self.assertNotIn("simulated-", str(response.headers))
                return response.status, response.getheader("Location")
        finally:
            peer.close()

    def authorize(self):
        self.prepare()
        status, location = self.callback(code="simulated-code", client_id="issued")
        self.assertEqual(status, 303)
        prefix = ORIGIN + "/admin/#manager-return=" + self.frame["nonce"] + "."
        self.assertRegex(location, "^" + re.escape(prefix) + "[a-f0-9]{64}$")
        return location.removeprefix(prefix)

    def connect(self, first=True):
        proof = self.authorize()
        result = self.request("connect", proof=proof)
        self.assertEqual(result, {"status": "connected", "first": first})
        return proof

    def test_consent_registration_reconnect_and_logout(self):
        self.connect()
        self.assertEqual(self.query["client_id"], b.login.NEW_CLIENT)
        issued, code, verifier, redirect = self.redeem.call_args.args
        self.assertEqual((issued, code), ("issued", "simulated-code"))
        self.assertEqual(redirect, self.query["redirect_uri"])
        self.assertNotIn(verifier, self.query.values())
        self.assertEqual(
            self.identity.call_args.args[1:], ("simulated-id", issued, self.query["nonce"])
        )
        self.api.assert_called_once_with("codex", "simulated-access", None, chatgpt=True)
        self.assertEqual(self.request("disconnect"), {"status": "disconnected"})
        self.revoke.assert_called_once_with("/revoke", "issued", grant())
        host = self.query["ext_agent_host_id"]
        self.frame.update(nonce=str(uuid.uuid4()), binding="d" * 32)
        self.connect(first=False)
        self.assertEqual(self.query["client_id"], "issued")
        self.assertEqual(self.query["ext_agent_host_id"], host)
        self.request("disconnect")
        self.assertEqual(self.revoke.call_count, 2)
        self.assertNotIn("simulated-", self.logs.getvalue())
        for path in self.directory.rglob("*"):
            if path.is_file():
                self.assertNotIn(b"simulated-", path.read_bytes())
                self.assertEqual(path.stat().st_mode & 0o077, 0)

    def test_rejects_malformed_frames_before_consent(self):
        for changes in (
            {"origin": "https://127.0.0.1:9443"},
            {"provider": "codex"},
            {"topics": ["open"]},
            {"proof": "f" * 64},
            {"nonce": uuid.uuid4().hex},
            {"binding": "f" * 31},
            {"account": "G" * 64},
            {"extra": "unexpected"},
        ):
            with self.subTest(changes=changes):
                self.reject("prepare", **changes)
        self.redeem.assert_not_called()

    def test_replay_and_mismatched_session_cannot_classify(self):
        proof = self.connect()
        self.reject("connect", proof=proof)
        for changes in (
            {"binding": "f" * 32},
            {"nonce": str(uuid.uuid4())},
            {"origin": "https://127.0.0.1:9443"},
            {"account": "d" * 64},
        ):
            with self.subTest(changes=changes):
                self.reject("plan", topics=["open"], **changes)
        self.redeem.assert_called_once()
        self.api.assert_called_once()
        self.request("disconnect")
        self.reject("plan", topics=["open"])
        self.reject("connect", proof=proof)
        self.revoke.assert_called_once()

    def test_only_valid_topics_reach_model(self):
        self.connect()
        self.api.reset_mock()
        self.api.return_value = answer("codex")
        for topics in ([], ["private text"], ["open", "open"], ["open", "invitations"], [42]):
            with self.subTest(topics=topics):
                self.reject("plan", topics=topics)
        self.api.assert_not_called()
        topics = ["invitations", "open"]
        self.assertEqual(
            self.request("plan", topics=topics), {"status": "planned", "plan": "invitations"}
        )
        self.api.assert_called_once()
        self.assertEqual(
            self.api.call_args.args[2]["input"], [{"role": "user", "content": json.dumps(topics)}]
        )

    def test_effort_is_limited_to_plans_and_forwards_to_chatgpt(self):
        self.reject("prepare", effort="medium")
        proof = self.authorize()
        self.reject("connect", proof=proof, effort="high")
        self.redeem.assert_not_called()
        self.request("connect", proof=proof)
        self.api.reset_mock()
        self.api.return_value = answer("codex")
        self.reject("disconnect", effort="low")
        self.revoke.assert_not_called()
        topics = ["open"]
        for effort in (None, "max", "HIGH", True, ["low"]):
            self.reject("plan", topics=topics, effort=effort)
        self.reject("plan", topics=["private text"], effort="high")
        self.api.assert_not_called()
        for options in ({"effort": "low"}, {"effort": "medium"}, {"effort": "high"}, {}):
            with self.subTest(options=options):
                self.api.reset_mock()
                self.assertEqual(
                    self.request("plan", topics=topics, **options),
                    {"status": "planned", "plan": "invitations"},
                )
                self.api.assert_called_once()
                body = self.api.call_args.args[2]
                self.assertEqual(body["reasoning"], {"effort": options.get("effort", "medium")})
                self.assertEqual(body["input"], [{"role": "user", "content": json.dumps(topics)}])
                self.assertTrue(body["stream"])

    def test_delegate_requires_the_existing_tab_and_account(self):
        task = {"role": "planner", "brief": "Plan the rollout", "confirmed": True}
        self.reject("delegate", task=task)
        proof = self.authorize()
        self.reject("delegate", task=task)
        self.api.assert_not_called()
        self.request("connect", proof=proof)
        for changes in (
            {"binding": "f" * 32},
            {"nonce": str(uuid.uuid4())},
            {"origin": "https://localhost:8443"},
            {"account": "d" * 64},
            {"provider": "codex"},
        ):
            self.reject("delegate", task=task, **changes)
        self.request("disconnect")
        self.reject("delegate", task=task)
        self.connect(first=False)
        with patch.object(b, "time") as clock:
            clock.monotonic.return_value = time.monotonic() + b.SESSION_SECONDS + 1
            self.reject("delegate", task=task)
        self.assertEqual(self.api.call_count, 2)  # Model checks only.

    def test_delegate_drops_an_answer_after_expiry(self):
        self.connect()
        task = {"role": "analyst", "brief": "Compare the designs", "confirmed": True}

        def delayed_answer(*_args, **_kwargs):
            self.broker.active[self.frame["binding"]].deadline = 0
            return answer("codex", '{"answer":"Check the sample."}')

        self.api.side_effect = delayed_answer
        self.reject("delegate", task=task)
        self.assertEqual(self.api.call_count, 2)

    def test_delegation_socket_preserves_utf8_and_hides_errors(self):
        self.connect()
        task = {"role": "planner", "brief": "é" * 1000, "confirmed": True}
        frame = {**self.frame, "operation": "delegate", "task": task}

        def exchange():
            client, peer = socket.socketpair()
            with client, peer, patch.object(b.signal, "alarm"):
                client.sendall(json.dumps(frame).encode())
                client.shutdown(socket.SHUT_WR)
                b.exchange(peer, self.broker)
                peer.shutdown(socket.SHUT_WR)
                with client.makefile("rb") as stream:
                    data = stream.read(12 * 1024 + 1)
            self.assertLessEqual(len(data), 12 * 1024)
            return json.loads(data)

        for text in ("é" * 3000, '"' * 6000):
            self.api.return_value = answer("codex", json.dumps({"answer": text}))
            self.assertEqual(exchange(), {"status": "completed", "answer": text})
        self.api.side_effect = TimeoutError("simulated-timeout")
        self.assertEqual(exchange(), {"status": "unavailable"})
        self.api.side_effect = PermissionError("simulated-refusal")
        self.assertEqual(exchange(), {"status": "denied"})
        self.assertEqual(self.api.call_count, 5)
        self.assertNotIn("simulated-", self.logs.getvalue())

    def test_delegate_requires_explicit_confirmation_and_exact_fields(self):
        proof = self.connect()
        task = {"role": "planner", "brief": "Plan the rollout", "confirmed": True}
        self.reject("delegate")
        self.reject("delegate", task=task, topics=["open"])
        self.reject("delegate", task=task, proof=proof)
        self.reject("delegate", task=task, history=[])
        self.reject("plan", task=task, topics=["open"])
        self.reject("disconnect", task=task)
        for effort in (None, True, "max", ["medium"]):
            self.reject("delegate", task=task, effort=effort)
        for invalid in (
            None,
            [],
            {"role": "planner", "brief": "Plan the rollout"},
            {**task, "confirmed": False},
            {**task, "confirmed": 1},
            {**task, "confirmed": "true"},
            {**task, "role": "admin"},
            {**task, "role": ["planner"]},
            {**task, "brief": " not trimmed"},
            {**task, "brief": "é" * 1001},
            {**task, "context": "additional information"},
        ):
            self.reject("delegate", task=invalid)
        self.api.assert_called_once()

    def test_delegate_sends_only_the_confirmed_brief_and_fixed_role(self):
        self.connect()
        brief = "Review the pilot.\nFour of ten users reported delays."
        text = "## Evidence\n- Four reports.\n## Next step\n- Check reporting coverage."
        self.api.return_value = answer("codex", json.dumps({"answer": text}))
        for role, options in (
            ("planner", {}),
            ("reviewer", {"effort": "high"}),
            ("researcher", {"effort": "medium"}),
            ("analyst", {"effort": "low"}),
        ):
            self.api.reset_mock()
            task = {"role": role, "brief": brief, "confirmed": True}
            result = self.request("delegate", task=task, **options)
            self.assertEqual(result, {"status": "completed", "answer": text})
            self.api.assert_called_once()
            provider, key, body = self.api.call_args.args
            self.assertEqual((provider, key), ("codex", "simulated-access"))
            self.assertEqual(
                set(body),
                {"model", "input", "reasoning", "instructions", "text", "stream", "store"},
            )
            self.assertEqual(body["model"], b.connector.MODELS["codex"][1])
            self.assertEqual(body["input"], [{"role": "user", "content": brief}])
            self.assertEqual(body["reasoning"], {"effort": options.get("effort", "medium")})
            self.assertEqual(
                body["instructions"], b.delegation.INSTRUCTIONS + b.delegation.ROLES[role]
            )
            self.assertTrue(body["stream"])
            self.assertFalse(body["store"])
            fmt = body["text"]["format"]
            self.assertTrue(fmt["strict"])
            self.assertEqual(fmt["schema"]["required"], ["answer"])
            self.assertFalse(fmt["schema"]["additionalProperties"])
            for field in ("origin", "account", "nonce", "binding"):
                self.assertNotIn(self.frame[field], json.dumps(body))
        for value in ("reported delays", "reporting coverage"):
            self.assertNotIn(value, self.logs.getvalue())
            for path in self.directory.rglob("*.json"):
                self.assertNotIn(value, path.read_text())

    def test_unknown_state_and_denied_consent_never_exchange_a_code(self):
        self.prepare()
        self.assertEqual(
            self.callback(state="unknown", code="simulated-code", client_id="issued"), (400, None)
        )
        status, location = self.callback(
            error="access_denied", error_description="simulated-detail"
        )
        self.assertEqual(status, 303)
        self.assertEqual(
            location, ORIGIN + "/admin/#manager-return=" + self.frame["nonce"] + ".cancel"
        )
        self.assertEqual(self.callback(code="simulated-code", client_id="issued"), (400, None))
        self.reject("connect", proof="f" * 64)
        self.redeem.assert_not_called()
        self.assertNotIn("simulated-", self.logs.getvalue())

    def test_callback_is_single_use_and_exchange_requires_matching_tab_and_proof(self):
        proof = self.authorize()
        self.assertEqual(self.callback(code="simulated-code", client_id="issued"), (400, None))
        self.reject("prepare")
        self.reject("connect", proof=None)
        self.reject("connect", proof="0" * 64)
        self.reject("connect", proof=proof, account="d" * 64)
        self.reject("connect", proof=proof, binding="e" * 32)
        self.reject("connect", proof=proof, nonce=str(uuid.uuid4()))
        self.reject("connect", proof=proof, origin="https://localhost:8443")
        self.redeem.assert_not_called()
        self.assertEqual(
            self.request("connect", proof=proof), {"status": "connected", "first": True}
        )
        self.redeem.assert_called_once()

    def test_reset_discards_returned_code(self):
        proof = self.authorize()
        self.reject("disconnect", nonce=str(uuid.uuid4()))
        self.assertEqual(self.request("disconnect"), {"status": "disconnected"})
        self.reject("connect", proof=proof)
        self.redeem.assert_not_called()
        self.revoke.assert_not_called()

    def test_pending_consent_receipt_and_session_expire(self):
        self.prepare()
        with patch.object(b, "time") as clock:
            clock.monotonic.return_value = time.monotonic() + b.SIGN_IN_SECONDS + 1
            self.assertEqual(self.callback(code="simulated-code", client_id="issued"), (400, None))
            self.broker.expire()
        self.frame.update(nonce=str(uuid.uuid4()), binding="d" * 32)
        proof = self.authorize()
        with patch.object(b, "time") as clock:
            clock.monotonic.return_value = time.monotonic() + 61
            self.reject("connect", proof=proof)
        self.redeem.assert_not_called()
        self.frame.update(nonce=str(uuid.uuid4()), binding="e" * 32)
        self.connect()
        with patch.object(b, "time") as clock:
            clock.monotonic.return_value = time.monotonic() + b.SESSION_SECONDS + 1
            self.reject("plan", topics=["open"])
        self.api.assert_called_once()
        self.revoke.assert_called_once_with("/revoke", "issued", grant())

    def test_failed_model_check_revokes_grant_without_saving_registration(self):
        self.api.side_effect = PermissionError("simulated-error")
        proof = self.authorize()
        self.reject("connect", proof=proof)
        self.reject("connect", proof=proof)
        self.reject("plan", topics=["open"])
        self.redeem.assert_called_once()
        self.revoke.assert_called_once_with("/revoke", "issued", grant())
        self.assertFalse(list(self.directory.rglob("panel-*.json")))

    def test_changed_identity_is_revoked_before_model_check(self):
        self.connect()
        self.request("disconnect")
        self.frame.update(nonce=str(uuid.uuid4()), binding="d" * 32)
        self.identity.return_value = "d" * 64
        self.reject("connect", proof=self.authorize())
        self.assertEqual(self.revoke.call_count, 2)
        self.api.assert_called_once()


if __name__ == "__main__":
    unittest.main()
