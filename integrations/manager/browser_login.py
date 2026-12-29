# SPDX-License-Identifier: AGPL-3.0-or-later
"""Local ChatGPT sign-in for a private, single-operator CCP installation."""

import argparse
import http.client
import json
import os
import re
import resource
import secrets
import signal
import socket
import stat
import sys
import threading
import time
import uuid
from contextlib import suppress
from dataclasses import dataclass
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from urllib.parse import parse_qsl, urlsplit

if __name__ == "__main__":
    sys.path.insert(0, str(Path(__file__).resolve().parent))

import chatgpt_login as login
import connector
import delegation

SIGN_IN_SECONDS = 600
SESSION_SECONDS = 900
MAX_PENDING = 16
MAX_REQUEST_BYTES = 8192
FIELDS = {"provider", "operation", "nonce", "binding", "account", "origin", "topics", "proof"}
FAILURES = (OSError, ValueError, KeyError, TypeError, http.client.HTTPException, RecursionError)


@dataclass
class Attempt:
    account: str
    tab: str
    state: str
    nonce: str
    verifier: str
    registration: dict | None
    deadline: float
    receipt: str = ""
    issued: str = ""
    code: str = ""


@dataclass
class Connection:
    account: str
    tab: str
    client_id: str
    tokens: dict
    provider: connector.ChatGPT
    deadline: float

    def delegate(self, task, effort):
        if self.deadline <= time.monotonic():
            raise PermissionError
        result = delegation.run(self.provider, task, effort)
        if self.deadline <= time.monotonic():
            raise PermissionError
        return result

    def close(self, revoke):
        self.provider.key = None
        self.provider.connected = False
        login.sign_out(revoke, self.client_id, self.tokens)


def panel_origin(origin):
    if not re.fullmatch(r"https://(?:127\.0\.0\.1|localhost)(?::[1-9][0-9]{0,4})?", origin):
        raise ValueError("Use the local CCP HTTPS origin without a path.")
    _ = urlsplit(origin).port  # Also checks the port range.
    return origin


class Callback(BaseHTTPRequestHandler):
    def setup(self):
        self.request.settimeout(3)
        super().setup()

    def log_message(self, *_args):
        # The request target contains a short-lived code. Never log it.
        pass

    def do_GET(self):
        broker = self.server.broker
        try:
            if self.headers.get_all("Host") != [broker.host] or len(self.path) > 8192:
                raise ValueError
            fragment = broker.return_from_provider(self.path)
        except FAILURES:
            self.send_response(400)
        else:
            # Only a single-use receipt can return to the configured CCP origin.
            self.send_response(303)
            self.send_header("Location", broker.origin + "/admin/#manager-return=" + fragment)
        self.send_header("Content-Length", "0")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Referrer-Policy", "no-referrer")
        self.send_header("Content-Security-Policy", "default-src 'none'; frame-ancestors 'none'")
        self.end_headers()


