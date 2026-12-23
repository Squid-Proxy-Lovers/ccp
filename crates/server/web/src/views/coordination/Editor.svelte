<script lang="ts">
  import {untrack} from 'svelte';
  import {ArrowRight, Bot, Check, CircleCheck, Copy, GitBranch, Sparkles} from '@lucide/svelte';
  import Alert from '../../lib/ui/Alert.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import Select from '../../lib/ui/Select.svelte';
  import Textarea from '../../lib/ui/Textarea.svelte';
  import {app as panel} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {stamp} from '../../lib/notify.svelte';
  import {actor, byteSize, endpoint, stages, states, suggest, type Board, type Changed, type Directory, type Stage, type Task} from './model';

  let {original, board, directory, frozen, close, refresh}: {
    original: Task | 'new'; board: Board; directory: Directory | null; frozen: boolean;
    close: () => void; refresh: () => Promise<void>;
  } = $props();
  const app = mountedView(panel);
  const workspace = app.workspace!;
  // Keep the exact task and revision the admin opened, even as the board refreshes.
  const task = untrack(() => original === 'new' ? null : original);
  let title = $state(task?.title ?? '');
  let details = $state(task?.details ?? '');
  let dependencies = $state<string[]>(task?.dependencies.slice() ?? []);
  let groupId = $state(task?.group_id ?? '');
  let assignee = $state(task?.assignee ?? '');
  let stage = $state<Stage>(task?.state ?? 'backlog');
  let handoff = $state(task?.handoff ?? '');
  let outcome = $state(task?.outcome ?? '');
  let failure = $state('');
  let retry = $state.raw<Record<string, unknown> | null>(null);
  const readonly = $derived(frozen || task?.state === 'completed');
  const latest = $derived(task ? board.tasks.find(item => item.id === task.id) : undefined);
  const stale = $derived(Boolean(task && latest?.revision !== task.revision));
  const disabled = $derived(readonly || !!retry || app.busy);
  const openDependencies = $derived(dependencies.filter(id => board.tasks.some(t => t.id === id && t.state !== 'completed')));
  const waiting = $derived(openDependencies.length > 0);
  const availableDependencies = $derived(board.tasks.filter(t => t.state !== 'completed' || dependencies.includes(t.id)));
  const group = $derived(board.groups.find(g => g.id === groupId));
  const agents = $derived((directory?.agents ?? []).filter(a => !group || group.members.includes(a.name)));
  const auto = $derived(!task && !!groupId && !assignee);
  const options = $derived(agents.map(a => ({value: a.name, label: a.name + ' · ' + a.state})));
  const caps = $derived(board.capabilities.find(item => item.agent === assignee));
  const suggestion = $derived(directory ? suggest(title + ' ' + details, {...directory, agents}, board) : undefined);
  const changed = $derived(task ? (task.assignee ?? '') !== assignee || task.state !== stage || task.handoff !== handoff || task.outcome !== outcome
    : !!(title || details || dependencies.length || assignee || groupId));
  const reassign = $derived(task && (task.assignee ?? '') !== assignee && !!assignee);
  const valid = $derived(changed && !!title.trim() && byteSize(title) <= 160 && byteSize(details) <= 2048 &&
    byteSize(handoff) <= 2048 && byteSize(outcome) <= 2048 && dependencies.length <= 16 &&
    (!assignee || assignee === task?.assignee || agents.some(agent => agent.name === assignee)) && (task !== null || !groupId || (!!group && agents.length > 0)));
  const intent = $derived(task ? {
    action: 'task_update', id: task.id, revision: task.revision, state: waiting ? 'blocked' : stage,
    assignee: assignee || null, handoff, outcome,
  } : {action: 'task_create', title: title.trim(), details, dependencies, assignee: assignee || null, group_id: groupId || null});
  const stateOptions = $derived(states
    .filter(s => s === 'completed' || s === 'blocked' || (assignee ? s === 'working' || s === 'assigned' : s === 'backlog'))
    .map(s => ({value: s, label: stages[s].label})));
  $effect(() => {
    if (retry) return;
    if (changed) app.setDraft(JSON.stringify({workspace_id: workspace.id, command: intent}));
    else app.clean();
  });

  function choose(value: string) {
    if (assignee === value) return;
    assignee = value;
    stage = waiting ? 'blocked' : value ? 'assigned' : 'backlog';
  }

  function cancel() {
    app.clean();
    close();
  }

  function save() {
    if (app.busy || readonly || (!retry && (!valid || stale))) return;
    const request = retry ?? {workspace_id: workspace.id, command: {...intent, operation_id: crypto.randomUUID()}};
    app.setDraft(JSON.stringify(request));
    void app.run(async () => {
      try {
        const receipt = await app.request<Changed>(endpoint, request);
        if (receipt.result !== 'changed' || !receipt.id) throw new Error('No task receipt returned.');
      } catch (e) {
        const error = e as Error & {status?: number};
        if (error.status === 400 || error.status === 409 || error.status === 404) {
          failure = 'The change was refused. Check the current task, assignee and dependencies before trying again.';
          await refresh();
        } else {
          retry = request;
          failure = error.message + ' Retry uses the original operation ID and task data.';
        }
        return;
      }
      app.notice(task ? 'Task updated.' : 'Task created.', 'success');
      cancel();
      await refresh();
    }, 'task-save');
  }
