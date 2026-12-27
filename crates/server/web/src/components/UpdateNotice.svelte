<script lang="ts">
  import {tick, untrack} from 'svelte';
  import {ArrowRight, X} from '@lucide/svelte';
  import {app as panelApp} from '../lib/app.svelte';
  import {mountedView, reloadView} from '../lib/viewLifecycle.js';
  import {ReadTask} from '../lib/readTask.js';
  import {UPDATES_PATH, pollDelay, updateStatus} from '../lib/serverUpdates.js';
  import {confirmState} from '../lib/ui/confirm.svelte';
  import {toasts} from '../lib/notify.svelte';
  import PixelArt from './PixelArt.svelte';

  let {drawer}: {drawer: boolean} = $props();
  const app = mountedView(panelApp);
  const reader = new ReadTask(app);
  let visible = $state(!document.hidden);
  let unsupported = false;
  let failures = $state(0);
  let discovering = $state(false);
  let dismissedFailure = $state(false);

  // Read the server's existing result. Only the Updates page can ask
  // the server to check a release or install it.
  async function load() {
    if (unsupported || !app.instanceScope || app.locked || app.view === 'updates' || !visible) return;
    await reader.run(async api => updateStatus(await api.read(UPDATES_PATH)), {
      receive: status => {
        failures = 0;
        discovering = false;
        app.observeUpdate(status);
      },
      error: error => {
        const code = (error as {status?: number})?.status;
        unsupported = code === 404;
        discovering = !app.serverUpdates && (!code || code === 408 || code === 429 || code >= 500);
        failures += 1;
        if (unsupported || !pollDelay(app.serverUpdates, failures)) app.observeUpdate(null);
      },
    });
  }
  reloadView(app, load);

  // A navigation can retire the initial read before capability discovery.
  // A manual refresh has its own reload callback.
  $effect(() => {
    void app.generation;
    if (!visible || app.view === 'updates') { reader.invalidate(); return; }
    untrack(() => {
      if (!app.serverUpdates && !app.working('refresh') && !discovering) void load();
    });
  });
  $effect(() => {
    // Navigation retires any in-flight read, including a just-fired poll.
    // Resume a busy poll or a bounded retry of initial capability discovery.
    void app.generation;
    if (!visible || app.view === 'updates' || app.working('refresh')) return;
    const delay = pollDelay(app.serverUpdates, failures, discovering);
    if (delay === null) return;
    const timer = setTimeout(() => void load(), delay);
    return () => clearTimeout(timer);
  });

  function visibility() {
    visible = !document.hidden;
    if (!visible || app.working('refresh')) return;
    // The polling effect already owns any scheduled retry.
    if ((app.serverUpdates || discovering) && pollDelay(app.serverUpdates, failures, discovering) === null) void load();
  }

  const release = $derived(app.offeredUpdate);
  const dismissals = $state<string[]>([]);
  const dismissed = $derived(dismissals.find(version => version === release));
  $effect(() => {
    if (app.view === 'updates' && release && !dismissed) dismissals.push(release);
  });
  const quiet = $derived(drawer || app.dirty || app.pending || app.createdWorkspace ||
    app.accessSecret || app.deletion || confirmState.current || toasts.length);
  const unavailable = $derived(discovering && !app.serverUpdates && !dismissedFailure &&
    pollDelay(null, failures, true) === null);
  const candidate = $derived(!app.locked && !quiet && release !== dismissed && app.view !== 'updates'
    ? release ?? (unavailable ? 'retry' : null) : null);

  // Defer a new notice while busy, but keep an existing one mounted so
  // repeated actions don't replay its entrance or drop keyboard focus.
  let shown = $state<string | null>(null);
  let notice = $state<HTMLElement>();
  let previous: HTMLElement | null = null;
  function rememberFocus(event: FocusEvent) {
    const from = event.relatedTarget;
    if (from instanceof HTMLElement && !notice?.contains(from)) previous = from;
  }
  $effect.pre(() => {
    if (candidate === shown) return;
    if (shown && notice?.contains(document.activeElement)) {
      const target = previous;
      void tick().then(() => {
        if (document.activeElement !== document.body || app.view === 'updates') return;
        if (target?.isConnected) target.focus({preventScroll: true});
        if (document.activeElement === document.body) document.getElementById('page-title')?.focus();
      });
    }
    shown = visible && !app.busy ? candidate : null;
  });
</script>

<svelte:document onvisibilitychange={visibility} />

{#if shown}
  <aside bind:this={notice} onfocusin={rememberFocus} aria-label={release ? 'Server update available' : 'Update status unavailable'}
    class="panel-notices fixed right-4 bottom-4 z-40 flex w-[min(22rem,calc(100vw-2rem))] items-center gap-4 rounded-2xl border bg-popover p-4 text-popover-foreground shadow-xl motion-safe:animate-[rise_0.35s_ease-out] sm:right-6 sm:bottom-6">
    {#if release}
      <div class="relative grid size-16 shrink-0 place-items-center overflow-hidden rounded-xl bg-primary/[0.08] text-primary-ink">
        <PixelArt swim class="w-8 overflow-visible" />
        <svg aria-hidden="true" class="absolute inset-0 size-full" viewBox="0 0 32 32" fill="currentColor" shape-rendering="crispEdges">
          <path d="M24 4h1v1h1v1h-1v1h-1V6h-1V5h1zM6 11h1v1H6zM26 18h1v1h-1z" />
          <path d="M4 19h1v1H4zM10 5h1v1h-1zM19 28h6v1h-6zM7 26h7v1H7z" opacity=".4" />
        </svg>
      </div>
      <div class="min-w-0 flex-1 space-y-1 [overflow-wrap:anywhere]">
        <div role="status">
          <p class="pr-6 text-[15px] font-semibold tracking-tight">Update available</p>
          <p class="mt-0.5 flex flex-wrap items-center gap-x-2 text-sm text-muted-foreground">
            <span>CCP {app.serverUpdates?.current}</span>
            <ArrowRight class="size-3.5" aria-hidden="true" />
            <strong class="font-semibold text-foreground">{release}</strong>
          </p>
        </div>
        <button type="button" class="inline-flex min-h-7 cursor-pointer items-center gap-1.5 rounded text-sm font-medium text-primary-ink outline-none hover:underline focus-visible:ring-2 focus-visible:ring-ring aria-disabled:cursor-not-allowed aria-disabled:opacity-50"
          aria-disabled={app.busy}
          onclick={() => app.run(() => app.navigate('updates'), 'nav:updates')}>
          Review update <ArrowRight aria-hidden="true" class="size-4" />
        </button>
      </div>
    {:else}
      <div class="min-w-0 flex-1 pr-6 text-sm">
        <p role="status" class="font-medium">Update status unavailable</p>
        <button type="button" class="min-h-8 cursor-pointer rounded text-primary-ink hover:underline focus-visible:ring-2 focus-visible:ring-ring aria-disabled:opacity-50"
          aria-disabled={app.busy} aria-busy={app.working('updates-discover')} onclick={() => app.run(load, 'updates-discover')}>
          {app.working('updates-discover') ? 'Retrying…' : 'Retry status check'}
        </button>
      </div>
    {/if}
    <button type="button" class="absolute top-2 right-2 grid size-8 cursor-pointer place-items-center rounded-lg text-muted-foreground outline-none hover:bg-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
      aria-label={release ? 'Dismiss update' : 'Dismiss update status warning'}
      onclick={() => { if (release) dismissals.push(release); else dismissedFailure = true; }}>
      <X aria-hidden="true" class="size-4" />
    </button>
  </aside>
{/if}
