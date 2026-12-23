# SPDX-License-Identifier: AGPL-3.0-or-later
"""Simulate the entire login and classifier without credentials or a network."""

import io
import json
import os
import stat
import sys
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest.mock import MagicMock, Mock, patch
from urllib.parse import parse_qs, urlsplit

import chatgpt_login as login
import connector
from test_connector import answer, send


def discovery():
    return {
        "issuer": login.ISSUER,
        "authorization_endpoint": login.ISSUER + login.AUTHORIZE,
        "token_endpoint": login.ISSUER + login.EXCHANGE,
        "jwks_uri": login.ISSUER + login.JWKS,
        "revocation_endpoint": login.ISSUER + "/revoke",
    }


def grant():
    return {
        "access_token": "simulated-access",
        "refresh_token": "simulated-refresh",
        "id_token": "simulated-id",
        "scope": login.SCOPE,
        "token_type": "Bearer",
        "expires_in": 3600,
    }


def completed(text='{"plan":"invitations"}'):
    value = {"type": "response.completed", "response": answer("codex", text)}
    return b"event: response.completed\ndata: " + json.dumps(value).encode() + b"\n\n"


class SessionTests(unittest.TestCase):
    def setUp(self):
        self.stdout = io.StringIO()
        capture = redirect_stdout(self.stdout)
        capture.__enter__()
        self.addCleanup(capture.__exit__, None, None, None)
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.directory = Path(directory.name)
        self.jwt = Mock()
        self.jwt.PyJWTError = ValueError
        self.jwt.get_unverified_header.return_value = {"alg": "RS256", "kid": "signing-key"}
        self.jwt.decode.return_value = {"nonce": "nonce", "sub": "person", "aud": "issued"}
        modules = patch.dict(sys.modules, {"jwt": self.jwt})
        modules.start()
        self.addCleanup(modules.stop)
        self.replace("builtins.input", return_value="work")
        self.replace("chatgpt_login.signal.alarm")
        self.replace("chatgpt_login.secrets.token_urlsafe", return_value="nonce")
        self.socket = self.replace("chatgpt_login.socket.socket")
        self.listener = self.socket.return_value.__enter__.return_value
        self.listener.getsockname.return_value = ("127.0.0.1", 4444)
        self.peer = MagicMock()
        self.listener.accept.return_value = self.peer, None
        self.auth = self.replace("chatgpt_login.auth_request")
        self.https = self.replace("connector.http.client.HTTPSConnection")
        self.response = self.https.return_value.getresponse.return_value.__enter__.return_value
        self.response.status = 200
        self.prepare()

    def replace(self, target, **kwargs):
        mock = patch(target, **kwargs)
        self.addCleanup(mock.stop)
        return mock.start()

    def prepare(self, query="code=simulated-code&state=nonce&client_id=issued"):
        request = f"GET /auth/callback?{query} HTTP/1.1\r\nHost: 127.0.0.1:4444\r\n\r\n"
        self.peer.makefile.return_value.__enter__.return_value = io.BytesIO(request.encode())
        self.grant = grant()
        keys = {"keys": [{"kty": "RSA", "kid": "signing-key"}]}
        self.auth.side_effect = [discovery(), self.grant, keys, None]

    def test_browser_consent_is_bound_to_issuer_registration_and_private_host(self):
        with login.sign_in(self.directory) as access:
            self.assertEqual(access, "simulated-access")
        self.listener.bind.assert_called_once_with(("127.0.0.1", 0))
        url = next(
            line for line in self.stdout.getvalue().splitlines() if line.startswith("https:")
        )
        query = parse_qs(urlsplit(url).query)
        self.assertEqual(query["client_id"], [login.NEW_CLIENT])
        self.assertEqual(query["agent_name_hint"], ["CCP Manager"])
        self.assertIn("chatgpt.tokens.use.direct", query["scope"][0].split())
        self.assertEqual(query["code_challenge_method"], ["S256"])
        self.assertNotIn("code_verifier", query)
        path, exchange = self.auth.call_args_list[1].args
        self.assertEqual(path, login.EXCHANGE)
        self.assertEqual(exchange["redirect_uri"], query["redirect_uri"][0])
        self.assertEqual(exchange["client_id"], "issued")
        self.assertEqual(exchange["code"], "simulated-code")
        self.assertEqual(self.jwt.decode.call_args.kwargs["issuer"], login.ISSUER)
        self.assertEqual(self.jwt.decode.call_args.kwargs["audience"], "issued")
        self.assertEqual(self.jwt.decode.call_args.kwargs["algorithms"], ["RS256"])
        self.auth.assert_called_with(
            "/revoke",
            {
                "token": "simulated-refresh",
                "client_id": "issued",
                "token_type_hint": "refresh_token",
            },
        )
        self.assertEqual(self.grant, {})
        records = list((self.directory / "chatgpt").iterdir())
        self.assertEqual(len(records), 2)
        for path in records:
            self.assertEqual(stat.S_IMODE(path.stat().st_mode), 0o600)
            self.assertNotRegex(path.read_text(), "simulated|person")
        self.assertNotIn("simulated", self.stdout.getvalue())
        self.prepare("code=simulated-code&state=nonce")
        with login.sign_in(self.directory):
            pass
        url = [line for line in self.stdout.getvalue().splitlines() if line.startswith("https:")][
            -1
        ]
        repeat = parse_qs(urlsplit(url).query)
        self.assertEqual(repeat["ext_agent_host_id"], query["ext_agent_host_id"])
        self.assertEqual(repeat["client_id"], ["issued"])
        self.assertNotIn("agent_name_hint", repeat)
        self.https.assert_not_called()

    def test_wrong_state_denial_missing_registration_and_duplicates_stop_before_exchange(self):
        for query in (
            "state=wrong&code=c&client_id=issued",
            "state=nonce&error=access_denied&code=c&client_id=issued",
            "state=nonce&code=c",
            "state=nonce&state=nonce&code=c&client_id=issued",
            "state=nonce&code=c&client_id=dynamic_agent_client",
        ):
            self.prepare(query)
            self.auth.reset_mock()
            with self.assertRaises(PermissionError), login.sign_in(self.directory):
                self.fail("Consent failed")
            self.auth.assert_called_once_with("/.well-known/openid-configuration")
        self.assertFalse((self.directory / "chatgpt/account-work.json").exists())
        self.https.assert_not_called()

    def test_bad_identity_scope_or_changed_user_never_reuses_a_session(self):
        with login.sign_in(self.directory):
            pass
        for invalid in ("scope", "nonce", "subject", "signature", "expiry"):
            self.prepare()
            self.jwt.decode.side_effect = None
            self.jwt.decode.return_value = {"nonce": "nonce", "sub": "person", "aud": "issued"}
            if invalid == "scope":
                self.grant["scope"] = "openid"
            elif invalid == "expiry":
                self.grant["expires_in"] = 1
            elif invalid == "signature":
                self.jwt.decode.side_effect = ValueError
            elif invalid == "nonce":
                self.jwt.decode.return_value["nonce"] = "wrong"
            else:
                self.jwt.decode.return_value["sub"] = "other"
            with self.assertRaises(PermissionError), login.sign_in(self.directory):
                self.fail("Invalid credentials accepted")
            self.assertEqual(self.auth.call_args.args[0], "/revoke")
            self.assertEqual(self.grant, {})
        with self.assertRaises(PermissionError):
            login.callback("/auth/callback?state=s&code=c&client_id=other", "s", "issued")
        self.https.assert_not_called()

    def test_interrupted_session_still_attempts_revocation_and_warns_on_failure(self):
        self.auth.side_effect = [
            discovery(),
            self.grant,
            {"keys": [{"kty": "RSA", "kid": "signing-key"}]},
            OSError("private"),
            OSError("private"),
        ]
        with (
            patch("chatgpt_login.time.sleep"),
            self.assertRaises(KeyboardInterrupt),
            login.sign_in(self.directory),
        ):
            raise KeyboardInterrupt
        self.assertEqual(self.auth.call_count, 5)
        self.assertEqual(self.grant, {})
        self.assertIn("Remote sign-out unconfirmed", self.stdout.getvalue())
        self.assertNotIn("private", self.stdout.getvalue().splitlines()[-1])

    def test_pairing_prefix_and_logout_are_bound_to_terminal_mode(self):
        code = "a" * 32
        with self.assertRaises(SystemExit):
            connector.chatgpt_session(self.directory, code)
        self.auth.assert_not_called()
        with (
            patch("connector.sys.stdin"),
            patch("connector.sys.stdout"),
            patch("connector.signal.signal"),
            patch("connector.serve") as serve,
        ):
            connector.chatgpt_session(self.directory, "chatgpt-" + code)
        path, session = serve.call_args.args
        self.assertEqual(path, self.directory / code)
        self.assertIsInstance(session, connector.ChatGPT)
        self.assertIsNone(session.key)
        self.assertEqual(self.auth.call_args.args[0], "/revoke")
        self.assertEqual(self.grant, {})

    def test_callback_timeout_does_not_exchange_or_store_credentials(self):
        self.listener.accept.side_effect = TimeoutError
        with self.assertRaises(TimeoutError), login.sign_in(self.directory):
            self.fail("Unexpected login after timeout")
        self.auth.assert_called_once_with("/.well-known/openid-configuration")
        self.assertFalse((self.directory / "chatgpt/account-work.json").exists())

    def test_untrusted_discovery_or_profile_fails_closed(self):
        self.auth.side_effect = [{**discovery(), "revocation_endpoint": "https://example.com/"}]
        with self.assertRaises(ValueError), login.sign_in(self.directory):
            self.fail("Unexpected discovery")
        self.socket.assert_not_called()
        host = self.directory / "chatgpt/host.json"
        os.chmod(host, 0o644)
        with self.assertRaises(PermissionError):
            login.select_account(self.directory)


