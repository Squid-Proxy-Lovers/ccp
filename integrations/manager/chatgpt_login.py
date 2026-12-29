# SPDX-License-Identifier: AGPL-3.0-or-later
"""One interactive ChatGPT plan session for a locally hosted Manager connector."""

import base64
import hashlib
import http.client
import json
import os
import re
import secrets
import signal
import socket
import stat
import sys
import time
import uuid
from contextlib import contextmanager
from urllib.parse import parse_qsl, urlencode, urlsplit

ISSUER = "https://auth.openai.com"
AUTHORIZE = "/api/accounts/authorize"
EXCHANGE = "/api/accounts/oauth/token"
JWKS = "/.well-known/jwks.json"
RESOURCE = "https://api.openai.com/v1"
SCOPE = "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct"
NEW_CLIENT = "dynamic_agent_client"


def auth_request(path, form=None):
    connection = http.client.HTTPSConnection("auth.openai.com", timeout=8)
    try:
        if form is None:
            connection.request("GET", path)
        else:
            headers = {"Content-Type": "application/x-www-form-urlencoded"}
            connection.request("POST", path, body=urlencode(form), headers=headers)
        with connection.getresponse() as response:
            if response.status >= 500:
                raise OSError
            if response.status != 200:
                raise PermissionError
            data = response.read(65537)
            if len(data) > 65536:
                raise ValueError
            return json.loads(data) if data else None
    finally:
        connection.close()


def discover():
    config = auth_request("/.well-known/openid-configuration")
    revoke = urlsplit(config["revocation_endpoint"])
    if (
        config["issuer"] != ISSUER
        or config["authorization_endpoint"] != ISSUER + AUTHORIZE
        or config["token_endpoint"] != ISSUER + EXCHANGE
        or config["jwks_uri"] != ISSUER + JWKS
        or revoke.scheme != "https"
        or revoke.netloc != "auth.openai.com"
        or not re.fullmatch(r"/[a-zA-Z0-9_/-]+", revoke.path)
        or revoke.query
        or revoke.fragment
    ):
        raise ValueError
    return revoke.path


def private_record(path):
    try:
        info = path.lstat()
    except FileNotFoundError:
        return None
    if (
        not stat.S_ISREG(info.st_mode)
        or info.st_uid != os.geteuid()
        or info.st_mode & 0o077
        or info.st_size > 4096
    ):
        raise PermissionError
    return json.loads(path.read_bytes())


def save_record(path, record):
    # New records only. Never replace a different account's registration.
    with path.open("x", encoding="ascii") as stream:
        os.fchmod(stream.fileno(), 0o600)
        json.dump(record, stream)


def registration_directory(directory):
    profile = directory / "chatgpt"
    profile.mkdir(mode=0o700, exist_ok=True)
    info = profile.lstat()
    if not stat.S_ISDIR(info.st_mode) or info.st_uid != os.geteuid() or info.st_mode & 0o077:
        raise PermissionError
    host = profile / "host.json"
    host_id = private_record(host)
    if host_id is None:
        host_id = uuid.uuid4().urn
        save_record(host, host_id)
    if not isinstance(host_id, str):
        raise ValueError
    identifier = uuid.UUID(host_id)
    if identifier.version != 4 or identifier.urn != host_id:
        raise ValueError
    return host_id, profile


def select_account(directory):
    host_id, profile = registration_directory(directory)
    labels = sorted(
        path.stem[8:]
        for path in profile.glob("account-*.json")
        if re.fullmatch(r"account-[a-z0-9_-]{1,32}", path.stem)
    )
    print("Saved ChatGPT registrations:", ", ".join(labels) or "none")
    label = input("Choose a saved label or type a new one (lowercase, 1–32 characters): ")
    if not re.fullmatch(r"[a-z0-9_-]{1,32}", label):
        raise ValueError
    path = profile / f"account-{label}.json"
    return host_id, path, private_record(path)


def authorization_request(host_id, client, redirect):
    state = secrets.token_urlsafe(32)
    nonce = secrets.token_urlsafe(32)
    verifier = secrets.token_urlsafe(64)
    digest = hashlib.sha256(verifier.encode("ascii")).digest()
    params = {
        "client_id": client or NEW_CLIENT,
        "ext_agent_host_id": host_id,
        "response_type": "code",
        "redirect_uri": redirect,
        "scope": SCOPE,
        "resource": RESOURCE,
        "state": state,
        "nonce": nonce,
        "code_challenge_method": "S256",
        "code_challenge": base64.urlsafe_b64encode(digest).decode("ascii").rstrip("="),
    }
    if not client:
        params["agent_name_hint"] = "CCP Manager"
    return ISSUER + AUTHORIZE + "?" + urlencode(params), state, nonce, verifier


def callback(target, state, client):
    path, _, query = target.partition("?")
    pairs = parse_qsl(query, keep_blank_values=True, strict_parsing=True, max_num_fields=16)
    params = dict(pairs)
    if (
        path != "/auth/callback"
        or len(params) != len(pairs)
        or not secrets.compare_digest(params.get("state", ""), state)
        or "error" in params
        or not params.get("code")
    ):
        raise PermissionError
    issued = params.get("client_id", client)
    if (
        not issued
        or issued == NEW_CLIENT
        or not re.fullmatch(r"[A-Za-z0-9_.-]{1,256}", issued)
        or (client is not None and issued != client)
    ):
        raise PermissionError
    return issued, params["code"]


