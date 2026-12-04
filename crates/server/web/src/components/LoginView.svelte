<script lang="ts">
  // Sign-in. The key is cleared from the field as soon as it is submitted, and a
  // reusable link is only produced on request because it carries the key itself.
  import {Eye, EyeOff, Link2, ShieldAlert, CircleAlert, KeyRound} from '@lucide/svelte';
  import RoundButton from '../lib/ui/RoundButton.svelte';
  import Input from '../lib/ui/Input.svelte';
  import Field from '../lib/ui/Field.svelte';
  import StageFrame from './StageFrame.svelte';
  import {app} from '../lib/app.svelte';
  import {viewLifetime} from '../lib/viewLifecycle.js';
  const scoped = viewLifetime(app);
  const copyText = (value: string) => scoped().copyText(value);

  let key = $state('');
  let shown = $state(false);
  let error = $state('');
  let link = $state('');
  let keyInput = $state<HTMLInputElement | null>(null);
  let linkInput = $state<HTMLInputElement | null>(null);
  let card = $state<HTMLDivElement | null>(null);
  const reduced = matchMedia('(prefers-reduced-motion: reduce)');

  function shake() {
    if (reduced.matches) return;
    card?.animate([{transform: 'translateX(0)'}, {transform: 'translateX(-7px)'}, {transform: 'translateX(6px)'}, {transform: 'translateX(-4px)'}, {transform: 'translateX(2px)'}, {transform: 'translateX(0)'}],
      {duration: 420, easing: 'cubic-bezier(0.36, 0.07, 0.19, 0.97)'});
  }

  $effect(() => { keyInput?.focus(); });

  function submit(event: SubmitEvent) {
    event.preventDefault();
    const value = key.trim();
    if (!value) { error = 'Enter an admin key.'; shake(); keyInput?.focus(); return; }
    key = '';
    link = '';
    error = '';
    void app.run(async () => {
      try { await app.login(value); }
      catch (failure) {
        error = (failure as Error).message;
        shake();
        keyInput?.focus();
      }
    }, 'login');
  }

  async function copyLink() {
    if (!key.trim()) { error = 'Enter your key first, then copy the link before signing in.'; keyInput?.focus(); return; }
    error = '';
    const value = `${location.origin}/admin#key=${encodeURIComponent(key.trim())}`;
    const generation = app.generation;
    if (!await copyText(value) && generation === app.generation && key) {
      link = value;
      queueMicrotask(() => { linkInput?.focus(); linkInput?.select(); });
    }
  }
</script>

<StageFrame bind:card busy={app.working('login') || app.working('boot')}>
  <div class="my-auto w-full max-w-md py-10">
    <h1 id="page-title" tabindex="-1" class="text-5xl font-normal tracking-[-0.04em] outline-none sm:text-6xl">Sign in</h1>
    <p class="mt-6 flex items-center gap-3 rounded-lg bg-foreground/[0.04] px-4 py-3 text-sm dark:bg-foreground/[0.06]">
      <KeyRound class="size-4 shrink-0 text-primary" aria-hidden="true" />Use an instance or workspace admin key.
    </p>
    <form id="login-form" class="mt-10 grid gap-2" onsubmit={submit} novalidate>
      <label for="key" class="text-xs font-medium">Admin key</label>
      <div class="relative flex items-center border-b border-foreground/25 transition-colors focus-within:border-foreground">
        <input id="key" type={shown ? 'text' : 'password'} autocomplete="off" spellcheck={false} bind:value={key} bind:this={keyInput}
          oninput={() => { link = ''; error = ''; }} placeholder="ccp_admin_…"
          class="h-11 w-full min-w-0 bg-transparent pr-10 font-mono text-base outline-none placeholder:text-muted-foreground/60"
          aria-invalid={error ? true : undefined} aria-describedby={error ? 'key-error' : undefined} />
        <button type="button" onclick={() => (shown = !shown)} aria-label={shown ? 'Hide key' : 'Show key'} aria-pressed={shown}
          class="absolute inset-y-0 right-0 flex w-10 cursor-pointer items-center justify-end text-muted-foreground outline-none hover:text-foreground focus-visible:text-foreground [&_svg]:size-4">
          {#if shown}<EyeOff aria-hidden="true" />{:else}<Eye aria-hidden="true" />{/if}
        </button>
      </div>
      {#if error}
        <p id="key-error" role="alert" class="flex items-start gap-1.5 text-sm text-destructive">
          <CircleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" />{error}
        </p>
      {/if}
      <div class="mt-2 flex items-center gap-1.5">
        <button type="button" onclick={copyLink} aria-describedby="link-warning"
          class="flex w-fit cursor-pointer items-center gap-2 rounded text-xs text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring [&_svg]:size-3.5">
          <Link2 aria-hidden="true" /> Copy reusable login link
        </button>
        <!-- The warning shows on hover or keyboard focus, and is read with the copy button. -->
        <span class="group relative flex">
          <button type="button" aria-label="Why keep a reusable link private" aria-describedby="link-warning"
            class="flex size-6 cursor-help items-center justify-center rounded text-muted-foreground outline-none hover:text-destructive focus-visible:text-destructive focus-visible:ring-2 focus-visible:ring-ring [&_svg]:size-3.5">
            <ShieldAlert aria-hidden="true" />
          </button>
          <span id="link-warning" role="tooltip"
            class="invisible absolute top-full left-1/2 z-20 mt-2 w-64 -translate-x-1/2 rounded-md border bg-popover px-3 py-2 text-xs leading-relaxed text-popover-foreground opacity-0 shadow-md transition-opacity group-focus-within:visible group-focus-within:opacity-100 group-hover:visible group-hover:opacity-100">
            A reusable link contains your key, so anyone with it has that key's access. Keep it private and revoke the key to invalidate it.
          </span>
        </span>
      </div>
      {#if link}
        <div class="mt-3">
          <Field id="login-link" label="Reusable login link (keep private)">
            <Input id="login-link" readonly value={link} bind:ref={linkInput} class="font-mono text-xs" />
          </Field>
        </div>
      {/if}
    </form>
  </div>
  <div class="flex items-end justify-between gap-6">
    <!-- AGPL-3.0 section 13: users of this network service are offered its source. -->
    <p class="max-w-xs text-xs leading-relaxed text-muted-foreground">
      © 2026 Squid Proxy Lovers <span class="whitespace-nowrap">501(c)(3)</span>. Free software under the
      <a href="https://www.gnu.org/licenses/agpl-3.0.html" target="_blank" rel="noreferrer" class="whitespace-nowrap underline decoration-foreground/25 underline-offset-4 hover:text-foreground hover:decoration-foreground">AGPL-3.0</a>;
      <a href="https://github.com/Squid-Proxy-Lovers/ccp" target="_blank" rel="noreferrer" class="whitespace-nowrap underline decoration-foreground/25 underline-offset-4 hover:text-foreground hover:decoration-foreground">source code</a>.
    </p>
    <RoundButton type="submit" form="login-form" busy={app.working('login') || app.working('boot')}>Sign in</RoundButton>
  </div>
</StageFrame>
