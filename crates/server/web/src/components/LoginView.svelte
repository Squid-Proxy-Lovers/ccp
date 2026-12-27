<script lang="ts">
  import {tick} from 'svelte';
  import {ArrowRight, ArrowUpRight, CircleAlert, Eye, EyeOff, KeyRound, Link2, ShieldAlert} from '@lucide/svelte';
  import Button from '../lib/ui/Button.svelte';
  import Input from '../lib/ui/Input.svelte';
  import Field from '../lib/ui/Field.svelte';
  import StageFrame from './StageFrame.svelte';
  import ProviderLogin from './ProviderLogin.svelte';
  import {app} from '../lib/app.svelte';
  import {viewLifetime} from '../lib/viewLifecycle.js';

  let {inline = false, placeholder = 'ccp_admin_…'}: {
    inline?: boolean; placeholder?: string;
  } = $props();
  const scoped = viewLifetime(app);
  const busy = $derived(app.working('login') || app.working('boot'));
  let key = $state('');
  let shown = $state(false);
  let available = $state(false);
  let ready = $state(false);
  let fallback = $state(false);
  let useKey = $state(false);
  let error = $state('');
  let link = $state('');
  let warning = $state<'hover' | 'focus' | 'pinned' | null>(null);
  let keyInput = $state<HTMLInputElement | null>(null);
  let linkInput = $state<HTMLInputElement | null>(null);
  let pendingCopy: ReturnType<typeof scoped> | undefined;

  $effect(() => {
    if (!inline) {
      if (useKey || (ready && !available && matchMedia('(pointer: fine)').matches)) keyInput?.focus();
      return;
    }
    // After the session handoff, put the cursor in the form on desktop.
    // Leave touch users in control of when their keyboard opens.
    if (!matchMedia('(pointer: fine)').matches) return;
    const focus = requestAnimationFrame(() => {
      if (document.activeElement?.id === 'page-title') keyInput?.focus({preventScroll: true});
    });
    return () => cancelAnimationFrame(focus);
  });

  // Keep key sign-in usable when discovery is slow or unavailable.
  $effect(() => {
    if (inline || ready) return;
    const timer = setTimeout(() => { fallback = true; }, 600);
    return () => clearTimeout(timer);
  });

  function clearFeedback() {
    // A late clipboard response must never reveal a previously entered key.
    pendingCopy?.dispose();
    link = '';
    error = '';
    warning = null;
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (app.busy) return;
    const value = key.trim();
    if (!value) {
      error = 'Enter an admin key.';
      keyInput?.focus();
      return;
    }
    clearFeedback();
    key = '';
    shown = false;
    void app.run(async () => {
      try {
        if (app.canResumeDrafts) await app.resumeDrafts(value);
        else if (app.locked) await app.signInAgain(value);
        else await app.login(value);
      }
      catch (failure) {
        error = (failure as Error).message;
        keyInput?.focus();
      }
    }, 'login');
  }

  async function copyLink() {
    if (busy) return;
    clearFeedback();
    if (!key.trim()) {
      error = 'Enter an admin key to copy a link.';
      keyInput?.focus();
      return;
    }
    const value = `${location.origin}/admin#key=${encodeURIComponent(key.trim())}`;
    const generation = app.generation;
    const scope = scoped();
    pendingCopy = scope;
    if (await scope.copyText(value) || !scope.isCurrent() || generation !== app.generation) return;
    link = value;
    await tick();
    if (scope.isCurrent()) {
      linkInput?.focus();
      linkInput?.select();
    }
  }
</script>

<svelte:window onkeydown={event => { if (event.key === 'Escape') warning = null; }} />

