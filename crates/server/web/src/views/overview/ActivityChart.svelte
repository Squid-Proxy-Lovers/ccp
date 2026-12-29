<script lang="ts">
  import {ACTIONS, activityScale, compact, dayLabel, total, whole, type ActivityDay} from './types';

  let {days, counts, previous, priorCounts, label}: {
    days: ActivityDay[]; counts: number[]; previous: ActivityDay[] | null; priorCounts: number[] | null; label: string;
  } = $props();

  const id = $props.id();
  const height = 200, top = 11, base = height - 28, left = 38, right = 10;
  let width = $state(0);
  let active = $state<number | null>(null);
  const scale = $derived(activityScale(Math.max(...counts, ...(priorCounts ?? []))));
  const plot = $derived(Math.max(0, width - left - right));
  const x = (index: number) => left + plot * index / Math.max(1, days.length - 1);
  const y = (count: number) => base - (base - top) * count / scale.max;
  const labels = $derived.by(() => {
    const n = Math.min(days.length, Math.max(2, Math.floor(plot / 78) + 1));
    return Array.from({length: n}, (_, i) => Math.round(i * (days.length - 1) / (n - 1)));
  });

  // Round the joins without inventing peaks between samples.
  function path(values: number[]): string {
    return values.map((count, i) => {
      if (!i) return `M${x(0)},${y(count)}`;
      const inset = (x(i) - x(i - 1)) * 0.28;
      return `C${x(i-1)+inset},${y(values[i-1] ?? 0)} ${x(i)-inset},${y(count)} ${x(i)},${y(count)}`;
    }).join(' ');
  }
  const line = $derived(path(counts));
  const cursor = $derived(active ?? days.length - 1);
  const day = $derived(days[cursor]);
  const prior = $derived(previous?.[cursor]);
  const point = $derived(counts[cursor] ?? 0);
  const readout = $derived(day ?
    [dayLabel(day.day, true) + ' UTC', whole.format(total(day)) + ' writes',
      ...ACTIONS.map(action => `${action.label} ${whole.format(day[action.key])}`),
      ...(prior && priorCounts ? [`${dayLabel(prior.day)} ${label} ${whole.format(priorCounts[cursor] ?? 0)}`] : [])].join(', ') : '');

  function inspect(event: PointerEvent & {currentTarget: HTMLInputElement}) {
    if (event.pointerType !== 'mouse') return;
    const box = event.currentTarget.getBoundingClientRect();
    const fraction = Math.max(0, Math.min(1, (event.clientX - box.left) / box.width));
    active = Math.round(fraction * (days.length - 1));
  }
</script>

<div class="relative min-h-[200px] min-w-0 rounded-md has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-ring" bind:clientWidth={width}>
  {#if width && day}
    <svg {width} {height} aria-hidden="true" class="block overflow-visible">
      <defs>
        <pattern id={id} width="5" height="5" patternUnits="userSpaceOnUse">
          <circle cx="2.5" cy="2.5" r="0.9" class="fill-primary" opacity=".26" />
        </pattern>
      </defs>
      {#each scale.ticks as tick (tick)}
        <line x1={left} x2={width-right} y1={y(tick)} y2={y(tick)} class="stroke-border" stroke-dasharray={tick ? '2 4' : undefined} />
        <text x={left-9} y={y(tick)} dy="0.32em" text-anchor="end" class="tabular fill-muted-foreground text-xs">{compact.format(tick)}</text>
      {/each}
      <path d={`${line} V${base} H${left} Z`} fill={`url(#${id})`} />
      {#if priorCounts}
        <path d={path(priorCounts)} fill="none" stroke-width="1.5" stroke-dasharray="4 5" class="stroke-muted-foreground" />
      {/if}
      <path d={line} fill="none" stroke-width="2.25" stroke-linejoin="round" stroke-linecap="round" class="stroke-primary-ink" />
      {#each labels as index (index)}
        {@const item = days[index]}
        {#if item}
          <text x={x(index)} y={height-5} text-anchor={index === days.length-1 ? 'end' : index === 0 ? 'start' : 'middle'}
            class="fill-muted-foreground text-xs">{dayLabel(item.day)}</text>
        {/if}
      {/each}
      {#if active !== null}
        <line x1={x(cursor)} x2={x(cursor)} y1={top} y2={base} class="stroke-muted-foreground" stroke-dasharray="3 3" />
      {/if}
      <circle cx={x(cursor)} cy={y(point)} r="7" class="fill-primary" opacity=".2" />
      <circle cx={x(cursor)} cy={y(point)} r="4" class="fill-primary-ink stroke-background" stroke-width="1.5" />
    </svg>
    <input type="range" min="0" max={days.length-1} step="1" value={cursor} aria-label="Inspect daily writes" aria-valuetext={readout}
      class="absolute top-0 left-[38px] m-0 h-44 w-[calc(100%-48px)] cursor-crosshair touch-pan-y opacity-0"
      onfocus={() => { active ??= days.length-1; }} onblur={() => { active = null; }}
      oninput={event => { active = event.currentTarget.valueAsNumber; }}
      onpointermove={inspect} onpointerdown={inspect}
      onpointerleave={event => { if (event.pointerType === 'mouse') active = null; }}
      onkeydown={event => { if (event.key === 'Escape') event.currentTarget.blur(); }} />
    {#if active !== null}
      <!-- Small plots use the space reserved for the three summary rows below. -->
      <div aria-hidden="true" data-inline-inspection={width < 400 ? '' : undefined}
        class={['pointer-events-none absolute text-xs', width < 400 ? 'inset-x-0 top-full mt-5' :
          ['top-0 z-10 w-44 rounded-lg border bg-popover p-3 shadow-md', x(cursor) > width / 2 ? 'left-0' : 'right-0']]}>
        <p class={['font-medium', width < 400 ? 'mb-1' : 'mb-2']}>{dayLabel(day.day, true)} UTC</p>
        <div class={['grid gap-x-4 gap-y-1', width < 400 ? 'grid-cols-2' : 'grid-cols-1']}>
          <div class="flex justify-between font-semibold"><span>Entry writes</span><span>{whole.format(total(day))}</span></div>
          {#each ACTIONS as action (action.key)}
            <div class="flex justify-between gap-1 text-muted-foreground"><span>{action.label}</span><span class="tabular text-foreground">{whole.format(day[action.key])}</span></div>
          {/each}
        </div>
        {#if prior && priorCounts}
          <p class={['flex flex-wrap justify-between gap-x-2 text-muted-foreground', width < 400 ? 'mt-1' : 'mt-2']}>
            <span>{dayLabel(prior.day)}</span>
            <span>{whole.format(priorCounts[cursor] ?? 0)} {label.toLowerCase()}</span>
          </p>
        {/if}
      </div>
    {/if}
  {/if}
</div>
