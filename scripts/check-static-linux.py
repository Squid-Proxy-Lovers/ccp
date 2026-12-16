# Copyright (C) 2026 Squid Proxy Lovers
# SPDX-License-Identifier: AGPL-3.0-or-later

"""Reject Linux release binaries that require a loader, shared libraries or glibc."""

import argparse
import os
import re
import subprocess


def check_binary(path: str) -> None:
    try:
        result = subprocess.run(  # noqa: S603 -- Fixed arguments and no shell.
            ["readelf", "-W", "-l", "-d", "--dyn-syms", "-V", "--", path],  # noqa: S607 -- GNU readelf on the runner.
            capture_output=True,
            text=True,
            env={**os.environ, "LC_ALL": "C"},
            check=False,
        )
    except OSError as error:
        raise SystemExit(f"{path}: cannot run readelf: {error}") from error

    # GNU readelf can warn about an incomplete inspection and still exit zero.
    if result.returncode or result.stderr.strip():
        detail = result.stderr.strip() or f"exit status {result.returncode}"
        raise SystemExit(f"{path}: readelf failed: {detail}")
    if not re.search(r"^\s*LOAD\s", result.stdout, re.MULTILINE):
        raise SystemExit(f"{path}: readelf found no loadable segments")
    for marker in ("INTERP", "(NEEDED)", "GLIBC_"):
        if marker in result.stdout:
            raise SystemExit(f"{path}: unexpected {marker} in static Linux binary")
    print(f"{path}: static Linux binary")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binaries", nargs="+")
    for binary in parser.parse_args().binaries:
        check_binary(binary)
