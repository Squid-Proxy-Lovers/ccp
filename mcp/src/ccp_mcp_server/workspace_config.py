# Cephalopod Coordination Protocol
# Copyright (C) 2026 Squid Proxy Lovers
# SPDX-License-Identifier: AGPL-3.0-or-later

"""Explicit host configuration for the workspace-only stdio bridge."""

from __future__ import annotations

import json
import os
import re
import stat
from dataclasses import dataclass
from pathlib import Path
from typing import Any


@dataclass(frozen=True)
class WorkspaceConfig:
    binary: Path
    profiles: dict[str, Path]
    source: Path | None = None


def unique_object(pairs: list[tuple[str, Any]]) -> dict[str, Any]:
    result: dict[str, Any] = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate configuration field")
        result[key] = value
    return result


def _stamp(info: os.stat_result) -> tuple[int, ...]:
    return info.st_dev, info.st_ino, info.st_mode, info.st_size, info.st_mtime_ns, info.st_ctime_ns


def _same_file(path_info: os.stat_result, opened: os.stat_result) -> bool:
    if os.name != "nt":
        return _stamp(path_info) == _stamp(opened)
    # Windows can report creation time for a path and change time for a
    # handle. Compare full timestamps within each API across the read.
    return (
        os.path.samestat(path_info, opened)
        and stat.S_ISREG(opened.st_mode)
        and path_info.st_size == opened.st_size
        and path_info.st_mtime_ns == opened.st_mtime_ns
    )


def _read_config(path: Path) -> bytes:
    limit = 64 * 1024
    info = path.lstat()
    if not stat.S_ISREG(info.st_mode) or info.st_size > limit:
        raise ValueError("workspace configuration must be a bounded regular file")
    if os.name == "posix" and stat.S_IMODE(info.st_mode) & 0o077:
        raise ValueError("workspace configuration must have owner-only permissions")
    # An editor can replace the file between the path check and open. Never
    # accept a different descriptor, a short read, or a concurrent replacement.
    flags = os.O_RDONLY | getattr(os, "O_BINARY", 0)
    if os.name == "posix":
        flags |= os.O_NOFOLLOW | os.O_NONBLOCK
    with os.fdopen(os.open(path, flags), "rb") as stream:
        opened = os.fstat(stream.fileno())
        if not _same_file(info, opened):
            raise ValueError("workspace configuration changed while opening it")
        payload = stream.read(limit + 1)
        if (
            len(payload) != info.st_size
            or _stamp(os.fstat(stream.fileno())) != _stamp(opened)
            or _stamp(path.lstat()) != _stamp(info)
        ):
            raise ValueError("workspace configuration changed while reading it")
    return payload


def load_config(path: Path, binary: Path) -> WorkspaceConfig:
    if not path.is_absolute() or not binary.is_absolute():
        raise ValueError("workspace config and client binary must use absolute paths")
    try:
        data = json.loads(_read_config(path), object_pairs_hook=unique_object)
    except RecursionError:
        raise ValueError("workspace configuration is too deeply nested") from None
    if (
        not isinstance(data, dict)
        or set(data) != {"format", "profiles"}
        or type(data["format"]) is not int
        or data["format"] != 1
    ):
        raise ValueError("unsupported workspace configuration")
    profiles = data["profiles"]
    if not isinstance(profiles, dict) or not 1 <= len(profiles) <= 32:
        raise ValueError("configure between one and 32 workspace profile aliases")
    result: dict[str, Path] = {}
    for alias, directory in profiles.items():
        if (
            not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,63}", alias)
            or not isinstance(directory, str)
            or "\x00" in directory
            or not Path(directory).is_absolute()
        ):
            raise ValueError("profile aliases need simple names and absolute directories")
        # Reject lone surrogate escapes before they reach subprocess encoding.
        directory.encode("utf-8")
        result[alias] = Path(directory)
    if not binary.is_file():
        raise ValueError("configured workspace client binary is missing")
    return WorkspaceConfig(binary, result, path)


def environment_config() -> WorkspaceConfig:
    path = os.environ.get("CCP_WORKSPACE_CONFIG")
    binary = os.environ.get("CCP_CLIENT_BIN")
    if not path or not binary:
        raise ValueError("set CCP_WORKSPACE_CONFIG and CCP_CLIENT_BIN explicitly")
    return load_config(Path(path), Path(binary))


def configured_agent(value: str | None) -> str:
    configured = os.environ.get("CCP_AGENT_NAME")
    if configured and value and configured != value:
        raise ValueError("Use the agent configured for this host")
    name = configured or value or ""
    if not re.fullmatch(r"[A-Za-z0-9_.-]{1,64}", name):
        raise ValueError("Set CCP_AGENT_NAME or pass an agent name of 1-64 letters, digits, . _ -")
    return name