{#snippet form()}
  <form id="login-form" class={['grid grid-cols-1', inline ? 'mt-6 gap-4' : 'mt-8 gap-6']} onsubmit={submit} novalidate>
    <div class="grid gap-2">
      <label for="key" class="sr-only">{inline ? placeholder : 'Admin key'}</label>
      <div class="relative">
        <KeyRound class="pointer-events-none absolute top-1/2 left-3.5 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden="true" />
        <Input id="key" type={shown ? 'text' : 'password'} autocomplete="off" spellcheck={false}
          bind:value={key} bind:ref={keyInput} readonly={busy} {placeholder}
          oninput={() => { if (fallback && !ready) useKey = true; clearFeedback(); }}
          class={['h-12 pr-12 pl-10 text-base placeholder:text-muted-foreground focus-visible:ring-1!', inline ? 'rounded-lg' : 'font-mono']}
          aria-invalid={error ? true : undefined} aria-describedby={error ? 'key-error' : 'key-hint'} />
        <button type="button" disabled={busy} onclick={() => (shown = !shown)}
          aria-label={shown ? 'Hide key' : 'Show key'} aria-pressed={shown}
          class="absolute top-1/2 right-1 grid size-10 -translate-y-1/2 cursor-pointer place-items-center rounded text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring [&_svg]:size-4">
          {#if shown}<EyeOff aria-hidden="true" />{:else}<Eye aria-hidden="true" />{/if}
        </button>
      </div>
      {#if error}
        <p id="key-error" role="alert" class="flex items-start gap-2 text-sm text-destructive">
          <CircleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" />{error}
        </p>
      {/if}
    </div>
    <Button type="submit" class={['h-11 w-full', inline && 'rounded-lg']} {busy} disabled={inline && (app.busy || app.waitingForWorkspaceCreate)}>
      {busy ? 'Signing in…' : 'Sign in'} {#if !busy}<ArrowRight aria-hidden="true" />{/if}
    </Button>
  </form>
{/snippet}

{#if inline}
  {@render form()}
{:else}
  <StageFrame {busy}>
    <main class="mx-auto my-auto w-full max-w-[26rem] py-10 sm:py-14">
      <h1 id="page-title" tabindex="-1" class="stage-heading outline-none">Sign in</h1>
      <ProviderLogin bind:available bind:ready />
      {#if !ready && !fallback}<p role="status" class="sr-only">Loading sign-in options…</p>{/if}
      {#if available}
        <Button class="mt-3 h-11 w-full" variant="ghost" aria-expanded={useKey} aria-controls="key-login"
          onclick={() => {
            useKey = !useKey;
            if (!useKey) { key = ''; shown = false; warning = null; clearFeedback(); }
          }}>
          <KeyRound aria-hidden="true" /> {useKey ? 'Hide admin key' : 'Use an admin key'}
        </Button>
      {/if}
      <div id="key-login" hidden={available && !useKey}>
        {#if (!available && (ready || fallback)) || useKey}
          <p id="key-hint" class={['mt-2 text-pretty text-muted-foreground', available && 'sr-only']}>
            Use an instance or workspace admin key.
          </p>
          {@render form()}
          <div class="relative mt-4 flex items-center justify-center text-sm text-muted-foreground">
            <button type="button" onclick={copyLink} disabled={busy} aria-describedby="link-warning"
              class="inline-flex min-h-10 cursor-pointer items-center gap-2 rounded font-medium outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring">
              <Link2 class="size-4" aria-hidden="true" /> Copy reusable login link
            </button>
            <div role="presentation"
              onpointerenter={event => { if (event.pointerType === 'mouse' && !warning) warning = 'hover'; }}
              onpointerleave={() => { if (warning === 'hover') warning = null; }}>
              <button type="button" aria-label="Why keep a login link private?" aria-describedby="link-warning"
                aria-expanded={Boolean(warning)} aria-controls="link-warning"
                onfocus={event => { if (event.currentTarget.matches(':focus-visible')) warning = 'focus'; }}
                onblur={() => { warning = null; }}
                onclick={event => { event.currentTarget.focus(); warning = warning === 'pinned' ? null : 'pinned'; }}
                class="grid size-10 cursor-pointer place-items-center rounded text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring aria-expanded:text-foreground">
                <ShieldAlert class="size-4" aria-hidden="true" />
              </button>
              <p id="link-warning" role="tooltip" hidden={!warning}
                class="absolute top-full left-1/2 z-10 w-full max-w-xs -translate-x-1/2 rounded-lg border bg-popover px-4 py-3 leading-relaxed text-popover-foreground">
                Anyone with this link can sign in with your key. Keep it private. Revoke the key to disable the link.
              </p>
            </div>
          </div>
          {#if link}
            <Field id="login-link" label="Reusable login link (keep private)" class="mt-4 grid-cols-1">
              <Input id="login-link" readonly value={link} bind:ref={linkInput} class="font-mono text-xs" />
            </Field>
          {/if}
        {/if}
      </div>
    </main>

    <footer class="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 text-xs text-muted-foreground">
      <p>© 2026 Squid Proxy Lovers <span class="whitespace-nowrap">501(c)(3)</span></p>
      <div class="flex items-center gap-4">
        <a href="https://www.gnu.org/licenses/agpl-3.0.html" target="_blank" rel="noreferrer"
          class="inline-flex min-h-8 items-center gap-1 rounded underline-offset-4 outline-none hover:text-foreground hover:underline focus-visible:ring-2 focus-visible:ring-ring">
          AGPL-3.0-or-later <ArrowUpRight class="size-3.5" aria-hidden="true" />
        </a>
        <a href="https://github.com/Squid-Proxy-Lovers/ccp" target="_blank" rel="noreferrer"
          class="inline-flex min-h-8 items-center gap-1 rounded underline-offset-4 outline-none hover:text-foreground hover:underline focus-visible:ring-2 focus-visible:ring-ring">
          Source code <ArrowUpRight class="size-3.5" aria-hidden="true" />
        </a>
      </div>
    </footer>
  </StageFrame>
{/if}
