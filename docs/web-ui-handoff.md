# Admin panel UI handoff

This draft covers the 0.3.0 admin panel and local setup. Start with
[the repository guide](../AGENTS.md). The preview uses Svelte 5, Tailwind 4, and
Vite. The Rust server serves a separate, embedded production build.

## Preview

From the repository root, with Node 24 and a running CCP instance:

```sh
npm ci --prefix crates/server/web --ignore-scripts
CCP_PANEL_UPSTREAM=https://127.0.0.1:8443 \
  npm --prefix crates/server/web run dev -- --port 5191 --strictPort
```

Open `http://localhost:5191/admin/`. Set the upstream to your instance's HTTPS
address. The review container used port `9743` on the original machine. Vite
serves HTTP on localhost by default. `CCP_PANEL_DEV_HTTPS=1` opts into a throwaway
certificate. The actual CCP server and its setup flow require HTTPS. Use a
disposable instance and admin key to test sign-in or copy a reusable link.

## What is in this checkpoint

- [SetupView.svelte](../crates/server/web/src/components/SetupView.svelte)
  opens directly at the workspace and owner names. The first successful
  submission on a pending server creates both roles. Keep new instances
  private until setup finishes. The status check detects completed setup
  and lets users recover from interrupted creation without repeating a write.
  A confirmed first claim opens the workspace-created dialog once. Close,
  Escape and **View keys** return focus to the key receipt. The dialog
  contains no secrets and never reappears on a status check. Both keys stay
  masked until revealed. Opening either destination requires acknowledgement.
  In a template preview, keep the guidance explanation behind the info button
  beside the draft in its book.
- [GuideLink.svelte](../crates/server/web/src/components/GuideLink.svelte)
  links directly to the setup and enrollment guides on GitHub until the
  documentation site is available. The panel serves no guide pages. Help
  opens in a new tab without a referrer or any form or invitation data.

- [StageFrame.svelte](../crates/server/web/src/components/StageFrame.svelte)
  puts the artwork on the left and the flat sign-in card on the right. At
  `64rem`, the artwork column slides sideways between zero and half the
  viewport width. Below that breakpoint the card header carries the small squid
  and the name, with the appearance menu aligned to the same row. The initials
  unfold into Cephalopod Coordination Platform on load and when crossing the
  breakpoint. The artwork has a separate entrance animation.
- [StageShader.svelte](../crates/server/web/src/components/StageShader.svelte)
  uses Paper's Gem Smoke. The split layout uses the preprocessed
  `public/squid-smoke.png` texture. Session recovery uses the same shader
  without an image, masked along the bottom and capped at 500,000 pixels.
  The requested direction is a slow, wavy plume across the left
  stage, with the squid's eyes still. The default accent is neutral white in
  dark mode and smoky near-black in light mode. Other accents use the selected
  theme's color. Keep the smoke subdued. The shader pauses in the collapsed
  column, responds to reduced motion changes and falls back to the plain
  squid when the texture or WebGL fails. The server embeds the PNG and
  Paper's license and notice. On shader upgrades, check the build transform
  in `vite.config.ts` and verify the canvas with the panel CSP enabled.
- [LoginView.svelte](../crates/server/web/src/components/LoginView.svelte)
  keeps the key field and Sign in action together. The shield beside the
  reusable-link action shows a privacy warning on hover, keyboard focus or
  tap. Escape dismisses it. The link carries the admin key in its URL
  fragment. Editing or submitting the key retires a pending clipboard fallback.
- [JoinView.svelte](../crates/server/web/src/components/JoinView.svelte)
  opens at `/join`. A complete invitation offers a single copyable command
  for sh, bash and zsh, with a hidden-prompt alternative. The download
  goes to the latest stable release. Refreshing or clearing the link returns
  to a masked paste field.
  The browser parses the link locally. Only the CLI performs enrollment.
  Check the workspace details, clipboard fallback and replacement links
  against the HTTPS build.
- [LockedView.svelte](../crates/server/web/src/components/LockedView.svelte)
  puts the closed-eye mark above a single key form when a session ends.
  The account menu shows the previous identity, server and lock reason.
  Drafts and deletion tracking share [SessionRecovery.svelte](../crates/server/web/src/components/SessionRecovery.svelte)
  and the inline form from LoginView. Compare the title, key input and action
  at the same viewport width. Expanding details should leave the controls in place.
  Check same-key resume,
  changed revisions, pending requests, one-time credentials and deletion
  tracking. A draft survives sign-in in the same tab. The discard decision
  must still cover the current session and work when the confirmation closes.
- [app.css](../crates/server/web/src/app.css) provides the shared Instrument
  Sans and JetBrains Mono fonts, stage layout, and motion styles. The font
  files and their OFL texts are mapped in the Rust build and asset handler.

## Design rules

**Use size and spacing for hierarchy.** Use Instrument Sans at 400 for body
text and prominent totals, 460 for controls and 510 for headings. Use
`page-heading` for panel titles and `stage-heading` for sign-in, setup and
join. Use 18px section headings, 16px row titles and 14px supporting copy. Shared
fields use 16px on phones. Keep JetBrains Mono for code, keys and IDs.

