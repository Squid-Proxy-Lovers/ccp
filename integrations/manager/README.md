# Optional panel Manager

Manager is off by default. Leave `CCP_MANAGER` unset to keep the normal panel. The server reads it at startup.

## Local use

Set `CCP_MANAGER=local` on the CCP server and restart it. No additional service, provider, credentials or database changes are needed. This mode works on the normal HTTPS panel hosts, including Windows.

Sign into CCP as usual. Tab to **Open Manager** in the top right and press Enter. Manager opens on the right. Choose **Workspace overview** or **Workspaces** for current counts. Select the name at the top to check the scope and permissions. On wide screens you can work beside it. On smaller screens it opens over the page. Enter sends a message, Shift+Enter adds a line, and Escape closes the panel. Shortcuts stay local, including while paired. Without a model, local mode answers a fixed set of task requests and suggests available actions for other messages.

- With a workspace key, ask “Which invitations are still open?” Manager filters the same 16-row pages as Access, using the current issuer, closure, expiry, revocation and usage flags. Use **Next page** even if none are open on this page. Group, role and ID suffix identify invitations without exposing links.
- A workspace key with effective `create_shelf` on an active workspace can add one named, empty shelf.
- With an instance key, the workspace summary shows aggregate counts for up to 100 workspaces. Opening a workspace gives read-only overview counts. Invitation inventory and shelf creation require that workspace's key.
- In **Workspaces**, an instance operator can ask “Help me set up a workspace for design reviews.” Supply a workspace name and new owner name. Creation gives the new owner full access and a non-expiring key. Close Manager to save the key shown once in Workspaces.

**Review change** freezes the names, target and effect. **Cancel** discards the proposal. Only the explicit confirmation sends a create request. A lost reply can mean the server committed. Refresh Workspaces or Context and check before starting another creation. If an owner key was lost, use the existing host owner-key recovery procedure. Manager never retries a write or recovers a secret from chat.

## Optional on-host chat

For free-form questions, run the separate CPU model adapter on a trusted Linux host. The [adapter setup](optional_local/chat.py) includes the model download, checksum and startup command. Use a private directory outside the served files. Run the adapter and CCP as the same OS user, with a mode-0700 directory and a mode-0600 socket.

Start the adapter, set `CCP_MANAGER=local` and `CCP_MANAGER_CHAT_SOCKET` to the absolute path of its `chat.sock` file, then start CCP. To turn off chat, unset the socket path and restart CCP. No model download or inference runs during a standard CCP install. The optional adapter uses Qwen2.5-1.5B-Instruct. Set `CCP_MANAGER_CHAT_MODEL="Qwen2.5 1.5B Instruct"` on the CCP host to label this model in the composer. Omit the variable if the model is unknown. This is independent of your external provider's model selection.

On-host chat sends the question, up to six recent conversation messages and a short summary of authorized counts and permissions to the local socket. Keep secrets out of messages. Replies can include formatted text and lists. Check important claims against the workspace. Use the shortcuts for current counts and open invitations. A chat answer cannot perform an action. Creating a shelf or workspace still requires review and confirmation.

Ordinary provider routing uses only the topics shown in the preview. Pairing a provider never sends the local conversation. A delegated task has a separate review step.

## Chat history

Open **Chat history** in the Manager header to search titles and messages, reopen a conversation, rename it, or delete it. **New chat** starts a blank thread. The first message supplies the suggested title. Reopening a chat displays past results without repeating a command, confirming a change or calling a provider. Run a shortcut again for current counts.

CCP saves regular chats on the server, including the text of approved task briefs and replies. Ordinary routed requests store the selected action or topic labels. Saved tool summaries omit invitation identifiers. Unsent drafts, sign-in data and confirmations are excluded. Anyone who shares the same admin key and scope may see its history. Use individual keys and protect the instance database and backups. History is separate across keys, linked accounts, effective access levels and workspaces. A permission change can make an older chat unavailable.

Choose **Temporary chat** in History before writing a message to skip server history. Closing Manager or starting another chat clears the temporary thread. Provider data policies and confirmed workspace writes still apply. Deleting a chat does not delete entries you explicitly saved in a book.