def receive(listener, host, state, client):
    peer, _ = listener.accept()
    with peer, peer.makefile("rb") as stream:
        peer.settimeout(5)
        method, target, version = stream.readline(8192).decode("ascii").split()
        headers = http.client.parse_headers(stream)
        if method != "GET" or version != "HTTP/1.1" or headers.get_all("Host") != [host]:
            raise PermissionError
        result = callback(target, state, client)
        peer.sendall(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\n"
            b"Content-Security-Policy: default-src 'none'\r\nReferrer-Policy: no-referrer\r\n"
            b"Connection: close\r\n\r\nReturn to the CCP Manager terminal to check sign-in."
        )
        return result


def authorize(host_id, client):
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        host = f"127.0.0.1:{listener.getsockname()[1]}"
        redirect = f"http://{host}/auth/callback"
        url, state, nonce, verifier = authorization_request(host_id, client, redirect)
        print("Open this private link on this machine. Never share it.\n" + url, flush=True)
        issued, code = receive(listener, host, state, client)
    return issued, nonce, redeem(issued, code, verifier, redirect)


def redeem(issued, code, verifier, redirect):
    return auth_request(
        EXCHANGE,
        {
            "grant_type": "authorization_code",
            "client_id": issued,
            "code": code,
            "code_verifier": verifier,
            "redirect_uri": redirect,
            "resource": RESOURCE,
        },
    )


def verify_identity(jwt, token, client, nonce):
    """Resolve a single RS256 key from the pinned issuer, never a token-supplied URL."""
    try:
        header = jwt.get_unverified_header(token)
        if header["alg"] != "RS256" or not isinstance(header["kid"], str) or not header["kid"]:
            raise PermissionError
        (key,) = [key for key in auth_request(JWKS)["keys"] if key["kid"] == header["kid"]]
        if (
            key["kty"] != "RSA"
            or key.get("use", "sig") != "sig"
            or key.get("alg", "RS256") != "RS256"
        ):
            raise PermissionError
        claims = jwt.decode(
            token,
            jwt.PyJWK.from_dict(key, algorithm="RS256").key,
            algorithms=["RS256"],
            issuer=ISSUER,
            audience=client,
            options={"require": ["exp", "iat", "iss", "aud", "sub", "nonce"]},
        )
    except jwt.PyJWTError as error:
        raise PermissionError from error
    if (
        not secrets.compare_digest(claims["nonce"], nonce)
        or not isinstance(claims["sub"], str)
        or not claims["sub"].strip()
        or claims.get("azp", client) != client
        or (isinstance(claims["aud"], list) and len(claims["aud"]) > 1 and "azp" not in claims)
    ):
        raise PermissionError
    return hashlib.sha256(claims["sub"].encode("utf-8")).hexdigest()


def validate(jwt, issued, nonce, tokens, account):
    subject = verify_identity(jwt, tokens["id_token"], issued, nonce)
    record = {"client_id": issued, "subject_hash": subject}
    if account is not None and account != record:
        raise PermissionError
    if (
        not isinstance(tokens["scope"], str)
        or not {"chatgpt.tokens.use.direct", "resource.invoke"} <= set(tokens["scope"].split())
        or not isinstance(tokens["token_type"], str)
        or tokens["token_type"].lower() != "bearer"
        or not isinstance(tokens["refresh_token"], str)
        or not tokens["refresh_token"]
        or not re.fullmatch(r"[A-Za-z0-9._~-]+", tokens["access_token"])
        or type(tokens["expires_in"]) is not int
        or tokens["expires_in"] <= 900
    ):
        raise PermissionError
    return record


def sign_out(path, client, tokens):
    """Bound logout separately. Always drop local tokens, even if revocation fails."""
    try:
        signal.alarm(12)
        form = {
            "client_id": client,
            "token_type_hint": "refresh_token",
            "token": tokens["refresh_token"],
        }
        try:
            result = auth_request(path, form)
        except (PermissionError, TimeoutError):
            raise
        except (OSError, http.client.HTTPException):
            time.sleep(0.5)
            result = auth_request(path, form)
        if result is not None:
            raise ValueError
        print("Signed out of CCP Manager.")
    except (OSError, http.client.HTTPException, KeyError, ValueError, TypeError, RecursionError):
        print("Remote sign-out unconfirmed. Disconnect CCP Manager in ChatGPT settings.")
    finally:
        signal.alarm(0)
        tokens.clear()


@contextmanager
def sign_in(directory):
    try:
        import jwt

        jwt.api_jws.PyJWS().get_algorithm_by_name("RS256")
    except (ImportError, AttributeError, NotImplementedError):
        sys.exit("ChatGPT sign-in needs PyJWT[crypto]. See the Manager setup guide.")
    host_id, path, account = select_account(directory)
    client = None if account is None else account["client_id"]
    tokens = None
    signal.alarm(600)
    try:
        revoke = discover()
        issued, nonce, tokens = authorize(host_id, client)
        if not isinstance(tokens, dict):
            raise PermissionError
        record = validate(jwt, issued, nonce, tokens, account)
        if account is None:
            print("Manager uses your ChatGPT plan or credits. Manage usage in ChatGPT settings.")
            input("Press Enter to continue or Ctrl+C to sign out. ")
            save_record(path, record)
        print(f"Using ChatGPT plan ({path.stem[8:]}). https://chatgpt.com/settings/usage")
        signal.alarm(0)
        yield tokens["access_token"]
    finally:
        signal.alarm(0)
        if isinstance(tokens, dict):
            sign_out(revoke, issued, tokens)
