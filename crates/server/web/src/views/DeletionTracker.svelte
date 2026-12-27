<script lang="ts">
  // Workspace deletion tracking. Lives in page memory (`app.deletion`) across
  // sign-in changes, holds only body-free IDs and receipts, and only ever
  // reads status: it never resends a deletion. Renders nothing when idle.
  import {tick, type Snippet} from 'svelte';
  import SessionRecovery from '../components/SessionRecovery.svelte';
  import {ChevronDown, CircleCheck, CircleHelp, Clock3, Copy, KeyRound, RefreshCw} from '@lucide/svelte';
  import Button from '../lib/ui/Button.svelte';
  import Field from '../lib/ui/Field.svelte';
  import Textarea from '../lib/ui/Textarea.svelte';
  import {app} from '../lib/app.svelte';
  import {viewLifetime} from '../lib/viewLifecycle.js';
  const scoped = viewLifetime(app);
  import {stamp} from '../lib/notify.svelte';
  import {deletionTracking} from '../lib/model.js';
  import {deletionSignIn, deletionTitle, inspectDeletion, tracked as current} from './settings/deletion';

  let {class: className = '', action}: {class?: string; action?: Snippet} = $props();

  const tracked = $derived(current(scoped()));
  const receipt = $derived(tracked?.receipt ?? null);
  const details = $derived(tracked ? deletionTracking(tracked.reference, receipt) as string : '');
  const canInspect = $derived(Boolean(tracked && app.session && !app.locked && app.session.identity.scope.kind === 'instance'
    && app.session.instance_id === tracked.reference.instance_id));
  const title = $derived(deletionTitle(receipt));
  const note = $derived(receipt
    ? `${receipt.completed_at === null ? 'Started' : 'Finished'} ${stamp(receipt.completed_at ?? receipt.started_at)}`
    : 'Check the status with an instance admin key.');
  const StatusIcon = $derived(!receipt ? CircleHelp : receipt.completed_at === null ? Clock3 : CircleCheck);
  let manualCopy = $state('');

  let heading: HTMLHeadingElement | null = $state(null);
  // When the control that opened or updated tracking disappears, land on the tracker.
  $effect(() => {
    if (!heading) return;
    void title;
    const visit = scoped();
    void tick().then(() => visit.effect(() => {
      if (!document.activeElement || document.activeElement === document.body) heading?.focus();
    }));
  });

  async function forget() {
    const visit = scoped();
    const {confirmAction, notice} = visit;
    const value = tracked;
    if (!value) return;
    if (!await confirmAction({title: 'Forget tracking?', confirm: 'Forget tracking', destructive: true,
      body: 'This removes the details from this tab. Any deletion already requested will continue.'})) return;
    if (!visit.isCurrent() || tracked !== value) return;
    if (visit.pending === value.reference) visit.pending = null;
    visit.deletion = null;
    notice('Tracking removed from this tab.', 'info');
    await tick();
    visit.effect(() => document.getElementById('page-title')?.focus());
  }

  function changeKey() {
    app.lock(deletionSignIn);
  }

  async function copyTracking() {
    const visit = scoped();
    const original = tracked;
    const text = details;
    const copied = await visit.copyText(text);
    if (!visit.isCurrent() || tracked !== original) return;
    manualCopy = copied ? '' : text;
    if (copied) return;
    await tick();
    visit.effect(() => {
      const field = document.getElementById('deletion-tracking');
      if (field instanceof HTMLTextAreaElement && tracked === original) {
        field.focus();
        field.select();
      }
    });
  }
</script>

