<script lang="ts">
  import {onMount, tick} from 'svelte';
  import {Bot, RefreshCw, Send, Inbox} from '@lucide/svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Textarea from '../lib/ui/Textarea.svelte';
  import Empty from '../lib/ui/Empty.svelte';
  import {mountedView} from '../lib/viewLifecycle.js';
  import {app as panel} from '../lib/app.svelte';
  import {stamp} from '../lib/notify.svelte';
  import type {Workspace} from '../lib/types';

  type State = 'online' | 'working' | 'idle' | 'offline';
  type Agent = {name: string; state: State; task: string | null; last_seen: number | null; pending: number};
  type Page = {observed_at: number; agents: Agent[]; offline_after: number};
  const app = mountedView(panel);
  const workspace = app.workspace as Workspace;
  const path = '/api/v1/admin/agents';
  const colors = {working: 'bg-blue-500', online: 'bg-emerald-500', idle: 'bg-amber-500', offline: 'bg-muted-foreground/50'};
  const labels = {working: 'Working', online: 'Online', idle: 'Idle', offline: 'Offline'};
  let page = $state.raw<Page | null>(null);
  let refreshing = $state(false);
  let error = $state('');
  let selected = $state('');
  let body = $state('');
  let failed = $state('');
  let retry = $state('');
  let filter = $state('');
  let alive = true;
  const bytes = $derived(new TextEncoder().encode(body).length);
  const rows = $derived((page?.agents ?? []).filter(row => row.name.toLowerCase().includes(filter.trim().toLowerCase())));
  const connected = $derived(page?.agents.filter(row => row.state !== 'offline').length ?? 0);
  const pending = $derived(page?.agents.reduce((total, row) => total + row.pending, 0) ?? 0);

  async function load() {
    if (!alive || refreshing || app.locked || document.hidden) return;
    refreshing = true;
    try {
      const next = await app.read<Page>(path, {workspace_id: workspace.id, command: {action: 'list'}}, () => alive);
      if (alive) { page = next; error = ''; }
    } catch {
      if (alive) error = 'Live updates paused. Check your connection or refresh this view.';
    } finally { refreshing = false; }
  }
  onMount(() => {
    const refresh = () => { if (!app.busy) void load(); };
    void load();
    const timer = setInterval(refresh, 10000);
    document.addEventListener('visibilitychange', refresh);
    return () => { alive = false; clearInterval(timer); document.removeEventListener('visibilitychange', refresh); };
  });

  function close() {
    selected = ''; body = ''; retry = ''; failed = ''; app.clean();
  }
  function send() {
    if (!selected || !body.trim() || bytes > 4096 || app.busy) return;
    const to = selected;
    const operation_id = retry || crypto.randomUUID();
    const request = {workspace_id: workspace.id, command: {action: 'send', to, body, operation_id}};
    app.setDraft(JSON.stringify(request));
    void app.run(async () => {
      try {
        const receipt = await app.request(path, request);
        if (receipt?.result !== 'sent' || !receipt.message_id) throw new Error('Missing delivery receipt.');
        close();
        app.notice(receipt.acknowledged ? to + ' already acknowledged this message.' : 'Message queued for ' + to + '.', 'success');
        await load();
      } catch (e) {
        retry = operation_id;
        failed = (e as Error).message + ' Retry sends the same message with its original ID.';
      }
    }, 'agent-send');
  }
</script>

