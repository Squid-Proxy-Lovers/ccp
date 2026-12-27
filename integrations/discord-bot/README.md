# Read-only Discord bot

This optional process answers two guild commands. `/ccp-status` confirms
that CCP is reachable and the linked workspace is active. `/ccp-summary`
returns counts of unarchived shelves, books, unarchived entries and archived
entries. Counts use the panel overview's definitions, including all books.
`/ccp-link` proves ownership of a Discord account during local setup.

Nothing starts with CCP. This process uses neither CCP sign-in providers nor
outgoing notifications. It has no bot token, Gateway connection, Discord API
client or access to the CCP data directory. Discord sees the command, link
code and [ephemeral reply](https://docs.discord.com/developers/resources/message#message-object-message-flags).
Consider whether even counts are appropriate for your workspace.

## Prepare a private installation

Use one service account, one CCP instance and one dedicated Discord
application per sidecar. Run on Unix with Node.js 24.15 or newer, an accurate
clock and a local writable filesystem. Deploy the CCP server with the
`read-summary` route from this tree. From this directory run the following
as the service account, replacing the private directory path as appropriate.

```sh
npm ci --ignore-scripts --no-audit --no-fund
umask 077
DIR=/var/lib/ccp-discord-bot
install -d -m 700 "$DIR"
```

1. Use the Discord Developer Portal to create a separate application. Copy its
   application ID and Ed25519 public key. Enable guild installation with
   [`applications.commands`](https://docs.discord.com/developers/interactions/application-commands#authorizing-your-application).
   No additional bot permissions or user installation are needed. Use
   Developer Mode to copy the server, channel and user IDs.
2. Verify the person's CCP principal and Discord account privately. In the
   active workspace, have the owner open **Clients & access → Team** and
   expand that person's administrator row. Use **Issue key**, **Set date**
   and the **Read only** preset. The key itself must have `permissions: []`.
   An inherited restriction, an unrestricted key, a permanent key and an
   instance key all fail. Use a fresh key per link. Record the workspace,
   owner, principal and key UUIDs. Only existing workspace administrators
   and owners can link. Never grant someone an admin role just to use Discord.
3. Store the one-time key value as `$DIR/reader.key`, with at most a final
   newline. Install the independently verified instance CA as `$DIR/ca.pem`.
   Keep these and `$DIR/config.json` in regular files owned by the service
   account with mode 0600. Use a private directory outside the checkout and
   CCP data directory. Exclude it from sync and unprotected backups.
   A dedicated read-only key still has CCP's baseline administrative reads.
   Protect the service account and never expand that key's permissions.
4. Use the following shape for `config.json`. Replace every placeholder.
   Use canonical lowercase UUIDs, decimal Discord IDs as strings and an
   HTTPS origin without a path or trailing slash. Obtain the instance UUID,
   origin and CA from the trusted CCP operator. Leave `links` empty for
   signature checks only.

```json
{
  "application_id": "<application ID>",
  "public_key": "<64 hex characters>",
  "origin": "https://ccp.example.org",
  "instance_id": "<instance UUID>",
  "links": [
    {
      "name": "reader",
      "guild_id": "<server ID>",
      "channel_id": "<channel ID>",
      "user_id": "<Discord user ID>",
      "workspace_id": "<workspace UUID>",
      "owner_id": "<current owner principal UUID>",
      "principal_id": "<linked principal UUID>",
      "key_id": "<read-only key UUID>"
    }
  ]
}
```

Each candidate needs its own alias and matching `NAME.key` file. Use a
non-identifying alias starting with a lowercase letter and up to 47 more
lowercase letters, digits, hyphens or underscores. Up to 256 candidates fit
within the 128 KiB configuration limit. A channel selects one workspace.
Within each workspace each Discord account maps to one principal and vice
versa. Threads require their own exact channel ID. A candidate has no access
until approved.

## Enable and link

Run `node bot.mjs serve "$DIR"` under supervision. Forward only HTTPS
`POST /interactions` on a dedicated public hostname to
`http://127.0.0.1:8787/interactions`. Terminate TLS at a trusted reverse
proxy. Limit bodies to 64 KiB, preserve the raw bytes and both signature
headers, disable retries, caching, body and header logs and debug tracing.
Apply an ingress rate limit. Keep CCP and the private directory off this
proxy. Set the Discord
[Interactions Endpoint URL](https://docs.discord.com/developers/interactions/overview#configuring-an-interactions-endpoint-url)
to that HTTPS URL.

Install the application in each approved guild. From a separate trusted
registration environment, submit each object in [commands.json](commands.json)
individually using Discord's
[create guild command](https://docs.discord.com/developers/interactions/application-commands#making-a-guild-command)
endpoint. Keep registration credentials out of the sidecar. Limit command
visibility to approved channels in Discord. Guild membership, roles and
command visibility never grant CCP access.

1. In a private interactive terminal as the service account, check the
   candidate and run `node bot.mjs link "$DIR" reader`. This authenticates
   the candidate's key to CCP and replaces any earlier approval for the alias.
2. Within three minutes have the intended user run the displayed
   `/ccp-link code:…` in the configured channel. Give them only the single-use
   challenge through a trusted channel. Never paste a CCP key into Discord.
3. After signed proof, type `approve` in the same local process. This checks
   the original binding and CCP access again. Closing the terminal cannot
   approve a link. Test with `/ccp-status` and `/ccp-summary`.

## Enforcement and limits

The sidecar verifies the
[signature on the original bytes](https://github.com/discord/discord-interactions-js#interactions-usage)
for every interaction, including PING. It checks the pinned application ID
and accepts timestamp skew up to 60 seconds. It requires guild installation,
guild context, the command's guild ID and the signed member's user ID. Direct
messages and global commands fail. Only link proof accepts an option.

For each authorized read the sidecar checks `GET /api/v1/health` against
the pinned CA and instance before sending a bearer credential. It then
calls `POST /api/v1/admin/workspaces/read-summary` with only
`instance_id`, `workspace_id`, `principal_id`, `owner_id` and `key_id`.
CCP authenticates the key, checks current authority, active state, exact key
scope, empty key permissions, expiry, principal and owner in the count
transaction. The response carries the instance and workspace IDs, key expiry
and four counts. No Discord identity goes to CCP. The sidecar rechecks local
approval and configuration before replying. These are separate stores.
A change after the last respective check can race an in-flight reply.

Approvals last at most 30 days or until key expiry. Private `bot.sqlite3`
holds aliases, binding and challenge digests, phases, expiries and short-lived
request digests. On new interactions it prunes expired approvals and requests
older than three minutes. It rejects duplicates across restarts and caps the
window at 4,096 IDs. Matched requests are limited to six per user and 30 per
workspace per rolling minute. Use one process and preserve its state file.

Replies are [inline](https://docs.discord.com/developers/interactions/receiving-and-responding#interaction-response-object),
ephemeral and mention-free. A 2.2-second request budget leaves room for
Discord's three-second deadline. There are no retries, follow-ups or cached
counts. A generic unavailable reply can indicate denial, an expired link,
a quota or a CCP outage. Check the exact IDs, clock, key cap, expiry, private
files, CA and reachability locally. Never log interaction tokens or payloads.

## Unlink, rotate or roll back

Run `node bot.mjs unlink "$DIR" reader` to cancel a challenge or approval
even during a CCP outage. Revoke the dedicated key in **Team → Workspace
keys** and remove the candidate and its key file. Use atomic file replacement.
For rotation, configure a fresh key and ID and repeat linking. Restart the
listener when the Discord application ID or public key changes.

Archive, lost authority, changed owner and expanded key permissions block
reads while those conditions hold. Restoring a previous configuration or
reactivating a workspace can restore an unexpired approval. Unlink and revoke
for permanent removal. Never restore old approvals from backup.

For full rollback, disable ingress, stop the sidecar, revoke its keys, remove
the guild commands, installation and endpoint in Discord, then retire the
private directory. No CCP schema or webhook changes require reversal.

## Offline tests

With dependencies installed and OpenSSL available, run `npm test` here.
Fixtures generate disposable signatures and a local HTTPS server. They send
no requests to Discord. From the repository root run
`cargo test --locked -p server --test workspace_http read_summary` to check
the actual CCP HTTPS policy and aggregate response.