class Broker:
    """The local HTTP callback never exchanges a code or starts a session.

    Only a fresh panel POST with the matching binding and tab receipt can do so.
    All credential operations run on the main thread, outside the callback lock.
    """

    def __init__(self, directory, origin, port):
        self.origin = panel_origin(origin)
        info = directory.lstat()
        if not directory.is_absolute() or not stat.S_ISDIR(info.st_mode):
            raise PermissionError
        if info.st_uid != os.geteuid() or info.st_mode & 0o077:
            raise PermissionError
        self.host_id, self.profiles = login.registration_directory(directory)
        self.pending = {}
        self.active = {}
        self.lock = threading.Lock()
        self.revoke = login.discover()
        self.http = HTTPServer(("127.0.0.1", port), Callback)
        self.http.broker = self
        self.host = f"127.0.0.1:{self.http.server_port}"
        self.redirect = f"http://{self.host}/auth/callback"

    def __enter__(self):
        self.worker = threading.Thread(target=self.http.serve_forever, args=(0.1,), daemon=True)
        self.worker.start()
        return self

    def __exit__(self, *_args):
        self.http.shutdown()
        self.http.server_close()
        self.worker.join()
        self.pending.clear()
        while self.active:
            self.active.popitem()[1].close(self.revoke)

    def expire(self):
        now = time.monotonic()
        with self.lock:
            self.pending = {k: a for k, a in self.pending.items() if a.deadline > now}
        for key in list(self.active):
            if self.active[key].deadline <= now:
                self.active.pop(key).close(self.revoke)

    def return_from_provider(self, target):
        path, _, query = target.partition("?")
        pairs = parse_qsl(query, keep_blank_values=True, strict_parsing=True, max_num_fields=16)
        params = dict(pairs)
        if path != "/auth/callback" or len(pairs) != len(params):
            raise ValueError
        with self.lock:
            for key, flow in self.pending.items():
                if not secrets.compare_digest(flow.state, params.get("state", "")):
                    continue
                if flow.deadline <= time.monotonic() or flow.receipt:
                    raise PermissionError
                if "error" in params:
                    del self.pending[key]
                    return flow.tab + ".cancel"
                client = flow.registration["client_id"] if flow.registration else None
                flow.issued, flow.code = login.callback(target, flow.state, client)
                flow.receipt = secrets.token_hex(32)
                flow.deadline = min(flow.deadline, time.monotonic() + 60)
                return flow.tab + "." + flow.receipt
        raise PermissionError

    def prepare(self, key, account, tab):
        record = login.private_record(self.profiles / f"panel-{account}.json")
        client = record["client_id"] if record is not None else None
        url, state, nonce, verifier = login.authorization_request(
            self.host_id, client, self.redirect
        )
        with self.lock:
            if (
                key in self.active
                or key in self.pending
                or len(self.pending) + len(self.active) >= MAX_PENDING
            ):
                raise PermissionError
            self.pending[key] = Attempt(
                account, tab, state, nonce, verifier, record, time.monotonic() + SIGN_IN_SECONDS
            )
        return {"status": "authorize", "url": url}

    def connect(self, key, account, tab, proof):
        import jwt

        with self.lock:
            attempt = self.pending.get(key)
            if not attempt or (attempt.account, attempt.tab) != (account, tab):
                raise PermissionError
            if (
                not secrets.compare_digest(attempt.receipt, proof)
                or attempt.deadline <= time.monotonic()
            ):
                raise PermissionError
            del self.pending[key]
        client_id = attempt.issued
        tokens = login.redeem(client_id, attempt.code, attempt.verifier, self.redirect)
        if not isinstance(tokens, dict):
            raise ValueError
        try:
            record = login.validate(jwt, client_id, attempt.nonce, tokens, attempt.registration)
            provider = connector.ChatGPT(tokens["access_token"])
            provider.verify()
            first = attempt.registration is None
            if first:
                login.save_record(self.profiles / f"panel-{account}.json", record)
            provider.connected = True
            self.active[key] = Connection(
                account, tab, client_id, tokens, provider, time.monotonic() + SESSION_SECONDS
            )
            return {"status": "connected", "first": first}
        finally:
            if key not in self.active:
                login.sign_out(self.revoke, client_id, tokens)

    def validate_binding(self, frame):
        if isinstance(frame, dict) and frame.get("operation") == "delegate":
            if set(frame) not in (FIELDS | {"task"}, FIELDS | {"task", "effort"}):
                raise ValueError
        else:
            connector.validate_fields(frame, FIELDS)
        if frame["provider"] != "chatgpt" or frame["origin"] != self.origin:
            raise PermissionError
        tab, key, account = frame["nonce"], frame["binding"], frame["account"]
        if not re.fullmatch("[0-9a-f]{32}", key) or not re.fullmatch("[0-9a-f]{64}", account):
            raise ValueError
        if not isinstance(tab, str) or str(uuid.UUID(tab)) != tab:
            raise ValueError
        return tab, key, account

    @staticmethod
    def validate_operation(operation, proof, topics):
        if operation == "plan":
            connector.validate_topics(topics)
        elif topics != []:
            raise ValueError
        if operation == "connect":
            if not isinstance(proof, str) or not re.fullmatch("[0-9a-f]{64}", proof):
                raise PermissionError
        elif proof is not None:
            raise ValueError

    def handle(self, frame):
        tab, key, account = self.validate_binding(frame)
        operation, proof, topics = frame["operation"], frame["proof"], frame["topics"]
        self.validate_operation(operation, proof, topics)
        self.expire()
        if operation == "prepare":
            return self.prepare(key, account, tab)
        if operation == "connect":
            return self.connect(key, account, tab, proof)
        if operation == "disconnect":
            with self.lock:
                attempt = self.pending.get(key)
                if attempt:
                    if (attempt.tab, attempt.account) != (tab, account):
                        raise PermissionError
                    del self.pending[key]
                    return {"status": "disconnected"}
        active = self.active.get(key)
        if not active or (active.account, active.tab) != (account, tab):
            raise PermissionError
        if operation == "disconnect":
            self.active.pop(key).close(self.revoke)
            return {"status": "disconnected"}
        if operation == "delegate":
            return active.delegate(frame["task"], frame.get("effort", connector.EFFORT))
        if operation == "plan":
            plan = active.provider.plan(topics, effort=frame.get("effort", connector.EFFORT))
            return {"status": "planned", "plan": plan}
        raise ValueError