{#if tracked}
  {#snippet fallback()}
    {#if manualCopy && manualCopy === details}
      <Field id="deletion-tracking" label="Copy these details manually" class="grid-cols-1">
        <Textarea id="deletion-tracking" readonly value={manualCopy} rows={5} class="min-w-0 font-mono text-xs" />
      </Field>
    {/if}
  {/snippet}

  {#snippet trackingDetails()}
    <dl class="mt-3 grid gap-3 [overflow-wrap:anywhere]">
      <div>
        <dt class="text-xs text-muted-foreground">Workspace ID</dt>
        <dd class="mt-1 font-mono text-xs select-all">{tracked.reference.workspace_id}</dd>
      </div>
      <div>
        <dt class="text-xs text-muted-foreground">Operation ID</dt>
        <dd class="mt-1 font-mono text-xs select-all">{tracked.reference.operation_id}</dd>
      </div>
      <div>
        <dt class="text-xs text-muted-foreground">Instance ID</dt>
        <dd class="mt-1 font-mono text-xs select-all">{tracked.reference.instance_id}</dd>
      </div>
      {#if receipt?.completed_at != null}
        <div>
          <dt class="text-xs text-muted-foreground">Started</dt>
          <dd>{stamp(receipt.started_at)}</dd>
        </div>
      {/if}
    </dl>
    <p class="mt-4 text-pretty text-muted-foreground">Copy these details before closing or reloading this tab.</p>
    {#if app.locked}
      <Button variant="outline" class="mt-2 h-10 w-full" onclick={copyTracking}>
        <Copy aria-hidden="true" /> Copy tracking details
      </Button>
      {@render fallback()}
    {/if}
    <Button variant="ghost" class={['min-h-11 text-destructive hover:text-destructive', app.locked ? 'w-full' : 'mt-2']}
      onclick={() => app.run(forget, 'deletion-forget')}>Forget tracking</Button>
  {/snippet}

  <section aria-label="Workspace deletion" class={['min-w-0 text-sm', !app.locked && 'grid grid-cols-1 gap-2', className]}>
    {#if action}
      <SessionRecovery {note} {action} label="Tracking details">
        {@render trackingDetails()}
      </SessionRecovery>
    {:else if app.locked}
      <details class="group">
        <summary class="mx-auto flex min-h-11 w-fit cursor-pointer list-none items-center gap-1.5 rounded text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
          {title} <ChevronDown class="size-4 group-open:rotate-180" aria-hidden="true" />
        </summary>
        <div class="grid grid-cols-1 gap-2">
          <p class="text-center text-muted-foreground">{note}</p>
          {@render trackingDetails()}
        </div>
      </details>
    {:else}
      <div class="flex items-center justify-between gap-3">
        <div class="flex min-w-0 items-center gap-3" role="status">
          <StatusIcon class="size-5 shrink-0 text-muted-foreground" aria-hidden="true" />
          <div class="min-w-0">
            <h2 bind:this={heading} tabindex="-1" class="font-semibold outline-none focus-visible:ring-2 focus-visible:ring-ring">{title}</h2>
            {#if receipt}<p class="mt-0.5 text-xs text-muted-foreground">{note}</p>{/if}
          </div>
        </div>
        <button type="button" onclick={copyTracking} aria-label="Copy tracking details" title="Copy tracking details"
          class="inline-flex min-h-10 shrink-0 cursor-pointer items-center gap-1.5 rounded-md px-2 font-medium outline-none hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring">
          <Copy class="size-4" aria-hidden="true" /><span class="hidden sm:inline">Copy</span>
        </button>
      </div>
      {@render fallback()}
      <details class="group">
        <summary class="flex min-h-8 w-fit cursor-pointer list-none items-center gap-1.5 rounded text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
          Tracking details <ChevronDown class="size-4 group-open:rotate-180" aria-hidden="true" />
        </summary>
        {@render trackingDetails()}
      </details>
    {/if}
    {#if !app.locked}
      <p class="text-pretty text-muted-foreground">
        {#if !receipt}
          The request may still complete. Check the status before submitting another deletion.
        {:else if receipt.completed_at === null}
          Access has ended. Cleanup can take several hours.
        {:else}
          Live content and history are gone. Security records and backups follow separate retention rules.
        {/if}
        {#if !canInspect}Use an instance admin key from this server to check status.{/if}
      </p>
      <div>
        {#if canInspect}
          <Button variant="outline" busy={app.working('deletion-status')}
            onclick={() => app.run(() => tracked && inspectDeletion(scoped(), tracked), 'deletion-status')}><RefreshCw /> Check status</Button>
        {:else if app.session}
          <Button variant="outline" disabled={app.busy} onclick={changeKey}><KeyRound /> Change key</Button>
        {/if}
      </div>
    {/if}
  </section>
{/if}
