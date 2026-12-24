<script lang="ts">
  import {clientLabel} from '../../lib/clientLabel';
  import {ChevronRight} from '@lucide/svelte';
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

<section class="@container/reports min-w-0" aria-label="Reported work">
  <div class="flex min-h-9 items-center justify-between gap-3">
    <div class="flex flex-wrap items-center gap-x-3">
      <h2 class="section-heading">Reported work</h2>
      {#if reports?.next_cursor}<p class="text-xs text-muted-foreground">Showing {recent.length} of the first {reports.items.length} reports.</p>{/if}
    </div>
    <button type="button" class="inline-flex min-h-9 shrink-0 cursor-pointer items-center gap-1 rounded text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring"
      aria-label="View all reports" onclick={onopen}>View all <ChevronRight aria-hidden="true" class="size-4" /></button>
  </div>
  {#if error}
    <div class="mt-2 flex min-h-14 flex-wrap items-center justify-between gap-2">
      <p role="alert" class="text-sm text-destructive">Couldn’t load reported work.</p>
      <Button size="sm" variant="outline" onclick={onretry}>Retry reports</Button>
    </div>
  {:else if !reports}
    <p role="status" class="mt-2 flex min-h-14 items-center text-sm text-muted-foreground">Loading reports…</p>
  {:else if !recent.length}
    <p class="mt-2 flex min-h-14 items-center text-sm text-muted-foreground">No client reports yet.</p>
  {:else}
    <ul class="mt-2 grid grid-cols-1 gap-1">
      {#each recent as report (report.status_id)}
        {@const agent = report.agent?.trim()}
        {@const client = clientLabel(report.client_name, report.client_id)}
        <li class="grid min-h-14 grid-cols-[2rem_minmax(0,1fr)_auto] content-center items-center gap-x-3 py-1.5">
          <div class="row-span-2" title={report.client_name}><ClientMark id={report.client_id} /></div>
          <div class="flex min-w-0 flex-wrap items-baseline gap-x-2 gap-y-1 self-baseline @min-[25rem]/reports:flex-nowrap">
            <bdi class="min-w-0 truncate text-sm font-medium" title={agent || report.client_name}>{agent || client}</bdi>
            {#if agent}
              <span class="sr-only @min-[30rem]/reports:not-sr-only @min-[30rem]/reports:max-w-1/3 @min-[30rem]/reports:truncate @min-[30rem]/reports:text-xs @min-[30rem]/reports:text-muted-foreground" title={report.client_name}>
                <span class="sr-only">Reported by client </span><bdi>{client}</bdi>
              </span>
            {/if}
            {#if report.client_disabled}<Badge tone="warning">Disabled</Badge>{/if}
            {#if report.stale}<Badge tone="warning">Stale</Badge>{:else}<span class="sr-only">Fresh</span>{/if}
          </div>
          <time class="tabular self-baseline text-right text-xs text-muted-foreground" datetime={new Date(report.updated_at * 1000).toISOString()} title={stamp(report.updated_at)}>
            {relative(report.updated_at)}
          </time>
          <p class="col-span-2 line-clamp-2 text-sm leading-5 text-muted-foreground [overflow-wrap:anywhere] @min-[25rem]/reports:line-clamp-1">{report.message}</p>
        </li>
      {/each}
    </ul>
  {/if}
</section>
