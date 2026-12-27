<script lang="ts">
  import {clientLabel} from '../../lib/clientLabel';
  import {ChevronDown, Eraser, Search, X} from '@lucide/svelte';
  import ClientMark from '../../components/ClientMark.svelte';
  import {relative, stamp} from '../../lib/notify.svelte';
  import Badge from '../../lib/ui/Badge.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Empty from '../../lib/ui/Empty.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import Tabs from '../../lib/ui/Tabs.svelte';
  import {reportList, type Report, type ReportFilter, type ReportPage} from './reports';

  let {page, paged, frozen, onclear}: {
    page: ReportPage; paged: boolean; frozen: boolean; onclear?: (report: Report) => void;
  } = $props();

  let search = $state('');
  let filter = $state<ReportFilter>('all');
  const list = $derived(reportList(page.items, filter, search));

  function reset() {
    search = '';
    filter = 'all';
    document.getElementById('report-search')?.focus();
  }
</script>

<div class="space-y-4">
  <div class="flex flex-wrap items-center justify-between gap-4">
    <Tabs label="Report freshness" bind:value={filter} items={[
      {value: 'all', label: 'All', count: list.counts.all},
      {value: 'fresh', label: 'Fresh', count: list.counts.fresh},
      {value: 'stale', label: 'Stale', count: list.counts.stale},
    ]} />
    <div class="relative w-full @min-[38rem]:w-64">
      <Search aria-hidden="true" class="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-muted-foreground" />
      <Input id="report-search" bind:value={search} class="rounded-lg pr-9 pl-9 text-base sm:text-sm"
        aria-label={paged ? 'Find reports on this page' : 'Find reports'} autocomplete="off" spellcheck={false}
        placeholder={paged ? 'Search this page' : 'Find a client or message'} />
      {#if search}
        <button type="button" aria-label="Clear search" class="absolute top-0 right-0 grid size-9 cursor-pointer place-items-center rounded-md text-muted-foreground hover:text-foreground"
          onclick={() => { search = ''; document.getElementById('report-search')?.focus(); }}><X class="size-4" /></button>
      {/if}
    </div>
  </div>
  <span role="status" class="sr-only">{list.rows.length} matching reports on this page</span>
  {#if list.rows.length}
    <ul aria-label="Status messages" class="-mx-3 grid min-w-0 grid-cols-1 gap-1">
      {#each list.rows as report (report.status_id)}
        {@const agent = report.agent?.trim()}
        <li class="min-w-0">
          <details class="group rounded-xl open:bg-muted/65 dark:open:bg-muted/50">
            <summary class="grid min-h-16 cursor-pointer list-none grid-cols-[minmax(0,1fr)_auto_1rem] items-center gap-x-3 gap-y-2 rounded-xl p-3 outline-none hover:bg-muted/60 group-open:hover:bg-transparent focus-visible:ring-2 focus-visible:ring-ring @min-[41rem]:grid-cols-[minmax(10rem,25%)_minmax(0,1fr)_7rem_1rem] @min-[41rem]:gap-x-4 [&::-webkit-details-marker]:hidden">
              <span class="flex min-w-0 items-center gap-3">
                <ClientMark id={report.client_id} />
                <span class="min-w-0 space-y-1 text-sm [overflow-wrap:anywhere]">
                  {#if agent}
                    <span class="block truncate font-semibold group-open:whitespace-normal" title="Agent label supplied by the client">
                      <span class="sr-only">Client-reported agent label </span><bdi>{agent}</bdi>
                    </span>
                  {/if}
                  <bdi class={['block truncate group-open:whitespace-normal', agent ? 'text-xs text-muted-foreground' : 'font-semibold']} title={report.client_name}>
                    <span class="group-open:hidden">{clientLabel(report.client_name, report.client_id)}</span>
                    <span class="hidden group-open:inline">{report.client_name}</span>
                  </bdi>
                  {#if report.client_disabled}<Badge tone="destructive">Disabled<span class="sr-only"> instance-wide</span></Badge>{/if}
                </span>
              </span>
              <span dir="auto" class="col-span-full row-start-2 line-clamp-3 min-w-0 text-sm leading-6 whitespace-pre-wrap [overflow-wrap:anywhere] group-open:line-clamp-none @min-[41rem]:col-span-1 @min-[41rem]:row-start-1 @min-[41rem]:col-start-2">{report.message}</span>
              <span class="grid max-w-28 gap-1 text-right text-xs text-muted-foreground">
                <span class={report.stale ? 'font-semibold text-warning-text' : 'font-medium'}>
                  {report.stale ? 'Stale' : 'Fresh'}<span class="sr-only"> at last check</span>
                </span>
                <time datetime={new Date(report.updated_at * 1000).toISOString()} title={stamp(report.updated_at)}>
                  {report.updated_at > page.observed_at ? 'Clock mismatch' : relative(report.updated_at, page.observed_at * 1000)}
                </time>
              </span>
              <ChevronDown class="size-4 text-muted-foreground group-open:rotate-180" aria-hidden="true" />
            </summary>
            <div class="space-y-4 px-3 pt-2 pb-4 @min-[41rem]:pl-14">
              <dl class="grid min-w-0 grid-cols-1 gap-4 text-xs [overflow-wrap:anywhere] [&_dt]:mb-1 [&_dt]:text-muted-foreground @min-[36rem]:grid-cols-2">
                <div><dt>Reported</dt><dd>{stamp(report.updated_at)}</dd></div>
                <div><dt>Revision</dt><dd>{report.revision}</dd></div>
                <div><dt>Client ID</dt><dd class="font-mono text-[11px] break-all">{report.client_id}</dd></div>
                <div><dt>Status ID</dt><dd class="font-mono text-[11px] break-all">{report.status_id}</dd></div>
              </dl>
              {#if onclear}
                <Button variant="ghost" size="sm" class="-ml-3 text-destructive" disabled={frozen} onclick={() => onclear?.(report)}>
                  <Eraser aria-hidden="true" /> Clear status message<span class="sr-only"> from {report.client_name}</span>
                </Button>
              {/if}
            </div>
          </details>
        </li>
      {/each}
    </ul>
  {:else}
    <Empty art="search" title={paged ? 'No matches on this page' : 'No matching reports'}>
      <Button size="sm" variant="outline" onclick={reset}>Clear filters</Button>
    </Empty>
  {/if}
</div>
