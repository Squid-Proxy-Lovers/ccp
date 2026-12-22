<script lang="ts">
  import {Settings2} from '@lucide/svelte';
  import {canChangeMode, MODE_DETAILS} from '../../lib/serverUpdates.js';
  import type {ServerUpdates} from '../../lib/types';

  type Mode = ServerUpdates['mode'];
  let {status, stale, busy, saving, onmode}: {
    status: ServerUpdates; stale: boolean; busy: boolean; saving: boolean; onmode: (mode: Mode) => void;
  } = $props();
  const options: Mode[] = ['disabled', 'manual', 'automatic'];
  const blocked = $derived(busy || stale || !canChangeMode(status));
</script>

<section aria-labelledby="update-mode" class="grid min-w-0 grid-cols-[1.25rem_minmax(0,1fr)] gap-3">
  <Settings2 aria-hidden="true" class="mt-0.5 size-5 text-muted-foreground" />
  <div class="@container/mode min-w-0 space-y-3">
    <h2 id="update-mode" class="text-lg leading-6 font-semibold tracking-tight">Update mode</h2>
    {#if status.mode_editable}
      <div role="group" aria-labelledby="update-mode" aria-describedby="mode-detail" aria-busy={saving}
        class="flex w-fit max-w-full rounded-lg bg-muted p-[3px]">
        {#each options as option (option)}
          <button type="button" aria-pressed={option === status.mode} aria-disabled={blocked}
            onclick={() => { if (!blocked && option !== status.mode) onmode(option); }}
            class="min-h-8 cursor-pointer rounded-md px-2 text-[13px] font-medium text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring aria-pressed:cursor-default aria-pressed:bg-background aria-pressed:text-foreground aria-pressed:shadow-sm aria-disabled:cursor-not-allowed aria-disabled:opacity-60 @min-[19rem]/mode:px-3 @min-[19rem]/mode:text-sm dark:aria-pressed:bg-input/40">
            {MODE_DETAILS[option].label}
          </button>
        {/each}
      </div>
    {/if}
    <p id="mode-detail" class="text-[15px] leading-relaxed text-pretty text-foreground/80">
      {#if status.mode_editable === false}
        <strong class="font-semibold text-foreground">Check only.</strong> This installation must be updated on the host.
      {:else if !status.mode_editable}
        <strong class="font-semibold text-foreground">{MODE_DETAILS[status.mode].label}.</strong> This server doesn’t support changing modes in the panel.
      {:else if status.state === 'restart_required'}
        Restart CCP before changing the update mode.
      {:else}
        {MODE_DETAILS[status.mode].detail}
      {/if}
    </p>
  </div>
</section>