def read_frame(stream):
    raw = stream.read(MAX_REQUEST_BYTES + 1)
    if len(raw) > MAX_REQUEST_BYTES:
        raise ValueError
    frame = json.loads(raw, object_pairs_hook=connector.unique_object)
    # Only a confirmed assignment needs room for an escaped, 2,000-byte brief.
    if len(raw) > 2048 and (not isinstance(frame, dict) or frame.get("operation") != "delegate"):
        raise ValueError
    return frame


def exchange(peer, broker):
    peer.settimeout(3)
    try:
        signal.alarm(21)
        with peer.makefile("rb") as stream:
            frame = read_frame(stream)
        result = broker.handle(frame)
    except PermissionError:
        result = {"status": "denied"}
    except FAILURES:
        result = {"status": "unavailable"}
    finally:
        signal.alarm(0)
    with suppress(OSError):
        peer.sendall(json.dumps(result, ensure_ascii=False).encode())


def serve(directory, broker):
    path = directory / "chatgpt.sock"
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as listener:
        listener.bind(str(path))
        try:
            path.chmod(0o600)
            listener.listen(4)
            listener.settimeout(1)
            print("ChatGPT sign-in ready for", broker.origin, flush=True)
            while True:
                broker.expire()
                try:
                    peer, _ = listener.accept()
                except TimeoutError:
                    continue
                with peer:
                    exchange(peer, broker)
        finally:
            path.unlink(missing_ok=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--origin", required=True, type=panel_origin)
    parser.add_argument("--port", type=int, default=0)
    args = parser.parse_args()
    os.umask(0o077)
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    signal.signal(signal.SIGTERM, connector.stop)
    signal.signal(signal.SIGHUP, connector.stop)
    signal.signal(signal.SIGALRM, connector.timeout)
    try:
        import jwt

        jwt.api_jws.PyJWS().get_algorithm_by_name("RS256")
        with Broker(args.directory, args.origin, args.port) as broker:
            serve(args.directory, broker)
    except KeyboardInterrupt:
        pass
    except ImportError:
        sys.exit("Install PyJWT[crypto] in the private connector environment.")
    except FAILURES:
        sys.exit(
            "ChatGPT sign-in unavailable. Check the private directory, listener and OpenAI connectivity."
        )


if __name__ == "__main__":
    main()