Each scope holds up to 100 chats, with up to 200 messages or 256 KiB per chat. A full history or conflicting change in another tab stops further saves to that thread. No older chats are silently removed. Copy unsaved work before switching and reopen the latest version from History.

The session-only `POST /api/v1/admin/manager/history` endpoint supports `list`, `get`, `append`, `rename` and `delete`. Searches return metadata only. Writes check the expected revision. Workspace deletion also removes the associated history.

## Manager settings and model selection

Open the **Manager settings** gear at the top of the drawer to manage your connection, usage, shortcuts and Enter key. With on-host AI you can also set reply length and turn off workspace context. Changing context clears the history sent to the local model. With context off, the adapter sees only the current question.

Use the picker beside Send to switch between a configured local model and built-in shortcuts. When connected to a provider, choose **Low**, **Medium** or **High** reasoning effort for task selection. Medium is the default. Update the connector or browser sign-in service alongside the server before selecting Low or High. Older connectors reject those requests. Ask “What model are you?” to see the selected model and effort without making a provider call.

Expand a routed task to see the topics shared with the provider. Counts and invitation details come directly from CCP. Select a result heading to collapse its details. Use **Next page** to continue through invitation results.

## Use a workspace template

Sign in with a workspace key that can create shelves, books and entries. Choose **Use a template**, or type a request such as `Set up a code review for the installer`, `Create a research handoff for release planning` or `Use hill climbing to reduce startup time, runs=5`.

1. Check the suggested template and edit its fields. The panel fills these in locally.
2. Choose **Preview template** for a dry run. Expand a book to inspect its starter entries.
3. Choose **Apply template** to create the shelf, books and entries in a single transaction. Open **Context** to browse them. Guidance stays in a draft entry.

The authenticated `POST /api/v1/admin/workspaces/template-preview` and `template-apply` routes use the same built-in manifests as setup. The server renders the plan again and checks the preview, destination and current permissions before applying it. Existing shelves are never overwritten. After an uncertain result, check Context before trying again.

## Delegate a task

Connect ChatGPT, then choose **Delegate task** or type `Delegate a plan for testing the installer on Linux`. After applying a template you can choose **Draft a follow-up task** to start from the fields you supplied.

1. Pick **Planner**, **Reviewer**, **Researcher** or **Analyst**. These are role instructions for the same connected model. Each run works from the text in **Task brief**. It has no repository access, browsing, shell or background worker.
2. Edit the brief. Keep private data, links and credentials out. **Run task** sends the full approved brief and role to ChatGPT and can use plan credits. A cancelled request may still finish at the provider. There is no automatic retry.
3. Choose **Ask a reviewer** to prepare a new brief with the draft. You can edit it before approving another call. The reviewer sees only the submitted text.
4. In an active workspace, choose **Save to book**. Select the shelf and book, edit the entry and choose **Review entry**, then **Confirm save**. This requires permission to create entries. Manager checks the destination again. A provider reply cannot write by itself.

Delegation is available at instance level and in an active workspace with its own workspace key. An instance key inspecting a workspace cannot delegate there. Use **Manager settings** to disconnect. A connection lasts up to 15 minutes and ends in the panel on navigation or reload. Use **Save to book** to share a result with workspace readers. The private conversation is separate.

## Optional provider connection

For a trusted single-operator Unix server with a private terminal, install Python 3.10+ with system HTTPS trust. Use the supplied `connector.py` from this directory. The direct API options work without a provider CLI. Codex CLI pairing requires the native executable. Neither path needs an admin MCP server. The API key modes need only the standard library. ChatGPT plan sign-in additionally needs a private virtual environment and a browser on the connector host.

