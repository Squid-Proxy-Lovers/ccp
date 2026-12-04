# Admin panel UI handoff

`refactor/web-ui-setup` is a checkpoint for the sign-in redesign. Start with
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

- [StageFrame.svelte](../crates/server/web/src/components/StageFrame.svelte)
  puts the artwork on the left and the flat sign-in card on the right. At
  `64rem`, the artwork column slides sideways between zero and half the
  viewport width. Below that breakpoint the card header carries the small squid
  and the name, with the appearance menu aligned to the same row. The initials
  unfold into Cephalopod Coordination Protocol on load and when crossing the
  breakpoint. The artwork has a separate entrance animation.
- [StageShader.svelte](../crates/server/web/src/components/StageShader.svelte)
  uses Paper's Gem Smoke and the preprocessed `public/squid-smoke.png` squid
  texture. The requested direction is a slow, wavy plume across the left
  stage, with the squid's eyes still. The default accent is neutral white in
  dark mode and smoky near-black in light mode. Other accents use the selected
  theme's color. Keep the smoke subdued. The shader pauses in the collapsed
  column, renders a still frame when reduced motion is set on load, and falls
  back to the plain squid when the texture or WebGL fails.
- [LoginView.svelte](../crates/server/web/src/components/LoginView.svelte)
  has a tinted key hint, a round Sign in action, and a shield icon beside the
  reusable-link action. The icon discloses the warning on hover and focus. The
  footer has copyright, license, and source links in place of the server
  version. The reusable link carries the admin key in its URL fragment.
- [app.css](../crates/server/web/src/app.css) provides the shared Instrument
  Sans and JetBrains Mono fonts, stage layout, and motion styles. The font
  files and their OFL texts are mapped in the Rust build and asset handler.

## Next pass

1. Review `/admin/` in dark and light ink themes and with a colored accent.
   Resize both ways across `64rem`, then check a narrow phone width. Verify the
   artwork stays on the left during the slide, the name unfolds on both sides
   of the breakpoint, and the full name and warning fit. Check the appearance
   control alignment, reduced motion, and the warning with keyboard and touch.
2. Wire the smoke into the embedded panel before release. Vite serves
   `public/squid-smoke.png`, but `crates/server/build.rs` and
   `crates/server/src/workspace_http/panel.rs` do not yet embed or serve
   `/admin/squid-smoke.png`. Add it with `image/png` and extend the existing
   asset test in `crates/server/tests/workspace_browser/panel.rs`. Paper's
   `ShaderMount` also injects a style element. Supply its canvas styles in the
   bundled stylesheet and avoid the runtime injection. Verify the actual
   HTTPS build under the existing CSP. Include Paper's Apache-2.0 `LICENSE`
   and `NOTICE` with the distributed shader bundle.
3. Confirm the footer text before release. The repository's license identifier
   is `AGPL-3.0-or-later`. Review which source the link should point to for
   deployed builds and confirm the `501(c)(3)` wording with the maintainer.
4. If extending the layout to other signed-out screens, start at the routing in
   [main.ts](../crates/server/web/src/main.ts) for setup and join and
   [App.svelte](../crates/server/web/src/App.svelte) for the locked screen.
   Those screens still use their existing layouts. Preserve the setup and
   enrollment fragment handling, form behavior, and authentication contracts.

## Checks

Run these from the repository root after installing the frontend and repository
tools:

```sh
npm --prefix crates/server/web run check
npm --prefix crates/server/web run build
node --test tests/workspace_panel_wiring.mjs
make check
```

The Vite preview exercises the UI and the proxy. Verify the embedded asset
routes and CSP against a locally built Rust server.

The checkpoint passed the Svelte check, Vite build, 472 Node tests, and the
Rust panel asset test. Vite reported a 506 kB JavaScript bundle, above its
500 kB warning threshold. The first `make check` run stopped during coverage
at `hyper_preserves_first_masked_tls_clienthello_buffered_with_upgrade`.
The same test passed in isolation and on the full retry. The retry passed
through coverage (87.70%), CLI integration, and test integrity, then stopped
when the sandbox blocked Cargo from writing to its dependency cache. The
protocol API gate passed separately with cache access.
