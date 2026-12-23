# Swarm chat and revision comparisons

Open a workspace and choose **Swarm chat**. The overview shows connected agents,
pending messages and open work. **Message agents** opens the same delivery
form as **Live agents**. Both features work without an AI provider.

With inference connected, choose Opus 5.6 (default), Sonnet or Haiku for each
question. Ask about a blocker or select **Draft an update**. Choose **Use as
message**, pick a recipient and review the editable text. Only **Send message**
or a confirmed **Send broadcast** queues delivery. A retry uses the same
operation ID. Broadcast membership is evaluated at delivery. Existing workspace
permissions and archive rules apply.

Each question sends up to four previous exchanges and a fresh snapshot to the
provider. This includes agent names, presence, reported tasks, pending counts,
groups, task titles, details, outcomes and handoffs. The worker limits the
snapshot to 64 agents, 48 tasks and 24 groups with per-field and byte limits.
Review confidential task details before enabling inference. The worker does
not fetch inbox bodies, context entries, credentials or repository files.
Treat generated output as a suggestion. CCP stores the conversation in memory
in the current view. **New chat** or leaving the view clears it. Provider
retention policies apply independently.

## Configure an optional worker

The server defaults to local summaries and messaging. On Unix, set
`CCP_CHAT_DIR` to the absolute path of a private socket directory accessible
to the server. Run [the Python worker](../tools/ccp_swarm_chat.py) separately
with Python 3.10 or later, in an empty working directory. Give the worker write
access to the directory and the CCP process group access to the socket.
A setgid directory owned by the worker and the server group with mode `2750`
works. Mount the directory read-only inside a server container. Keep the
worker and provider credentials outside the server container and source tree.

For Claude Code, run the worker as the person who signed in. On a server
with multiple people, restrict each worker to the operator's CCP principal
UUID, which stays the same across key rotations.

```sh
python3 /opt/ccp/tools/ccp_swarm_chat.py --directory /run/ccp-chat \
  --principal "$CCP_OPERATOR_UUID" --claude /absolute/path/to/claude
```

On a **single-operator instance** where every WebUI login belongs to the
same person, that person can use their Claude Code login across their
instance and workspace keys. This also covers new logins. Each request
still uses the current CCP session's own workspace permissions.

```sh
python3 /opt/ccp/tools/ccp_swarm_chat.py --directory /run/ccp-chat \
  --single-operator --claude /absolute/path/to/claude
```

Before giving another person a login, stop this worker, remove
`single-operator.sock` and use per-principal workers or the Messages API.
The two Claude Code scope flags are mutually exclusive.

The CLI runs in print and safe modes with tools, MCP, slash commands and
session persistence disabled. It uses its own local login. See the
[Claude Code hosting terms](https://code.claude.com/docs/en/legal-and-compliance)
before configuring access for multiple people.

For shared inference, supply `ANTHROPIC_API_KEY` through the worker's service
environment and omit both personal flags. This mode calls the Messages API
directly. All authorized workspace administrators can incur API charges.
A shared `messages-api.sock` takes precedence over `single-operator.sock`,
which takes precedence over a personal socket.

```sh
python3 /opt/ccp/tools/ccp_swarm_chat.py --directory /run/ccp-chat
```

Supervise each worker separately. Stop the service and remove its socket when
disabling the integration. The browser-only `POST /api/v1/admin/swarm-chat`
requires a session, same-origin CSRF proof and workspace read access. An empty
`turns` array checks configuration without starting inference. The server checks
authorization again after inference. Provider errors return no raw worker logs.
No database migration is required.

## Compare revisions

In **Context**, open an entry, expand **Revision history** and select **± Diff**.
The left line number belongs to the previous revision and the right to the
selected one. Revision 1 starts from empty content. Description and label
changes appear separately. Comparisons read saved snapshots, including across
history pages, and leave editor drafts unchanged. Large replacements use
block counts. After 500 rows, open the individual revisions for the full text.
