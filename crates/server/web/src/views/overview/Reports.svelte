<script lang="ts">
  import {ArrowUpRight} from '@lucide/svelte';
  import {relative, stamp} from '../../lib/notify.svelte';
  import Badge from '../../lib/ui/Badge.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import ClientMark from '../../components/ClientMark.svelte';
  import type {ReportPage} from './types';

  let {reports, error, onopen, onretry}: {
    reports: ReportPage | null; error: boolean; onopen: () => void; onretry: () => void;
  } = $props();
  const recent = $derived(reports ? [...reports.items].sort((a, b) => b.updated_at - a.updated_at).slice(0, 5) : []);
</script>

<section class="min-w-0" aria-label="Reported work">
  <div class="flex min-h-9 items-center justify-between gap-3">
    <h2 class="text-base font-semibold tracking-tight">Reported work</h2>
    <button type="button" class="inline-flex min-h-9 cursor-pointer items-center gap-1 rounded text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
      onclick={onopen}>View all <ArrowUpRight aria-hidden="true" class="size-4" /></button>
  </div>
  {#if error}
    <div class="mt-3 flex flex-wrap items-center justify-between gap-2">
      <p role="alert" class="text-sm text-destructive">Couldn’t load reported work.</p>
      <Button size="sm" variant="outline" onclick={onretry}>Retry reports</Button>
    </div>
  {:else if !reports}
    <p role="status" class="mt-4 text-sm text-muted-foreground">Loading reports…</p>
  {:else if !recent.length}
    <p class="mt-4 text-sm text-muted-foreground">No client reports yet.</p>
  {:else}
    {#if reports.next_cursor}<p class="mt-1 text-xs text-muted-foreground">Showing {recent.length} of the first {reports.items.length} reports.</p>{/if}
    <ul class="mt-2 grid grid-cols-1 gap-1">
      {#each recent as report (report.status_id)}
        <li class="grid min-h-14 grid-cols-[2rem_minmax(0,1fr)_auto] content-center items-center gap-x-3 py-1.5">
          <div class="row-span-2"><ClientMark id={report.client_id} /></div>
          <div class="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
            <bdi class="min-w-0 truncate text-sm font-medium" title={report.client_name}>{report.client_name}</bdi>
            {#if report.agent}<bdi class="truncate text-xs text-muted-foreground">{report.agent}</bdi>{/if}
            {#if report.client_disabled}<Badge tone="destructive">Disabled</Badge>{/if}
            {#if report.stale}<Badge tone="warning">Stale</Badge>{:else}<span class="sr-only">Fresh</span>{/if}
          </div>
          <time class="shrink-0 text-xs text-muted-foreground" datetime={new Date(report.updated_at * 1000).toISOString()} title={stamp(report.updated_at)}>
            {relative(report.updated_at)}
          </time>
          <p class="col-span-2 line-clamp-2 text-[13px] text-muted-foreground [overflow-wrap:anywhere] sm:line-clamp-1">{report.message}</p>
        </li>
      {/each}
    </ul>
  {/if}
</section>
