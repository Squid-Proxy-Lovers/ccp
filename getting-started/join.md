# Join a workspace

Enroll this computer with the [latest stable CCP client](https://github.com/Squid-Proxy-Lovers/ccp/releases/latest).

**You need** the full private invitation from your admin, a terminal and
access to the server. Connect to your team's VPN first if required.

## Get the client

For automatic setup, follow [Install](../README.md#install). Choose **Client** on
macOS or Linux, or **Windows client** in PowerShell.
Reopen your terminal. The installer provides `ccp-client` and adds the shorter
name `ccp` when available. If another program uses that name, use `ccp-client`.

Downloading just the executable instead? [Verify it](../docs/install.md#verify-release-assets)
and run it from the download folder. It keeps its filename and creates no alias.

- On a **Mac**, Apple silicon uses `ccp-client-darwin-aarch64`. For Intel,
  replace `aarch64` with `x86_64`.
- On **Linux**, use `ccp-client-linux-x86_64` for Intel or AMD, or replace
  `x86_64` with `aarch64` for ARM64.
- On **Windows x64**, use `ccp-client-windows-x86_64.exe`.

## Enroll once

With the installer, run this on any platform.

```bash
ccp-client enroll
```

Command missing? Try `"$HOME/.local/bin/ccp-client" enroll` on Mac or Linux,
or `& "$env:LOCALAPPDATA\ccp\bin\ccp-client.exe" enroll` in PowerShell.

For a direct download, use the matching command instead.

```bash
# Mac (Apple silicon)
chmod +x ./ccp-client-darwin-aarch64
./ccp-client-darwin-aarch64 enroll
```

```bash
# Linux (Intel or AMD)
chmod +x ./ccp-client-linux-x86_64
./ccp-client-linux-x86_64 enroll
```

```powershell
.\ccp-client-windows-x86_64.exe enroll
```

At the hidden prompt, paste the original link and press Enter. Nothing
appears as you paste. This keeps the link out of shell history.

- **Incomplete link?** Copy it again, including everything after `#`.
  The browser may have cleared that part from the address bar.
- **Expired or used?** Ask your admin to check enrollment and issue a fresh
  invitation if needed. Keep any [pending profile](../docs/workspace-client.md#enroll-from-a-link).
- **Certificate mismatch?** Stop. Confirm the server address and certificate
  with your admin over a trusted channel before retrying.

**Check** that the terminal reports the expected workspace and a profile path.
Keep the profile folder private. Use its path to [connect your coding tool](use.md#connect-a-tool).
