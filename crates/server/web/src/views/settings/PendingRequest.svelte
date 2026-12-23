<script lang="ts">
  // An unconfirmed settings write. Nothing retries automatically; the exact
  // original request stays available until it is resolved or explicitly forgotten.
  // Only policy changes (operation ID + base revision) offer an exact re-send.
  import {tick} from 'svelte';
  import {Copy, Eye, RotateCcw, Send, TriangleAlert} from '@lucide/svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Textarea from '../../lib/ui/Textarea.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {RetentionIntent} from '../../lib/model.js';
  import {StructureIntent} from './structure';
  import type {SettingsState, Uncertain} from './state.svelte';

  const app = mountedView(panelApp);
  const {copyText} = app;

  let {ctl, uncertain}: {ctl: SettingsState; uncertain: Uncertain} = $props();

  const transfer = $derived(uncertain.attempt.kind === 'transfer');
  const body = $derived(uncertain.attempt.body);
  const title = $derived(uncertain.stage === 'pending'
    ? transfer ? 'Transfer not confirmed' : 'Settings request not confirmed'
    : uncertain.stage === 'discarded' ? 'Local transfer copy discarded'
      : transfer ? 'Transfer request kept locally' : 'Request kept locally');
  const label = $derived(uncertain.stage === 'pending'
    ? transfer ? 'Original ownership transfer' : 'Original settings request'
    : transfer ? 'Local transfer copy' : 'Forgotten settings request');

  // Move keyboard users into the box when it appears, and keep them there when
  // its controls change underneath them.
  let heading: HTMLHeadingElement | null = $state(null);
  $effect(() => {
    void uncertain.stage;
    void tick().then(() => app.effect(() => {
      const box = heading?.closest('[data-pending-request]');
      if (!box?.contains(document.activeElement)) heading?.focus();
    }));
  });

  function retry() {
    const intent = uncertain.attempt;
    if (intent instanceof StructureIntent && ctl.ownerTools) {
      void app.run(() => ctl.changeStructure(intent), 'settings-retry');
      return;
    }
    if (intent instanceof RetentionIntent && ctl.canManageRetention) {
      void app.run(() => ctl.changeRetention(intent), 'settings-retry');
    }
  }
</script>

<section data-pending-request class="space-y-4 rounded-2xl bg-warning/[0.06] p-4 text-sm leading-relaxed @min-[39rem]:p-5">
  <div class="space-y-2" role="status">
    <h2 bind:this={heading} tabindex="-1" class="flex scroll-mt-24 items-center gap-2 text-base font-semibold tracking-tight outline-none">
      <TriangleAlert class="size-4 shrink-0 text-warning-text" aria-hidden="true" />{title}
    </h2>
    {#if uncertain.stage === 'pending'}
      <p class="text-warning-text">{uncertain.error}</p>
      {#if transfer}
        <p><strong class="font-semibold">Do not repeat the transfer.</strong> It may have completed and revoked your keys. Check ownership if you still have access, or ask the intended owner, an instance admin or the host operator to check.</p>
        <p class="text-muted-foreground">Checking ownership can’t confirm which request changed it.</p>
      {:else if uncertain.attempt.kind === 'lifecycle'}
        <p><strong class="font-semibold">Do not repeat this request.</strong> It may still complete. Checking workspace status can’t confirm which request changed it.</p>
      {:else}
        <p>The original request and revision are saved in this tab. <strong class="font-semibold">Read the current policy</strong> before retrying the exact change. CCP won’t retry automatically.</p>
      {/if}
    {:else if uncertain.stage === 'forgotten'}
      <p>Forgetting this request <strong class="font-semibold">didn’t cancel it</strong>.
        {transfer ? 'Ask an authorized key holder to check ownership before continuing.' : 'Keep a copy if needed, then discard your draft and reload the latest settings.'}</p>
    {:else}
      <p>The transfer may still complete. Check the current owner before taking another action.</p>
    {/if}
  </div>

  {#if uncertain.stage !== 'discarded'}
    <details class="space-y-2">
      <summary class="w-fit cursor-pointer rounded text-xs font-medium outline-none focus-visible:ring-2 focus-visible:ring-ring">Request details</summary>
      <Field id="settings-original-request" label={label}>
        <Textarea id="settings-original-request" readonly value={body} rows={5} class="font-mono text-xs" />
      </Field>
    </details>
  {/if}
  {#if uncertain.observation}<p role="status">{uncertain.observation}</p>{/if}

  <div class="flex flex-wrap items-center gap-2">
    {#if uncertain.stage === 'pending'}
      <Button size="sm" busy={app.working('settings-compare')} onclick={() => app.run(() => ctl.compare(), 'settings-compare')}>
        <Eye aria-hidden="true" /> {transfer ? 'Read current ownership' : 'Read current state'}
      </Button>
      {#if uncertain.attempt.kind === 'retention' || uncertain.attempt.kind === 'structure'}
        <Button size="sm" variant="outline" disabled={uncertain.attempt.kind === 'retention' ? !ctl.canManageRetention : !ctl.ownerTools}
          busy={app.working('settings-retry')} onclick={retry}><Send aria-hidden="true" /> Retry exact policy change</Button>
      {/if}
      <Button size="sm" variant="outline" onclick={() => copyText(body)}><Copy aria-hidden="true" /> Copy request</Button>
      <Button size="sm" variant="ghost" busy={app.working('settings-forget')} onclick={() => app.run(() => ctl.forget(), 'settings-forget')}>Forget locally</Button>
    {:else if uncertain.stage === 'forgotten'}
      <Button size="sm" variant="outline" onclick={() => copyText(body)}><Copy aria-hidden="true" /> Copy request</Button>
      {#if transfer}
        <Button size="sm" variant="ghost" busy={app.working('settings-discard')} onclick={() => app.run(() => ctl.discardTransferCopy(), 'settings-discard')}>Discard local transfer copy</Button>
      {:else}
        <Button size="sm" variant="ghost" busy={app.working('settings-reload')}
          onclick={() => app.run(() => ctl.reload(uncertain.attempt.kind === 'lifecycle' || uncertain.attempt.kind === 'structure'), 'settings-reload')}><RotateCcw aria-hidden="true" /> Discard and reload</Button>
      {/if}
    {:else}
      <Button size="sm" variant="outline" busy={app.working('settings-reload')} onclick={() => app.run(() => ctl.refresh(), 'settings-reload')}><RotateCcw aria-hidden="true" /> Read current workspace</Button>
    {/if}
  </div>
</section>
