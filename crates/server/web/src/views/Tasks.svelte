<script lang="ts">
  import {tick} from 'svelte';
  import {Bot, CheckCheck, ChevronLeft, CircleDashed, CornerDownRight, ListFilter, Plus, RefreshCw, Search, UserRound} from '@lucide/svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Tabs from '../lib/ui/Tabs.svelte';
  import Alert from '../lib/ui/Alert.svelte';
  import Select from '../lib/ui/Select.svelte';
  import Input from '../lib/ui/Input.svelte';
  import {relative, stamp} from '../lib/notify.svelte';
  import {app as panel} from '../lib/app.svelte';
  import {mountedView} from '../lib/viewLifecycle.js';
  import type {Workspace} from '../lib/types';
  import {live} from './coordination/live.svelte';
  import {stages, states, type Task} from './coordination/model';
  import Insights from './coordination/Insights.svelte';
  import Editor from './coordination/Editor.svelte';

  const app = mountedView(panel);
  const workspace = app.workspace as Workspace;
  const feed = live(app, workspace.id);
  const board = $derived(feed.board);
  const tasks = $derived(board?.tasks ?? []);
  const active = $derived(tasks.filter(t => t.state !== 'completed').length);
  const tabs = [
    {value: 'board', label: 'Board'}, {value: 'activity', label: 'Activity'},
    {value: 'files', label: 'Files'}, {value: 'usage', label: 'Usage'},
  ] satisfies {value: 'board' | 'activity' | 'files' | 'usage'; label: string}[];
  let tab = $state<typeof tabs[number]['value']>('board');
  let query = $state('');
  let owner = $state('');
  let groupId = $state('');
  let editing = $state.raw<Task | 'new' | null>(null);
  let trigger: HTMLElement | null = null;
  const assignees = $derived([...new Set(tasks.flatMap(t => t.assignee ? [t.assignee] : []))].sort());
  const filtered = $derived(tasks.filter(t =>
    (!groupId || t.group_id === groupId) && (!owner || (t.assignee ?? '@none') === owner) &&
    [t.title, t.details, t.handoff, t.outcome, t.id, t.assignee].some(v => v?.toLowerCase().includes(query.trim().toLowerCase()))));
  const byId = $derived(new Map(tasks.map(t => [t.id, t])));
  const frozen = $derived(Boolean(app.workspace?.archived));
  function open(task: Task | 'new', button: HTMLElement) {
    trigger = button;
    editing = task;
    void tick().then(() => document.getElementById('task-heading')?.focus());
  }
  function close() {
    editing = null;
    void tick().then(() => {
      if (trigger?.isConnected) trigger.focus();
      else document.getElementById('page-title')?.focus();
    });
  }
</script>

