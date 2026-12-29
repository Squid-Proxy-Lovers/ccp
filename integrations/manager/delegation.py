# SPDX-License-Identifier: AGPL-3.0-or-later
"""One confirmed, text-only assignment for a browser-linked ChatGPT account."""

import json
import re

import connector

MAX_STREAM_BYTES = 2 * 1024 * 1024
ROLES = {
    "planner": (
        "As a planner, turn the goal into ordered milestones. Give dependencies, a "
        "concrete deliverable and acceptance check for each, then identify the first step."
    ),
    "reviewer": (
        "As a reviewer, assess the proposal in the brief. Rank findings by impact and "
        "tie each to the supplied evidence. Suggest fixes and verification steps. If only "
        "a scope is provided, produce a review checklist."
    ),
    "researcher": (
        "As a researcher, frame the question, synthesize the supplied evidence, separate "
        "supported claims from gaps and propose sources or checks for further research."
    ),
    "analyst": (
        "As an analyst, compare options against the stated goal. For an experiment, "
        "specify a hypothesis, baseline, first change, measures, confounders and decision rule."
    ),
}
INSTRUCTIONS = (
    "Use only the user's brief. You have no workspace access, history or tools. "
    "Label assumptions and missing information. Never invent sources, results or actions "
    "taken. Give advice only. Never request credentials, issue commands or include links. "
    "Write the answer as concise plain text with short Markdown headings and lists, "
    "under 250 words. Avoid HTML, code and tables. "
)
SCHEMA = {
    "type": "object",
    "properties": {"answer": {"type": "string"}},
    "required": ["answer"],
    "additionalProperties": False,
}

# Mirror the panel server's plain-text checks, including whitespace-split markers.
SENSITIVE = (
    "ccp_",
    "ccp:",
    "://",
    "www.",
    "join#",
    "recover#",
    "/api/v1/",
    "bearer",
    "authorization:",
    "cookie:",
    "csrf",
    "-----begin",
    "password=",
    "password:",
    "token=",
    "token:",
    "secret=",
    "secret:",
    "key=",
    "key:",
    "api_key",
    "api-key",
    "sk-",
    "%2f",
    "%5f",
)


def plain(value, limit):
    if not isinstance(value, str) or not value.strip() or len(value.encode()) > limit:
        raise ValueError
    if re.search(
        r"[<>{}`\x00-\x08\x0b\x0c\x0e-\x1f\x7f-\x9f"
        r"\u200b-\u200f\u202a-\u202e\u2060-\u206f\ufeff]",
        value,
    ):
        raise ValueError
    compact = "".join(value.split()).lower()
    if any(marker in compact for marker in SENSITIVE):
        raise ValueError
    if any(len(word.replace("-", "")) >= 32 for word in re.findall("[a-f0-9-]+", compact)):
        raise ValueError
    return value.strip()


def request(task, effort):
    if not isinstance(task, dict) or set(task) != {"role", "brief", "confirmed"}:
        raise ValueError
    role = task["role"]
    if not isinstance(role, str) or role not in ROLES or task["confirmed"] is not True:
        raise ValueError
    brief = plain(task["brief"], 2000)
    if brief != task["brief"] or effort not in connector.EFFORTS:
        raise ValueError
    return {
        "model": connector.MODELS["codex"][1],
        "store": False,
        "stream": True,
        "reasoning": {"effort": effort},
        "instructions": INSTRUCTIONS + ROLES[role],
        "input": [{"role": "user", "content": brief}],
        "text": {
            "format": {
                "type": "json_schema",
                "name": "assignment",
                "strict": True,
                "schema": SCHEMA,
            }
        },
    }


def parse(result):
    message = connector.response_message(result)
    if message.get("status", "completed") != "completed" or result.get("incomplete_details"):
        raise ValueError
    (block,) = message["content"]
    if block["type"] != "output_text" or block.get("annotations"):
        raise ValueError
    body = json.loads(block["text"], object_pairs_hook=connector.unique_object)
    if not isinstance(body, dict) or set(body) != {"answer"}:
        raise ValueError
    return plain(body["answer"], 6000)


def run(provider, task, effort):
    if not isinstance(provider, connector.ChatGPT) or not provider.connected:
        raise PermissionError
    body = request(task, effort)
    # Streaming includes a JSON event per text delta and repeats the final text.
    result = connector.api("codex", provider.key, body, chatgpt=True, limit=MAX_STREAM_BYTES)
    return {"status": "completed", "answer": parse(result)}
