<script lang="ts">
  // Reported work: explicit client status messages, paged 32 at a time.
  // Owners/admins of an active workspace can clear a message with a
  // revision-bound, operation-ID intent. An unconfirmed clear is kept verbatim
  // and never retried automatically.
  import {onMount, tick} from 'svelte';
  import {ChevronDown, ChevronLeft, ChevronRight, CircleCheck, CircleHelp, Copy, LockKeyhole, RefreshCw} from '@lucide/svelte';
  import Alert from '../lib/ui/Alert.svelte';
  import Button from '../lib/ui/Button.svelte';
  import Dialog from '../lib/ui/Dialog.svelte';
  import Empty from '../lib/ui/Empty.svelte';
  import Field from '../lib/ui/Field.svelte';
  import Delayed from '../lib/ui/Delayed.svelte';
  import Popover from '../lib/ui/Popover.svelte';
  import Skeleton from '../lib/ui/Skeleton.svelte';
  import Textarea from '../lib/ui/Textarea.svelte';
  import ReportList from './reported/ReportList.svelte';
  import {freshnessWindow, type Report, type ReportPage} from './reported/reports';
  import {app as panelApp} from '../lib/app.svelte';
  import {mountedView, reloadView} from '../lib/viewLifecycle.js';
  import {ReadTask} from '../lib/readTask.js';
  import {stamp} from '../lib/notify.svelte';
  import {reportedWorkPage, reportedWorkStatus, StatusClearIntent, wire, canManageInvitations, hasPermission} from '../lib/model.js';
  import type {Session, Workspace} from '../lib/types';

  const app = mountedView(panelApp);
  const {copyText, confirmAction} = app;

  type Mode = 'list' | 'unavailable' | 'local-copy' | 'discarded';

  const workspace = $derived(app.workspace as Workspace);
  let page = $state.raw<ReportPage | null>(null);
  let after = $state<string | null>(null);
  let mode = $state<Mode>('list');
  let loadError = $state('');
  /** Historical receipt from a completed clear, independent of later reads. */
  let confirmed = $state('');
  let selected = $state.raw<Report | null>(null);
  let confirming = $state(false);
  /** The original clear whose outcome is unknown; mirrors `app.pending`. */
  let intent = $state.raw<StatusClearIntent | null>(null);
  let failure = $state('');
  let conflict = $state(false);
  let observation = $state.raw<(Omit<Report, 'message'> & {message: string | null}) | null>(null);
  let localCopy = $state('');

  const canClear = $derived(Boolean(app.session && canManageInvitations(app.session, app.workspace) && !app.workspace?.archived
    && hasPermission(app.session, app.workspace, 'clear_status')));
  const frozen = $derived(intent !== null || app.pending !== null || app.busy);
  const paged = $derived(Boolean(after || page?.next_cursor));
  const originalId = 'reported-original-clear';

  onMount(() => {
    // Restore an unresolved clear if this view was remounted while it was pending.
    const pending = app.pending;
    if (pending instanceof StatusClearIntent && pending.workspace_id === workspace.id) intent = pending;
    else void load(null, '');
  });

  const reader = new ReadTask(app);
  async function load(cursor: string | null, carried: string): Promise<void> {
    if (!app.mayLeave()) return;
    const session = app.forSession();
    await reader.run(async readApp => {
      const result = reportedWorkPage(await readApp.read('/api/v1/work/status/list',
        {workspace_id: workspace.id, after: cursor, limit: 32}), workspace.id) as ReportPage;
      // Safe integer seconds can still exceed the range of Date.toISOString().
      if ([result.observed_at, ...result.items.map(item => item.updated_at)].some(time => Number.isNaN(new Date(time * 1000).getTime()))) {
        throw new Error('A report timestamp is outside the supported date range.');
      }
      return result;
    }, {
      receive: data => {
        page = data; after = cursor; confirmed = carried; mode = 'list'; loadError = '';
      },
      error: error => {
        after = cursor;
        loadError = (error as {status?: number}).status === 503 ? 'The server is unavailable.' : (error as Error).message;
        mode = 'unavailable';
      },
    });
    // A session lock retires the view before ReadTask can deliver its error.
    if (carried && session.isCurrent() && session.locked) session.lock(receiptNotice(carried));
  }
  reloadView(app, () => load(after, confirmed));

  function receiptNotice(receipt: string) {
    return `Status clear confirmed. Sign in again to check current messages. Keep this receipt. ${receipt}`;
  }

  function read(cursor: string | null, key = 'reported-read') {
    void app.run(async () => {
      await load(cursor, mode === 'unavailable' ? confirmed : '');
      await tick();
      app.effect(() => document.getElementById('page-title')?.focus());
    }, key);
  }

  function select(report: Report) {
    if (frozen || !canClear) return;
    selected = report;
    confirming = true;
  }

  function clear(report: Report) {
    confirming = false;
    void app.run(async () => {
      if (!app.mayLeave() || !app.session || !canClear) return;
      await send(new StatusClearIntent(app.session, workspace, report));
    }, 'reported-clear');
  }

  async function send(next: StatusClearIntent): Promise<void> {
    const session = app.forSession();
    observation = null;
    await app.verify();
    if (!canClear) throw new Error('Your current access doesn’t allow clearing this message.');
    confirmed = '';
    app.pending = next;
    let receipt: unknown;
    try {
      const request = next.request(app.session as Session);
      receipt = next.receipt(await wire(next.path, request.body, request.proof));
    } catch (error) {
      const status = (error as {status?: number}).status;
      if (status === 401 || status === 403) { app.lock(`Status clear unconfirmed. ${(error as Error).message}`); return; }
      if (!app.locked) {
        intent = next;
        conflict = status === 409;
        failure = (error as Error).message;
        await tick();
        app.effect(() => document.getElementById('report-unconfirmed')?.focus());
      }
      return;
    }
    app.pending = null;
    app.clean();
    intent = null;
    failure = '';
    observation = null;
    // Keep the receipt before checking the session or reading a newer snapshot.
    confirmed = JSON.stringify(receipt, null, 2);
    try { await app.verify(); }
    catch { if (session.isCurrent()) session.lock(receiptNotice(confirmed)); return; }
    await load(after, confirmed);
    await tick();
    app.effect(() => document.getElementById('report-receipt')?.focus());
  }

  function observe(original: StatusClearIntent) {
    void app.run(async () => {
      observation = null;
      const data = await app.read('/api/v1/work/status/get', {workspace_id: original.workspace_id, status_id: original.status_id});
      reportedWorkStatus(data, original.workspace_id);
      if (data.workspace_id !== original.workspace_id || data.status_id !== original.status_id || data.client_id !== original.client_id) {
        throw new Error('The separate status observation did not match this slot.');
      }
      if (intent === original) observation = data;
    }, 'reported-observe');
  }

  async function forget(original: StatusClearIntent) {
    if (app.busy || intent !== original) return;
    const ok = await confirmAction({
      title: 'Forget this status clear locally?',
      body: 'It is not cancelled and may already have completed. Keep a copy of the original request.',
      confirm: 'Forget locally',
      destructive: true,
    });
    if (!ok || app.busy || intent !== original) return;
    app.pending = null;
    app.setDraft(original.body);
    localCopy = original.body;
    intent = null;
    failure = '';
    observation = null;
    mode = 'local-copy';
    await tick();
    app.effect(() => document.getElementById('reported-local-copy')?.focus());
  }

  async function discardCopy() {
    const ok = await confirmAction({
      title: 'Discard the local copy?',
      body: 'This does not cancel any server operation.',
      confirm: 'Discard local copy',
      destructive: true,
    });
    if (!ok) return;
    app.clean();
    localCopy = '';
    mode = 'discarded';
    await tick();
    app.effect(() => document.getElementById('reported-return')?.focus());
  }
