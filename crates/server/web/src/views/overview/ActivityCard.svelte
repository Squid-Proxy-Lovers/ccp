<script lang="ts">
  import {ArrowDownRight, ArrowUpRight, CalendarDays, ChartSpline, Check, ChevronDown, Clock3, Mountain, Table2} from '@lucide/svelte';
  import Menu from '../../lib/ui/Menu.svelte';
  import MenuItem from '../../lib/ui/MenuItem.svelte';
  import ActivityChart from './ActivityChart.svelte';
  import QuietActivity from './QuietActivity.svelte';
  import {ACTIONS, MEASURES, compact, dayLabel, share, summarize, total, whole, type ActivityDay, type Measure} from './types';

  let {days, current, previous, comparing, quiet, onextend, oncontext, measure = $bindable(), compare = $bindable(), table = $bindable()}: {
    current: ReturnType<typeof summarize>;
    quiet: boolean; onextend: () => void; oncontext: () => void;
    measure: Measure; compare: boolean; table: boolean;
    days: ActivityDay[]; previous: ActivityDay[] | null; comparing: boolean;
  } = $props();
  const label = $derived(MEASURES.find(item => item.key === measure)?.label ?? 'Entry writes');
  const nouns = {
    all: ['entry write', 'entry writes'], create: ['entry created', 'entries created'],
    append: ['append', 'appends'], revise: ['revision', 'revisions'],
    archive: ['entry archived', 'entries archived'], restore: ['entry restored', 'entries restored'],
  } as const;
  const unit = $derived(nouns[measure][current.sum === 1 ? 0 : 1]);
  const amount = $derived(whole.format(current.sum));
  const prior = $derived(previous ? summarize(previous, measure) : null);
  const delta = $derived(prior ? current.sum - prior.sum : 0);
  const peak = $derived(days[current.peakIndex]);
  const resting = $derived(quiet && !table && measure === 'all' && !(compare && prior?.sum));
  const control = 'inline-flex min-h-9 cursor-pointer items-center justify-center gap-1.5 rounded-md px-2 text-xs font-medium text-muted-foreground outline-none hover:bg-foreground/5 hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring aria-pressed:bg-foreground/10 aria-pressed:text-foreground';
</script>

<section class="@container/activity flex min-w-0 flex-col @max-[44rem]:rounded-2xl @max-[44rem]:bg-muted/60 @max-[44rem]:p-4 @max-[44rem]:dark:bg-foreground/[0.065]" aria-label="Entry activity">
  <div class="flex min-w-0 flex-wrap items-center justify-between gap-x-2 gap-y-1">
    {#if resting}
      <p class="section-heading">Entry writes</p>
    {:else}
      <Menu label="Activity metric" description={amount + ' ' + unit} class="w-56"
        triggerClass="flex min-h-9 max-w-full items-center gap-1.5 rounded-md text-left">
        {#snippet trigger()}
          <span class="flex min-w-0 items-baseline gap-2 font-medium tracking-tight" title={amount + ' ' + unit}>
            <span class="tabular text-[1.75rem] leading-none font-semibold">
              {#if current.sum >= 100000}
                <span class="@min-[28rem]/activity:hidden">{compact.format(current.sum)}</span>
                <span class="hidden @min-[28rem]/activity:inline">{amount}</span>
              {:else}{amount}{/if}
            </span>
            <span class="section-heading @max-[19rem]/activity:text-base">{unit}</span>
          </span>
          <ChevronDown class="size-4 shrink-0 text-muted-foreground" aria-hidden="true" />
        {/snippet}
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
        <button type="button" class={control + " min-w-9"} aria-label="Compare with previous period" title="Compare with previous period" aria-pressed={compare} onclick={() => compare = !compare}>
          <svg width="17" height="10" aria-hidden="true"><path d="M0 8 L6 2 L11 7 L17 1" stroke="currentColor" fill="none" stroke-width="1.5" stroke-dasharray="3 2" /></svg>
          <span class="@max-[19rem]/activity:hidden">Compare</span>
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
    <p class="tabular mt-1 flex min-h-5 flex-wrap items-center gap-x-1.5 text-[13px] text-muted-foreground">
      {#if compare && prior && (current.sum || prior.sum)}
        {#if delta && prior.sum}
          <span class="inline-flex items-center gap-0.5 font-medium text-foreground">
            {#if delta > 0}<ArrowUpRight class="size-4" aria-hidden="true" /><span class="sr-only">Up</span>{:else}<ArrowDownRight class="size-4" aria-hidden="true" /><span class="sr-only">Down</span>{/if}
            {share(Math.abs(delta), prior.sum)}
          </span>
          <span>from {whole.format(prior.sum)} in the previous {days.length} days</span>
        {:else if !delta}
          Unchanged from the previous {days.length} days
        {:else}
          <ArrowUpRight class="size-4 text-foreground" aria-hidden="true" />
          Up from 0 in the previous {days.length} days
        {/if}
      {:else if compare && days.length <= 45 && !prior && !comparing}
        Comparison unavailable
      {:else}
        Last {days.length} days
      {/if}
    </p>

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
    <dl class="flex flex-col justify-between gap-x-4 text-sm @min-[32rem]/activity:flex-row @min-[32rem]/activity:flex-wrap">
      <div class="flex min-h-8 items-center justify-between gap-2">
        <dt class="flex items-center gap-2 text-muted-foreground" title="Partial UTC day">
          <Clock3 class="size-3.5" aria-hidden="true" />Today (UTC)
        </dt>
        <dd class="tabular font-semibold">{whole.format(current.today)}</dd>
      </div>
      <div class="flex min-h-8 items-center justify-between gap-2">
        <dt class="flex items-center gap-2 text-muted-foreground">
          <CalendarDays class="size-3.5" aria-hidden="true" />Active days
        </dt>
        <dd class="tabular font-semibold">{current.active} <span class="font-normal text-muted-foreground">of {days.length}</span></dd>
      </div>
      <div class="flex min-h-8 items-center justify-between gap-2">
        <dt class="flex items-center gap-2 text-muted-foreground">
          <Mountain class="size-3.5" aria-hidden="true" />Daily peak
        </dt>
        <dd class="tabular text-right font-semibold">
          {whole.format(current.peak)}
          {#if peak}<span class="font-normal text-muted-foreground">&nbsp;on {dayLabel(peak.day)}</span>{/if}
        </dd>
      </div>
    </dl>
  {/if}
</section>

<style>
  /* Keep the summary's height and screen-reader text while inspecting a day. */
  section:has(:global([data-inline-inspection])) > dl { opacity: 0; }
</style>
