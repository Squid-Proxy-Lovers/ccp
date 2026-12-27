# Cephalopod Coordination Protocol
# Copyright (C) 2026 Squid Proxy Lovers
# SPDX-License-Identifier: AGPL-3.0-or-later

from __future__ import annotations

import json
import os
import shutil
import sqlite3
import subprocess
import sys
import time
from contextlib import closing
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from fastmcp import FastMCP

SERVER_NAME = "ccp"
PACKAGE_DIR = Path(__file__).resolve().parent
REPO_ROOT = PACKAGE_DIR.parents[2]
SERVER_DIR = REPO_ROOT / "crates" / "server"
MCP_DIR = REPO_ROOT / "mcp"
DEFAULT_CLIENT_MANIFEST = REPO_ROOT / "Cargo.toml"
DEFAULT_CLIENT_BINARY = REPO_ROOT / "target" / "release" / "client"
DEFAULT_SERVER_MANIFEST = REPO_ROOT / "Cargo.toml"
DEFAULT_SERVER_BINARY = REPO_ROOT / "target" / "release" / "server"
ENROLLMENTS_DIR_NAME = "enrollments"
SERVER_RUNTIME_DIR_NAME = "servers"
SERVER_RUNTIME_METADATA_NAME = "runtime.json"

mcp = FastMCP(
    "ccp",
    instructions=(
        "CCP is your shared memory. Use it to store and retrieve context that persists "
        "across conversations and is shared with other agents in the same session.\n\n"
        "Before starting work, search CCP for existing context with find_entries or "
        "search_context. When you learn something useful, write it with add_entry or "
        "append_entry so other agents can find it.\n\n"
        "Data is organized as: session > shelf > book > entry. Shelves group topics "
        "(e.g. 'research', 'logs'). Books group related entries within a shelf "
        "(e.g. 'findings', 'errors'). Entries hold the actual content.\n\n"
        "Read the ccp://help resource for a full guide on how to use CCP effectively."
    ),
)


class CCPClientError(RuntimeError):
    """Raised when the Rust CCP client returns a non-zero exit status."""


class CCPServerError(RuntimeError):
    """Raised when managed CCP server lifecycle operations fail."""


class CCPPermissionError(RuntimeError):
    """Raised when an operation requires elevated access."""


def _require_server_admin() -> None:
    """Gate for server management operations. Blocks if no server binary is configured."""
    if not os.environ.get("CCP_SERVER_BIN") and not DEFAULT_SERVER_BINARY.exists():
        raise CCPPermissionError(
            "server management is not available in client-only mode; "
            "install with 'bash install.sh' (full install) to enable it"
        )


@dataclass(frozen=True)
class LocalCommand:
    argv: list[str]
    description: str


def _resolve_client_command() -> LocalCommand:
    configured_binary = os.environ.get("CCP_CLIENT_BIN")
    if configured_binary:
        return LocalCommand([configured_binary], f"binary:{configured_binary}")

    if DEFAULT_CLIENT_BINARY.exists():
        return LocalCommand(
            [str(DEFAULT_CLIENT_BINARY)],
            f"binary:{DEFAULT_CLIENT_BINARY}",
        )

    cargo = shutil.which("cargo")
    if cargo and DEFAULT_CLIENT_MANIFEST.exists():
        return LocalCommand(
            [
                cargo,
                "run",
                "--quiet",
                "--manifest-path",
                str(DEFAULT_CLIENT_MANIFEST),
                "--bin",
                "client",
                "--",
            ],
            f"cargo:{DEFAULT_CLIENT_MANIFEST}",
        )

    raise CCPClientError(
        "unable to resolve the CCP client binary; set CCP_CLIENT_BIN or build crates/client"
    )


def _resolve_server_command() -> LocalCommand:
    configured_binary = os.environ.get("CCP_SERVER_BIN")
    if configured_binary:
        return LocalCommand([configured_binary], f"binary:{configured_binary}")

    if DEFAULT_SERVER_BINARY.exists():
        return LocalCommand(
            [str(DEFAULT_SERVER_BINARY)],
            f"binary:{DEFAULT_SERVER_BINARY}",
        )

    cargo = shutil.which("cargo")
    if cargo and DEFAULT_SERVER_MANIFEST.exists():
        return LocalCommand(
            [
                cargo,
                "run",
                "--quiet",
                "--manifest-path",
                str(DEFAULT_SERVER_MANIFEST),
                "--bin",
                "server",
                "--",
            ],
            f"cargo:{DEFAULT_SERVER_MANIFEST}",
        )

    raise CCPServerError(
        "unable to resolve the CCP server binary; set CCP_SERVER_BIN or build crates/server"
    )


