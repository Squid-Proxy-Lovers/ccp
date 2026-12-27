<script lang="ts">
  import {ArrowDownRight, ArrowUpRight, ChartSpline, Check, ChevronDown, Table2} from '@lucide/svelte';
  import Menu from '../../lib/ui/Menu.svelte';
  import MenuItem from '../../lib/ui/MenuItem.svelte';
  import PixelArt from '../../components/PixelArt.svelte';
  import ActivityChart from './ActivityChart.svelte';
  import QuietActivity from './QuietActivity.svelte';
  import {ACTIONS, MEASURES, dayLabel, share, summarize, total, whole, type ActivityDay, type Measure} from './types';

  let {days, current, single, previous, comparing, quiet, onextend, oncontext, measure = $bindable(), compare = $bindable(), table = $bindable()}: {
    current: ReturnType<typeof summarize>; single: boolean;
    quiet: boolean; onextend: () => void; oncontext: () => void;
    measure: Measure; compare: boolean; table: boolean;
    days: ActivityDay[]; previous: ActivityDay[] | null; comparing: boolean;
  } = $props();
  const label = $derived(MEASURES.find(item => item.key === measure)?.label ?? 'Entry writes');
  const prior = $derived(previous ? summarize(previous, measure) : null);
  const delta = $derived(prior ? current.sum - prior.sum : 0);
  const peak = $derived(days[current.peakIndex]);
  const resting = $derived(quiet && !table && !(compare && prior?.sum));
  const control = 'inline-flex min-h-9 cursor-pointer items-center justify-center gap-1.5 rounded-md px-2 text-xs font-medium text-muted-foreground outline-none hover:bg-foreground/5 hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring aria-pressed:bg-foreground/10 aria-pressed:text-foreground';
</script>

