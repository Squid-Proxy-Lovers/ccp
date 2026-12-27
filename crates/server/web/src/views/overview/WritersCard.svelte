<script lang="ts">
  import {clientLabel} from '../../lib/clientLabel';
  import {relative, stamp} from '../../lib/notify.svelte';
  import {share, whole, type Writer} from './types';
  import ClientMark from '../../components/ClientMark.svelte';

  let {writers, range, writes}: {writers: Writer[]; range: number; writes: number} = $props();
</script>

<section class="min-w-0" aria-label="Top writers">
  <div class="flex min-h-9 items-center justify-between gap-3">
    <h2 class="section-heading">Top writers</h2>
    <span class="tabular text-sm text-muted-foreground">{range} days</span>
  </div>
  {#if writers.length}
    <ol class="mt-2 grid grid-cols-1 gap-1">
      {#each writers as writer (writer.client_id ?? 'admin')}
        <li class="flex min-h-14 items-center gap-3">
          <ClientMark id={writer.client_id} />
          <div class="min-w-0 flex-1">
            <p class="truncate text-sm font-medium" title={writer.label}>{clientLabel(writer.label, writer.client_id)}</p>
            <time class="tabular block text-xs text-muted-foreground" datetime={new Date(writer.last_write_at * 1000).toISOString()} title={stamp(writer.last_write_at)}>
              {relative(writer.last_write_at)}
            </time>
          </div>
          <div class="tabular shrink-0 text-right">
            <p class="text-sm font-medium">{whole.format(writer.writes)}<span class="sr-only"> writes</span></p>
            <p class="text-xs text-muted-foreground">{share(writer.writes, writes)}<span class="sr-only"> of all writes</span></p>
          </div>
        </li>
      {/each}
    </ol>
  {:else}
    <p class="mt-2 flex min-h-14 items-center text-sm text-muted-foreground">No writers in this period.</p>
  {/if}
</section>
