---
name: ccp-local-instance
description: Start or reopen a local CCP instance in its original data directory and hand browser setup or sign-in to the operator.
metadata:
  version: "1.0.0"
---

# Open the local panel

Minimum CLI is the 0.3.0 development server with browser setup. Verify `ccp-server up --help` lists `--data-dir` and both listener flags. This existing server workflow is independent of #56. If missing, stop and use the [human setup guides](../../getting-started/README.md). The operator needs local control of the instance directory. No key is needed to start the process.

1. Identify the approved absolute `DATA` path. On reopen, check for the existing `ccp.sqlite3` and confirm the path with the operator if ambiguous. Stop if it is missing. For a new instance, show the empty private directory, loopback listeners and the effect of first ownership before starting. Require authorization to initialize it. Anyone able to reach an unclaimed panel can take ownership, including other local users. Keep it isolated and avoid tunnels or forwarding.
2. Run `ccp-server up --data-dir "$DATA"` in a long-lived foreground terminal. Reuse any approved loopback listener overrides on restart. If the directory or port is busy, check the original terminal and process. Never create a replacement store, reset keys or kill another process to get past a conflict.
3. Read the exact HTTPS URL on the server's `Open:` line and the server leaf SHA-256 fingerprint. Hand these to the operator privately. Have them compare the browser certificate fingerprint before proceeding. Do not construct a URL from a guessed port. Stop on a mismatch or unexpected setup screen.
4. At `/admin/setup`, the operator selects the initial workspace name and creates the owner in the browser. Have them save any one-time keys privately. At `/admin`, they sign in themselves and select the existing workspace by name and UUID. Never script setup or login, request secrets, or capture the screen or browser session.
5. Verify the operator sees the intended workspace and owner. If the claim outcome is unclear, have them check the panel again before taking any further action. On an authorized restart, use Ctrl-C for graceful shutdown, wait for exit and reuse the same directory. Expect the same CA and an owned instance to open at `/admin`. A pending setup can reopen at `/admin/setup`. There is no guidance revision or admin write to replay here.