<section class="flex min-w-0 flex-col @max-[44rem]:rounded-2xl @max-[44rem]:bg-muted/60 @max-[44rem]:p-4 @max-[44rem]:dark:bg-foreground/[0.065]" aria-label="Entry activity">
  <div class="flex min-w-0 flex-wrap items-center justify-between gap-x-2">
    {#if resting}
      <p class="section-heading">Entry writes</p>
    {:else}
      <Menu label="Activity metric" description={label} class="w-56"
        triggerClass="flex min-h-9 items-center gap-2 rounded-md section-heading">
        {#snippet trigger()}{label} <ChevronDown class="size-4 text-muted-foreground" aria-hidden="true" />{/snippet}
        {#snippet children(close)}
          {#each MEASURES as metric (metric.key)}
            <MenuItem checked={measure === metric.key} onselect={() => { measure = metric.key; close(); }}>
              <span class="min-w-0 flex-1">{metric.label}</span>
              <span class="tabular text-muted-foreground">{whole.format(summarize(days, metric.key).sum)}</span>
              {#if measure === metric.key}<Check aria-hidden="true" />{/if}
            </MenuItem>
          {/each}
        {/snippet}
      </Menu>
    {/if}
    <div class="-mr-2 ml-auto flex items-center gap-1">
      {#if prior && (current.sum || prior.sum) && !table}
        <button type="button" class={control} aria-label="Compare with previous period" aria-pressed={compare} onclick={() => compare = !compare}>
          <svg width="17" height="10" aria-hidden="true"><path d="M0 8 L6 2 L11 7 L17 1" stroke="currentColor" fill="none" stroke-width="1.5" stroke-dasharray="3 2" /></svg>
          Compare
        </button>
      {/if}
      <button type="button" class={control} aria-label={table ? 'Show chart' : 'Show table'} title={table ? 'Show chart' : 'Show table'}
        onclick={() => table = !table}>
        {#if table}<ChartSpline class="size-4" />{:else}<Table2 class="size-4" />{/if}
      </button>
    </div>
  </div>
  {#if resting}
    <QuietActivity {days} {previous} {onextend} {oncontext} />
  {:else}
    <div class="mt-2 flex min-h-10 flex-wrap items-center gap-x-3 gap-y-2">
      <p class="tabular text-4xl leading-none font-normal tracking-tight">{whole.format(current.sum)}</p>
      <p class="tabular flex flex-wrap items-center gap-x-1.5 text-xs text-muted-foreground">
        {#if prior && (current.sum || prior.sum)}
          <span class="inline-flex items-center gap-0.5 font-medium text-foreground" title={`${whole.format(prior.sum)} in previous ${days.length} days`}>
            {#if delta > 0}<ArrowUpRight class="size-4" aria-hidden="true" /><span class="sr-only">Up</span>{:else if delta < 0}<ArrowDownRight class="size-4" aria-hidden="true" /><span class="sr-only">Down</span>{/if}
            {delta === 0 ? 'No change' : prior.sum ? share(Math.abs(delta), prior.sum) : '+' + whole.format(delta)}
          </span>
          <span>vs {whole.format(prior.sum)} in prior {days.length} days</span>
        {:else if days.length <= 45 && !prior && !comparing}
          Comparison unavailable
        {:else}
          Last {days.length} days
        {/if}
      </p>
    </div>

    {#if single && peak}
      <div class="mt-5 flex flex-1 flex-col justify-end gap-2.5">
        <div class="flex flex-wrap items-baseline gap-x-3 gap-y-1 text-[13px]">
          <time class="font-medium" datetime={new Date(peak.day * 1000).toISOString()}>{dayLabel(peak.day, true)} UTC</time>
          {#if measure === 'all'}
            {#each ACTIONS.filter(action => peak[action.key]) as action (action.key)}
              <span class="text-muted-foreground">{whole.format(peak[action.key])} {action.label.toLowerCase()}</span>
            {/each}
          {/if}
        </div>
        <div class="flex items-end gap-px pt-5 @min-[30rem]:gap-0.5" aria-hidden="true">
          {#each days as day (day.day)}
            <span class={['relative h-2 flex-1 rounded-[2px]', day === peak ? 'bg-primary' : 'bg-foreground/10']}>
              {#if peak === day}
                <PixelArt class="absolute bottom-full left-1/2 mb-1 w-4 -translate-x-1/2 text-primary-ink" />
              {/if}
            </span>
          {/each}
        </div>
        <div class="flex items-center justify-between text-xs text-muted-foreground">
          <span>{dayLabel(days[0]!.day)}</span>
          <span>1 active day</span>
          <span>{dayLabel(days[days.length - 1]!.day)}</span>
        </div>
      </div>
    {:else}
      <div class="my-5 min-w-0 flex-1 content-center">
        {#if table}
          <!-- Keyboard users need to scroll the daily rows and reach all columns on phones. -->
          <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
          <div class="-mx-2 h-[200px] overflow-auto rounded-lg outline-none focus-visible:ring-2 focus-visible:ring-ring" role="region" tabindex="0" aria-label="Activity table">
            <table class="tabular w-full text-right text-xs whitespace-nowrap">
              <caption class="sr-only">Entry writes by UTC day, newest first</caption>
              <thead class="sticky top-0 z-10 bg-muted text-muted-foreground dark:bg-secondary">
                <tr>
                  <th scope="col" class="sticky left-0 bg-inherit px-2 py-2 text-left font-medium">Day (UTC)</th>
                  {#each ACTIONS as action (action.key)}
                    <th scope="col" class={['px-2 py-2 font-medium', action.key === measure && 'text-foreground']}>{action.label}</th>
                  {/each}
                  <th scope="col" class="px-2 py-2 font-medium">Total</th>
                </tr>
              </thead>
              <tbody>
                {#each [...days].reverse() as day (day.day)}
                  <tr class="hover:bg-foreground/5">
                    <th scope="row" class="sticky left-0 bg-muted px-2 py-2 text-left font-medium dark:bg-card">{dayLabel(day.day)}</th>
                    {#each ACTIONS as action (action.key)}
                      <td class={['px-2 py-2', action.key === measure ? 'bg-primary/10 font-semibold' : 'text-muted-foreground']}>{whole.format(day[action.key])}</td>
                    {/each}
                    <td class="px-2 py-2 font-semibold">{whole.format(total(day))}</td>
                  </tr>
                {/each}
              </tbody>
            </table>
          </div>
        {:else if current.sum || (prior?.sum && compare)}
          <ActivityChart {days} counts={current.counts} {label} {previous} priorCounts={compare && prior ? prior.counts : null} />
        {:else}
          <div class="flex h-[200px] flex-col items-center justify-center gap-3 text-center text-sm text-muted-foreground">
            No writes of this type in this period.
            <button type="button" class="cursor-pointer font-medium text-primary-ink underline underline-offset-4" onclick={() => measure = 'all'}>Show all writes</button>
          </div>
        {/if}
      </div>
      <dl class="grid grid-cols-3 gap-x-2 gap-y-1">
        <div class="row-span-2 grid grid-rows-subgrid">
          <dt class="text-xs text-muted-foreground" title="Partial UTC day">Today (UTC)</dt>
          <dd class="tabular font-medium">{whole.format(current.today)}</dd>
        </div>
        <div class="row-span-2 grid grid-rows-subgrid">
          <dt class="text-xs text-muted-foreground">Active days</dt>
          <dd class="tabular font-medium">{current.active} <span class="text-sm text-muted-foreground">/ {days.length}</span></dd>
        </div>
        <div class="row-span-2 grid grid-rows-subgrid">
          <dt class="text-xs text-muted-foreground">Daily peak</dt>
          <dd class="tabular flex flex-wrap items-baseline gap-x-2 font-medium">
            {whole.format(current.peak)}
            {#if peak}<span class="text-xs font-normal text-muted-foreground">{dayLabel(peak.day)}</span>{/if}
          </dd>
        </div>
      </dl>
    {/if}
  {/if}
</section>
