<script lang="ts">
  // The transfer has no operation ID and is never resent. Every former-owner
  // key for this workspace loses authority after a successful transfer.
  import {tick} from 'svelte';
  import {ChevronLeft, ChevronRight, UserRoundCog} from '@lucide/svelte';
  import Alert from '../../lib/ui/Alert.svelte';
  import Badge from '../../lib/ui/Badge.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import Delayed from '../../lib/ui/Delayed.svelte';
  import Skeleton from '../../lib/ui/Skeleton.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {canTransferOwnership} from '../../lib/model.js';
  import type {Session, Workspace} from '../../lib/types';
  import SettingRow from './SettingRow.svelte';
  import type {SettingsState} from './state.svelte';

  const app = mountedView(panelApp);

  let {ctl, workspace, session}: {ctl: SettingsState; workspace: Workspace; session: Session} = $props();
  let choosing = $state(false);
  let delivered: HTMLInputElement | null = $state(null);
  const blocked = $derived(ctl.frozen || app.busy);
  const ready = $derived(ctl.transferKey === 'ready');
  let status: HTMLDivElement | null = $state(null);
  $effect(() => {
    if (!ctl.admin || blocked || (document.activeElement !== document.body
      && document.activeElement?.id !== 'transfer-submit')) return;
    if (ready && document.activeElement === document.body) delivered?.focus();
    else if (!ready) status?.focus();
  });

  function submit(event: SubmitEvent) {
    event.preventDefault();
    if (!blocked && ready && ctl.admin && canTransferOwnership(session, workspace, ctl.admin)) void app.run(() => ctl.submitTransfer(), 'transfer');
  }

  async function discard() {
    await ctl.discardTransfer();
    if (ctl.admin) return;
    await tick();
    app.effect(() => document.getElementById('transfer-choose')?.focus());
  }
</script>

