<script lang="ts">
  // Instance-only server updates. Reads status on open, polls only while the
  // server reports checking or installing, and sends a check or install only
  // on an explicit click. Install asks first and is never resent.
  import {onMount, tick} from 'svelte';
  import {KeyRound, RefreshCw} from '@lucide/svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Alert from '../lib/ui/Alert.svelte';
  import Badge from '../lib/ui/Badge.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Delayed from '../lib/ui/Delayed.svelte';
  import Empty from '../lib/ui/Empty.svelte';
  import SkeletonCard from '../lib/ui/skeleton/SkeletonCard.svelte';
  import StatusCard from './updates/StatusCard.svelte';
  import ModeCard from './updates/ModeCard.svelte';
  import ClientCard from './updates/ClientCard.svelte';
  import {app as panelApp} from '../lib/app.svelte';
  import {mountedView, reloadView} from '../lib/viewLifecycle.js';
  import {ReadTask} from '../lib/readTask.js';
  import {UPDATES_PATH, MODE_DETAILS, actionNotice, pollDelay, runUpdateAction, updateFailure, updateStatus} from '../lib/serverUpdates.js';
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
      receive: data => { status = data; failed = ''; failures = 0; },
      error: error => {
        if (app.locked) return;
        failed = updateFailure(error, 'read'); failures += 1;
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

  async function restoreFocus(action: () => Promise<void>): Promise<void> {
    await action();
    await tick();
    app.effect(() => {
      if (document.activeElement === document.body) document.getElementById('update-status')?.focus();
    });
  }

  async function act(action: UpdateAction): Promise<void> {
    const outcome = await runUpdateAction({
      confirm: options => app.confirmAction(options),
      request: (path, body) => app.request(path, body),
    }, action, status);
    if (outcome.kind === 'declined' || app.locked || !app.isCurrent()) return;
    // A status read started before this acknowledgement may still report idle.
    reader.invalidate();
    if (outcome.kind === 'done') {
      status = outcome.status; unconfirmed = ''; failed = ''; failures = 0;
      notice(...actionNotice(action, outcome.status));
      return;
    }
    // Never resend: read what the server actually did.
    unconfirmed = outcome.message;
    await load();
  }
</script>

<div class="space-y-6">
  <PageHeader title="Server updates" description="Check for and install stable CCP server releases. Clients update separately.">
    {#snippet meta()}
      <Badge tone="outline">Instance admin</Badge>
      {#if status}<span>{MODE_DETAILS[status.mode].label} updates</span>{/if}
    {/snippet}
  </PageHeader>

  {#if !app.instanceScope}
    <Empty icon={KeyRound} title="Instance admin key required"
      description="Sign in with an instance admin key to check or install server updates." />
  {:else}
    {#if failed}
      <Alert tone="destructive" title="Update status unavailable" live>
        {#snippet action()}
          <Button size="sm" variant="outline" busy={app.working('updates-load')} onclick={() => app.run(() => restoreFocus(load), 'updates-load')}><RefreshCw /> Try again</Button>
        {/snippet}
        <p>{failed}</p>
      </Alert>
    {/if}
    {#if status}
      <div class="grid items-start gap-6 xl:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
        <StatusCard {status} {unconfirmed} oncheck={() => app.run(() => act('check'), 'updates-check')}
          oninstall={() => app.run(() => restoreFocus(() => act('install')), 'updates-install')} />
        <ModeCard mode={status.mode} />
      </div>
    {:else if !failed}
      <Delayed>
        <div class="grid items-start gap-6 xl:grid-cols-[minmax(0,3fr)_minmax(0,2fr)]">
          <SkeletonCard action lines={4} label="Loading update status" />
          <SkeletonCard lines={3} />
        </div>
      </Delayed>
    {/if}
    <ClientCard />
  {/if}
</div>
