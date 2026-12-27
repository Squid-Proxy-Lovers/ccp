# Discord and Slack sign-in for CCP

Both providers start off. Each instance can register one Discord app and one
Slack app. They work independently of event delivery, webhooks, bots and the
manager. By default, sign-in requires an explicit link to a CCP admin key.
A workspace owner can also [open Discord registration](#open-discord-registration)
for eligible members of one Discord server. Slack still requires manual linking.

## Before enabling sign-in

1. Finish normal CCP setup. Verify direct key sign-in and retain an instance
   key for recovery. Issue individual keys with the required scope and limits.
   Anyone with a shared key can manage its links.
2. Use a Unix server with a private instance data directory. Use the canonical
   HTTPS address of the panel, with a certificate the browser trusts. The
   browser must reach the panel and the provider. The server must reach the
   provider directly over HTTPS and have an accurate clock.
3. Exclude callback query strings, cookies, authorization headers, and request
   and response bodies from any upstream access logs, tracing or analytics.
   Callback queries contain short-lived codes. Keep the panel on its own origin.
4. Sign in directly with an instance admin key. Open **Instance → Sign-in
   providers**. Choose **Set up Discord** or **Set up Slack** to reveal the
   callback URL. Register it exactly as shown, including any port.
   CCP pins the origin at save time. Use that address for testing and login.

## Discord

1. Create a dedicated application in the [Discord Developer Portal](https://discord.com/developers/applications).
   Keep the client confidential. In **OAuth2**, add the Discord callback to
   **Redirects** and save. The path is `/api/v1/admin/oauth/callback/discord`.
2. In CCP, enter the OAuth2 client ID and client secret.
   To restrict login to one server, enter its numeric server ID. In Discord,
   enable Developer Mode and use **Copy Server ID** on the server. Leaving the
   field blank permits any explicitly linked Discord user.
3. Save, choose **Test connection**, and authorize with an eligible account.
   Check the success notice on return, then choose **Enable**. Saving leaves
   the provider off and testing creates no link.
4. CCP uses the [authorization code flow](https://docs.discord.com/developers/topics/oauth2)
   with S256 PKCE and `identify`. A server restriction also requests
   `guilds.members.read` and checks the [current member](https://docs.discord.com/developers/resources/user#get-current-user-guild-member)
   in that server. A missing or pending member is denied. CCP uses the Discord
   user ID. No bot token, webhook, email, or guild listing is needed.

### Open Discord registration

1. As the instance admin, configure Discord with a **server ID**, test the
   connection and enable it. For a community with private areas, set the
   [role rules](#require-discord-roles) before opening registration.
2. Sign in with the **workspace owner key** for the workspace people should
   join. In **Linked accounts**, select **Open registration** and confirm the
   workspace and Discord server. One workspace at a time can accept signups.
3. Members select **Continue with Discord** and authorize CCP. Their first
   sign-in creates a read-only account. Later visits use the same account.
   Nobody needs to copy a key. An existing link always keeps its original scope.

Read-only members can see workspace content, guidance, and access metadata.
Under **Clients & access → Team**, the owner can edit each person's permissions
or revoke membership. The account appears with the other scoped administrators.
Its internal session identifier cannot be used as a bearer key or to accept
ownership. Discord role rules can further limit the actions an owner grants.

CCP uses the Discord user ID for identity. Names and avatars are for display.
At sign-in CCP prefers the server nickname and avatar, then the global profile.
The initial name identifies the account in Team. The sidebar shows the current
profile. Avatar images are fetched by CCP and kept only for the session.
Missing images fall back to initials.

**Close registration** stops new signups and preserves existing access.
Archiving the workspace or transferring ownership also closes registration.
Revoking a registered member ends access and prevents automatic rejoining
under that provider registration. CCP retains the member association to enforce
this. For a deliberate return, issue a new scoped key and link it explicitly.
Removing the provider ends its sessions and removes all of its links and
registration records. Reconfiguring it creates a new identity namespace.
Keep a direct owner key for recovery.

### Require Discord roles

Sign in directly with an **instance admin key**. Under **Instance → Sign-in
providers → Discord → Role rules**, enter the server ID if you skipped it
during setup. Saving binds the app to that server and keeps existing links.
To change servers later, remove the provider and set it up again.

1. In Discord, enable Developer Mode and copy IDs from **Server Settings →
   Roles**. Paste role IDs or role mentions into CCP. Names can change.
   The server ID represents @everyone and cannot be used as a role.
2. Under **Sign-in**, choose **Any** or **All** for the required roles.
   Leave them empty to allow all verified members. A blocked role always
   wins. Add an extra condition for instance admins if needed. These checks
   apply when linking and signing in.
3. Under **Actions**, select workspace actions and the roles they require.
   For example, require the Editors role to publish guidance and a separate
   Maintainers role to purge entries. If two rules name an action, both
   must pass. An unmet action rule also restricts owner tools for that
   session, including issuing keys. Baseline reads are unchanged.
4. Try role combinations in **Preview** before saving. This checks role
   rules locally. CCP still enforces the linked key and workspace limits.
   Use **Test connection** to check your own sign-in eligibility with Discord
   without linking an account.

Rules apply across workspaces to **Discord sign-ins only**. Direct keys,
Slack and client credentials remain independent. Someone who holds the
underlying key can still use its full scope directly. Restrict the key
itself for limits that must apply across all login methods.

Saving invalidates existing Discord sessions on their next request and
cancels pending sign-ins. Discord membership and roles refresh at login.
Set a session length from 1 to 15 minutes to bound the time before a new
sign-in. For immediate offboarding, unlink the account or revoke the key.
CCP checks the [member's role IDs](https://docs.discord.com/developers/resources/guild#guild-member-object)
without modifying Discord roles. It stores the configured rules and keeps
only the resulting limits in active sessions.

## Slack

1. Create a dedicated app at [Your Apps](https://api.slack.com/apps) for the
   intended Slack workspace. In **OAuth & Permissions → Redirect URLs** add
   and save the callback ending in `/api/v1/admin/oauth/callback/slack`.
   Use [Sign in with Slack](https://docs.slack.dev/authentication/sign-in-with-slack/)
   with a confidential web client. Leave the public-client PKCE setting off.
2. From **Basic Information → App Credentials**, obtain the client ID and
   client secret. In CCP, enter both values along with the exact
   workspace ID beginning with `T`, found in the web client URL
   `https://app.slack.com/client/T…/…`. Use a workspace ID, not the channel
   name or Enterprise organization ID.
3. Save, choose **Test connection**, and authorize in that workspace. Resolve
   any Slack app approval requirement with the workspace administrator.
   On a successful return, choose **Enable**. Test does not link an account.
4. Only `openid` is requested. CCP exchanges the code at
   [openid.connect.token](https://docs.slack.dev/reference/methods/openid.connect.token/),
   verifies the RS256 signature against Slack's fixed public keys, and checks
   issuer, audience, timestamps and nonce. It verifies the subject and team
   with [openid.connect.userInfo](https://docs.slack.dev/reference/methods/openid.connect.userInfo/).
   The workspace in the request is a hint. Only the verified workspace and
   subject identify the account. No bot, message or email permissions are used.

## Link, sign in and revoke

Use this flow for an existing key or for Slack. Automatic Discord members can
sign in directly with **Continue with Discord**.

1. Sign in with the **specific admin key** you want to use. Open the account
   menu and **Linked accounts**. Save any one-time key or draft before leaving
   the panel. Choose **Link Discord** or **Link Slack**, authorize, check both
   IDs and confirm the link. Cancel if either identity is wrong.
2. Sign out, then choose **Continue with Discord** or **Continue with Slack**.
   Verify the key ID and access level in the account menu. Each account can
   link to just one key per registration, and vice versa. Unlink first to
   change keys. Even another key for the same principal is a different key.
3. **Sign out** ends that browser session. To stop future provider access, sign
   in directly with the linked key, open **Linked accounts**, and **Unlink**.
   This ends CCP access for all sessions using that link. Direct key sessions
   and the provider's own browser login remain independent.
4. CCP checks the original key, role, permissions and link on protected
   requests. Changes to key limits apply to existing sessions. Revoking or
   replacing the key, or removing a CCP workspace admin, removes its links.
   Provider membership is checked on each new login. There is no membership
   event subscription. An existing provider session can run for up to 15
   minutes. For immediate offboarding revoke the CCP key or unlink the account.

A provider trip expires five minutes after it starts. Use one tab per flow.
A restart, a new flow, a session change, a rejected consent or a provider
outage may require starting again. Check the registered origin, credentials,
membership and server clock. Use key sign-in while troubleshooting.

## Storage and rollback

The instance stores each client secret in a private `ccp-oauth-<UUID>.secret`
file alongside `ccp.sqlite3`. Protect the directory and backups. The file
must be regular, mode `0600`, with one link. The panel accepts the secret
once and never displays it again. Provider access, refresh and ID tokens are
discarded after verification. Database schema 28 holds provider settings and
stable account links, plus the optional Discord role rules. Audit entries identify changes by internal IDs.

Before running a build without role support, remove the Discord provider.
Older builds cannot enforce these rules.

1. Verify direct instance key access first. In **Sign-in providers**, choose
   **Remove** for the affected provider and confirm. This removes the saved
   setup, all its links and its secret file. Existing provider sessions lose
   access on their next request. Confirm the button is gone after signing out.
   Repeat for the other provider if needed. No schema downgrade is required.
2. For Discord, remove the callback and reset the secret or retire the
   dedicated app in the Developer Portal. For Slack, remove the redirect URL
   and rotate the secret or retire the dedicated app in app settings. Users
   can revoke app access at the provider. CCP does not retain tokens to
   revoke upstream grants. Leave independent notification integrations alone.
3. If a disk error or interrupted write left an orphan credential, rotate the
   affected provider secret and have the host operator reconcile the private
   files against the remaining registration IDs. Restore the database and
   private files from the same trusted backup. Restoring an older backup can
   restore links, so verify registrations and revocations before reopening.
4. To change an origin, tenant or client credential, remove and configure
   that provider again. Users must relink. If direct keys are lost, stop the
   server and run `server admin-info --data-dir <DIR>` on the host. Use
   `server reset-instance-key --data-dir <DIR> --principal <UUID>` for an
   existing instance admin, or `server reset-owner-key --data-dir <DIR> --workspace <UUID>`
   for a workspace owner. Save the replacement privately, restart and sign
   in with it. The reset revokes the old keys in that scope.

## Local checks

Run `cargo test --locked -p server --lib workspace_http::browser` and
`node --test tests/oauth_panel.mjs`. The tests use temporary instances,
loopback HTTPS, simulated provider responses and a locally generated signing
key. They require no provider application or network login.