<SettingRow icon={UserRoundCog} title="Ownership">
  {#snippet description()}
    {#if workspace.archived}
      Reactivate this workspace before transferring ownership.
    {:else if ctl.admin}
      Transfer <strong><bdi>{workspace.name}</bdi></strong> to <strong><bdi>{ctl.admin.name}</bdi></strong>.
    {:else}
      Transfer ownership to an enabled workspace administrator with an unrestricted key.
    {/if}
  {/snippet}
  {#snippet action()}
    {#if !workspace.archived && !ctl.admin}
      <Button id="transfer-choose" variant={choosing ? 'ghost' : 'outline'} size="sm" class="min-h-9"
        aria-expanded={choosing} aria-controls={choosing ? 'transfer-roster' : undefined}
        disabled={blocked} onclick={() => choosing = !choosing}>
        {choosing ? 'Close list' : 'Transfer ownership'}
      </Button>
    {/if}
  {/snippet}

  {#if !workspace.archived && ctl.admin}
    {@const admin = ctl.admin}
    <form class="space-y-4" onsubmit={submit} oninput={() => ctl.transferDraft()} onchange={() => ctl.transferDraft()}>
      <dl class="grid grid-cols-1 gap-x-6 gap-y-3 text-xs @min-[43rem]:grid-cols-2 [&_dd]:mt-1 [&_dd]:font-mono [&_dd]:break-all [&_dt]:text-muted-foreground">
        <div><dt>Workspace ID</dt><dd>{workspace.id}</dd></div>
        <div><dt>Current owner ID</dt><dd>{session.identity.principal_id}</dd></div>
        <div><dt>New owner ID</dt><dd>{admin.id}</dd></div>
      </dl>
      <div bind:this={status} tabindex="-1" role="status" class="scroll-mt-24 space-y-2 rounded-md outline-none focus-visible:ring-2 focus-visible:ring-ring">
        {#if ctl.transferKey === 'checking'}
          <p class="text-muted-foreground">Checking the recipient’s workspace keys…</p>
        {:else if ready}
          <p>Found an active, unrestricted workspace key. We’ll check again before transferring ownership.</p>
        {:else}
          {#if ctl.transferKey === 'missing'}
            <p>No active, unrestricted workspace key found. Issue one in Team and deliver it privately before transferring ownership.</p>
          {:else}
            <p>Couldn’t verify the recipient’s workspace keys. Check again before transferring ownership.</p>
          {/if}
          <Button size="sm" variant="outline" disabled={blocked} onclick={() => app.run(() => ctl.checkTransferKey(), 'transfer-check')}>
            {ctl.transferKey === 'missing' ? 'Check again' : 'Retry'}
          </Button>
        {/if}
      </div>
      <Alert tone="warning" title="You’ll lose owner access">
        <p>All your keys for this workspace will be <strong class="font-semibold text-foreground">revoked</strong>, including this login.
          Only the new owner’s unrestricted keys gain owner access. No new key is issued.</p>
        <p>Other roles, keys and stored content stay unchanged.</p>
      </Alert>
      <p class="text-muted-foreground">Verify privately that the recipient can use an unrestricted workspace key. Restricted keys keep their limits.</p>
      <label class="flex items-start gap-3">
        <input bind:this={delivered} type="checkbox" required class="mt-1 size-4 shrink-0 accent-primary"
          disabled={blocked || !ready} bind:checked={ctl.transfer.delivered} />
        <span>I have privately delivered an unrestricted workspace key to <strong class="font-semibold"><bdi>{admin.name}</bdi></strong> and confirmed that they can use it.</span>
      </label>
      <Field id="transfer-target" label="Confirm new owner principal ID" hint="Type the new owner’s exact principal ID." class="max-w-lg">
        <Input id="transfer-target" required autocomplete="off" spellcheck={false} aria-describedby="transfer-target-hint"
          class="font-mono" disabled={blocked || !ready} bind:value={ctl.transfer.target} />
      </Field>
      <div class="flex flex-wrap gap-2">
        <Button id="transfer-submit" type="submit" variant="destructive" disabled={blocked || !ready} busy={app.working('transfer')}>Confirm ownership transfer</Button>
        <Button variant="ghost" disabled={blocked} busy={app.working('transfer-discard')}
          onclick={() => app.run(discard, 'transfer-discard')}>Discard transfer draft</Button>
      </div>
    </form>
  {:else if choosing && !workspace.archived}
    <div id="transfer-roster" class="space-y-3">
      {#if ctl.rosterLoading && !ctl.roster.length}
        <Delayed>
          <span class="sr-only" role="status">Loading administrators</span>
          <Skeleton class="h-12 w-full" />
        </Delayed>
      {:else if ctl.rosterError}
        <Alert tone="warning" title="Administrators unavailable" live>{ctl.rosterError}</Alert>
        <Button variant="outline" size="sm" disabled={blocked} busy={app.working('roster')}
          onclick={() => app.run(() => ctl.rosterPage(ctl.rosterAfter), 'roster')}>Retry</Button>
      {:else}
        <ul aria-label="Workspace administrators" class="grid min-w-0 grid-cols-1 gap-3">
          {#each ctl.roster as admin (admin.id)}
            <li class="flex min-w-0 flex-wrap items-center justify-between gap-2">
              <div class="min-w-0">
                <div class="flex flex-wrap items-center gap-x-3 gap-y-1">
                  <bdi class="font-medium">{admin.name}</bdi>
                  <Badge>{admin.is_owner ? 'Owner' : 'Administrator'}</Badge>
                  {#if !admin.enabled}<Badge tone="warning">Disabled</Badge>{/if}
                </div>
                <code class="font-mono text-xs break-all text-muted-foreground">{admin.id}</code>
              </div>
              {#if canTransferOwnership(session, workspace, admin)}
                <Button variant="outline" size="sm" disabled={blocked}
                  onclick={() => app.run(() => ctl.prepareTransfer(admin), 'transfer-prepare')}>
                  Choose<span class="sr-only"> <bdi>{admin.name}</bdi> as new owner</span>
                </Button>
              {/if}
            </li>
          {/each}
        </ul>
        {#if !ctl.roster.some(admin => canTransferOwnership(session, workspace, admin))}
          <p class="text-muted-foreground">No eligible administrators on this page.</p>
        {/if}
        {#if ctl.rosterNext || ctl.rosterAfter}
          <div class="flex flex-wrap justify-end gap-1">
            <Button variant="ghost" size="sm" disabled={blocked || !ctl.rosterAfter} busy={app.working('roster-first')}
              onclick={() => app.run(() => ctl.rosterPage(null), 'roster-first')}>
              <ChevronLeft aria-hidden="true" /> First<span class="sr-only"> administrators</span>
            </Button>
            <Button variant="ghost" size="sm" disabled={blocked || !ctl.rosterNext} busy={app.working('roster-next')}
              onclick={() => app.run(() => ctl.rosterPage(ctl.rosterNext), 'roster-next')}>
              Next<span class="sr-only"> administrators</span> <ChevronRight aria-hidden="true" />
            </Button>
          </div>
        {/if}
      {/if}
    </div>
  {/if}
</SettingRow>