1. As the Unix user running CCP, create a new private directory outside the data directory and any served path. Use a short absolute path to fit the Unix socket name. For example, run `mkdir -m 700 "$HOME/.ccp-planner"`.
2. Set `CCP_MANAGER` on the server process to the **expanded absolute path** of that directory, then restart CCP. For a shell launch use `export CCP_MANAGER="$HOME/.ccp-planner"` before the normal start command. The path itself stays on the host.
3. For browser sign-in, continue to [Sign in with ChatGPT](#sign-in-with-chatgpt). For other options, select **Connect a provider** beside the sign-in button or in **Manager settings**. For Codex CLI, follow [Codex CLI pairing](#codex-cli-pairing). For API billing, choose **Claude API** or **OpenAI API** and run the corresponding command as the same OS user.

```sh
python3 -I -S connector.py claude "$HOME/.ccp-planner"
python3 -I -S connector.py codex "$HOME/.ccp-planner"
```

4. Enter the code from **your own** Manager tab, then your own provider API key, at the hidden terminal prompts. Keep both private. Use only the private terminal prompt for a provider key. Never put a key in a command argument or in the panel. Never pair with someone else's code. Wait for **Ready**, then press **Connect**. This checks model access via the provider's model lookup. Inference is billed to the provider account.
5. Type a question, check the exact topics beneath it, then send. **Disconnect** ends the connection and clears any unsent provider draft. Open **Manager settings** for connection controls. Ctrl+C in the terminal also stops the connector. Revoke the API key at the provider to invalidate the key itself.

The private connector serves one pairing for up to 15 minutes. Closing the panel clears unsent text, pending reads, proposals and temporary chats. Saved chats remain in History. A connected provider remains selected for the same view until disconnect, expiry, refresh, navigation, session change or a permission change. A dropped tab or interrupted disconnect can leave the separate process waiting until its own timeout. Stop it in the terminal to end it immediately. Cancelling a request discards its result. Already transmitted topics may still be processed and billed. On a failed sign-in, timeout, refusal or malformed response, check the terminal, stop any old process and pair again. Local tasks remain available. There is no automatic resend or provider switch.

### Codex CLI pairing

Choose **Codex CLI** in Manager. On the same trusted Unix host, use a private interactive terminal in this directory. Replace the last argument with the absolute path to your trusted, unmodified executable. Use an unmanaged installation without mandatory extensions or hooks. A launcher script needs its interpreter on `/usr/bin:/bin`.

```sh
python3 -I -S connector.py codex_cli "$HOME/.ccp-planner" /absolute/path/to/codex
```

Paste the complete code from **your own tab**, including the `codex_cli-` prefix.

**Codex CLI** runs [device sign-in](https://developers.openai.com/codex/auth/) in a fresh, private profile. Device login must be enabled for the account. Complete the authorization in your own browser within ten minutes. The CLI owns the profile and its credentials. CCP does not import a preexisting login.

Choose **Connect** after the terminal prints **Ready**. Verification makes a real request using the single topic `overview`, which may be billed. Codex classifies the same limited topics as the API connector. Codex runs an ephemeral, read-only turn with shell, apps and other integrations turned off. The connector accepts only a structured task selection. A CLI with incompatible flags, model access, sign-in method or output format stops the request. Never resolve a setup issue by sharing an existing profile.

**Disconnect** stops the paired connector. Ctrl+C also works. The temporary CLI home is removed on normal shutdown, including handled interruptions. If the host crashes or the process is forcibly killed, the private profile may remain. Remove that profile privately and revoke the authorization with the provider if needed. Disconnecting a pairing does not revoke your provider account.

### Run a scoped CLI read

Append `--skills` to the Codex CLI connector command to opt into the read-only steps from the [administration skills](../../skills/INSTALL.md). Use a separate, least-privileged CCP key in an owner-only file. At the terminal, supply the absolute path to `ccp-client`, verified HTTPS origin, pinned CA file, key file, instance UUID and optional workspace and shelf UUIDs. Verify the displayed target and type **ENABLE**. Leaving the workspace blank restricts the connector to instance reads. A shelf check needs a preselected shelf.

In the panel, choose **Run CLI skill**. Review the command and target. Only **Confirm CLI skill** requests the read. Neither a prompt nor a provider response can run it. The browser's current authority must permit the task and the separate CLI key must authorize the read. The connector refuses a different instance or workspace and checks workspace identity and archive state first.

| Selection | Fixed command after `ccp-client admin` | Terminal result |
| --- | --- | --- |
| Instance | `workspaces` | First page of visible workspaces |
| Workspace | `grants` | First page with active, revoked and disabled counts |
| Workspace | `invitations list` | First page of invitations |
| Instance or workspace | `guidance get` | Board revision |
| Workspace and shelf | `shelves state` | Archive state and revision |

The terminal shows a summary only. The panel receives the completion status. Full command output, key paths, board text and receipts are never provider input. The connector cannot run arbitrary instructions, launch a server or perform administrative writes. Use the existing review and confirmation flow in the panel for changes.

### Sign in with ChatGPT

Open Manager and select **Continue with ChatGPT**. In the OpenAI window, sign in and review the account, workspace and plan permission. Return to Manager. It connects automatically. Open **Manager settings** to see **Using ChatGPT plan**. No terminal, pairing code or API key is needed at sign-in.

The first connection explains plan usage. Review the topics before routing a request or the full brief before delegating a task. Eligible requests use your plan or credits. [Manage usage](https://chatgpt.com/settings/usage) is always available while connected. For ordinary requests, the model chooses a task from the previewed topics. CCP still checks permissions and asks before making changes.

If you close the OpenAI tab early, press **Cancel** in Manager. You can start again immediately. After a cancellation, close any remaining provider tab. A late response cannot connect the cancelled attempt. Select **Disconnect** to end the connection.

#### One-time operator setup

Use this [open-source sign-in flow](https://developers.openai.com/siwc/token-sharing-open-source) only for an eligible, private, single-operator installation. It requires Python 3.10+ on a trusted Unix host. Keep the panel and callback on loopback. Do not publish the callback on a public hostname or use this flow for a shared or paid service.

1. Create the private directory and configure the server as described in steps 1 and 2 of [Optional provider connection](#optional-provider-connection).
2. Run the sign-in service as the same Unix user as CCP. From this directory, prepare its environment once and supervise the final command alongside CCP. Substitute your exact HTTPS panel origin, including any nonstandard port, with no trailing slash.

```bash
python3 -m venv "$HOME/.ccp-manager-venv"
"$HOME/.ccp-manager-venv/bin/python" -I -m pip install 'PyJWT[crypto]==2.15.1'
"$HOME/.ccp-manager-venv/bin/python" -I browser_login.py "$HOME/.ccp-planner" --origin https://127.0.0.1:8443
```

3. Reload the panel. The button appears when the server detects the private `chatgpt.sock` socket and the browser uses HTTPS on `127.0.0.1` or `localhost`. The service rejects a different origin. If another process already owns the socket, stop that process first.

The service binds the [OpenAI callback](https://developers.openai.com/siwc/token-sharing-open-source/sign-in) to an available HTTP port on `127.0.0.1`. When the browser is on another machine, a self-hosted operator must make that loopback port reachable privately at the same address and port, in addition to the panel. Use `--port` to specify a fixed callback port for a private tunnel. The callback must not be publicly routed.

The callback delivers a short-lived receipt back to the initiating tab. CCP rechecks its browser session, workspace and permissions before the service exchanges the authorization code and validates the provider identity. Each registration is bound to the CCP instance, principal and key. Use individual CCP keys. Sign back in with the same ChatGPT account and workspace for that key. The private `chatgpt/` directory stores the installation identifier, client IDs and hashes of verified subjects. Keep it private and unique to this installation.

Tokens stay in service memory. Signing in times out after ten minutes and a connection lasts at most fifteen minutes. Navigation and reload discard the browser link. On disconnect, expiry or orderly shutdown the service attempts revocation and discards credentials. If remote sign-out is unconfirmed, remove CCP Manager in ChatGPT settings. This does not sign you out of Codex CLI.

## Provider support and limits

Provider authentication is independent of CCP authorization. The three direct connections below run without a CLI. The optional Codex CLI mode launches the selected executable in a fresh temporary profile. Neither path imports an existing CLI login or uses ambient API keys.

- **Claude** uses a workspace-scoped Anthropic Developer API key, model read access and [Messages structured outputs](https://platform.claude.com/docs/en/build-with-claude/structured-outputs) with [Claude Sonnet 5.6](https://platform.claude.com/docs/en/models/overview) (`claude-sonnet-5-6`) with [adjustable effort](https://platform.claude.com/docs/en/build-with-claude/effort). Use a key from [Claude Console](https://platform.claude.com/). Organization-wide keys requiring a workspace header are unsupported. [Anthropic's credential rules](https://code.claude.com/docs/en/legal-and-compliance) preclude offering Claude.ai subscription sign-in through this integration.
- **OpenAI API** uses an [OpenAI project API key](https://platform.openai.com/api-keys) with model read and Responses write access. The `codex` connector command sends [structured output requests](https://developers.openai.com/api/docs/guides/structured-outputs) to [GPT-6.3 Astra](https://developers.openai.com/api/docs/models/gpt-6.3-astra) (`gpt-6.3-astra`) at the selected reasoning effort with storage disabled. If this model is unavailable, the request stops.
- **ChatGPT** uses the same GPT-6.3 Astra model, reasoning controls and task schema as the OpenAI API connector. The sign-in service uses the public Responses endpoint with streaming enabled, storage disabled and no tools. The [Codex app-server](https://developers.openai.com/codex/app-server/) supports interactive login and structured output, but [its local tools, MCP and child agents](https://developers.openai.com/siwc/token-sharing-open-source/preview-limitations) extend beyond the classifier's scope. The direct API route does not launch an agent or import existing sessions.

Provider connections require a private owner-only directory and socket and outbound HTTPS to the chosen API. CLI and API key connections also require a terminal with hidden input. ChatGPT sign-in also needs HTTPS to `auth.openai.com`. Shared or untrusted host accounts, remote TCP connectors, proxies, custom model endpoints, pasted subscription tokens, cloud credentials, Windows connector hosts and unattended provider login are unsupported. Keep the OS user and all parent directories trusted. Use local mode if you lack private host access.

## What crosses the boundary

The panel projects a question into a sorted set of allowed topics. For the invitation example, the topics are `invitations, list, open`. CCP receives the provider choice, operation, per-tab nonce, selected workspace ID, topics and non-default plan effort under the normal browser cookie and CSRF checks. The server binds a private socket name to the session, nonce, provider, workspace and current permissions. It rechecks the binding after each exchange. Connector planning frames carry the provider, operation, topics and optional reasoning effort. The browser sign-in broker also checks the origin and session binding. Confirmed CLI reads use a separate frame with an allowlisted read name and server-verified instance and workspace identifiers. The connector uses those IDs locally to check the target.

For classification, the provider receives only previewed topics, effort, fixed instructions and task schema, and ordinary request metadata. The reply selects one allowed action.

The separate ChatGPT-only `delegate` operation requires an explicit confirmation and an empty topics list. It sends the approved brief (up to 2,000 UTF-8 bytes), role instructions, reasoning effort and answer schema. No previous conversation, stored files or workspace details are attached. Text you put in the brief, including a previous answer you approve for review, is shared. Only a text answer up to 6,000 UTF-8 bytes is accepted. Provider data policies apply. Regular chats save the approved brief and reply in CCP. Use a temporary chat to skip this storage.

The optional session field `manager` is `local` or `connector`. Only connector mode enables browser POST `/api/v1/admin/manager` with `prepare`, `connect`, `plan`, `delegate`, `skill` and `disconnect`. No provider operation writes to a workspace. Saving an answer uses the regular confirmed entry creation endpoint. Reads use the existing workspace list, overview and invitation list. Confirmations use the existing `/api/v1/admin/workspaces/create` and `/api/v1/content/shelves/create` contracts, with current server-side authorization and normal audit records.

## Offline checks

Run from the repository root. These checks use simulated providers.

```sh
cargo test --locked -p server --lib workspace_http::browser::manager::
node --test tests/manager_panel.mjs
python3 -m unittest discover -s integrations/manager
python3 -m unittest discover -s integrations/manager/optional_local
```

For the optional rendered test, build the panel with `npm --prefix crates/server/web run build`. Copy `browser.mjs` into a disposable Playwright installation with Chromium available and run `node /path/to/browser.mjs crates/server/web/dist` from the repository root. The script intercepts every browser request.