<div class="space-y-6">
  <PageHeader title="Live agents" description="Track connected agents and send messages to their inboxes, even while they’re offline.">
    {#snippet actions()}
      <Button variant="outline" size="sm" disabled={refreshing} onclick={() => void load()}><RefreshCw /> Refresh</Button>
    {/snippet}
    {#snippet meta()}
      {#if page}<span>{connected} of {page.agents.length} connected</span><span>{pending} pending</span><span>Checked {stamp(page.observed_at)}</span>{/if}
    {/snippet}
  </PageHeader>
  {#if error}<p role="alert" class="text-sm text-destructive">{error} Last results may be out of date.</p>{/if}
  {#if selected}
    <section class="space-y-3 rounded-xl border bg-card p-5 shadow-xs">
      <label class="text-sm font-semibold" for="agent-body">Message to {selected}</label>
      <Textarea id="agent-body" class="mt-2" placeholder="Write a message…" bind:value={body} readonly={!!retry || app.busy}
        oninput={event => { const text = event.currentTarget.value; if (text) app.setDraft(text); else app.clean(); }} />
      {#if failed}<p role="alert" class="text-sm text-destructive">{failed}</p>{/if}
      <div class="flex flex-wrap items-center justify-between gap-3">
        <p class="text-xs text-muted-foreground">Sent as administrator · <span class:text-destructive={bytes > 4096}>{bytes} / 4096 bytes</span></p>
        <div class="flex gap-2">
          <Button size="sm" variant="outline" disabled={app.busy} onclick={close}>{retry ? 'Discard retry' : 'Cancel'}</Button>
          <Button size="sm" busy={app.working('agent-send')} disabled={!body.trim() || bytes > 4096 || app.busy} onclick={send}><Send /> {retry ? 'Retry' : 'Send message'}</Button>
        </div>
      </div>
    </section>
  {/if}
  {#if !page}
    {#if !error}<p role="status" class="text-sm text-muted-foreground">Loading agents…</p>{/if}
  {:else if !page.agents.length}
    <Empty icon={Bot} title="No registered agents" description="Invite a client from Clients & access. Start its configured MCP bridge to register an inbox and share presence." />
  {:else}
    <div class="overflow-hidden rounded-xl border bg-card shadow-xs">
      <div class="flex flex-wrap items-center justify-between gap-3 border-b px-5 py-4">
        <h2 class="text-sm font-semibold">Agent directory</h2>
        <input class="h-8 w-52 max-w-full rounded-md border bg-background px-3 text-sm" type="search" aria-label="Filter agents" placeholder="Filter by name" bind:value={filter} />
      </div>
      <div class="hidden grid-cols-[1.2fr_1fr_2fr_1.3fr_1fr_7rem] gap-3 border-b bg-muted/40 px-5 py-3 text-xs font-medium text-muted-foreground lg:grid">
        <span>Agent</span><span>State</span><span>Current task</span><span>Last seen</span><span>Pending</span><span></span>
      </div>
      {#each rows as row (row.name)}
        <div class="grid grid-cols-2 items-center gap-3 border-b px-5 py-4 text-sm last:border-0 lg:grid-cols-[1.2fr_1fr_2fr_1.3fr_1fr_7rem]">
          <div class="flex min-w-0 items-center gap-2 font-medium"><Bot class="size-4 shrink-0 text-muted-foreground"/><bdi class="break-all">{row.name}</bdi></div>
          <div class="flex items-center gap-2"><span class={'size-2 rounded-full ' + colors[row.state]}></span>{labels[row.state]}</div>
          <div class="col-span-2 break-words [overflow-wrap:anywhere] lg:col-span-1">{row.task ?? (row.state === 'working' ? 'Processing a request' : '—')}</div>
          <span class="text-xs text-muted-foreground"><span class="lg:hidden">Last seen · </span>{row.last_seen === null ? 'Never' : stamp(row.last_seen)}</span>
          <span class="flex items-center gap-2 tabular-nums"><Inbox class="size-4 text-muted-foreground"/>{row.pending}<span class="lg:hidden">pending</span></span>
          <Button size="sm" variant="outline" disabled={!!selected || workspace.archived || app.busy}
            aria-label={'Message ' + row.name} onclick={() => { selected = row.name; void tick().then(() => document.getElementById('agent-body')?.focus()); }}><Send /> Message</Button>
        </div>
      {:else}<p class="p-5 text-sm text-muted-foreground">No matching agents.</p>{/each}
    </div>
    <p class="text-xs text-muted-foreground">Refreshes every 10 seconds. Agents go offline after {page.offline_after} seconds without a heartbeat. Task details come from recent status updates.</p>
  {/if}
</div>
