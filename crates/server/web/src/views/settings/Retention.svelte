<script lang="ts">
  // Timed cleanup requires a duration, explicit confirmation and a manual policy.
  import {tick} from 'svelte';
  import {Copy, Info, LockKeyhole, RotateCcw, Timer, TimerOff} from '@lucide/svelte';
  import Alert from '../../lib/ui/Alert.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import Popover from '../../lib/ui/Popover.svelte';
  import Select from '../../lib/ui/Select.svelte';
  import Skeleton from '../../lib/ui/Skeleton.svelte';
  import Delayed from '../../lib/ui/Delayed.svelte';
  import Textarea from '../../lib/ui/Textarea.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {stamp} from '../../lib/notify.svelte';
  import type {Workspace} from '../../lib/types';
  import SettingRow from './SettingRow.svelte';
  import {duration, type SettingsState} from './state.svelte';

  const app = mountedView(panelApp);
  const {copyText} = app;

  let {ctl, workspace}: {ctl: SettingsState; workspace: Workspace} = $props();

  const units = [{value: '86400', label: 'Days'}, {value: '3600', label: 'Hours'}, {value: '1', label: 'Seconds'}];
  const policy = $derived(ctl.policy);
  const blocked = $derived(ctl.frozen || app.busy || Boolean(ctl.admin));
  let configuring = $state(false);

  async function configure() {
    if (blocked || !ctl.canManageRetention) return;
    configuring = true;
    await tick();
    app.effect(() => document.getElementById('retention-duration')?.focus());
  }

  // A successful change replaces the form that had focus.
  async function change(write: () => Promise<void>) {
    await write();
    await tick();
    app.effect(() => {
      if (policy?.retention_seconds !== null) configuring = false;
      if (document.activeElement === document.body) document.getElementById('retention-card')?.focus();
    });
  }
  function enable(event: SubmitEvent) {
    event.preventDefault();
    if (!blocked && ctl.canManageRetention) void app.run(() => change(() => ctl.enableRetention()), 'retention-enable');
  }

  async function close() {
    if (app.dirty) await ctl.reload();
    if (app.dirty || ctl.frozen) return;
    configuring = false;
    await tick();
    app.effect(() => document.getElementById('retention-configure')?.focus());
  }
</script>