class InferenceTests(unittest.TestCase):
    @patch("connector.http.client.HTTPSConnection")
    def test_only_canonical_topics_and_a_fixed_schema_reach_responses(self, https):
        connection = https.return_value
        response = connection.getresponse.return_value.__enter__.return_value
        response.status = 200
        catalog = {"models": [{"slug": "gpt-6.3-astra", "visibility": "list"}]}
        response.read.side_effect = [json.dumps(catalog).encode(), completed()]
        session = connector.ChatGPT("simulated-access")
        self.assertEqual(send(session, "connect"), (True, {"status": "connected"}))
        self.assertEqual(connection.request.call_args.args, ("GET", "/v1/models"))
        topics = ["invitations", "open"]
        self.assertEqual(
            send(session, "plan", topics), (True, {"status": "planned", "plan": "invitations"})
        )
        https.assert_called_with("api.openai.com", timeout=15)
        self.assertEqual(connection.request.call_args.args, ("POST", "/v1/responses"))
        request = connection.request.call_args.kwargs
        self.assertEqual(request["headers"]["Authorization"], "Bearer simulated-access")
        body = json.loads(request["body"])
        self.assertEqual(
            set(body), {"model", "input", "instructions", "text", "stream", "store", "reasoning"}
        )
        self.assertEqual(body["reasoning"], {"effort": "medium"})
        self.assertEqual(body["input"], [{"role": "user", "content": json.dumps(topics)}])
        self.assertEqual(body["model"], "gpt-6.3-astra")
        self.assertEqual(body["instructions"], connector.INSTRUCTIONS)
        self.assertEqual(body["text"]["format"]["schema"], connector.SCHEMA)
        self.assertTrue(body["text"]["format"]["strict"])
        self.assertTrue(body["stream"])
        self.assertFalse(body["store"])
        self.assertEqual(send(session, "disconnect"), (False, {"status": "disconnected"}))
        self.assertIsNone(session.key)
        self.assertEqual(send(session, "connect"), (False, {"status": "unavailable"}))
        self.assertEqual(https.call_count, 2)

    @patch("connector.http.client.HTTPSConnection")
    def test_refusals_tools_malformed_and_incomplete_streams_fail_closed(self, https):
        response = https.return_value.getresponse.return_value.__enter__.return_value
        response.status = 200
        session = connector.ChatGPT("simulated-access")
        response.read.return_value = b'{"models":[]}'
        self.assertEqual(send(session, "connect"), (False, {"status": "denied"}))
        session.connected = True
        unavailable = False, {"status": "unavailable"}
        self.assertEqual(send(session, "plan", ["sensitive"]), unavailable)
        self.assertEqual(https.call_count, 1)
        for data in (
            b'data: {"type":"response.output_text.delta","delta":"private"}\n',
            b'data: {"type":"response.failed"}\n' + completed(),
            b'data: {"type":"response.output_item.added","item":{"type":"tool_call"}}\n'
            + completed(),
            completed('{"plan":"overview","target":"private"}'),
            completed('{"plan":"unknown","plan":"workspaces"}'),
            completed() + completed(),
            b" " * 65537,
        ):
            response.read.return_value = data
            count = https.call_count
            self.assertEqual(send(session, "plan", ["open"]), unavailable)
            self.assertEqual(https.call_count, count + 1)
        response.status = 401
        self.assertEqual(send(session, "plan", ["open"]), (False, {"status": "denied"}))


if __name__ == "__main__":
    unittest.main()
