<script lang="ts">
  import {tick} from 'svelte';
  import {Bot, ChevronDown, Inbox, Megaphone, RefreshCw, Send} from '@lucide/svelte';
  import PageHeader from '../components/PageHeader.svelte';
  import Alert from '../lib/ui/Alert.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Textarea from '../lib/ui/Textarea.svelte';
  import Tabs from '../lib/ui/Tabs.svelte';
  import Empty from '../lib/ui/Empty.svelte';
  import {mountedView} from '../lib/viewLifecycle.js';
  import {app as panel} from '../lib/app.svelte';
  import {stamp} from '../lib/notify.svelte';
  import {live} from './coordination/live.svelte';
  import {endpoint, byteSize, type Changed, type Group} from './coordination/model';
  import Groups from './coordination/Groups.svelte';

  type Recipient = {kind: 'direct'; name: string} | {kind: 'broadcast'; group?: Group};
  const app = mountedView(panel);
  const workspace = app.workspace!;
  const feed = live(app, workspace.id);
  const page = $derived(feed.directory);
  const board = $derived(feed.board);
  const frozen = $derived(Boolean(app.workspace?.archived));
  const colors = {working: 'bg-blue-500', online: 'bg-emerald-500', idle: 'bg-amber-500', offline: 'bg-muted-foreground/50'};
  const labels = {working: 'Working', online: 'Online', idle: 'Idle', offline: 'Offline'};
  let tab = $state<'directory' | 'groups'>('directory');
  let editing = $state(false);
  let selected = $state.raw<Recipient | null>(null);
  let body = $state('');
  let failed = $state('');
  let retry = $state('');
  let filter = $state('');
  const bytes = $derived(byteSize(body));
  const capability = $derived(new Map(board?.capabilities.map(cap => [cap.agent, cap])));
  const membership = $derived.by(() => {
    const result = new Map<string, string[]>();
    for (const group of board?.groups ?? []) {
      for (const name of group.members) result.set(name, [...(result.get(name) ?? []), group.name]);
    }
    return result;
  });
  const rows = $derived((page?.agents ?? []).filter(row => {
    const cap = capability.get(row.name);
    return [row.name, row.state, cap?.model, cap?.repo, ...cap?.tools ?? [], ...cap?.skills ?? [], ...membership.get(row.name) ?? []]
      .some(text => text?.toLowerCase().includes(filter.trim().toLowerCase()));
  }));
  const connected = $derived(page?.agents.filter(row => row.state !== 'offline').length ?? 0);
  const pending = $derived(page?.agents.reduce((total, row) => total + row.pending, 0) ?? 0);
  const targetGroup = $derived(selected?.kind === 'broadcast' ? selected.group : undefined);
  const changed = $derived(targetGroup && board?.groups.find(g => g.id === targetGroup?.id)?.revision !== targetGroup.revision);

  function compose(target: Recipient) {
    selected = target;
    void tick().then(() => document.getElementById('agent-body')?.focus());
  }
  function close() {
    selected = null; body = ''; retry = ''; failed = ''; app.clean();
  }
  function send() {
    if (!selected || !body.trim() || bytes > 4096 || app.busy || frozen || (changed && !retry)) return;
    const operation_id = retry || crypto.randomUUID();
    const recipient = selected;
    const command = recipient.kind === 'direct' ? {action: 'send', to: recipient.name, body, operation_id}
      : {action: 'broadcast', body, operation_id, ...(recipient.group ? {group_id: recipient.group.id} : {})};
    const request = {workspace_id: workspace.id, command};
    void app.run(async () => {
      if (recipient.kind === 'broadcast' && !retry && !await app.confirmAction({
        title: 'Send broadcast?', confirm: 'Send broadcast',
        body: 'Queue this message for all eligible agents in ' + (recipient.group ? 'the group “' + recipient.group.name + '”' : 'this workspace') + ', including offline agents? The recipient list is determined at delivery.',
      })) return;
      app.setDraft(JSON.stringify(request));
      try {
        const receipt = await app.request<Changed | {result:'sent'; message_id:string; acknowledged:boolean}>(endpoint, request);
        if (recipient.kind === 'broadcast' ? receipt.result !== 'changed' || !receipt.id : receipt.result !== 'sent' || !receipt.message_id) throw new Error('Missing delivery receipt.');
        const notice = recipient.kind === 'broadcast' ? 'Broadcast queued.' :
          receipt.result === 'sent' && receipt.acknowledged ? recipient.name + ' already acknowledged this message.' : 'Message queued for ' + recipient.name + '.';
        close();
        app.notice(notice, 'success');
        await feed.refresh();
      } catch (e) {
        retry = operation_id;
        failed = (e as Error).message + ' Retry sends the same message with its original ID.';
      }
    }, 'agent-send');
  }