def _run_client(*args: str, env_overrides: dict[str, str] | None = None) -> str:
    command = _resolve_client_command()
    env = os.environ.copy()
    if env_overrides:
        env.update(env_overrides)
    # Execute trusted local command argv without a shell; tool text stays in arguments.
    process = subprocess.run(  # noqa: S603
        [*command.argv, *args],
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    if process.returncode != 0:
        detail = (process.stderr or process.stdout).strip() or "unknown client failure"
        raise CCPClientError(detail)
    return process.stdout.strip()


def _client_home() -> Path:
    # Match storage::client_home_dir, including HOME precedence on Windows.
    override = os.environ.get("CCP_CLIENT_HOME")
    if override is not None:
        return Path(override)
    home = os.environ.get("HOME")
    if home is None and sys.platform == "win32":
        home = os.environ.get("USERPROFILE")
    if home is None:
        raise CCPClientError("Unable to determine client home directory. Set CCP_CLIENT_HOME")
    return Path(home) / ".ccp-client"


def _server_home() -> Path:
    override = os.environ.get("CCP_SERVER_HOME")
    return Path(override) if override is not None else Path.home() / ".ccp-mcp"


def _enrollments_dir() -> Path:
    return _client_home() / ENROLLMENTS_DIR_NAME


def _server_runtime_root() -> Path:
    return _server_home() / SERVER_RUNTIME_DIR_NAME


def _utc_now() -> str:
    return datetime.now(timezone.utc).isoformat().replace("+00:00", "Z")


def _current_unix_timestamp() -> int:
    return int(time.time())


def _cert_warning_window_seconds() -> int:
    # Match the native client's u64 parser and zero fallback, even after a successful write.
    value = os.environ.get("CCP_CERT_WARNING_WINDOW_SECONDS", "")
    digits = value.removeprefix("+").lstrip("0")
    if len(digits) > 20 or not digits.isascii() or not digits.isdecimal():
        return 0
    seconds = int(digits)
    return seconds if seconds < (1 << 64) else 0


def _cert_warning_for_expiry(expires_at: int | None) -> str | None:
    if not expires_at:
        return None
    now = _current_unix_timestamp()
    if now >= expires_at:
        return (
            f"client certificate expired at unix={expires_at}; "
            "request a new enrollment token and re-enroll"
        )
    warning_window = _cert_warning_window_seconds()
    if warning_window <= 0:
        return None
    if expires_at - now <= warning_window:
        return (
            f"client certificate expires soon at unix={expires_at}; "
            "request a new enrollment token before it expires"
        )
    return None


def _pid_is_running(pid: int | None) -> bool:
    if pid is None or pid <= 0:
        return False
    try:
        waited_pid, _ = os.waitpid(pid, os.WNOHANG)
        if waited_pid == pid:
            return False
    except ChildProcessError:
        pass
    try:
        os.kill(pid, 0)
    except OSError:
        return False
    return True


def _load_runtime_auth_info(record: dict[str, Any]) -> dict[str, Any]:
    data_dir = Path(record["data_dir"])
    db_path = data_dir / "ccp.sqlite3"
    if not db_path.exists():
        return {}

    session_id = _query_session_id(db_path, record["session_name"])
    if session_id is None:
        return {}

    auth_base_url = str(record["auth_base_url"]).rstrip("/")
    info: dict[str, Any] = {
        "session_id": session_id,
        "auth_redeem_url": f"{auth_base_url}/auth/redeem",
    }
    return info


def _query_session_id(db_path: Path, session_name: str) -> int | None:
    with closing(sqlite3.connect(db_path)) as connection:
        row = connection.execute(
            "SELECT id FROM sessions WHERE name = ?",
            (session_name,),
        ).fetchone()
    return int(row[0]) if row else None


def _load_runtime_record(path: Path) -> dict[str, Any] | None:
    if not path.exists():
        return None
    record: dict[str, Any] = json.loads(path.read_text(encoding="utf-8"))
    return record


def _write_runtime_record(path: Path, record: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(record, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def _refresh_runtime_record(stored: dict[str, Any], persist: bool = True) -> dict[str, Any]:
    record = dict(stored)
    pid = record.get("pid")
    is_running = _pid_is_running(pid if isinstance(pid, int) else None)
    if not is_running and record.get("status") == "running":
        record["status"] = "stopped"
        record.setdefault("stopped_at", _utc_now())

    auth_info = _load_runtime_auth_info(record)
    record["is_running"] = is_running
    if auth_info:
        record.update(auth_info)
    if persist and (record != stored or "initial_tokens" in stored):
        persisted = dict(record)
        persisted.pop("initial_tokens", None)
        _write_runtime_record(Path(record["metadata_path"]), persisted)
    return record


def _describe_runtime_record(record: dict[str, Any]) -> dict[str, Any]:
    refreshed = _refresh_runtime_record(record)
    return {
        "session_name": refreshed["session_name"],
        "session_slug": refreshed["session_slug"],
        "pid": refreshed.get("pid"),
        "status": refreshed.get("status", "unknown"),
        "is_running": refreshed.get("is_running", False),
        "started_at": refreshed.get("started_at"),
        "stopped_at": refreshed.get("stopped_at"),
        "auth_port": refreshed["auth_port"],
        "mtls_port": refreshed["mtls_port"],
        "auth_base_url": refreshed["auth_base_url"],
        "auth_redeem_url": refreshed.get("auth_redeem_url"),
        "mtls_base_url": refreshed["mtls_base_url"],
        "session_id": refreshed.get("session_id"),
        "token_policy": {
            "one_time": False,
            "mode": "multi_use_until_expiry",
            "default_ttl_seconds": int(os.environ.get("CCP_ENROLLMENT_TOKEN_TTL_SECONDS", "3600")),
        },
        "cert_policy": {
            "client_cert_ttl_seconds": int(
                os.environ.get("CCP_CLIENT_CERT_TTL_SECONDS", str(3650 * 24 * 60 * 60))
            ),
            "warning_window_seconds": _cert_warning_window_seconds(),
            "ca_ttl_days": int(os.environ.get("CCP_CA_CERT_TTL_DAYS", "3650")),
        },
        "runtime_dir": refreshed["runtime_dir"],
        "data_dir": refreshed["data_dir"],
        "log_path": refreshed["log_path"],
        "metadata_path": refreshed["metadata_path"],
    }


def _list_runtime_records() -> list[dict[str, Any]]:
    root = _server_runtime_root()
    if not root.exists():
        return []

    records: list[dict[str, Any]] = []
    for child in sorted(root.iterdir()):
        if not child.is_dir():
            continue
        record = _load_runtime_record(child / SERVER_RUNTIME_METADATA_NAME)
        if record is None:
            continue
        records.append(_describe_runtime_record(record))
    return records


def _filter_records(records: list[dict[str, Any]], filter_text: str | None) -> list[dict[str, Any]]:
    if not filter_text:
        return records
    needle = filter_text.lower()
    return [record for record in records if needle in json.dumps(record, sort_keys=True).lower()]


def _load_session_summaries() -> list[dict[str, Any]]:
    enrollments_dir = _enrollments_dir()
    if not enrollments_dir.exists():
        return []

    grouped: dict[tuple[str, int, str], dict[str, Any]] = {}
    for child in sorted(enrollments_dir.iterdir()):
        if not child.is_dir():
            continue
        metadata_path = child / "metadata.json"
        if not metadata_path.exists():
            continue
        metadata = json.loads(metadata_path.read_text(encoding="utf-8"))
        key = (
            metadata["session_name"],
            int(metadata["session_id"]),
            metadata["mtls_endpoint"],
        )
        summary = grouped.setdefault(
            key,
            {
                "session_name": metadata["session_name"],
                "session_id": int(metadata["session_id"]),
                "access": [],
                "cert_count": 0,
                "endpoint": metadata["mtls_endpoint"],
                "session_description": metadata.get("session_description", ""),
                "owner": metadata.get("owner", ""),
                "labels": metadata.get("labels", []),
                "visibility": metadata.get("visibility", "private"),
                "purpose": metadata.get("purpose", ""),
                "latest_client_cert_expires_at": int(metadata.get("client_cert_expires_at", 0)),
                "cert_warning": _cert_warning_for_expiry(
                    int(metadata.get("client_cert_expires_at", 0))
                ),
            },
        )
        if metadata["access"] not in summary["access"]:
            summary["access"].append(metadata["access"])
            summary["access"].sort()
        summary["cert_count"] += 1
        expires_at = int(metadata.get("client_cert_expires_at", 0))
        if expires_at >= int(summary.get("latest_client_cert_expires_at", 0)):
            summary["latest_client_cert_expires_at"] = expires_at
            summary["cert_warning"] = _cert_warning_for_expiry(expires_at)

    return list(grouped.values())


def _session_target(session: str, endpoint: str | None) -> tuple[list[str], str | None]:
    # Check before spawning even when CCP_CLIENT_BIN points to an older client.
    # Capture the warning now so a later enrollment cannot change a write receipt.
    matches = [
        summary
        for summary in _load_session_summaries()
        if session in {summary["session_name"], str(summary["session_id"])}
        and (endpoint is None or endpoint == summary["endpoint"])
    ]
    if len({summary["endpoint"] for summary in matches}) > 1:
        raise CCPClientError(
            "ambiguous session matches multiple servers. Pass the exact endpoint from sessions"
        )
    if endpoint is not None and not matches:
        raise CCPClientError("no saved enrollment for this session at the requested endpoint")
    flags = [f"--endpoint={endpoint}"] if endpoint is not None else []
    for summary in matches:
        warning = summary.get("cert_warning")
        if isinstance(warning, str) and warning:
            return flags, warning
    return flags, None


def _run_client_json(
    command: str,
    session: str,
    endpoint: str | None,
    *values: str,
    options: list[str] | None = None,
    env_overrides: dict[str, str] | None = None,
) -> Any:
    flags, warning = _session_target(session, endpoint)
    # Keep positional tool inputs separate from routing options.
    output = _run_client(
        command, *flags, *(options or []), "--", session, *values, env_overrides=env_overrides
    )
    data = json.loads(output) if output else {}
    if isinstance(data, dict) and warning:
        data["ccp_certificate_warning"] = warning
    return data


def _location_options(shelf: str | None, book: str | None) -> list[str]:
    options = []
    if shelf is not None:
        options.append(f"--shelf={shelf}")
    if book is not None:
        options.append(f"--book={book}")
    return options


def _parse_enroll_output(output: str) -> dict[str, Any]:
    result: dict[str, Any] = {"message": output}
    for line in output.splitlines():
        stripped = line.strip()
        if stripped.startswith("Saved enrollment for session '"):
            result["summary"] = stripped
        elif stripped.startswith("Stored at "):
            result["stored_at"] = stripped.removeprefix("Stored at ").strip()
        elif stripped.startswith("Client certificate expires at unix="):
            result["client_cert_expires_at"] = int(
                stripped.removeprefix("Client certificate expires at unix=").strip()
            )
    return result


@mcp.tool()
def server_status() -> dict[str, Any]:
    """Return the resolved CCP client command and key local paths."""

    client_command = _resolve_client_command()
    server_command = _resolve_server_command()
    saved_sessions = _load_session_summaries()
    managed = _list_runtime_records()
    return {
        "server_name": SERVER_NAME,
        "client_command": client_command.argv,
        "client_resolution": client_command.description,
        "server_command": server_command.argv,
        "server_resolution": server_command.description,
        "client_home": str(_client_home()),
        "server_home": str(_server_home()),
        "repo_root": str(REPO_ROOT),
        "server_dir": str(SERVER_DIR),
        "mcp_dir": str(MCP_DIR),
        "saved_sessions": saved_sessions,
        "managed_sessions": managed,
        "managed_servers": managed,
    }


@mcp.tool()
def enroll(token: str, redeem_url: str | None = None) -> dict[str, Any]:
    """Redeem a CCP enrollment token and save the resulting enrollment material locally."""

    if redeem_url is None:
        servers = running_servers()
        if len(servers) != 1:
            raise CCPClientError(
                "redeem_url is required unless exactly one managed server is running"
            )
        redeem_url = servers[0].get("auth_redeem_url")
    if not redeem_url:
        raise CCPClientError("missing auth_redeem_url for enrollment")
    return _parse_enroll_output(_run_client("enroll", "--redeem-url", redeem_url, "--token", token))


@mcp.tool()
def sessions(filter_text: str | None = None) -> list[dict[str, Any]]:
    """List sessions discoverable from saved CCP enrollments."""

    return _filter_records(_load_session_summaries(), filter_text)


def running_servers() -> list[dict[str, Any]]:
    """List CCP server processes managed by this MCP bridge."""
    _require_server_admin()

    return _list_runtime_records()


@mcp.tool()
def list_entries(session: str, endpoint: str | None = None) -> list[dict[str, Any]]:
    """List message entries for a session, including shelf and book metadata."""

    data = _run_client_json("list", session, endpoint)
    if isinstance(data, list):
        return data
    raise CCPClientError("client returned a non-list payload for list")


@mcp.tool()
def find_entries(session: str, query: str, endpoint: str | None = None) -> list[dict[str, Any]]:
    """Search entry names and descriptions for keywords."""

    data = _run_client_json("search-entries", session, endpoint, query)
    if isinstance(data, list):
        return data
    raise CCPClientError("client returned a non-list payload for search-entries")


@mcp.tool()
def find_shelves(session: str, query: str, endpoint: str | None = None) -> list[dict[str, Any]]:
    """Search shelf names and descriptions for keywords."""

    data = _run_client_json("search-shelves", session, endpoint, query)
    if isinstance(data, list):
        return data
    raise CCPClientError("client returned a non-list payload for search-shelves")


@mcp.tool()
def find_books(session: str, query: str, endpoint: str | None = None) -> list[dict[str, Any]]:
    """Search book names and descriptions for keywords."""

    data = _run_client_json("search-books", session, endpoint, query)
    if isinstance(data, list):
        return data
    raise CCPClientError("client returned a non-list payload for search-books")


@mcp.tool()
def search_context(session: str, query: str, endpoint: str | None = None) -> list[dict[str, Any]]:
    """Search entry context for keywords and return snippets."""

    data = _run_client_json("search-context", session, endpoint, query)
    if isinstance(data, list):
        return data
    raise CCPClientError("client returned a non-list payload for search-context")


@mcp.tool()
def search_deleted_entries(
    session: str, query: str = "", endpoint: str | None = None
) -> list[dict[str, Any]]:
    """Search deleted entries by name and description, or list them all with an empty query."""

    data = _run_client_json("search-deleted", session, endpoint, *([query] if query else []))
    if isinstance(data, list):
        return data
    raise CCPClientError("client returned a non-list payload for search-deleted")


@mcp.tool()
def get_entry(
    session: str,
    entry_name: str,
    shelf_name: str | None = None,
    book_name: str | None = None,
    endpoint: str | None = None,
) -> dict[str, Any]:
    """Fetch a full message entry, including context, by session and chapter path."""

    data = _run_client_json(
        "get", session, endpoint, entry_name, options=_location_options(shelf_name, book_name)
    )
    if isinstance(data, dict):
        return data
    raise CCPClientError("client returned a non-object payload for get")


@mcp.tool()
def add_shelf(
    session: str, shelf_name: str, shelf_description: str, endpoint: str | None = None
) -> dict[str, Any]:
    """Create or describe a shelf in a session using a read_write enrollment."""

    data = _run_client_json("add-shelf", session, endpoint, shelf_name, shelf_description)
    if isinstance(data, dict):
        return data
    raise CCPClientError("client returned a non-object payload for add-shelf")


@mcp.tool()
def add_book(
    session: str,
    shelf_name: str,
    book_name: str,
    book_description: str,
    endpoint: str | None = None,
) -> dict[str, Any]:
    """Create or describe a book in an existing shelf using a read_write enrollment."""

    data = _run_client_json(
        "add-book",
        session,
        endpoint,
        book_name,
        book_description,
        options=[f"--shelf={shelf_name}"],
    )
    if isinstance(data, dict):
        return data
    raise CCPClientError("client returned a non-object payload for add-book")


# PLR0913: each parameter is part of the published MCP tool schema.
@mcp.tool()
def add_entry(  # noqa: PLR0913
    session: str,
    shelf_name: str,
    book_name: str,
    entry_name: str,
    entry_description: str,
    entry_data: str,
    labels: list[str] | None = None,
    endpoint: str | None = None,
) -> dict[str, Any]:
    """Create a new entry in an existing shelf/book using a read_write enrollment."""

    options = _location_options(shelf_name, book_name)
    if labels:
        options.append(f"--labels={','.join(labels)}")
    data = _run_client_json(
        "add-entry", session, endpoint, entry_name, entry_description, entry_data, options=options
    )
    if isinstance(data, dict):
        return data
    raise CCPClientError("client returned a non-object payload for add-entry")


# PLR0913: each parameter is part of the published MCP tool schema.
@mcp.tool()
def append_entry(  # noqa: PLR0913
    session: str,
    entry_name: str,
    content: str,
    agent_name: str | None = None,
    host_name: str | None = None,
    reason: str | None = None,
    shelf_name: str | None = None,
    book_name: str | None = None,
    endpoint: str | None = None,
) -> dict[str, Any]:
    """Append content to an existing chapter using a read_write enrollment."""

    env_overrides = {
        key: value
        for key, value in {
            "CCP_AGENT_NAME": agent_name,
            "CCP_AGENT_HOST": host_name,
            "CCP_APPEND_REASON": reason,
        }.items()
        if value is not None
    }
    data = _run_client_json(
        "append",
        session,
        endpoint,
        entry_name,
        content,
        options=_location_options(shelf_name, book_name),
        env_overrides=env_overrides or None,
    )
    if isinstance(data, dict):
        return data
    raise CCPClientError("client returned a non-object payload for append")


@mcp.tool()
def get_history(
    session: str,
    entry_name: str,
    shelf_name: str | None = None,
    book_name: str | None = None,
    endpoint: str | None = None,
) -> list[dict[str, Any]]:
    """Return the append history for a specific chapter."""

    data = _run_client_json(
        "history", session, endpoint, entry_name, options=_location_options(shelf_name, book_name)
    )
    if isinstance(data, list):
        return data
    raise CCPClientError("client returned a non-list payload for history")


# PLR0913: each parameter is part of the published MCP tool schema.
@mcp.tool()
def export_bundle(  # noqa: PLR0913
    session: str,
    output_path: str | None = None,
    shelf: str | None = None,
    book: str | None = None,
    entries: list[str] | None = None,
    no_history: bool = False,
    endpoint: str | None = None,
) -> dict[str, Any]:
    """Export a session, shelf, book, or named entries as a JSON bundle.

    Scope is determined by which filters are provided:
    - no filters: full session export
    - shelf only: all entries in that shelf
    - shelf + book: all entries in that book
    - shelf + book + entries: specific named entries
    """

    flags, warning = _session_target(session, endpoint)
    options = _location_options(shelf, book)
    if entries:
        options.extend(f"--entry={entry}" for entry in entries)
    if no_history:
        options.append("--no-history")
    if output_path is not None:
        options.append(f"--output={output_path}")
    output = _run_client("export", *flags, *options, "--", session)
    result = {"written_path": output} if output_path is not None else json.loads(output)
    if not isinstance(result, dict):
        raise CCPClientError("client returned a non-object payload for export")
    if warning:
        result["ccp_certificate_warning"] = warning
    return result


@mcp.tool()
def server_health(session: str) -> dict[str, Any]:
    """Get health status of a CCP server session.

    Returns server status, active session count, issued/revoked certificates,
    database path, journal path, and certificate expiry information.
    """
    server_cmd = _resolve_server_command()
    try:
        # Execute the resolved local server argv without a shell.
        output = subprocess.run(  # noqa: S603
            [*server_cmd.argv, "health", session],
            capture_output=True,
            text=True,
            timeout=5,
            check=True,
        ).stdout
        data = json.loads(output)
        if isinstance(data, dict):
            return data
        raise CCPServerError("server health returned non-object payload")
    except subprocess.CalledProcessError as e:
        raise CCPServerError(f"server health check failed: {e.stderr}") from e
    except json.JSONDecodeError as e:
        raise CCPServerError(f"failed to parse server health response: {e}") from e


@mcp.tool()
def brief_me(session: str, endpoint: str | None = None) -> dict[str, Any]:
    """Get a quick overview of a session in one call.

    Returns session structure (shelves, books, entry counts), the 10 most
    recently updated entries, and the most common labels. Use this when
    starting work on a session to understand what's already there.
    """

    data = _run_client_json("brief-me", session, endpoint)
    if isinstance(data, dict):
        return data
    raise CCPClientError("client returned a non-object payload for brief-me")


# PLR0913: each parameter is part of the published MCP tool schema.
@mcp.tool()
def get_entry_at(  # noqa: PLR0913
    session: str,
    entry_name: str,
    at_timestamp: str,
    shelf_name: str | None = None,
    book_name: str | None = None,
    endpoint: str | None = None,
) -> dict[str, Any]:
    """Get an entry's content as it was at a specific point in time.

    Reconstructs the entry by replaying appends up to the given timestamp.
    Useful for understanding what was known at a particular moment.
    """

    options = _location_options(shelf_name or None, book_name or None)
    options.append(f"--at={at_timestamp}")
    data = _run_client_json("get-entry-at", session, endpoint, entry_name, options=options)
    if isinstance(data, dict):
        return data
    raise CCPClientError("client returned a non-object payload for get-entry-at")


@mcp.resource("ccp://sessions")
def sessions_resource() -> str:
    """Enrolled sessions available to this client."""

    # FastMCP 2.x turns a decorated tool into a FunctionTool, not a callable.
    return json.dumps(_load_session_summaries(), indent=2, sort_keys=True)


@mcp.resource("ccp://help")
def help_resource() -> str:
    """How to use CCP effectively."""

    return """# CCP Quick Reference

## What is CCP?

CCP is shared persistent storage for AI agents. Multiple agents enrolled in
the same session can read and write structured data over authenticated
connections. Everything is persisted and searchable.

## Data model

  Session > Shelf > Book > Entry

- Shelves group broad topics (e.g. "research", "logs", "shared-context")
- Books group related entries within a shelf (e.g. "findings", "api-notes")
- Entries hold the actual content, which you can append to over time
- Every append is tracked with who wrote it and when

## Choosing a server

Use sessions to look up the exact mTLS endpoint. If a session name or ID
matches multiple servers, pass the intended endpoint in the endpoint argument
to each client-backed session tool.

## Workflow

1. Search before writing. Use find_entries or search_context to check if
   someone already wrote about what you're working on.
2. Write what you learn. When you discover something useful, create an entry
   or append to an existing one. Be specific in the description and use
   labels so other agents can find it.
3. Organize by topic. Put related work in the same shelf/book. Don't dump
   everything into the default shelf.

## Available tools

### Reading
- list_entries: see everything in the session
- get_entry: read a specific entry's full content
- get_history: see who appended what and when
- export_bundle: dump entries as JSON

### Searching
- find_entries: search by name, description, and labels
- find_shelves / find_books: search the organizational structure
- search_context: full-text search inside entry content
- search_deleted_entries: find archived deleted entries

### Writing
- add_shelf: create a new shelf for a topic
- add_book: create a new book inside a shelf
- add_entry: create a new entry with content
- append_entry: add content to an existing entry

### Session
- enroll: join a session with a token
- sessions: list your enrolled sessions
- brief_me: get a quick overview of a session (structure, recent entries, common labels)
- server_health: check server status

### Time travel
- get_entry_at: read an entry's content as it was at a specific timestamp

## Tips

- Start with brief_me when working on a session you haven't touched in a while.

- Use descriptive entry names. "day1-findings" is better than "notes".
- Use labels. They make find_entries much more useful.
- Append rather than creating new entries when adding to an existing topic.
- Search before you write. Duplicate entries waste everyone's context.
- Put the reason in your append metadata so the history is useful later.

## What you can't do through MCP

Delete, restore, import, and certificate operations are CLI-only for safety.
Ask a human to run those through ccp-client if needed.
"""


def main() -> None:
    mcp.run()


if __name__ == "__main__":
    main()
