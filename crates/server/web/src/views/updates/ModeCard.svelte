<script lang="ts">
  import {LoaderCircle, Settings2} from '@lucide/svelte';
  import Button from '../../lib/ui/Button.svelte';
  import {canChangeMode, canResaveMode, canStopUpdates, MODE_DETAILS} from '../../lib/serverUpdates.js';
  import type {ServerUpdates} from '../../lib/types';

  type Mode = ServerUpdates['mode'];
  let {status, stale, busy, saving, onmode}: {
    status: ServerUpdates; stale: boolean; busy: boolean; saving: boolean; onmode: (mode: Mode) => void;
  } = $props();
  const options: Mode[] = ['disabled', 'manual', 'automatic'];
</script>

<section aria-labelledby="update-mode" class="grid min-w-0 grid-cols-[1.25rem_minmax(0,1fr)] gap-3">
  <Settings2 aria-hidden="true" class="mt-0.5 size-5 text-muted-foreground" />
  <div class="@container/mode min-w-0 space-y-4">
    <h2 id="update-mode" tabindex="-1" class="flex items-center gap-2 rounded-md text-lg leading-6 font-semibold tracking-tight outline-none focus-visible:ring-2 focus-visible:ring-ring">
      Update mode
      {#if saving}<LoaderCircle class="size-4 motion-safe:animate-spin" aria-hidden="true" />{/if}
    </h2>
    {#if status.mode_editable}
      <div role="group" aria-labelledby="update-mode" aria-describedby="mode-detail" aria-busy={saving}
        class="flex w-fit max-w-full flex-col rounded-lg bg-muted p-1 @min-[15rem]/mode:flex-row">
        {#each options as option (option)}
          {@const blocked = busy || stale || !(canChangeMode(status) || (option === 'disabled' && canStopUpdates(status)))}
          <button type="button" aria-pressed={option === status.mode} aria-disabled={blocked}
            onclick={() => { if (!blocked && option !== status.mode) onmode(option); }}
            class="min-h-8 cursor-pointer rounded-md px-2 text-[13px] font-medium text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring aria-pressed:cursor-default aria-pressed:bg-background aria-pressed:text-foreground aria-pressed:shadow-sm aria-disabled:cursor-not-allowed aria-disabled:opacity-60 @min-[19rem]/mode:px-3 @min-[19rem]/mode:text-sm dark:aria-pressed:bg-input/40">
            {MODE_DETAILS[option].label}
          </button>
        {/each}
      </div>
    {/if}
    <p id="mode-detail" class="text-[15px] leading-6 text-pretty text-foreground/80">
      {#if status.mode_editable === false}
        <strong class="font-semibold text-foreground">Check only.</strong> This installation must be updated on the host.
      {:else if !status.mode_editable}
        <strong class="font-semibold text-foreground">{MODE_DETAILS[status.mode].label}.</strong> This server doesn’t support changing modes in the panel.
      {:else if status.state === 'restart_required'}
        Restart CCP to enable other installation modes.
      {:else}
        {MODE_DETAILS[status.mode].detail}
      {/if}
    </p>
    {#if status.suspended_mode}
      <p class="text-sm text-muted-foreground">
        <strong class="font-semibold text-foreground">{MODE_DETAILS[status.suspended_mode].label}</strong> is saved and will resume when this host supports installation again.
      </p>
    {/if}
    {#if status.suspended_mode && canStopUpdates(status)}
      <Button size="sm" variant="outline" disabled={busy || stale} onclick={() => onmode('disabled')}>
        Clear saved mode
      </Button>
    {/if}
    {#if status.mode_sync_pending}
      <p role="status" class="text-sm text-warning-text">The mode is active but may not survive a system failure.</p>
      {#if canResaveMode(status)}
        <Button size="sm" variant="outline" disabled={busy || stale} onclick={() => onmode(status.mode)}>Retry save</Button>
      {/if}
    {/if}
  </div>
</section>
