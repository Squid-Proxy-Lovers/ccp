# Install CCP with a coding agent

Use this guide on the computer that will run CCP. It covers the stable
release from [Squid Proxy Lovers on GitHub](https://github.com/Squid-Proxy-Lovers/ccp).
For an existing installation, skip to the section you need.

## Pick the right path

1. Check the OS, architecture, installed CCP commands and existing setup. Look
   for the executables on PATH and in the standard install directory. Check
   for an existing data directory or enrolled profile without reading keys.
   If the requested setup already works, skip installation and verify it.
2. If unclear, ask one question. **Host** creates a workspace on this machine.
   **Join** connects to someone else's server with a private invitation.
   If the user wants a coding agent on the host too, do both in that order.
3. Keep invitation and setup URLs, keys and profile contents out of chat,
   command arguments and logs. The user handles private steps on their device.
   Never reset an account, replace a database or open a public listener to
   complete setup.

## Preview on macOS and Linux

On Windows x64, skip to **Join from a coding tool**. For macOS or Linux,
check for curl, Bash and Python 3. The client bridge
needs Python 3.10+ with venv. Download the installer once in a private
temporary directory. Run only the preview for the selected role.

```bash
ccp_tmp="$(mktemp -d)" &&
  curl -fsSL --proto '=https' --proto-redir '=https' -w '%{url_effective}\n' \
    https://ccp.dev/install -o "$ccp_tmp/install.sh"
```

Stop if the download fails or the printed URL does not match
`https://raw.githubusercontent.com/Squid-Proxy-Lovers/ccp/COMMIT/install.sh`
with a full 40-digit hexadecimal commit ID. Inspect the script before running
it. Keep the same shell or use the absolute temporary path across commands.

- To host from the user's terminal, preview with `bash "$ccp_tmp/install.sh" --server --dry-run`.
- To install host binaries from an agent session, use `bash "$ccp_tmp/install.sh" --non-interactive --dry-run`.
- To join with workspace MCP, use `bash "$ccp_tmp/install.sh" --client --workspace-mcp --dry-run`.

Tell the user what changes, including any existing installation or tool
configuration affected. Follow the requested scope. Never switch release
channels or overwrite an existing setup without agreement.

## Host on macOS or Linux

Use the existing server and original data directory if present. Back up
existing data before upgrading. For a new local instance, install both tools
with `bash "$ccp_tmp/install.sh" --non-interactive`. Have the user run this
in a private terminal they can keep open.

```bash
"$HOME/.local/bin/ccp-server" up --data-dir "$HOME/.ccp-server/workspace"
```

Alternatively, if the user is running the installer directly in a private
terminal, give them the exact temporary file path and the `--server` option
to install and start together. This can select alternate ports on first use.
Do not stream startup output into chat. It can contain a private setup link.

Keep the server private. The user opens the printed HTTPS address, checks
the browser certificate against **Server leaf SHA-256** in that same terminal,
creates the workspace and saves both keys in a password manager. Stop on a
mismatch. Have them confirm the workspace name after signing in with the
owner key. Reuse the printed restart command or original data directory.
For remote hosting, agree on addresses and trust before starting.

## Join from a coding tool

On macOS or Linux, close affected tools before configuration changes.
If this session runs in one of them, give the user the command with the
actual temporary path to run after closing the tool.

```bash
bash "$ccp_tmp/install.sh" --client --workspace-mcp
```

On **Windows x64**, only the client is supported. Use PowerShell 5.1+,
Python 3.10+ and a recent GitHub CLI. Review the pinned script and explain
the client, user PATH and MCP changes first. The Windows installer has no
dry run. Use the workspace option when installing.

```powershell
$installer = irm https://raw.githubusercontent.com/squid-proxy-lovers/ccp/9ac970959e5544b90f54b7bbcdf41bf910e6844c/install.ps1
& ([scriptblock]::Create($installer)) -WorkspaceMcp
```

Reuse a working profile. Otherwise have the user run `ccp-client enroll`
in their own terminal and paste the invitation at the hidden prompt.
For a host, the workspace owner can issue an invitation in **Clients & access**.
Use only the resulting profile's folder path. If a credential or invitation
fails, stop and ask the owner to check its status.

## Verify before reporting success

- For a **host**, confirm the intended workspace opens and the user has saved both
  keys. An installed executable alone does not establish ownership.
- For a **client**, run `ccp-client workspace workspaces --profile "PROFILE_PATH"`
  with the actual enrolled folder. Confirm the intended workspace by ID.
- For a **coding tool**, get permission to add the chosen profile alias and absolute
  path under `profiles` in `~/.ccp-client/workspace-mcp.json` (or the configured
  client home). Preserve existing entries and private file permissions. For a
  new file use `{"format":1,"profiles":{"team":"PROFILE_PATH"}}` with the real
  path, escaping Windows backslashes. Restart the tool after registration.
  Run `workspace_list` with that alias and `workspace_target` with the alias
  and intended workspace ID. Confirm the returned ID without writing content.

Report what was installed, which checks passed and any remaining private
step. If verification is pending, say so. Remove only your temporary
installer after it is no longer needed.
