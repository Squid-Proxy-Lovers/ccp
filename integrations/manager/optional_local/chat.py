# SPDX-License-Identifier: AGPL-3.0-or-later
r"""Optional CPU chat for one trusted Unix account. Run separately from CCP.

On a Linux host with Python 3.10+, CMake and a C++ compiler, create a private
directory outside any served path. In that directory prepare the runtime and
the official Qwen2.5-1.5B-Instruct Q4_K_M file. Review the model license first.

    umask 077
    python3 -m venv runtime
    CMAKE_BUILD_PARALLEL_LEVEL=5 runtime/bin/python -m pip install \
        --no-binary llama-cpp-python llama-cpp-python==0.3.19
    curl -q -fL -o model.gguf https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/91cad51170dc346986eccefdc2dd33a9da36ead9/qwen2.5-1.5b-instruct-q4_k_m.gguf
    echo '6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e  model.gguf' | sha256sum -c -

After the checksum passes, start from that same mode-0700 directory as the CCP
user. Supply a trusted absolute path to this script and the lifetime in seconds.

    env -i PATH=/usr/bin:/bin HOME="$PWD" OPENBLAS_NUM_THREADS=1 \
        OMP_NUM_THREADS=5 runtime/bin/python -I /path/to/chat.py 3600

The socket is $PWD/chat.sock. All processes of this user are trusted. One
request per connection, terminated by shutdown(SHUT_WR). Questions, recent
messages and aggregate facts stay in process memory. Set CCP_MANAGER_CHAT_MODEL
to Qwen2.5 1.5B Instruct on the CCP server to identify this model in the panel. No accounts, inference
services, tools or chat log. Up to six history items are included, truncated
to 400 characters each. A prompt over 2304 tokens or an incomplete generation
returns unavailable. The model can invent details, counts and permissions.
Filtering catches common action claims but cannot ensure factual accuracy.
Treat replies as untrusted display text. Check the panel before acting and
never use these replies for authorization or execution.

Unit checks require only Python. From the script directory run
python3 -m unittest discover -s . -p test_chat.py
"""

import fcntl
import json
import os
import re
import resource
import signal
import socket
import stat
import sys
import time
from contextlib import suppress
from pathlib import Path

SOCKET = Path("chat.sock")
INSTRUCTIONS = """You are CCP Manager, a read-only assistant. CCP stands for Cephalopod Coordination Platform.
CCP gives collaborating agents a shared place to keep notes. Each workspace contains shelves
of books, each holding entries. You only help users understand CCP.
Give {brief}friendly answers in plain text. No code, links, commands, or HTML.
The user has a role in CCP. You have no role or permissions. You cannot act for the user.
{visibility} Never invent names, actions or facts.
Never ask for credentials. Never say you can perform or have performed any task.
For requests to change things, explain what the user can do using CCP's controls.
Manager shortcuts: Summary, Open invitations, New shelf (if allowed), New workspace (instance admin).
Only an unrestricted workspace owner can manage permissions in Clients & access, then Team.
To invite a client if permitted, go to Clients & access, Invitations, then Invite client.

Examples:
User: Create a shelf for me.
Assistant: I can't make changes in chat. If you have access, choose New shelf in Manager.
User: How do I change permissions?
Assistant: Only an unrestricted workspace owner can change permissions. Use Clients & access, then Team.
User: How do I give access?
Assistant: If you have permission, go to Clients & access, choose Invitations, then Invite client.
User: Who are my admins?
Assistant: I can't see names. A workspace owner can check Team under Clients & access.
"""
WORKSPACE_EXAMPLES = """User: Which invitations are pending?
Assistant: I can only see counts. Choose Open invitations in Manager to inspect invitations.
User: What can you do?
Assistant: I can answer questions about your workspace summary and explain the CCP controls.

Use ONLY these latest facts. Each number is a count. These permissions belong to the user:
"""


def field(value, limit=2000):
    if not isinstance(value, str) or not value.strip() or len(value) > limit:
        raise ValueError
    # Prevent text from introducing special ChatML tokens.
    return value.replace("<|", "< |")


def instructions(context):
    # Only the server supplies context. A second line carries its fixed style instruction.
    summary, _, style = context.partition("\n")
    if summary.startswith("Role: "):
        visibility = "You can see only the counts and permissions below."
        # Put the value before the noun, especially in "0 credentials expiring within 7 days".
        facts = re.sub(r"([A-Za-z][^.:]*): (\d+)\.", r"\2 \1.", summary)
        details = WORKSPACE_EXAMPLES + facts
    else:
        visibility = "You cannot see the user's workspace, role, counts or permissions."
        details = "\n" + summary + " Say you cannot see these details if asked."
    system = INSTRUCTIONS.format(brief="" if style else "brief, ", visibility=visibility) + details
    return system + "\n" + style if style else system


