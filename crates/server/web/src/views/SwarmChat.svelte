<script lang="ts">
  import {onMount, tick} from 'svelte';
  import {Bot, CirclePlus, Send, Sparkles, Users} from '@lucide/svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Alert from '../lib/ui/Alert.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Select from '../lib/ui/Select.svelte';
  import Textarea from '../lib/ui/Textarea.svelte';
  import {mountedView} from '../lib/viewLifecycle.js';
  import {app as panel} from '../lib/app.svelte';
  import {stamp} from '../lib/notify.svelte';
  import {live} from './coordination/live.svelte';
  import {byteSize, type Recipient} from './coordination/model';
  import AgentMessage from './coordination/AgentMessage.svelte';

  type Turn = {role: 'assistant' | 'user'; text: string; model?: string; truncated?: boolean};
  const app = mountedView(panel);
  const workspace = app.workspace!;
  const feed = live(app, workspace.id);
  const endpoint = '/api/v1/admin/swarm-chat';
  const models = [{value: 'claude-opus-5-6', label: 'Opus 5.6'}, {value: 'sonnet', label: 'Sonnet'}, {value: 'haiku', label: 'Haiku'}];
  const prompts = [
    ['Summarize', 'Summarize current work, recent completions and next steps.'],
    ['Find blockers', 'What is blocked and who could help?'],
    ['Draft an update', 'Draft a short progress update for the whole swarm.'],
  ] as const;
  let model = $state('claude-opus-5-6');
  let available = $state<boolean | null>(null);
  let waiting = $state(false);
  let failure = $state('');
  let prompt = $state('');
  let turns = $state.raw<Turn[]>([]);
  let log: HTMLDivElement;
  let draft = $state<string | null>(null);
  let target = $state('');
  let selected = $state.raw<Recipient | null>(null);
  const agents = $derived(feed.directory?.agents ?? []);
  const connected = $derived(agents.filter(a => a.state !== 'offline'));
  const tasks = $derived(feed.board?.tasks ?? []);
  const blocked = $derived(tasks.filter(t => t.state === 'blocked'));
  const active = $derived(tasks.filter(t => t.state === 'working'));
  const canMessage = $derived(!app.workspace?.archived && agents.length > 0 && draft === null && !waiting && !prompt);
  const recipients = $derived([
    ...agents.map(a => ({value: 'a:' + a.name, label: a.name + ' · ' + a.state})),
    ...(feed.board?.groups ?? []).map(g => ({value: 'g:' + g.id, label: 'Group · ' + g.name})),
    {value: 'all', label: 'All workspace agents'},
  ]);

  async function check() {
    failure = '';
    available = null;
    try {
      const reply = await app.read<{available:boolean}>(endpoint, {workspace_id: workspace.id, model, turns: []});
      available = reply.available;
    } catch {
      available = false;
      failure = 'Could not check the chat connection.';
    }
  }
  onMount(() => { void check(); });

  async function scroll() {
    await tick();
    if (log) log.scrollTop = log.scrollHeight;
  }

  async function ask(text: string) {
    if (!available || waiting || draft !== null || !text.trim() || byteSize(text) > 4096) return;
    waiting = true;
    failure = '';
    prompt = '';
    app.clean();
    turns = [...turns, {role: 'user', text}];
    void scroll();
    try {
      const history = turns.slice(-9).map(({role, text}) => ({role, text}));
      // Keep complete exchanges within the HTTP body limit even after JSON escaping.
      while (history.length > 1 && byteSize(JSON.stringify(history)) > 64000) history.splice(0, 2);
      const answer = await app.read<{text:string; model:string; truncated:boolean}>(endpoint, {
        workspace_id: workspace.id, model, turns: history,
      });
      if (!answer.text) throw new Error();
      turns = [...turns.slice(-39), {role: 'assistant', ...answer}];
    } catch {
      turns = turns.slice(0, -1);
      prompt = text;
      app.setDraft(text);
      failure = 'Claude could not answer. Your question is ready to retry. No agent message was sent.';
    } finally {
      waiting = false;
      void scroll();
    }
  }

  function compose(text: string) {
    draft = text;
    target = '';
    if (text) app.setDraft(text);
    void tick().then(() => document.getElementById('chat-recipient')?.focus());
  }
  function review() {
    if (target === 'all') selected = {kind:'broadcast'};
    const agent = agents.find(a => 'a:' + a.name === target);
    const group = feed.board?.groups.find(g => 'g:' + g.id === target);
    if (agent) selected = {kind:'direct', name:agent.name};
    if (group) selected = {kind:'broadcast', group};
    void tick().then(() => document.getElementById('agent-body')?.focus());
  }
  function dismiss() {
    selected = null;
    draft = null;
    app.clean();
  }
</script>

