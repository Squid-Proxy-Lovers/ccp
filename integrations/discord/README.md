# Discord workspace notifications

Notifications start off. In an active workspace, sign in with an unrestricted
workspace owner key and open **Settings → Discord notifications**. Create an
incoming webhook for a regular text channel in Discord. Enable Developer Mode
in Discord to copy the channel ID. Paste the ID and webhook URL into **Connect
Discord**. Use a dedicated webhook and restrict who can move it or read the
channel.

Leave the events unchecked to start with tests only. Choose **Send test** and
check the channel and delivery status. Use **Edit** to subscribe to client
enrollment, reported work changes, workspace guidance revisions, or server
update availability. Update notices use existing successful release checks.
Subscribing never starts an update check or installation.

Each workspace can connect up to eight channels. Every message contains a
fixed summary. An optional link shares only the panel's HTTPS origin and
`/admin/` path. The hostname must be in the server's TLS names. Everyone
reading the channel can see the summary, time and any included panel address.
CCP omits names, IDs, work text, guidance content, keys and invitations.
[Discord mentions](https://docs.discord.com/developers/resources/message#allowed-mentions-object)
and link previews are suppressed.

## Rotation and removal

Edit the channel and supply a replacement URL to rotate it. An empty
replacement field keeps the saved URL. Saving replaces subscriptions and
discards outstanding messages. Disconnecting removes CCP's saved URL and
queue. Delete the old webhook in Discord to revoke it at the source. Already
submitted messages may still arrive.

Archiving the workspace, transferring ownership, disabling the principal,
revoking or restricting the authorizing key removes its connections. Key
expiry also stops delivery. The worker checks permission before contacting
Discord and again before sending. Reconnect with a current owner key.

The server encrypts webhook URLs in SQLite with AES-256-GCM. Protect the
separate `ccp-discord.key` file in the data directory like other instance
secrets. Keep it private when backing up or restoring a server. A database
copy alone cannot recover the URLs. Missing or invalid key material disables
affected destinations on attempted delivery. Reconnect with fresh URLs.
Restoring an old backup can restore old subscriptions and queued events.
Revoke retired webhooks in Discord before bringing such a backup online.

## Delivery semantics

The server accepts only `https://discord.com/api/webhooks/{id}/{token}` and
the equivalent `/api/v10/webhooks/` form. It uses certificate-verified HTTPS,
no proxy or redirects, and no thread or channel overrides. The worker
[looks up the incoming webhook](https://docs.discord.com/developers/resources/webhook#get-webhook-with-token)
before each post and compares its ID, type and channel with the saved
destination. A mismatch, revoked webhook or permanent refusal disables it.
A Discord administrator could still move the webhook between lookup and
execution. Discord does not offer an atomic channel check with execution.

A background worker reads committed audit events after the subscription
cursor. It coalesces bursts to one queued summary per event type per channel
plus one test. Delivery is best effort. A busy or unavailable endpoint can
delay other notifications. It cannot hold a workspace transaction open over
the network. The worker requests
[delivery confirmation](https://docs.discord.com/developers/resources/webhook#execute-webhook),
applies [Discord rate limits](https://docs.discord.com/developers/topics/rate-limits)
and tries up to four times for transient failures. An ambiguous POST transport
failure or interruption during send is marked unconfirmed and never replayed
automatically. Check Discord before testing again.

## Separate read-only bot follow-up

This release includes no bot, inbound interactions endpoint, account linking
or OAuth sign-in. CCP has no verified binding from a Discord user ID to a
current workspace principal. A webhook, guild role, display name or channel
membership provides no CCP authority. Enabling bot commands requires all
four safeguards below.

1. Register a separate Discord application and opt-in HTTPS interactions
   endpoint. Pin its application ID and public key. Verify the
   [signature and timestamp](https://docs.discord.com/developers/interactions/overview#validating-security-headers)
   over the original bytes for every request including PING. Reject stale
   timestamps, replayed interaction IDs, wrong application, unapproved guilds
   or channels and direct messages. Store application secrets separately.
2. Provide a revocable link from an authenticated CCP principal and scoped
   credential to a Discord user ID. Require a short-lived single-use
   challenge initiated in CCP, completed by a signed Discord interaction and
   confirmed in the same authenticated CCP session. Bind the challenge to the
   instance, workspace, principal and intended Discord user. Never transmit a
   CCP credential to Discord. Support unlinking from CCP independently of
   webhook configuration or sign-in providers.
3. Permit only status and aggregate summary commands. Resolve the signed
   caller and approved channel to one linked workspace. Recheck the link,
   principal, live credential, expiry, effective read permissions and
   workspace lifecycle in the same transaction as each read. Deny by default
   and recheck before deferred replies. No fallback to the webhook owner.
4. Return only bounded, mention-free
   [ephemeral responses](https://docs.discord.com/developers/interactions/receiving-and-responding#interaction-response-object).
   Apply per-user and workspace quotas. Keep interaction tokens and payloads
   out of logs. Test unlink, revocation, permission changes, transfers,
   archived workspaces, duplicate requests and cross-workspace denial with
   signed fixtures and mocked responses before release.