<div id="retention-card" tabindex="-1" role="group" aria-label="Archived entry retention" class="scroll-mt-24 rounded-lg outline-none focus-visible:ring-2 focus-visible:ring-ring">
  <SettingRow icon={Timer} title="Archived entries">
    {#snippet description()}
      {#if ctl.loading}
        <span class="sr-only" role="status">Loading current policy</span>
        <Delayed><Skeleton class="mt-2 h-3 w-full max-w-60" /></Delayed>
      {:else if !policy}
        The current retention policy is unavailable.
      {:else if policy.retention_seconds === null}
        Keep entries until an owner or admin deletes them.
      {:else}
        Permanently delete archived entries and their history after <strong>{duration(policy.retention_seconds)}</strong>.
        {#if workspace.archived}<strong>Cleanup is paused.</strong>{/if}
      {/if}
    {/snippet}
    {#snippet action()}
      {#if !ctl.loading && policy}
        <div class="@max-[39rem]:order-last @max-[39rem]:ml-auto">
          <Popover label="Retention policy details"
            class="max-h-[60dvh] w-80 max-w-[calc(100vw-2rem)] overflow-y-auto"
            triggerClass="grid size-8 place-items-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground aria-expanded:bg-accent">
            {#snippet trigger()}<Info class="size-4" aria-hidden="true" />{/snippet}
            {#snippet children()}
              <div class="space-y-3 text-sm leading-5 text-muted-foreground [&_strong]:font-semibold [&_strong]:text-popover-foreground">
                <div class="flex flex-wrap items-baseline justify-between gap-x-3 gap-y-1">
                  <h3 class="font-semibold text-popover-foreground">Timed cleanup</h3>
                  <span class="text-xs">
                    {#if policy.retention_seconds === null}
                      {policy.changed_at === null ? 'Off by default' : 'Off'}
                    {:else}
                      {workspace.archived ? 'Paused' : `After ${duration(policy.retention_seconds)}`}
                    {/if}
                  </span>
                </div>
                <p><strong>Permanently deletes</strong> archived entries and their revision history.</p>
                <p><strong>Keeps</strong> audit records and operation receipts. Backups have their own policy.</p>
                <p><strong>Pauses</strong> when you archive the workspace. Revoking an admin key doesn’t stop cleanup.</p>
                {#if policy.retention_seconds !== null}
                  <p>To change the duration, disable cleanup first. Turning it back on <strong>resets the timer</strong> for every archived entry.</p>
                {/if}
                {#if policy.changed_at !== null}
                  <p class="flex flex-wrap justify-between gap-x-3 text-xs">
                    <span>Revision {policy.revision}</span>
                    <span>{stamp(policy.changed_at)}</span>
                  </p>
                {/if}
              </div>
            {/snippet}
          </Popover>
        </div>
        {#if !ctl.canManageRetention}
          <span class="inline-flex max-w-[calc(100%-2.5rem)] items-center gap-1.5 text-xs text-muted-foreground">
            <LockKeyhole class="size-3.5 shrink-0" aria-hidden="true" />
            {workspace.archived ? 'Reactivate to edit' : app.instanceScope ? 'Workspace key required' : 'Retention permission required'}
          </span>
        {:else if policy.retention_seconds !== null}
          <Button variant="outline" size="sm" class="min-h-9" disabled={blocked} busy={app.working('retention-disable')}
            onclick={() => app.run(() => change(() => ctl.disableRetention()), 'retention-disable')}>
            <TimerOff aria-hidden="true" /> Disable timed cleanup
          </Button>
        {:else if !configuring || ctl.admin}
          <Button id="retention-configure" variant="outline" size="sm" class="min-h-9" disabled={blocked} onclick={configure}>Set up timed cleanup</Button>
        {/if}
      {:else if !ctl.loading}
        <Button variant="outline" size="sm" class="min-h-9" disabled={blocked} busy={app.working('retention-reload')}
          onclick={() => app.run(() => ctl.reload(), 'retention-reload')}><RotateCcw aria-hidden="true" /> Retry</Button>
      {/if}
    {/snippet}

    {#if ctl.retentionReceipt}
      <Alert tone="success" title="Retention change confirmed" live>{ctl.retentionReceipt}</Alert>
    {/if}
    {#if !ctl.loading && (!policy || !ctl.canManageRetention)}
      {#if !policy}<p class="text-sm text-warning-text" role="alert">{ctl.policyError}</p>{/if}
      {#if app.dirty && app.draft && !ctl.admin && !ctl.preview && !ctl.uncertain}
        <Field id="settings-local-draft" label="Local configuration draft">
          <Textarea id="settings-local-draft" readonly value={app.draft} rows={6} class="font-mono text-xs" />
        </Field>
        <div class="flex flex-wrap gap-2">
          <Button size="sm" variant="outline" onclick={() => copyText(app.draft)}><Copy aria-hidden="true" /> Copy draft</Button>
          <Button size="sm" variant="ghost" onclick={() => app.run(() => ctl.discardDraft(), 'retention-discard')}>Discard draft</Button>
        </div>
      {/if}
    {:else if configuring && !ctl.loading && policy?.retention_seconds === null && ctl.canManageRetention && !ctl.admin}
      <form class="max-w-2xl space-y-4" onsubmit={enable} oninput={() => ctl.retentionDraft()} onchange={() => ctl.retentionDraft()}>
        <div class="grid max-w-sm grid-cols-1 gap-3 @min-[20rem]:grid-cols-2">
          <Field id="retention-duration" label="Retention duration">
            <Input id="retention-duration" type="number" min="1" step="1" required inputmode="numeric"
              disabled={blocked} bind:value={ctl.retention.duration} />
          </Field>
          <Field id="retention-unit" label="Duration unit">
            <Select id="retention-unit" options={units} disabled={blocked} bind:value={ctl.retention.unit} />
          </Field>
        </div>
        <p class="text-muted-foreground">
          Existing archives get a <strong class="font-semibold text-foreground">full period starting now</strong>.
          New ones start when archived. Archiving the workspace pauses cleanup.
          Revoking your key does not stop it.
        </p>
        <p class="text-muted-foreground">Audit records and operation receipts remain. Backups follow a separate policy.</p>
        <label class="flex items-start gap-3">
          <input type="checkbox" required class="mt-1 size-4 shrink-0 accent-primary" disabled={blocked}
            bind:checked={ctl.retention.confirmed} />
          <span>I confirm that cleanup will <strong class="font-semibold">permanently delete</strong> due entries and their revision history.</span>
        </label>
        <div class="flex flex-wrap items-center gap-2">
          <Button type="submit" disabled={blocked} busy={app.working('retention-enable')}>Enable timed cleanup</Button>
          <Button variant="ghost" disabled={blocked} busy={app.working('retention-reload')}
            onclick={() => app.run(close, 'retention-reload')}>{app.dirty ? 'Discard changes' : 'Cancel'}</Button>
        </div>
      </form>
    {/if}
  </SettingRow>
</div>