</script>

<div class="@container page-stack [overflow-wrap:anywhere]">
  <div class="flex min-h-9 items-start gap-3">
    <div class="flex min-h-9 min-w-0 flex-1 flex-wrap items-center gap-x-3 gap-y-1">
      <h1 id="page-title" tabindex="-1" class="scroll-mt-20 rounded-sm page-heading outline-none focus-visible:ring-2 focus-visible:ring-ring">Reported work</h1>
      {#if !canClear}
        <span class="inline-flex items-center gap-1.5 text-xs text-muted-foreground">
          <LockKeyhole class="size-3.5" aria-hidden="true" />{app.workspace?.archived ? 'Archived' : 'Read-only'}
        </span>
      {/if}
      {#if page && mode === 'list'}
        <time class="tabular basis-full text-xs text-muted-foreground @min-[30rem]:ml-auto @min-[30rem]:basis-auto"
          datetime={new Date(page.observed_at * 1000).toISOString()} title={stamp(page.observed_at)}>
          Checked {new Date(page.observed_at * 1000).toLocaleTimeString()}
        </time>
      {/if}
    </div>
    <Popover label="How reports work" class="max-h-[65dvh] w-80 max-w-[calc(100vw-2rem)] overflow-y-auto"
      triggerClass="grid h-9 w-8 place-items-center rounded-md text-muted-foreground hover:bg-accent hover:text-foreground">
      {#snippet trigger()}<CircleHelp class="size-4" aria-hidden="true" />{/snippet}
      {#snippet children()}
        <div class="space-y-3 text-sm leading-relaxed [&_strong]:font-semibold">
          <h2 class="font-semibold">How reports work</h2>
          <p>Clients supply their messages and agent labels. A report doesn’t tell you whether a client is online or a task is complete.</p>
          {#if page && mode === 'list'}
            <p>Reports become <strong>stale</strong> after <strong>{freshnessWindow(page.stale_after_seconds)}</strong> without a status update. Use <strong>Refresh</strong> to check again.</p>
            <p class="text-xs text-muted-foreground">Last checked {stamp(page.observed_at)}</p>
          {/if}
          {#if app.workspace?.archived}
            <p>This workspace is <strong>archived</strong>. Its reports are read-only.</p>
          {:else if !canClear && !app.instanceScope}
            <p>You need permission to <strong>clear status messages</strong> in this workspace.</p>
          {:else if !canClear}
            <p>To clear a message, use a <strong>workspace owner or admin key</strong>.</p>
          {:else}
            <p>Expand a report to see its details or <strong>clear the message</strong>.</p>
          {/if}
        </div>
      {/snippet}
    </Popover>
  </div>

  {#if intent}
    {@const original = intent}
    <Alert tone="warning" title={conflict ? 'Status changed' : 'Clear not confirmed'} live>
      <div id="report-unconfirmed" tabindex="-1" class="scroll-mt-28 space-y-3 outline-none [&_strong]:font-semibold [&_strong]:text-foreground">
        {#if conflict}
          <p><strong>Check the current status</strong> before deciding what to do. The original clear may already have succeeded.</p>
        {:else}
          <p>Your original request is saved in this tab. CCP won’t retry it automatically.</p>
        {/if}
        <div class="flex flex-wrap gap-2">
          <Button size="sm" variant={conflict ? 'outline' : 'default'} busy={app.working('reported-retry')} disabled={!canClear} onclick={() => canClear && app.run(() => send(original), 'reported-retry')}>Retry exact clear</Button>
          <Button size="sm" variant={conflict ? 'default' : 'outline'} busy={app.working('reported-observe')} onclick={() => observe(original)}>Check current status</Button>
          <Button size="sm" variant="ghost" onclick={() => copyText(original.body)}><Copy aria-hidden="true" /> Copy request</Button>
          <Button size="sm" variant="ghost" disabled={app.busy} onclick={() => forget(original)}>Forget locally</Button>
        </div>
        <details class="space-y-2">
          <summary class="w-fit cursor-pointer rounded text-xs font-medium outline-none focus-visible:ring-2 focus-visible:ring-ring">Request details</summary>
          {#if failure}<p>{failure}</p>{/if}
          <Field id={originalId} label="Original status clear">
            <Textarea id={originalId} readonly rows={5} value={original.body} class="font-mono text-xs text-foreground" />
          </Field>
        </details>
        {#if observation}
          <div class="space-y-2" role="status">
            <p class="text-foreground"><strong><bdi>{observation.client_name}</bdi></strong> at revision {observation.revision}</p>
            {#if observation.message === null}
              <p>No current message.</p>
            {:else}
              <Textarea aria-label="Observed message" readonly rows={6} class="text-foreground" dir="auto" value={observation.message} />
            {/if}
            <p>This is a separate read. It <strong>can’t confirm or cancel</strong> your original clear.</p>
            <details class="space-y-2">
              <summary class="w-fit cursor-pointer rounded text-xs font-medium outline-none focus-visible:ring-2 focus-visible:ring-ring">Observation details</summary>
              <Textarea aria-label="Observation JSON" readonly rows={8} class="font-mono text-xs text-foreground" value={JSON.stringify(observation, null, 2)} />
            </details>
          </div>
        {/if}
      </div>
    </Alert>
  {/if}

  {#if confirmed}
    <details class="group text-sm">
      <summary id="report-receipt" class="scroll-mt-24 flex min-h-8 w-fit cursor-pointer list-none items-center gap-2 rounded outline-none focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
        <CircleCheck aria-hidden="true" class="size-4 text-success-text" /> Clear confirmed
        <span class="text-xs text-muted-foreground">Receipt</span>
        <ChevronDown aria-hidden="true" class="size-3.5 text-muted-foreground group-open:rotate-180" />
      </summary>
      <p class="my-2 text-muted-foreground">This receipt confirms the clear. It doesn’t show the client’s current status or access.</p>
      <pre class="rounded-xl bg-muted/60 p-4 font-mono text-xs whitespace-pre-wrap">{confirmed}</pre>
    </details>
  {/if}

  {#if mode === 'local-copy'}
    <div class="max-w-2xl space-y-4">
      <h2 class="text-base font-semibold">Local copy of the request</h2>
      <p class="text-sm">Forgetting the request <strong class="font-semibold">didn’t cancel it</strong>. The server may have cleared the message.</p>
      <Textarea id="reported-local-copy" aria-label="Local status-clear copy" readonly rows={5} value={localCopy} class="font-mono text-xs" />
      <div class="flex flex-wrap gap-2">
        <Button variant="outline" onclick={() => copyText(localCopy)}><Copy aria-hidden="true" /> Copy request</Button>
        <Button variant="destructive" onclick={discardCopy}>Discard local copy</Button>
      </div>
    </div>
  {:else if mode === 'discarded'}
    <div class="space-y-3">
      <p class="text-sm">Local copy discarded. The server outcome is still <strong class="font-semibold">unconfirmed</strong>.</p>
      <Button id="reported-return" variant="outline" busy={app.working('reported-read')} onclick={() => read(after)}>Return to reported work</Button>
    </div>
  {:else if mode === 'unavailable'}
    <Alert tone="destructive" title="Couldn’t load reports" live>
      <p>{loadError}</p>
      <Button class="mt-2" size="sm" variant="outline" busy={app.working('reported-read')} onclick={() => read(after)}><RefreshCw aria-hidden="true" /> Try again</Button>
    </Alert>
  {:else if !page && !intent}
    <Delayed>
      <div role="status" class="space-y-4">
        <span class="sr-only">Loading reports</span>
        <Skeleton class="h-9 w-56" />
        {#each [0, 1, 2, 3] as i (i)}
          <div class="flex items-center gap-3 px-3 py-2">
            <Skeleton class="size-8 shrink-0" />
            <div class="flex-1 space-y-2"><Skeleton class="h-3 w-1/3" /><Skeleton class="h-3 w-4/5" /></div>
            <Skeleton class="h-3 w-12" />
          </div>
        {/each}
      </div>
    </Delayed>
  {:else if page}
    {#if page.items.length}
      <ReportList {page} {paged} {frozen} onclear={canClear ? select : undefined} />
    {:else}
      <div class="grid min-h-[45svh] place-items-center">
        <Empty art="message" title={paged ? 'No reports on this page' : 'No current reports'}
          description={paged ? undefined : 'Status messages from clients will appear here.'} />
      </div>
    {/if}
    {#if paged}
      <div class="flex flex-wrap items-center justify-between gap-2">
        <span class="text-xs text-muted-foreground">{page.items.length} {page.items.length === 1 ? 'report' : 'reports'} on this page</span>
        <div class="flex gap-1">
          <Button size="sm" variant="ghost" disabled={!after || frozen} busy={app.working('reported-first')} onclick={() => read(null, 'reported-first')}><ChevronLeft /> First</Button>
          <Button size="sm" variant="ghost" disabled={!page.next_cursor || frozen} busy={app.working('reported-next')} onclick={() => read(page?.next_cursor ?? null, 'reported-next')}>Next <ChevronRight /></Button>
        </div>
      </div>
    {/if}
  {/if}
</div>

<Dialog bind:open={confirming} title="Clear status message?" onclose={() => selected = null}>
  {#if selected}
    <div class="space-y-4 text-sm leading-relaxed [overflow-wrap:anywhere] [&_strong]:font-semibold">
      <p>Remove the <strong>message and agent label</strong> from <strong><bdi>{selected.client_name}</bdi></strong> in <strong><bdi>{workspace.name}</bdi></strong>?</p>
      {#if selected.agent}<p>Agent label <strong><bdi>{selected.agent}</bdi></strong></p>{/if}
      <Textarea aria-label="Message to clear" readonly rows={4} class="resize-none rounded-lg border-0 bg-muted/65 p-3 shadow-none" dir="auto" value={selected.message} />
      <p class="text-muted-foreground">The client keeps ownership. {selected.client_disabled ? 'Clearing this message leaves the client disabled.' : 'The client can report again.'} Past receipts stay available.</p>
      <details>
        <summary class="w-fit cursor-pointer rounded text-xs font-medium outline-none focus-visible:ring-2 focus-visible:ring-ring">Target details for revision {selected.revision}</summary>
        <dl class="mt-2 grid gap-2 text-xs [&_dd]:font-mono [&_dd]:text-[11px] [&_dd]:break-all [&_dt]:text-muted-foreground">
          <div><dt>Workspace ID</dt><dd>{workspace.id}</dd></div>
          <div><dt>Client ID</dt><dd>{selected.client_id}</dd></div>
          <div><dt>Status ID</dt><dd>{selected.status_id}</dd></div>
        </dl>
      </details>
    </div>
  {/if}
  {#snippet footer()}
    <Button variant="outline" onclick={() => confirming = false}>Cancel</Button>
    <Button variant="destructive" disabled={!selected || frozen || !canClear} onclick={() => selected && clear(selected)}>Clear status message</Button>
  {/snippet}
</Dialog>
