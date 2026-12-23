# Connect coding agents and custom harnesses

Use `ccp-agents` to connect an enrolled client to a local stdio MCP host.
Each host can join a shared workspace with its own inbox, presence, task board,
group messages, file reservations and content change feed. A shell or SDK can
also call a tool directly. The existing [Codex and Claude Code runners](coordination.md)
remain the only built-in automatic model workers. Adding a host never launches a model.

## Set up a host

Install the workspace client for your server. Install the Python bridge in a
durable virtual environment with Python 3.10 or newer. From this checkout run

```sh
python3 -m venv "$HOME/.local/share/ccp-hosts"
. "$HOME/.local/share/ccp-hosts/bin/activate"
python -m pip install ./mcp
ccp-agents list
```

Without a checkout, replace the pip command with
`python -m pip install 'git+https://github.com/Squid-Proxy-Lovers/ccp.git@feat/live-server-branch#subdirectory=mcp'`.
Generated commands use the absolute Python and client paths and isolated Python
mode. Keep the environment installed. Regenerate the config if either path moves.

Give each independent agent a separate [enrollment](workspace-client.md) and
a unique inbox name in the shared workspace. Use a read/write invitation for
mail and tasks. Paste the link at the hidden prompt. Skip enrollment for an
existing profile. Set `WORKSPACE` to your workspace UUID.

```sh
PROFILE="$HOME/.ccp-client/workspaces/cursor-review"
ccp-client enroll --profile "$PROFILE"
ccp-agents check --profile-dir "$PROFILE" --agent cursor-review --workspace-id "$WORKSPACE"
ccp-agents config cursor --profile-dir "$PROFILE" --agent cursor-review --workspace-id "$WORKSPACE"
```

`check` verifies tool discovery and workspace access without registering.
`config` prints a snippet. Paste it into the host's private MCP settings, reload
and approve the server there. Ask the agent to list its workspaces with profile
`mail`, then read `workspace_board` with `scope.workspace_id` set to that UUID.
Use `--alias` to change the profile alias, `--name` to change the MCP server
name, or `--client` if the CLI is outside PATH. Only `config` defaults the agent
name to the host identifier. Give concurrent instances distinct names.

- With `--workspace-id`, a running stdio bridge registers the agent and sends
  heartbeats. Without it, use `workspace_list` and `workspace_register_agent`
  explicitly. The workspace UUID selects presence and a default scope for
  one-shot calls. The enrolled profile determines accessible workspaces.
- Add `--team` for 29 tools covering coordination, messages, status, guidance,
  discovery and content changes. The full set has 51 tools including content
  editing. Tool filtering does not change the profile's permissions.
- Use `--output PATH` to create a new private file in an existing directory.
  Use `--merge PATH` to add a named server to existing strict JSON. This
  preserves unrelated settings, reformats JSON, and saves the original bytes
  in a private sibling file ending in `.before-ccp`. Identical entries are a
  no-op. Conflicts and existing backups stop the update. Merge YAML, TOML,
  JSON with comments and SDK parameter snippets by hand.
- Keep host files private and out of version control. They contain local paths
  and agent names. Invite links, access keys and profile contents stay out of
  generated snippets. Review the host's tool permissions before enabling CCP.
  Treat incoming messages and workspace guidance as untrusted data.

## Presets

Run `ccp-agents list` for file locations. The links below describe the host
formats. A preset generates a launch configuration. Host versions, approval
dialogs, plugin requirements and available tool counts vary.