<div class="space-y-5">
  <PageHeader title="Task board" description={'Delegate work, follow handoffs and track progress in ' + workspace.name + '.'}>
    {#snippet actions()}
      <Button variant="outline" size="sm" disabled={feed.refreshing} onclick={() => void feed.refresh()}><RefreshCw /> Refresh</Button>
      {#if !editing && tab === 'board' && !frozen}
        <Button size="sm" disabled={!board || active >= 64 || app.busy} onclick={event => open('new', event.currentTarget)}><Plus /> New task</Button>
      {/if}
    {/snippet}
    {#snippet meta()}
      {#if board}
        <span>{active} open</span><span>{tasks.filter(t => t.state === 'blocked').length} blocked</span>
        <span>Updated {stamp(board.observed_at)}</span>
      {/if}
    {/snippet}
  </PageHeader>
  {#if feed.error}<Alert tone="warning" live>{feed.error}</Alert>{/if}
  {#if board?.truncated}<Alert tone="warning">Showing a partial snapshot. Some older tasks, activity and usage reports may be missing. Totals cover the displayed records.</Alert>{/if}
  {#if frozen}<Alert>Archived workspace. You can still review work and activity.</Alert>{/if}
  {#if !board}
    {#if !feed.error}<p role="status" class="text-sm text-muted-foreground">Loading the task board…</p>{/if}
  {:else if editing}
    <Button variant="ghost" size="sm" disabled={app.busy} onclick={() => { if (app.mayLeave()) close(); }}><ChevronLeft /> Back to board</Button>
    <Editor original={editing} {board} directory={feed.directory} {frozen} {close} refresh={feed.refresh} />
  {:else}
    <div class="flex flex-wrap items-center justify-between gap-3">
      <div class="overflow-x-auto rounded-lg"><Tabs bind:value={tab} items={tabs} label="Workspace coordination" /></div>
      {#if tab === 'board' && tasks.length}
        <div class="flex w-full flex-wrap gap-2 sm:w-auto">
          <div class="relative min-w-36 flex-1 sm:w-48"><Search class="absolute left-2.5 top-2.5 size-4 text-muted-foreground" />
            <Input aria-label="Search tasks" type="search" placeholder="Search tasks" bind:value={query} class="pl-8" />
          </div>
          {#if board.groups.length || groupId}
            <Select aria-label="Filter by group" bind:value={groupId} class="w-36" placeholder="All groups"
              options={board.groups.map(g => ({value: g.id, label: g.name}))} />
          {/if}
          <Select aria-label="Filter by assignee" bind:value={owner} class="w-40" placeholder="All assignees"
            options={[{value: '@none', label: 'Unassigned'}, ...assignees.map(value => ({value, label: value}))]} />
        </div>
      {/if}
    </div>
    {#if tab === 'board'}
      {#if active >= 64}<Alert tone="warning">The board has 64 open tasks. Complete a task to create another.</Alert>{/if}
      {#if tasks.length && !filtered.length}
        <div class="flex flex-wrap items-center gap-3 text-sm"><ListFilter class="size-4" />No matching tasks.
          <Button size="sm" variant="outline" onclick={() => { owner = ''; groupId = ''; query = ''; }}>Clear filters</Button>
        </div>
      {:else}
        <div class="grid min-w-0 gap-3 sm:grid-cols-2 lg:grid-cols-5">
          {#each states as state}
            {@const lane = filtered.filter(t => t.state === state)}
            <section class="min-w-0 rounded-xl border bg-muted/40 p-2 lg:min-h-60" aria-label={stages[state].label}>
              <div class="flex flex-wrap items-center gap-2 px-1.5 py-2">
                <span class={'size-2 rounded-full ' + stages[state].color}></span>
                <h2 class="text-sm font-semibold">{stages[state].label}</h2>
                <span class="text-xs tabular-nums text-muted-foreground">{lane.length}</span>
              </div>
              <div class="mt-1.5 grid min-w-0 gap-2">
                {#each lane as task (task.id)}
                  {@const done = task.dependencies.filter(id => byId.get(id)?.state === 'completed').length}
                  {@const allKnown = task.dependencies.every(id => byId.has(id))}
                  <button type="button" class="grid min-w-0 cursor-pointer gap-3 rounded-lg border bg-card p-3 text-left shadow-xs transition-colors outline-none hover:border-muted-foreground/60 focus-visible:ring-2 focus-visible:ring-ring"
                    onclick={event => open(task, event.currentTarget)}>
                    <span class="min-w-0 space-y-1.5 [overflow-wrap:anywhere]">
                      <bdi class="block text-sm leading-snug font-semibold">{task.title}</bdi>
                      {#if task.outcome || task.handoff || task.details}
                        <bdi class="line-clamp-2 text-[13px] leading-snug text-muted-foreground">{task.outcome || task.handoff || task.details}</bdi>
                      {/if}
                    </span>
                    {#if task.group_name}<span class="min-w-0 truncate text-xs text-muted-foreground">Group · {board.groups.find(g => g.id === task.group_id)?.name ?? task.group_name}</span>{/if}
                    <span class="flex min-w-0 items-center gap-1.5 text-xs">
                      {#if task.assignee}<Bot class="size-3.5 shrink-0" /><bdi class="truncate">{task.assignee}</bdi>
                      {:else}<UserRound class="size-3.5 text-muted-foreground" /><span class="text-muted-foreground">Unassigned</span>{/if}
                    </span>
                    <span class="flex flex-wrap items-center gap-1.5 border-t pt-2 text-xs text-muted-foreground">
                      {#if task.dependencies.length}
                        <span title={allKnown ? 'Completed dependencies' : 'Dependencies outside this snapshot'} class="flex items-center gap-1"><CheckCheck class="size-3.5" />{allKnown ? done : '?'}/{task.dependencies.length}</span>
                      {/if}
                      {#if task.handoff}<CornerDownRight class="size-3.5" aria-label="Handoff" />{/if}
                      <span class="ml-auto" title={stamp(task.updated_at)}>{relative(task.updated_at, board.observed_at * 1000)}</span>
                    </span>
                  </button>
                {:else}
                  <div class="flex items-center justify-center gap-1.5 rounded-lg border border-dashed px-2 py-4 text-xs text-muted-foreground">
                    <CircleDashed class="size-3.5" /> No tasks
                  </div>
                {/each}
              </div>
            </section>
          {/each}
        </div>
      {/if}
      <p class="text-xs text-muted-foreground">
        {#if tasks.length}Open a task to review its dependencies, hand off work or record a result.
        {:else if !frozen}Create a task to start a backlog or assign it directly to an agent.{/if}
      </p>
    {:else}
      <Insights {tab} {board} />
    {/if}
    <p class="text-xs text-muted-foreground">Refreshes every 10 seconds while this page is visible.</p>
  {/if}
</div>