def prompt(request):
    keys = {"operation", "context", "history", "question"}
    if not isinstance(request, dict) or set(request) != keys:
        raise ValueError
    history = request["history"]
    if request["operation"] != "chat" or not isinstance(history, list) or len(history) > 6:
        raise ValueError
    context = field(request["context"], 1024)
    if not context.isascii():
        raise ValueError
    messages = [("system", instructions(context))]
    for entry in history:
        if not isinstance(entry, dict) or set(entry) != {"role", "content"}:
            raise ValueError
        if entry["role"] not in ("user", "assistant"):
            raise ValueError
        messages.append((entry["role"], field(entry["content"])[:400]))
    messages.append(("user", field(request["question"])))
    return (
        "".join(f"<|im_start|>{role}\n{content}<|im_end|>\n" for role, content in messages)
        + "<|im_start|>assistant\n"
    )


def plain_text(text):
    answer = text.strip()
    if not answer or len(answer) > 2000 or any(c in answer for c in "<>{}`"):
        raise ValueError
    if any(not (c.isprintable() or c == "\n") for c in answer):
        raise ValueError
    if re.search(r"https?://|www\.|\]\(", answer, re.I):
        raise ValueError
    # A text filter helps with common claims. No reply is ever an executable command.
    if re.search(
        r"\b(created|added|updated|deleted|changed|removed|sent|invited|revoked|granted|"
        r"enabled|disabled|done|completed|successfully)\b"
        r"|\b(i|we)( can| will| shall|'ll|’ll| could| am able to) (only )?"
        r"(?!explain|answer|help|guide|see|describe|tell|show|suggest|summarize)"
        r"|\b(i am|i'm|i’m) (an? |the |your )?(workspace |instance )?(admin|owner)",
        answer,
        re.I,
    ):
        return "I can explain the workspace summary. Use the CCP panel to review or make changes."
    return answer


def generate(model, text):
    tokens = model.tokenize(text.encode(), add_bos=False, special=True)
    if len(tokens) > 2304:
        raise ValueError
    model.reset()
    result = model.create_completion(
        tokens, max_tokens=180, temperature=0, stop=["<|im_end|>", "<|im_start|>"]
    )["choices"][0]
    if result["finish_reason"] != "stop":
        raise ValueError
    return result["text"]


def exchange(client, model):
    data = bytearray()
    deadline = time.monotonic() + 3
    try:
        while len(data) <= 32768:
            client.settimeout(max(0, deadline - time.monotonic()))
            chunk = client.recv(32769 - len(data))
            if not chunk:
                break
            data.extend(chunk)
        else:
            raise ValueError
        text = prompt(json.loads(data.decode("utf-8")))
        answer = plain_text(generate(model, text))
        response = json.dumps({"status": "answered", "answer": answer}, ensure_ascii=False).encode()
        if len(response) > 12288:
            raise ValueError
    except (ValueError, TypeError, LookupError, RuntimeError, OSError, OverflowError):
        response = b'{"status":"unavailable"}'
    client.settimeout(1)
    client.sendall(response)
    client.shutdown(socket.SHUT_WR)


def stop(*_):
    raise SystemExit


def serve(seconds):
    from llama_cpp import Llama

    os.umask(0o077)
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    directory = os.open(".", os.O_RDONLY | os.O_DIRECTORY)
    info = os.fstat(directory)
    if info.st_uid != os.geteuid() or stat.S_IMODE(info.st_mode) != 0o700:
        raise SystemExit("Run in a private directory with mode 0700.")
    fcntl.flock(directory, fcntl.LOCK_EX | fcntl.LOCK_NB)
    signal.signal(signal.SIGALRM, stop)
    signal.signal(signal.SIGTERM, stop)
    signal.alarm(seconds)
    model = Llama(
        model_path="model.gguf",
        n_gpu_layers=0,
        n_threads=5,
        n_threads_batch=5,
        n_ctx=2560,
        n_batch=512,
        verbose=False,
    )
    with socket.socket(socket.AF_UNIX) as listener:
        if SOCKET.is_socket():
            SOCKET.unlink()
        listener.bind(str(SOCKET))
        try:
            SOCKET.chmod(0o600)
            listener.listen(2)
            while True:
                client, _ = listener.accept()
                with client, suppress(OSError):
                    exchange(client, model)
        finally:
            SOCKET.unlink(missing_ok=True)


if __name__ == "__main__":
    if len(sys.argv) != 2 or not sys.argv[1].isdigit() or not 1 <= int(sys.argv[1]) <= 86400:
        raise SystemExit("Specify a lifetime of 1 to 86400 seconds.")
    serve(int(sys.argv[1]))