</script>

{#snippet meter(value: string, limit: number)}
  <span class="justify-self-end text-xs tabular-nums text-muted-foreground" class:text-destructive={byteSize(value) > limit}>{byteSize(value)} / {limit} bytes</span>
{/snippet}

<div class="space-y-4">
  <div class="flex flex-wrap items-start justify-between gap-3">
    <div class="min-w-0 space-y-1">
      <h2 id="task-heading" tabindex="-1" class="text-xl font-semibold tracking-tight outline-none [overflow-wrap:anywhere]"><bdi>{task ? task.title : 'New task'}</bdi></h2>
      {#if task}
        <p class="break-words text-xs text-muted-foreground">Created by {actor(task.creator)} · Updated by {actor(task.updated_by)} · {stamp(task.updated_at)} · Revision {task.revision}</p>
        {#if latest?.lease_until}<p class="text-xs">Worker lease expires {stamp(latest.lease_until)}</p>{/if}
        {#if latest?.recoveries}<p class="text-xs">Recovered after lease expiry {latest.recoveries} {latest.recoveries === 1 ? 'time' : 'times'}</p>{/if}
      {:else}
        <p class="text-sm text-muted-foreground">Everyone with access to this board can read task details, handoffs and results.</p>
      {/if}
    </div>
    {#if task}<Button variant="outline" size="sm" onclick={() => app.copyText(task.id)}><Copy /> Copy task ID</Button>{/if}
  </div>
  {#if stale && !readonly && !retry}
    <Alert tone="warning" live>This task has changed since you opened it. Copy any edits, then return to the board and reopen the task.</Alert>
  {/if}
  <div class="grid min-w-0 items-start gap-4 xl:grid-cols-[minmax(0,1fr)_minmax(19rem,0.65fr)]">
    <section class="grid min-w-0 gap-5 rounded-xl border bg-card p-5 shadow-xs">
      {#if task}
        <div class="space-y-2">
          <h3 class="text-sm font-semibold">Details</h3>
          <p class="whitespace-pre-wrap text-sm text-muted-foreground [overflow-wrap:anywhere]">{task.details || 'No details provided.'}</p>
        </div>
        <Field id="task-handoff" label="Handoff" hint="Share progress, context and next steps with the assignee.">
          <Textarea id="task-handoff" bind:value={handoff} readonly={disabled} placeholder="What should the next agent know?" />
          {@render meter(handoff, 2048)}
        </Field>
        <Field id="task-outcome" label="Result">
          <Textarea id="task-outcome" bind:value={outcome} readonly={disabled} placeholder="Findings, changes or verification results" />
          {@render meter(outcome, 2048)}
        </Field>
      {:else}
        <Field id="task-title" label="Title">
          <Input id="task-title" bind:value={title} disabled={disabled} placeholder="What needs doing?" required />
          {@render meter(title, 160)}
        </Field>
        <Field id="task-details" label="Details">
          <Textarea id="task-details" class="min-h-32" bind:value={details} disabled={disabled} placeholder="Scope, relevant files and expected result" />
          {@render meter(details, 2048)}
        </Field>
      {/if}
      <fieldset class="min-w-0 space-y-2">
        <legend class="flex items-center gap-1.5 text-sm font-semibold"><GitBranch class="size-4" /> Dependencies {#if !task}<span class="text-xs font-normal text-muted-foreground">{dependencies.length} / 16</span>{/if}</legend>
        {#if task}
          {#each dependencies as id}
            {@const dep = board.tasks.find(t => t.id === id)}
            <p class="flex items-start gap-2 text-sm [overflow-wrap:anywhere]">
              {#if dep?.state === 'completed'}<CircleCheck class="mt-0.5 size-4 shrink-0 text-success-text" />{/if}
              <span><bdi>{dep?.title ?? id}</bdi> · {dep ? stages[dep.state].label : 'Outside the current page'}</span>
            </p>
          {:else}<p class="text-sm text-muted-foreground">No dependencies.</p>{/each}
        {:else if availableDependencies.length}
          <p class="text-xs text-muted-foreground">Work starts after the selected tasks finish.</p>
          <div class="max-h-48 overflow-y-auto rounded-md border">
            {#each availableDependencies as dep (dep.id)}
              <label class="flex cursor-pointer items-start gap-2 px-3 py-2 text-sm hover:bg-muted">
                <input type="checkbox" class="mt-1" value={dep.id} bind:group={dependencies}
                  disabled={disabled || (dependencies.length >= 16 && !dependencies.includes(dep.id))} />
                <bdi class="[overflow-wrap:anywhere]">{dep.title}{dep.state === 'completed' ? ' · Completed' : ''}</bdi>
              </label>
            {/each}
          </div>
        {:else}<p class="text-sm text-muted-foreground">No open tasks to wait for.</p>{/if}
        {#if waiting}<p class="text-xs text-warning-text">Blocked until {openDependencies.length === 1 ? 'the dependency is' : 'all dependencies are'} complete. Then this task moves to {assignee || auto ? 'Assigned' : 'Backlog'} automatically.</p>{/if}
      </fieldset>
    </section>

    <section class="grid min-w-0 gap-5 rounded-xl border bg-card p-5 shadow-xs">
      {#if !task && (board.groups.length || groupId)}
        <Field id="task-group" label="Group" hint="Limit assignment and future handoffs to this group. Everyone in the workspace can still see the task.">
          <Select id="task-group" value={groupId} disabled={disabled} placeholder="No group"
            options={board.groups.map(g => ({value: g.id, label: g.name}))}
            onchange={event => { groupId = event.currentTarget.value; choose(''); }} />
        </Field>
        {#if groupId && (!group || !agents.length)}
          <Alert tone="warning">This group has no eligible agents. Choose another group or update its roster in Live agents.</Alert>
        {/if}
      {:else if task?.group_name}
        <p class="break-all text-sm">Group · <bdi class="font-medium">{group?.name ?? task.group_name}</bdi>{group ? '' : ' (deleted)'}</p>
      {/if}
      <Field id="task-assignee" label="Assignee">
        <Select id="task-assignee" value={assignee} onchange={event => choose(event.currentTarget.value)}
          disabled={disabled} placeholder={!task && groupId ? 'Auto-assign a group member' : 'Unassigned'}
          options={assignee && !options.some(o => o.value === assignee) ? [{value: assignee, label: assignee + ' · unavailable'}, ...options] : options} />
      </Field>
      {#if auto && group && agents.length}
        <p class="text-xs text-muted-foreground">CCP will choose one member at creation based on availability and open tasks. Pick a specific agent to override.</p>
      {/if}
      {#if caps}
        <div class="space-y-1 text-xs text-muted-foreground [overflow-wrap:anywhere]">
          {#if caps.model}<p class="flex items-center gap-1"><Bot class="size-4 shrink-0" />{caps.model}</p>{/if}
          {#if caps.repo}<p>Repository · {caps.repo}</p>{/if}
          {#if caps.skills.length}<p>Skills · {caps.skills.join(', ')}</p>{/if}
          {#if caps.tools.length}<p>Tools · {caps.tools.join(', ')}</p>{/if}
        </div>
      {/if}
      {#if !readonly && suggestion}
        <div class="grid min-w-0 gap-2 rounded-lg border bg-muted/40 p-3 text-xs [overflow-wrap:anywhere]">
          <p class="flex items-center gap-1.5 font-medium"><Sparkles class="size-3.5 shrink-0" /> Suggested agent</p>
          <p class="text-sm font-semibold"><bdi>{suggestion.agent.name}</bdi></p>
          <p class="text-muted-foreground">{suggestion.agent.state} · {suggestion.open} open · {suggestion.agent.pending} pending {suggestion.agent.pending === 1 ? 'message' : 'messages'}</p>
          <p class="text-muted-foreground">{suggestion.matches.length ? 'Matched ' + suggestion.matches.join(', ') : 'Based on current availability and workload.'}</p>
          {#if suggestion.agent.name !== assignee}
            <Button variant="outline" size="sm" disabled={disabled} onclick={() => suggestion && choose(suggestion.agent.name)}>Use suggestion <ArrowRight /></Button>
          {:else}<span class="flex gap-1"><Check class="size-3.5" /> Selected</span>{/if}
        </div>
      {:else if !readonly}
        <p class="text-sm text-muted-foreground">No connected agents to recommend. You can still assign an offline agent.</p>
      {/if}
      {#if task && !readonly && !waiting}
        <Field id="task-state" label="Status">
          <Select id="task-state" bind:value={stage} options={stateOptions} disabled={disabled} />
        </Field>
      {:else}
        {@const status = waiting ? 'blocked' : auto ? 'assigned' : stage}
        <p class="flex items-center gap-2 text-sm"><span class={'size-2 rounded-full ' + stages[status].color}></span>{stages[status].label}</p>
      {/if}
      {#if !readonly && stage === 'completed'}<Alert tone="warning">Completion is final and can unblock other tasks.</Alert>{/if}
      {#if !readonly && assignee && (!task || reassign)}
        <p class="text-sm text-muted-foreground [overflow-wrap:anywhere]">Saving assigns this task to <bdi class="font-medium text-foreground">{assignee}</bdi>.</p>
      {/if}
    </section>
  </div>
  {#if failure}<Alert tone="destructive" live>{failure}</Alert>{/if}
  <div class="flex flex-wrap justify-end gap-2">
    <Button variant="outline" disabled={app.busy} onclick={cancel}>{readonly ? 'Close' : retry ? 'Discard retry' : changed ? 'Discard edits' : 'Cancel'}</Button>
    {#if !readonly}
      <Button busy={app.working('task-save')} disabled={app.busy || (!retry && (!valid || stale))} onclick={save}>
        {retry ? 'Retry exact request' : !task ? 'Create task' : stage === 'completed' ? 'Complete task' : reassign ? 'Hand off task' : 'Save changes'}
      </Button>
    {/if}
  </div>
</div>