**Align pages on the same grid.** Use `panel-frame` for the toolbar and main
content. Both use 16px, 24px and 32px side insets as the screen grows.
Keep the sidebar, toolbar and Manager headers 56px high without a divider.
Use `page-stack` to leave 20px below the title block on phones and 24px
from tablet width. Keep related fields 16px apart and allow 32px between
independent groups. Use `section-heading` for group titles. Preserve the
same left edge and top alignment when two panes sit side by side.
Check at 320px and on either side of each split with Manager open and closed.

**Bold the words that guide a decision.** In help text, permission
messages and confirmations, use `<strong>` (weight 560) for the
scope, required key, destination or consequence a reader needs to spot.
Keep the surrounding sentence in regular weight. For example, “Use an
**instance admin key** to edit them in **Global guidance**.” Leave IDs,
timestamps and client-supplied text as written.

## Review order

Setup, sign-in, join and session recovery have passed the initial visual
review. The desktop sidebar collapses
for the current session. On phones the workspace switcher stays in the header
when the drawer closes. Check both key scopes, a long workspace list and
the switch back from a global board with unsaved edits.

Each workspace gets one of 64 creatures in one of 16 colours from its ID.
The expanded set changes the old mapping once. A workspace keeps the same pixel
sea creature in the picker, directory, invitation and settings. The smaller
mirrored marks identify clients in Overview, Reported work and Clients & access.
Keep controls and warnings conventional. Use pixel art for recognition and
empty states. The sidebar squid toggles an in-memory pixel version with a
short bubble animation that respects reduced motion.

Check the workspace list at phone width and with more than 32 records.
Search and state filters apply only to the loaded page. Try closing and
resuming a draft and saving a new owner's key before creating another.

**Context** passed the initial visual review. Check the two adjacent levels on
desktop and single level on phones. Follow a shelf to a book and an entry,
then use the path to go back to the filtered list. Verify that changes
survive a failed read and that the editor and a separate note can each
be discarded without losing the other. Keep the description and labels with
the title. The entry reader pairs **Entry text** with **Copy text**. Check
that clipboard fallback selects just the original text, including blank lines.
Use space and alignment to group metadata without decorative separators.

**Guidance** passed the initial visual review. Show both boards side by side on
desktop and stack them on a phone. Only editable boards offer Write and
Preview. Read-only boards display Markdown with copy and lock controls
in the heading. Keep Save and Discard in the page header while editing.
Switching views must preserve the draft. Check the first
draft, published and cleared states. Verify the byte limit with
multibyte text, compare a stale draft, and simulate a failed read after a
confirmed save. Retry must reuse the original request.

**Reported work** is ready for review. The list shows literal client
messages. Search and freshness filters apply to the loaded page. Expand a
row to see identifiers and the clear action. Check the read-only view,
long messages on phones, an unconfirmed clear and a confirmed clear whose
follow-up read fails. Keep the original receipt available after a failure.

The [dashboard case study](dashboard-case-study.md)
explains the metrics and comparison windows. Check the daily readout with
touch and arrow keys, the 90-day limit, partial reports and the empty
owner workspace. Invitations should open the matching tab only for a
workspace owner or admin.

**Clients & access and Settings** are one review batch. In Clients, try
searching by name and ID, filtering grants, jumping directly to an invitation,
and returning from recovery. In Invitations and Enrollment compare an unused,
open and permanently closed group. In Team reopen an unfinished key draft.
In Settings verify the UUID, delivery and deletion confirmations before
running any irreversible action. Compare owner, admin, instance and archived
access. Check both themes, a narrow phone, keyboard focus and failed reads.

The macOS and Linux installer now supports a foreground web start. Follow
[local setup](workspace-foundation.md#start-an-instance-in-one-command)
with an isolated home directory. Test the new server and installer together,
including their fallback when no desktop browser is available.

1. **Setup** is the first checkpoint. Check long names, one-time keys,
   interrupted creation and reopening a completed setup URL.
2. **Sign in**, **Join**, then **Session ended**. Check the link warning on
   touch and keyboard, simplify enrollment instructions, and preserve recovery
   before sign-in or discard. Confirm footer wording and the source link.
3. **Navigation**, **Workspaces**, then **Overview**. Keep the current scope
   visible. Separate empty results from failed reads and respect role limits.
4. **Context**, **Guidance**, then **Reported work**. Reveal deeper levels as
   users select items. Keep the editable board prominent and show freshness
   once. Preserve drafts, conflicts, receipts and retry behavior.
5. **Access** by tab, then **Settings**. Prioritize the list or current policy.
   Explain irreversible choices at the action, including the effect of an
   individual invitation on initial group enrollment. Keep explicit recovery,
   ownership transfer, retention and deletion safeguards.

## Checks

Run these from the repository root after installing the frontend and repository
tools:

```sh
npm --prefix crates/server/web run check
npm --prefix crates/server/web run build
node --test tests/onboarding_panel.mjs tests/workspace_panel_wiring.mjs
make check
```

The Vite preview exercises the UI and the proxy. Verify the embedded asset
routes and CSP against a locally built Rust server.
