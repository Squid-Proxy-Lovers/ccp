# Set up a server

Create your first workspace and invite one teammate.

**You need** a private Mac or Linux host, a browser and a password manager.
Windows releases are client-only.
For another computer to join, plan [network access](../docs/workspace-foundation.md#remote-hosts)
before first boot. A link pointing to localhost only works on the server machine.

## Start privately

Keep other users off the host and block outside access until you finish.
On newer builds the first person to finish setup gets both admin roles.
Run the [installer](../README.md#install) and choose **Server**. It installs
the server and client, then starts CCP. Keep the terminal open.

Press **Ctrl+C** to stop. To start again, use the restart command printed in
the terminal. It points to `~/.ccp-server/workspace` and includes any alternate
ports. If you already have a server in another directory such as `./ccp-data`,
keep using its original path and settings.

## Claim the workspace

1. Open the setup address printed in the terminal. Keep it private.
   On v0.2.2 it includes a setup code.
2. Compare the [browser certificate](../docs/workspace-foundation.md#browser-certificate-trust)
   SHA-256 fingerprint with **Server leaf SHA-256** in the terminal.
   If they differ, stop and check the address and server before proceeding.
3. Enter your name and workspace name. In the 0.3.0 draft, open **Workspace template**
   to start from a template. Open a book in the preview to read its notes.
   **Use this template** returns to the form without creating anything.
   Choose **Create workspace** when you're ready.
4. Save both keys separately in your password manager before leaving.
   Each appears only once. The **workspace owner key** manages content and
   access. The **instance admin key** creates more workspaces.

## Invite a teammate

Sign in at `/admin` with the workspace owner key. Allow the intended client
to reach both server ports (normally 8443 and 8444). In **Clients & access**,
choose an individual invitation and the access your teammate needs.
If you need initial group enrollment, set that up first. An individual
invitation closes that option.

Create the enrollment link, check the address is reachable from their device
and send only the link privately. Keep both admin keys to yourself.

**Check** that the new client appears in **Clients & access** after your
teammate enrolls. Confirm the workspace and access level together.
