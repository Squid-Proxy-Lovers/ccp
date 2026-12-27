<script lang="ts">
  // Instance-only server updates. Reads status on open, polls only while the
  // server reports checking or installing. Mode changes are separate from
  // check and install requests. No writes are retried.
  import {onMount, tick} from 'svelte';
  import {CircleHelp, RefreshCw} from '@lucide/svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Alert from '../lib/ui/Alert.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Delayed from '../lib/ui/Delayed.svelte';
  import Empty from '../lib/ui/Empty.svelte';
  import Popover from '../lib/ui/Popover.svelte';
  import Skeleton from '../lib/ui/Skeleton.svelte';
  import StatusCard from './updates/StatusCard.svelte';
  import ModeCard from './updates/ModeCard.svelte';
  import ClientCard from './updates/ClientCard.svelte';
  import {app as panelApp} from '../lib/app.svelte';
  import {mountedView, reloadView} from '../lib/viewLifecycle.js';
  import {ReadTask} from '../lib/readTask.js';
  import {UPDATES_PATH, actionNotice, pollDelay, runUpdateAction, updateFailure, updateStatus} from '../lib/serverUpdates.js';
  import type {ServerUpdates, UpdateAction} from '../lib/types';

  const app = mountedView(panelApp);
  const {notice} = app;

  let status = $state.raw<ServerUpdates | null>(null);
  let failed = $state('');
  let failures = $state(0);
  let unconfirmed = $state('');

  const reader = new ReadTask(app);
  async function load(): Promise<void> {
    if (!app.instanceScope) return;
    await reader.run(async readApp => updateStatus(await readApp.read(UPDATES_PATH)), {
      receive: data => {
        status = data; failed = ''; failures = 0;
        app.observeUpdate(status);
      },
      error: error => {
        if (app.locked) return;
        failed = updateFailure(error, 'read'); failures += 1;
        app.observeUpdate(null);
      },
    });
  }
  reloadView(app, load);
  onMount(() => { void load(); });

  // Polls only while the server is busy. Cleanup stops it on unmount or change.
  $effect(() => {
    const delay = pollDelay(status, failures);
    if (delay === null) return;
    const timer = setTimeout(() => void load(), delay);
    return () => clearTimeout(timer);
  });

  async function restoreFocus(action: () => Promise<void>, target = 'update-status'): Promise<void> {
    await action();
    await tick();
    app.effect(() => {
      if (document.activeElement === document.body) document.getElementById(target)?.focus();
    });
  }

  async function act(action: UpdateAction, mode?: ServerUpdates['mode']): Promise<void> {
    if (!app.instanceScope || (action === 'set_mode' && failed)) return;
    const outcome = await runUpdateAction({
      confirm: options => app.confirmAction(options),
      request: (path, body) => app.request(path, body),
    }, action, status, mode);
    if (outcome.kind === 'declined' || app.locked || !app.isCurrent()) return;
    // A status read started before this acknowledgement may still report idle.
    reader.invalidate();
    if (outcome.kind === 'done') {
      status = outcome.status; unconfirmed = ''; failed = ''; failures = 0;
      app.observeUpdate(status);
      notice(...actionNotice(action, outcome.status));
      return;
    }
    // Never resend: read what the server actually did.
    unconfirmed = outcome.message;
    await load();
  }
</script>

<div class="@container page-stack [overflow-wrap:anywhere]">
  <PageHeader title="Server updates">
    {#snippet actions()}
      <Popover label="How server updates work" class="max-h-[60dvh] w-80 max-w-[calc(100vw-2rem)] overflow-y-auto"
        triggerClass="grid size-8 place-items-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground">
        {#snippet trigger()}<CircleHelp class="size-4" aria-hidden="true" />{/snippet}
        {#snippet children()}
          <div class="space-y-3 text-sm leading-relaxed [&_strong]:font-semibold">
            <h2 class="font-semibold">How server updates work</h2>
            <p>CCP checks GitHub for stable releases and prefers a <strong>patch in your current series</strong>.</p>
            <p>Back up the server binary and data first. Installation requires a writable standalone binary and the GitHub CLI on the host.</p>
            <p><strong>Restart the server</strong> after installation to load the new version. Clients update separately.</p>
          </div>
        {/snippet}
      </Popover>
    {/snippet}
  </PageHeader>

  {#if !app.instanceScope}
    <Empty art="key" title="Instance admin key required" description="Sign in with an instance admin key to manage server updates." />
  {:else}
    {#if failed}
      <Alert tone="destructive" title="Update status unavailable" live>
        <p>{failed}</p>
        {#if status}<p>Showing the last known status.</p>{/if}
        <Button class="mt-2" size="sm" variant="outline" disabled={app.busy} busy={app.working('updates-load')} onclick={() => app.run(() => restoreFocus(load), 'updates-load')}>
          <RefreshCw aria-hidden="true" /> Try again
        </Button>
      </Alert>
    {/if}
    {#if unconfirmed}
      <Alert tone="warning" title="Request not confirmed" live><p>{unconfirmed}</p></Alert>
    {/if}
    {#if status}
      <div class="grid max-w-6xl grid-cols-1 items-start gap-8 @min-[46rem]:grid-cols-[minmax(0,3fr)_minmax(18rem,2fr)]">
        <StatusCard {status} stale={Boolean(failed)} oncheck={() => app.run(() => act('check'), 'updates-check')}
          oninstall={() => app.run(() => restoreFocus(() => act('install')), 'updates-install')} />
        <div class="min-w-0 space-y-8">
          <ModeCard {status} stale={Boolean(failed)} busy={app.busy} saving={app.working('updates-mode')}
            onmode={mode => app.run(() => restoreFocus(() => act('set_mode', mode), 'update-mode'), 'updates-mode')} />
          <ClientCard />
        </div>
      </div>
    {:else if failed}
      <div class="max-w-xl"><ClientCard /></div>
    {:else}
      <Delayed>
        <div role="status" class="grid max-w-6xl grid-cols-1 gap-8 @min-[46rem]:grid-cols-[minmax(0,3fr)_minmax(18rem,2fr)]">
          <span class="sr-only">Loading update status</span>
          <Skeleton class="h-80 rounded-2xl" />
          <div class="space-y-4">
            <Skeleton class="h-5 w-40" />
            <Skeleton class="h-3 w-4/5" />
            <Skeleton class="h-3 w-1/2" />
          </div>
        </div>
      </Delayed>
    {/if}
  {/if}
</div>