<div class="space-y-5">
  <PageHeader title="Swarm chat" description="Ask about this workspace or send a message to its agents.">
    {#snippet actions()}
      <Button variant="outline" size="sm" disabled={!turns.length || waiting || draft !== null} onclick={() => { turns = []; failure = ''; }}><CirclePlus /> New chat</Button>
      <Button size="sm" disabled={!canMessage} onclick={() => compose('')}><Send /> Message agents</Button>
    {/snippet}
  </PageHeader>

  {#if feed.error}<Alert tone="warning">{feed.error}</Alert>{/if}
  <div class="grid min-w-0 items-start gap-5 xl:grid-cols-[minmax(0,1fr)_17rem]">
    <section class="min-w-0 overflow-hidden rounded-xl border bg-card shadow-xs" aria-label="Conversation">
      <header class="flex flex-wrap items-center justify-between gap-2 border-b px-4 py-3">
        <h3 class="flex items-center gap-2 text-sm font-semibold"><Sparkles class="size-4" /> Workspace assistant</h3>
        <Select aria-label="Chat model" options={models} bind:value={model} disabled={!available || waiting} />
      </header>
      <div bind:this={log} role="log" aria-label="Chat history" class="max-h-[48vh] space-y-5 overflow-y-auto p-5">
        {#if !turns.length}
          <div class="mx-auto max-w-md py-6 text-center">
            <Bot class="mx-auto mb-3 size-8 text-muted-foreground" />
            <h3 class="font-medium">{available ? 'What would you like to know?' : available === null ? 'Checking connection…' : 'Workspace snapshot'}</h3>
            {#if available}
              <p class="mt-2 text-sm text-muted-foreground">Claude can summarize work and draft messages. Only you can send them.</p>
            {:else if available === false}
              <p class="my-2 text-sm text-muted-foreground">Claude is unavailable for this login. You can still check live work and message agents.</p>
              <Button size="sm" variant="outline" onclick={check}>Check again</Button>
            {/if}
          </div>
        {/if}
        {#each turns as turn}
          <div class={turn.role === 'user' ? 'ml-auto w-fit max-w-[90%] rounded-xl bg-muted px-4 py-3' : 'mr-3'}>
            <p class="mb-1 text-xs font-medium text-muted-foreground">{turn.role === 'user' ? 'You' : turn.model}</p>
            <p class="whitespace-pre-wrap text-sm leading-relaxed [overflow-wrap:anywhere]">{turn.text}</p>
            {#if turn.truncated}<p class="text-xs text-muted-foreground">Response shortened.</p>{/if}
            {#if turn.role === 'assistant' && canMessage}
              <Button variant="outline" size="sm" class="mt-2" onclick={() => compose(turn.text)}><Send /> Use as message</Button>
            {/if}
          </div>
        {/each}
        {#if waiting}<p class="animate-pulse text-sm text-muted-foreground">Reviewing workspace activity…</p>{/if}
      </div>
      {#if failure}<p role="alert" class="px-4 pb-3 text-sm text-destructive">{failure}</p>{/if}
      {#if draft !== null}
        {#if selected}
          <AgentMessage {selected} initial={draft} board={feed.board} refresh={feed.refresh} {dismiss} />
        {:else}
          <div class="space-y-3 border-t p-4">
            <label for="chat-recipient" class="text-sm font-medium">Choose a recipient</label>
            <Select id="chat-recipient" class="mt-2" options={recipients} placeholder="Agent, group or everyone" bind:value={target} />
            <div class="flex justify-end gap-2">
              <Button variant="outline" onclick={dismiss}>Cancel</Button>
              <Button disabled={!target || !recipients.some(r => r.value === target)} onclick={review}>Review message</Button>
            </div>
          </div>
        {/if}
      {:else if available}
        <div class="space-y-3 border-t p-4">
          <div class="flex flex-wrap gap-2">
            {#each prompts as item}
              <Button variant="outline" size="sm" disabled={waiting || !!prompt} onclick={() => void ask(item[1])}>{item[0]}</Button>
            {/each}
          </div>
          <Textarea aria-label="Ask Claude" class="min-h-20" placeholder="Ask about your swarm…" bind:value={prompt} readonly={waiting}
            oninput={event => { const text = event.currentTarget.value; if (text) app.setDraft(text); else app.clean(); }}
            onkeydown={event => { if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) { event.preventDefault(); void ask(prompt); } }} />
          <div class="flex items-center justify-between gap-3">
            <span class="text-xs text-muted-foreground" class:text-destructive={byteSize(prompt) > 4096}>{byteSize(prompt)} / 4096 bytes · Shift + Enter for a new line</span>
            <Button busy={waiting} disabled={!prompt.trim() || byteSize(prompt) > 4096} onclick={() => void ask(prompt)}><Send /> Ask Claude</Button>
          </div>
          <p class="text-xs leading-relaxed text-muted-foreground">Each request shares your question, up to four previous exchanges, agent status, groups and task details with Claude. Leaving this view clears the chat.</p>
        </div>
      {/if}
    </section>
    <aside class="space-y-4 rounded-xl border bg-card p-4 text-sm shadow-xs">
      <h3 class="flex items-center gap-2 font-semibold"><Users class="size-4" /> Swarm overview</h3>
      {#if feed.board && feed.directory}
        <p>{connected.length} of {agents.length} connected · {agents.reduce((n,a) => n + a.pending, 0)} pending messages</p>
        <p>{active.length} in progress · {blocked.length} blocked · {tasks.filter(t => t.state === 'completed').length} completed</p>
        {#each [...blocked, ...active].slice(0, 6) as task (task.id)}
          <div class="border-t pt-3 [overflow-wrap:anywhere]">
            <p class="mb-1 text-xs text-muted-foreground">{task.state} · {task.assignee ?? task.group_name ?? 'Unassigned'}</p>{task.title}
          </div>
        {/each}
        <p class="text-xs text-muted-foreground">{feed.board.truncated ? 'Partial board · ' : ''}{stamp(feed.board.observed_at)}</p>
      {:else}
        <p class="text-muted-foreground">Waiting for workspace data…</p>
      {/if}
    </aside>
  </div>
</div>
