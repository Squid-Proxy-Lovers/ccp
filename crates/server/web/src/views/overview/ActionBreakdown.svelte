<script lang="ts">
  import {ACTIONS, compact, dayLabel, whole, type ActivityDay, type Measure} from './types';

  let {days, measure = $bindable(), stacked}: {days: ActivityDay[]; measure: Measure; stacked: boolean} = $props();
  const rows = $derived(ACTIONS.map(({key, label}) => {
    const counts = days.map(day => day[key]);
    const last = [...days].reverse().find(day => day[key] > 0);
    return {key, label, counts, peak: Math.max(1, ...counts), total: counts.reduce((a, b) => a + b, 0),
      last: last ? dayLabel(last.day, true) : null};
  }));
</script>

<section class="@container/actions min-w-0" aria-label="Writes by action">
  <div class="flex min-h-9 items-center justify-between gap-2">
    <h2 class="section-heading">Writes by action</h2>
    {#if measure !== 'all'}
      <button class="min-h-9 cursor-pointer rounded-md text-[13px] text-muted-foreground hover:text-foreground focus-visible:outline-ring"
        onclick={() => measure = 'all'}>All writes</button>
    {/if}
  </div>
  <div class={['-mx-2 mt-2 grid gap-1', !stacked && '@min-[40rem]/actions:grid-cols-5 @min-[46rem]/actions:gap-3']}>
    {#each rows as row (row.key)}
      <button type="button" aria-pressed={measure === row.key} aria-label={'Filter by ' + row.label.toLowerCase() + ', ' + row.total + (row.total === 1 ? ' write' : ' writes')}
        title={row.last ? 'Last write on ' + row.last : 'No writes in this period'}
        onclick={() => measure = measure === row.key ? 'all' : row.key}
        class={['grid min-h-11 min-w-0 cursor-pointer grid-cols-[5rem_minmax(0,1fr)_3.75rem] items-center gap-x-2 gap-y-1 rounded-lg px-2 py-1.5 text-left text-sm text-muted-foreground outline-none hover:bg-muted/65 focus-visible:ring-2 focus-visible:ring-ring aria-pressed:bg-muted aria-pressed:text-foreground',
          stacked && '@min-[44rem]:min-h-14',
          !stacked && '@min-[40rem]/actions:min-h-14 @min-[40rem]/actions:grid-cols-[auto_minmax(0,1fr)] @min-[40rem]/actions:@max-[46rem]/actions:gap-x-1.5 @min-[40rem]/actions:@max-[46rem]/actions:text-[13px]']}>
        <span>{row.label}</span>
        <span title={whole.format(row.total)} class={['col-start-3 row-start-1 text-right font-semibold text-foreground tabular-nums',
          !stacked && '@min-[40rem]/actions:col-start-2 @min-[40rem]/actions:text-left']}>
          {row.total < 10000 ? whole.format(row.total) : compact.format(row.total)}
        </span>
        <svg viewBox={'0 0 ' + days.length * 6 + ' 16'} preserveAspectRatio="none" aria-hidden="true"
          class={['col-start-2 row-start-1 h-4 w-full text-primary-ink', !stacked && '@min-[40rem]/actions:col-span-full @min-[40rem]/actions:row-start-2']}>
          {#each row.counts as amount, i}
            {@const height = amount ? Math.max(5, Math.round(16 * amount / row.peak)) : 3}
            <rect x={6*i} y={16-height} width="4.5" {height} rx="0.75" fill="currentColor" opacity={amount ? 0.9 : 0.13} />
          {/each}
        </svg>
      </button>
    {/each}
  </div>
</section>
