<script lang="ts">
  import {clientLabel} from '../../lib/clientLabel';
  import {relative, stamp} from '../../lib/notify.svelte';
  import {share, whole, type Writer} from './types';
  import ClientMark from '../../components/ClientMark.svelte';

  let {writers, range, writes}: {writers: Writer[]; range: number; writes: number} = $props();
</script>

<section class="@container/writers min-w-0" aria-label="Top writers">
  <div class="flex min-h-9 items-center justify-between gap-3">
    <h2 class="section-heading">Top writers</h2>
    <span class="tabular text-sm text-muted-foreground">{range} days</span>
  </div>
  {#if writers.length}
    <ol class="mt-2 grid gap-1">
      {#each writers as writer (writer.client_id ?? 'admin')}
        <li class="tabular grid min-h-14 grid-cols-[2rem_minmax(0,1fr)_auto] items-center gap-3 py-1.5 text-sm">
          <ClientMark id={writer.client_id} />
          <div class="grid min-w-0 gap-0.5">
            <bdi class="truncate font-semibold" title={writer.label}>{clientLabel(writer.label, writer.client_id)}</bdi>
            <time class="text-xs text-muted-foreground" datetime={new Date(writer.last_write_at * 1000).toISOString()} title={stamp(writer.last_write_at)}>
              <span class="@max-[19rem]/writers:sr-only">Last wrote&nbsp;</span>{relative(writer.last_write_at)}
            </time>
          </div>
          <div class="grid justify-items-end gap-0.5">
            <span class="font-medium">{whole.format(writer.writes)} {writer.writes === 1 ? 'write' : 'writes'}</span>
            <span class="flex items-center gap-1.5 text-xs text-muted-foreground">
              <svg class="h-1.5 w-10 text-primary-ink @max-[17rem]/writers:w-7" viewBox="0 0 100 8" preserveAspectRatio="none" aria-hidden="true">
                <rect width="100" height="8" rx="4" fill="currentColor" opacity="0.14" />
                <rect width={writes ? Math.min(100, 100 * writer.writes / writes) : 0} height="8" rx="4" fill="currentColor" />
              </svg>
              <span class="min-w-9 text-right">{share(writer.writes, writes)}<span class="sr-only"> of all writes</span></span>
            </span>
          </div>
        </li>
      {/each}
    </ol>
  {:else}
    <p class="mt-2 flex min-h-14 items-center text-sm text-muted-foreground">No writers in this period.</p>
  {/if}
</section>
