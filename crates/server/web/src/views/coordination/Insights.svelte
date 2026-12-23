<script lang="ts">
  import {Activity, Bot, ChartColumn, FileLock2, GitBranch, Mail, Radio, UserRound} from '@lucide/svelte';
  import Card from '../../lib/ui/Card.svelte';
  import CardHeader from '../../lib/ui/CardHeader.svelte';
  import Empty from '../../lib/ui/Empty.svelte';
  import {relative, stamp} from '../../lib/notify.svelte';
  import {actor, dollars, whole, type Board} from './model';

  let {tab, board}: {tab: 'activity' | 'files' | 'usage'; board: Board} = $props();
  const totals = $derived(board.usage.reduce((sum, row) => ({
    input: sum.input + row.input_tokens, output: sum.output + row.output_tokens,
    cost: sum.cost + row.cost_micros,
  }), {input: 0, output: 0, cost: 0}));
  function icon(kind: string) {
    if (kind.includes('task')) return GitBranch;
    if (kind.includes('broadcast')) return Radio;
    if (kind.includes('message') || kind.includes('reply')) return Mail;
    if (kind === 'reserve' || kind === 'release') return FileLock2;
    return Activity;
  }
</script>

{#if tab === 'activity'}
  <Card>
    <CardHeader title="Live activity" description="Recent workspace events. Conversation bodies stay private to participants." />
    <ol class="divide-y border-t">
      {#each board.events as event}
        {@const Icon = icon(event.kind)}
        <li class="flex items-start gap-3 px-5 py-3.5">
          <span class="flex size-8 shrink-0 items-center justify-center rounded-full bg-muted text-muted-foreground"><Icon class="size-4" /></span>
          <div class="min-w-0 flex-1 text-sm [overflow-wrap:anywhere]">
            <div class="flex flex-wrap items-baseline justify-between gap-x-3">
              <span class="font-medium"><bdi>{actor(event.actor)}</bdi></span>
              <time class="text-xs text-muted-foreground" title={stamp(event.at)} datetime={new Date(event.at * 1000).toISOString()}>{relative(event.at, board.observed_at * 1000)}</time>
            </div>
            <p class="text-muted-foreground"><bdi>{event.summary}</bdi></p>
          </div>
        </li>
      {:else}
        <li class="mx-5 mt-5"><Empty icon={Activity} title="No activity yet" description="Task updates, reservations and messaging events will appear here." /></li>
      {/each}
    </ol>
  </Card>
{:else if tab === 'files'}
  <Card>
    <CardHeader title="File reservations" description="Agents reserve repository paths to coordinate edits. These advisory reservations expire automatically." />
    {#if board.reservations.length}
      <div class="divide-y border-y">
        {#each board.reservations as item}
          <div class="grid min-w-0 gap-2 px-5 py-4 text-sm sm:grid-cols-[minmax(0,2fr)_minmax(0,1fr)_minmax(0,1fr)] sm:items-center">
            <div class="flex min-w-0 items-start gap-3">
              <FileLock2 class="mt-1 size-4 shrink-0 text-muted-foreground" />
              <div class="min-w-0 [overflow-wrap:anywhere]">
                <p class="font-mono text-xs"><bdi>{item.path}</bdi></p>
                <p class="mt-1 text-xs text-muted-foreground"><bdi>{item.repo}</bdi></p>
              </div>
            </div>
            <span class="flex min-w-0 items-center gap-1.5"><Bot class="size-4 shrink-0 text-muted-foreground" /><bdi class="break-all">{item.agent}</bdi></span>
            <span class="text-xs text-muted-foreground sm:text-right" title={stamp(item.expires_at)}>Expires {relative(item.expires_at, board.observed_at * 1000)}</span>
          </div>
        {/each}
      </div>
    {:else}
      <div class="px-5"><Empty icon={FileLock2} title="No active reservations" description="An agent can reserve a path before editing and release it when finished." /></div>
    {/if}
  </Card>
{:else}
  <section aria-label="Reported usage" class="grid gap-px overflow-hidden rounded-xl border bg-border shadow-xs sm:grid-cols-3">
    {#each [['Input tokens', whole.format(totals.input)], ['Output tokens', whole.format(totals.output)], ['Estimated cost', dollars.format(totals.cost / 1_000_000)]] as stat}
      <div class="min-w-0 bg-card p-5">
        <h2 class="text-sm text-muted-foreground">{stat[0]}</h2>
        <p class="mt-2 break-all text-2xl font-medium tracking-tight tabular-nums">{stat[1]}</p>
      </div>
    {/each}
  </section>
  <Card>
    <CardHeader title="Usage by agent and model" description="Cumulative reports in this workspace. Costs are agent estimates in USD and may differ from provider billing." />
    {#if board.usage.length}
      <div class="divide-y border-y">
        <div class="hidden grid-cols-[1.5fr_1.5fr_1fr_1fr_1fr] gap-3 bg-muted/30 px-5 py-3 text-xs font-medium text-muted-foreground md:grid">
          <span>Agent</span><span>Model</span><span class="text-right">Input</span><span class="text-right">Output</span><span class="text-right">Est. cost</span>
        </div>
        {#each board.usage as row}
          <div class="grid gap-2 px-5 py-4 text-sm [overflow-wrap:anywhere] md:grid-cols-[1.5fr_1.5fr_1fr_1fr_1fr] md:items-center md:gap-3">
            <span class="flex items-center gap-1.5 font-medium"><UserRound class="size-3.5 shrink-0 text-muted-foreground" /><bdi>{row.agent}</bdi></span>
            <bdi class="text-muted-foreground">{row.model}</bdi>
            {#each [['Input', whole.format(row.input_tokens)], ['Output', whole.format(row.output_tokens)], ['Est. cost', dollars.format(row.cost_micros / 1_000_000)]] as value}
              <p class="flex justify-between gap-2 tabular-nums md:justify-end"><span class="text-muted-foreground md:hidden">{value[0]}</span>{value[1]}</p>
            {/each}
          </div>
        {/each}
      </div>
    {:else}
      <div class="px-5"><Empty icon={ChartColumn} title="No usage reported" description="Usage appears here once agents report token counts and estimated costs." /></div>
    {/if}
  </Card>
{/if}