</script>

<div class="space-y-6">
  <PageHeader title="Live agents" description="Track connected agents, organize groups and send messages, even while recipients are offline.">
    {#snippet actions()}
      <Button variant="outline" size="sm" disabled={feed.refreshing} onclick={() => void feed.refresh()}><RefreshCw /> Refresh</Button>
      {#if !selected && !editing && !frozen && page?.agents.length}
        <Button size="sm" disabled={app.busy} onclick={() => compose({kind:'broadcast'})}><Megaphone /> Broadcast</Button>
      {/if}
    {/snippet}
    {#snippet meta()}
      {#if page}<span>{connected} of {page.agents.length} connected</span><span>{pending} pending</span><span>Checked {stamp(page.observed_at)}</span>{/if}
    {/snippet}
  </PageHeader>
  {#if feed.error}<Alert tone="warning" live>{feed.error}</Alert>{/if}
  {#if selected}
    <section class="space-y-3 rounded-xl border bg-card p-5 shadow-xs">
      <label class="break-all text-sm font-semibold" for="agent-body">
        {selected.kind === 'direct' ? 'Message to ' + selected.name : targetGroup ? 'Message group · ' + targetGroup.name : 'Broadcast to all agents'}
      </label>
      {#if selected.kind === 'broadcast'}
        <p class="text-xs text-muted-foreground [overflow-wrap:anywhere]">
          {targetGroup ? 'Members · ' + targetGroup.members.join(', ') : 'All eligible agents in ' + workspace.name + ', including offline agents.'}
        </p>
      {/if}
      <Textarea id="agent-body" class="mt-2" placeholder="Write a message…" bind:value={body} readonly={!!retry || app.busy || frozen}
        oninput={event => { const text = event.currentTarget.value; if (text) app.setDraft(text); else app.clean(); }} />
      {#if changed && !retry}<Alert tone="warning">The group changed. Review the current roster before composing again.</Alert>{/if}
      {#if failed}<p role="alert" class="text-sm text-destructive">{failed}</p>{/if}
      <div class="flex flex-wrap items-center justify-between gap-3">
        <p class="text-xs text-muted-foreground">Sent as administrator · <span class:text-destructive={bytes > 4096}>{bytes} / 4096 bytes</span></p>
        <div class="flex gap-2">
          <Button size="sm" variant="outline" disabled={app.busy} onclick={close}>{retry ? 'Discard retry' : 'Cancel'}</Button>
          <Button size="sm" busy={app.working('agent-send')} disabled={!body.trim() || bytes > 4096 || app.busy || frozen || (!!changed && !retry)} onclick={send}><Send /> {retry ? 'Retry' : selected.kind === 'direct' ? 'Send message' : 'Send broadcast'}</Button>
        </div>
      </div>
    </section>
  {/if}
  {#if !page}
    {#if !feed.error}<p role="status" class="text-sm text-muted-foreground">Loading agents…</p>{/if}
  {:else if !selected}
    {#if !editing}
      <Tabs bind:value={tab} label="Live agents" items={[{value:'directory', label:'Directory', count:page.agents.length},{value:'groups',label:'Groups',count:board?.groups.length}]} />
    {/if}
    {#if tab === 'groups'}
      {#if board}
        <Groups {board} directory={page} {frozen} bind:editing refresh={feed.refresh} broadcast={group => compose({kind:'broadcast', group})} />
      {/if}
    {:else if !page.agents.length}
      <Empty icon={Bot} title="No registered agents" description="Invite a client from Clients & access. Start its configured MCP bridge to register an inbox and share presence." />
    {:else}
      <div class="overflow-hidden rounded-xl border bg-card shadow-xs">
        <div class="flex flex-wrap items-center justify-between gap-3 border-b px-5 py-4">
          <h2 class="text-sm font-semibold">Agent directory</h2>
          <input class="h-8 w-60 max-w-full rounded-md border bg-background px-3 text-sm" type="search" aria-label="Filter agents" placeholder="Search agents, groups or skills" bind:value={filter} />
        </div>
        <div class="hidden grid-cols-[1.2fr_1fr_2fr_1.3fr_1fr_7rem] gap-3 border-b bg-muted/40 px-5 py-3 text-xs font-medium text-muted-foreground lg:grid">
          <span>Agent</span><span>State</span><span>Current task</span><span>Last seen</span><span>Pending</span><span></span>
        </div>
        {#each rows as row (row.name)}
          {@const cap = capability.get(row.name)}
          {@const groups = membership.get(row.name)}
          <div class="border-b px-5 py-4 text-sm last:border-0">
            <div class="grid grid-cols-2 items-center gap-3 lg:grid-cols-[1.2fr_1fr_2fr_1.3fr_1fr_7rem]">
              <div class="flex min-w-0 items-center gap-2 font-medium"><Bot class="size-4 shrink-0 text-muted-foreground"/><bdi class="break-all">{row.name}</bdi></div>
              <div class="flex items-center gap-2"><span class={'size-2 rounded-full ' + colors[row.state]}></span>{labels[row.state]}</div>
              <div class="col-span-2 break-words [overflow-wrap:anywhere] lg:col-span-1">{row.task ?? (row.state === 'working' ? 'Processing a request' : 'No reported task')}</div>
              <span class="text-xs text-muted-foreground"><span class="lg:hidden">Last seen · </span>{row.last_seen === null ? 'Never' : stamp(row.last_seen)}</span>
              <span class="flex items-center gap-2 tabular-nums"><Inbox class="size-4 text-muted-foreground"/>{row.pending}<span class="lg:hidden">pending</span></span>
              <Button size="sm" variant="outline" disabled={frozen || app.busy}
                aria-label={'Message ' + row.name} onclick={() => compose({kind:'direct', name:row.name})}><Send /> Message</Button>
            </div>
            {#if cap || groups?.length}
              <details class="group mt-2 text-xs">
                <summary class="flex w-fit max-w-full cursor-pointer items-center gap-2 text-muted-foreground hover:text-foreground">
                  <ChevronDown class="size-3.5 shrink-0 transition-transform group-open:rotate-180" />
                  <span class="truncate">{[cap?.model || (cap ? 'Capabilities' : null), ...(groups ?? [])].filter(Boolean).join(' · ')}</span>
                </summary>
                <dl class="mt-3 grid grid-cols-[auto_1fr] gap-x-4 gap-y-2 rounded-lg bg-muted/50 p-3 [overflow-wrap:anywhere]">
                  {#if groups?.length}<dt class="text-muted-foreground">Groups</dt><dd>{groups.join(', ')}</dd>{/if}
                  {#if cap}
                    <dt class="text-muted-foreground">Model</dt><dd>{cap.model || 'Not reported'}</dd>
                    <dt class="text-muted-foreground">Repository</dt><dd>{cap.repo || 'Not reported'}</dd>
                    <dt class="text-muted-foreground">Skills</dt><dd>{cap.skills.join(', ') || 'Not reported'}</dd>
                    <dt class="text-muted-foreground">Tools</dt><dd>{cap.tools.join(', ') || 'Not reported'}</dd>
                  {/if}
                </dl>
              </details>
            {/if}
          </div>
        {:else}<p class="p-5 text-sm text-muted-foreground">No matching agents.</p>{/each}
      </div>
      <p class="text-xs text-muted-foreground">Refreshes every 10 seconds. Agents go offline after {page.offline_after} seconds without a heartbeat. Only participants can read agent-to-agent threads. Administrator messages are one-way.</p>
    {/if}
  {/if}
</div>