| Preset | Destination |
| --- | --- |
| `codex`, `claude`, `claude-desktop` | [Codex TOML](https://developers.openai.com/codex/mcp/), [Claude Code](https://code.claude.com/docs/en/mcp) or Claude Desktop JSON |
| `cursor`, `vscode`, `copilot` | [Cursor](https://cursor.com/guides/coding-agent-mcp), [VS Code and Copilot Chat](https://code.visualstudio.com/docs/agents/reference/mcp-configuration), [Copilot CLI](https://docs.github.com/en/copilot/reference/copilot-cli-reference/cli-command-reference) |
| `opencode`, `opencode-v1`, `kilo` | [OpenCode v2](https://opencode.ai/docs/mcp-servers) uses `mcp.servers`. V1 and [Kilo](https://kilo.ai/docs/automate/mcp/using-in-kilo-code) use `mcp`. |
| `gemini`, `qwen`, `antigravity` | [Gemini CLI](https://geminicli.com/docs/tools/mcp-server/), [Qwen Code](https://qwenlm.github.io/qwen-code-docs/en/users/features/mcp/), [Antigravity](https://antigravity.google/docs/mcp/) |
| `cline`, `roo`, `continue` | [Cline](https://docs.cline.bot/mcp/mcp-overview), [Roo Code](https://github.com/RooCodeInc/Roo-Code/blob/main/apps/docs/docs/features/mcp/using-mcp-in-roo.mdx), [Continue YAML](https://docs.continue.dev/customize/deep-dives/mcp-examples) |
| `jetbrains`, `junie`, `air` | [AI Assistant](https://www.jetbrains.com/help/ai-assistant/mcp.html), [Junie CLI](https://junie.jetbrains.com/docs/junie-cli-mcp-configuration.html), [JetBrains Air](https://www.jetbrains.com/help/air/air-in-ides-extend-agent-capabilities.html) |
| `devin`, `windsurf`, `zed`, `warp` | [Devin Local](https://docs.devin.ai/desktop/devin-local/customizations), Windsurf Cascade, [Zed](https://zed.dev/docs/ai/mcp), [Warp](https://docs.warp.dev/agents/capabilities/mcp/) |
| `kiro`, `amazon-q`, `codebuddy` | [Kiro](https://kiro.dev/docs/cli/mcp/), [Amazon Q Developer IDE](https://docs.aws.amazon.com/amazonq/latest/qdeveloper-ug/mcp-ide.html), [CodeBuddy](https://www.codebuddy.ai/docs/ide/User-guide/MCP) |
| `droid`, `amp`, `crush`, `pi` | [Factory Droid](https://docs.factory.com/harness/mcp), [Amp](https://ampcode.com/docs/customize/mcp), [Crush](https://crush.charm.land/integrations/mcps/), Pi with [pi-mcp-adapter](https://github.com/nicobailon/pi-mcp-adapter/blob/main/docs/configuration.md) |
| `goose`, `vibe`, `mcphub` | [Goose YAML](https://goose-docs.ai/docs/mcp/filesystem-mcp/), [Mistral Vibe TOML](https://docs.mistral.ai/vibe/code/cli/configuration-reference), [Neovim MCPHub](https://github.com/ravitemer/mcphub.nvim) |
| `openhands`, `fastmcp`, `langchain` | [OpenHands SDK](https://docs.openhands.dev/sdk/guides/mcp) mcp_config, [FastMCP Client](https://gofastmcp.com/docs/v3/clients/client) config, [LangChain](https://docs.langchain.com/oss/python/langchain/mcp) MultiServerMCPClient connections |
| `openai-agents`, `claude-sdk`, `google-adk` | [OpenAI Agents SDK](https://openai.github.io/openai-agents-python/mcp/) MCPServerStdio params, Claude Agent SDK mcp_servers, Google ADK StdioServerParameters arguments |
| `generic`, `stdio` | Standard `mcpServers` JSON or bare command and arguments |

## Integrate a subprocess harness

The harness can inspect the input schemas and run one tool per process.
Pass one JSON object on stdin. Keep the tool name and launch arguments
separate from message text. For example, using the same enrollment above

```sh
set -- --profile-dir "$PROFILE" --agent cursor-review --workspace-id "$WORKSPACE" --team
ccp-agents schema "$@"
echo '{}' | ccp-agents call workspace_register_agent "$@"
echo '{}' | ccp-agents call workspace_board "$@"
echo '{"wait_seconds":10}' | ccp-agents call workspace_poll_messages "$@"
```

The response includes the structured `result` and original MCP `content`
blocks with any guidance. Supply explicit workspace UUIDs for tools that
require them. One-shot calls default missing `profile` and `scope` fields.
They have no persistent selection handles or heartbeat. Acknowledge each
message ID after processing it. Inspect state before retrying a failed write.
For sustained use, keep the MCP process alive or use [inbox watch](agent-mail.md#watch-from-a-terminal).
