<script lang="ts">
  import {clientLabel} from '../../lib/clientLabel';
  import {relative, stamp} from '../../lib/notify.svelte';
  import {share, whole, type Writer} from './types';
  import ClientMark from '../../components/ClientMark.svelte';

  let {writers, range, writes, wide}: {writers: Writer[]; range: number; writes: number; wide: boolean} = $props();
</script>

<section class={['@container/writers min-w-0', wide && 'col-span-full']} aria-label="Top writers">
  <div class="grid grid-cols-[2rem_minmax(0,1fr)_auto] gap-x-3 @min-[34rem]/writers:grid-cols-[2rem_minmax(0,2fr)_1fr_0.7fr_0.7fr]">
    <div class="col-span-full grid min-h-9 grid-cols-subgrid items-center text-sm text-muted-foreground">
      <div class="col-span-full flex items-center justify-between gap-3 @min-[34rem]/writers:col-span-2 @min-[34rem]/writers:justify-start">
        <h2 class="section-heading text-foreground">Top writers</h2>
        <span class="tabular">{range} days</span>
      </div>
      {#if writers.length}
        <span aria-hidden="true" class="hidden @min-[34rem]/writers:block">Last write</span>
        <span aria-hidden="true" class="hidden text-right @min-[34rem]/writers:block">Writes</span>
        <span aria-hidden="true" class="hidden text-right @min-[34rem]/writers:block">Share</span>
      {/if}
    </div>
    {#if writers.length}
      <ol class="col-span-full mt-1 grid grid-cols-subgrid gap-y-1">
        {#each writers as writer (writer.client_id ?? 'admin')}
          <li class="tabular col-span-full grid min-h-12 grid-cols-subgrid items-center content-center text-sm">
            <div class="row-span-2 @min-[34rem]/writers:row-span-1"><ClientMark id={writer.client_id} /></div>
            <bdi class="truncate font-medium" title={writer.label}>{clientLabel(writer.label, writer.client_id)}</bdi>
            <time class="text-muted-foreground @max-[34rem]/writers:col-start-2 @max-[34rem]/writers:row-start-2 @max-[34rem]/writers:text-xs"
              datetime={new Date(writer.last_write_at * 1000).toISOString()} title={stamp(writer.last_write_at)}>
              <span class="sr-only">Last write </span>{relative(writer.last_write_at)}
            </time>
            <span class="text-right font-medium">{whole.format(writer.writes)}<span class="@min-[34rem]/writers:sr-only">&nbsp;{writer.writes === 1 ? 'write' : 'writes'}</span></span>
            <span class="text-right text-muted-foreground @max-[34rem]/writers:text-xs">{share(writer.writes, writes)}<span class="sr-only"> of all writes</span></span>
          </li>
        {/each}
      </ol>
    {:else}
      <p class="col-span-full mt-1 flex min-h-12 items-center text-sm text-muted-foreground">No writers in this period.</p>
    {/if}
  </div>
</section>
