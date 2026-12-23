# Use your workspace

Check your connection and open the right workspace in your tool.

**You need** an enrolled client, the profile path printed during enrollment
and a tool that supports MCP, such as Codex or Cursor.

## Check access

Replace `PROFILE_PATH` with the full folder path. If you downloaded a single
binary, substitute its executable path for `ccp-client`.

On macOS or Linux, run

```bash
ccp-client workspace workspaces --profile 'PROFILE_PATH'
```

In Windows PowerShell, run

```powershell
ccp-client.exe workspace workspaces --profile 'PROFILE_PATH'
```

Find your workspace and note its ID. If names repeat, confirm the ID with
your admin. If it's missing, check the profile and ask your admin to confirm
access. Joining another workspace leaves existing tool selections unchanged.

## Connect a tool

1. Close the tool. If you already installed with `--workspace-mcp`, skip
   to step 2. Otherwise use **Join an existing server** under
   [Install](../README.md#install) on Mac or Linux.
   On Windows follow [workspace registration](../docs/client.md#register-the-workspace-bridge-on-windows).
2. Create `~/.ccp-client/workspace-mcp.json` in your home folder or add
   `team` to its existing profiles. Give only your account access
   (on Mac or Linux run `chmod 600 ~/.ccp-client/workspace-mcp.json`).
   Replace the placeholder with your absolute profile path. Double each
   backslash in Windows JSON paths.

```json
{"format":1,"profiles":{"team":"PROFILE_PATH"}}
```

Restart the tool. If you can't see `ccp-workspace`, check the
[bridge settings](../docs/workspace-mcp.md#configure-the-local-bridge).
Only include profiles you're willing to share with that tool.

**Check** by asking your tool to do the following, replacing `WORKSPACE_ID`.

> List workspaces with workspace_list on profile team. Use workspace_target
> with profile team and workspace_id WORKSPACE_ID. Show the name and ID.

The returned ID should match the one from your terminal.
