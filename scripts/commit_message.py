# Copyright (C) 2026 Squid Proxy Lovers
# SPDX-License-Identifier: AGPL-3.0-or-later

"""Check a commit message or a pull request title on standard input."""

import argparse
import re
import sys

TYPES = ["feat", "fix", "perf", "refactor", "test", "docs", "build", "ci", "chore", "revert"]
SCOPES = ["protocol", "server", "client", "mcp", "tests", "deps", "release", "docker", "ops"]
SUBJECT = re.compile(
    rf"(?:{'|'.join(TYPES)})(?:\((?:{'|'.join(SCOPES)})\))?(?P<breaking>!)?: "
    r"(?P<summary>\S.*)"
)


def check_subject(subject: str) -> bool:
    match = SUBJECT.fullmatch(subject)
    if not match:
        raise ValueError(
            "Use type(scope): summary or type: summary.\n"
            f"Types: {', '.join(TYPES)}\nScopes: {', '.join(SCOPES)}"
        )
    if len(subject) > 72 or subject != subject.rstrip() or subject.endswith("."):
        raise ValueError("Use at most 72 characters and omit trailing whitespace and periods.")
    if match["summary"][0].isupper():
        raise ValueError("Start the summary in lower case.")
    return bool(match["breaking"])


def check_message(message: str) -> None:
    subject, _, body = message.rstrip("\n").partition("\n")
    breaking = check_subject(subject)
    if body and not body.startswith("\n"):
        raise ValueError("Separate the subject and body with a blank line.")
    footers = re.findall(r"^BREAKING CHANGE:", body, re.MULTILINE)
    if not breaking and not footers:
        return
    last_paragraph = body.rsplit("\n\n", 1)[-1].lstrip("\n")
    if (
        not breaking
        or len(footers) != 1
        or not re.match(r"(?:[\w-]+: .*\n)*BREAKING CHANGE: \S", last_paragraph)
    ):
        raise ValueError("Pair ! before the colon with a final BREAKING CHANGE: migration footer.")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--title", action="store_true", help="check only the pull request title")
    args = parser.parse_args()
    message = sys.stdin.read()
    try:
        if args.title:
            check_subject(message.removesuffix("\n"))
        else:
            check_message(message)
    except ValueError as error:
        parser.exit(1, f"{error}\n")


if __name__ == "__main__":
    main()
