<script lang="ts">
  // One guidance board. A save is bound to the loaded revision and carries an
  // operation ID; an unconfirmed save keeps the exact request and never retries
  // on its own. Saves go live immediately.
  import {onMount, tick, untrack, type Snippet} from 'svelte';
  import {ArrowUpRight, Copy, Eye, GitCompare, Info, Lightbulb, LockKeyhole, RefreshCw, RotateCcw, Save} from '@lucide/svelte';
  import WorkspaceAvatar from '../../components/WorkspaceAvatar.svelte';
  import Alert from '../../lib/ui/Alert.svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Empty from '../../lib/ui/Empty.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Popover from '../../lib/ui/Popover.svelte';
  import Tabs from '../../lib/ui/Tabs.svelte';
  import Textarea from '../../lib/ui/Textarea.svelte';
  import Markdown from './Markdown.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView} from '../../lib/viewLifecycle.js';
  import {stamp} from '../../lib/notify.svelte';
  import {GuidanceIntent, wire} from '../../lib/model.js';
  import type {Session} from '../../lib/types';
  import {MAX_BYTES, bytes, readGuidance, savedGuidanceDraft, type Board, type Bundle} from './guidance';

  const app = mountedView(panelApp);
  const {notice, copyText, confirmAction} = app;

  const SAVE = '/api/v1/admin/guidance/save';

  let {board, workspaceId, editable, registerActions, onreplace}: {
    board: Board; workspaceId: string | null; editable: boolean; onreplace: (bundle: Bundle) => void;
    registerActions: (form: Snippet) => () => void;
  } = $props();
  type Mode = 'source' | 'preview';
  let mode = $state<Mode>(untrack(() => editable ? 'source' : 'preview'));

  // New read snapshots update a clean editor in place. Edited text and its
  // base revision stay owned by the draft until explicitly reloaded.
  // svelte-ignore state_referenced_locally
  let text = $state(board.text);
  let edited = $state(false);
  /** The original save whose outcome is unknown; mirrors `app.pending`. */
  let intent = $state.raw<GuidanceIntent | null>(null);
  let failure = $state('');
  let conflict = $state(false);
  let comparison = $state.raw<Board | null>(null);
  let forgotten = $state(false);
  let confirmedRevision = $state<number | null>(null);

  // The board mounts after a verified read. Later refreshes and explicit
  // discards update it in place and must never pull in a second saved copy.
  onMount(() => {
    if (!editable || !app.isCurrent() || app.locked || app.pending || app.dirty) return;
    const saved = savedGuidanceDraft(app.drafts, board);
    if (!saved) return;
    text = saved.text;
    edited = true;
    app.setDraft(saved.original);
    app.dropFormDraft(saved.key);
  });

  $effect(() => {
    const snapshot = board;
    if (untrack(() => !edited && !intent && !forgotten)) text = snapshot.text;
  });

  const global = $derived(board.scope.kind === 'global');
  const id = $derived(`guidance-${board.scope.kind}`);
  const title = $derived(global ? 'Global instructions' : 'Workspace instructions');
  const standalone = $derived(global && !workspaceId && editable);
  $effect(() => {
    if (editable) return registerActions(draftActions);
  });
  const size = $derived(bytes(text));
  const over = $derived(size > MAX_BYTES);
  const busyKey = $derived(`guidance:${board.scope.kind}`);
  const needsRefresh = $derived(confirmedRevision !== null && confirmedRevision > board.revision);
  // A save verifies the session before setting intent. Lock the field from
  // the first await until the replacement snapshot has reached this editor.
  const frozen = $derived(!editable || needsRefresh || app.pending !== null || app.working(`${busyKey}:save`)
    || app.working(`${busyKey}:retry`) || app.working(`${busyKey}:reload`));
  const format = new Intl.NumberFormat();
  let editor = $state<HTMLTextAreaElement>();
  let preview = $state<HTMLElement>();

  // Follow long drafts while scrolling the source. Scrolling the preview
  // independently never moves the caret or the editor.
  function followEditor() {
    if (!editor || !preview || !editor.clientHeight || !preview.clientHeight) return;
    const distance = editor.scrollHeight - editor.clientHeight;
    if (distance > 0) preview.scrollTop = (preview.scrollHeight - preview.clientHeight) * editor.scrollTop / distance;
  }

  function updateDraft(value: string) {
    text = value;
    edited = forgotten || value !== board.text;
    if (!edited) { app.clean(); return; }
    app.setDraft(JSON.stringify({scope: board.scope, base_revision: board.revision, text: value}, null, 2));
  }

  function useExample() {
    if (frozen || edited || text || board.revision) return;
    updateDraft(global
      ? '## Recording decisions\n\n- Link to the **original source**.\n- Keep open questions separate from confirmed decisions.'
      : '## Workspace notes\n\nCheck existing entries before adding a new one.\n\n### Decisions\n\n- Record the **reason** for each decision.\n- Include the next step and who owns it.');
    editor?.focus();
  }

  function save(event: SubmitEvent) {
    event.preventDefault();
    if (frozen || !edited || over) return;
    void app.run(async () => {
      if (!text.trim() && !await confirmAction({
        title: global ? 'Clear global instructions?' : 'Clear workspace instructions?',
        body: global ? 'This removes the global instructions for every workspace immediately.'
          : 'This removes the workspace instructions immediately. Global instructions still apply.',
        confirm: 'Clear instructions',
        destructive: true,
      })) return;
      if (!editable) return;
      const next = new GuidanceIntent(app.session as Session, board.scope, board.revision, text);
      await app.verify();
      if (!editable) return;
      app.pending = next;
      await send(next);
    }, `${busyKey}:save`);
  }

  async function send(next: GuidanceIntent): Promise<void> {
    comparison = null;
    let revision: number;
    try {
      await app.verify();
      const request = next.request(app.session as Session);
      revision = next.receipt(await wire(SAVE, request.body, request.proof));
    } catch (error) {
      if (app.locked) return;
      const status = (error as {status?: number}).status;
      if (status === 401 || status === 403) { app.lock((error as Error).message); return; }
      intent = next;
      failure = (error as Error).message;
      conflict = status === 409;
      await tick();
      app.effect(() => document.getElementById(`${id}-unconfirmed`)?.focus());
      return;
    }
    app.pending = null;
    app.clean();
    intent = null;
    failure = '';
    conflict = false;
    comparison = null;
    forgotten = false;
    edited = false;
    confirmedRevision = null;
    try {
      const bundle = await readGuidance(app, workspaceId);
      const latest = global ? bundle.global : bundle.workspace;
      onreplace(bundle);
      notice(latest && latest.revision > revision
        ? `Saved revision ${revision}. Revision ${latest.revision} is now live.`
        : `Saved revision ${revision}.`, 'success');
    } catch (error) {
      confirmedRevision = revision;
      failure = (error as {status?: number}).status === 503 ? 'The server is unavailable.' : (error as Error).message;
    }
  }

  function reload() {
    void app.run(async () => {
      if (app.pending) { notice('Resolve or explicitly forget the original save before reloading.', 'warning'); return; }
      if (app.dirty && !await confirmAction({
        title: 'Discard this guidance draft?',
        body: 'Your draft will be replaced with the latest saved instructions.',
        confirm: 'Discard and reload',
        destructive: true,
      })) return;
      // Keep the draft until the read succeeds; a failed read can lock safely.
      const bundle = await readGuidance(app, workspaceId);
      app.clean();
      edited = false; failure = ''; conflict = false; comparison = null; forgotten = false; confirmedRevision = null;
      onreplace(bundle);
    }, `${busyKey}:reload`);
  }

  function compare(original: GuidanceIntent) {
    void app.run(async () => {
      comparison = null;
      const bundle = await readGuidance(app, workspaceId);
      if (intent === original) comparison = global ? bundle.global : bundle.workspace;
    }, `${busyKey}:compare`);
  }

  function forget() {
    void app.run(async () => {
      if (!await confirmAction({
        title: 'Forget this save attempt?',
        body: 'It may already have completed or may still complete later. Forgetting does not cancel it. Copy your draft first.',
        confirm: 'Forget locally',
        destructive: true,
      })) return;
      await app.verify();
      app.pending = null;
      intent = null;
      failure = '';
      conflict = false;
      comparison = null;
      forgotten = true;
      edited = true;
      app.setDraft(JSON.stringify({scope: board.scope, base_revision: board.revision, text}, null, 2));
    }, `${busyKey}:forget`);
  }
</script>

{#snippet draftActions()}
  {#if edited && !intent && !needsRefresh}
    <form id={`${id}-form`} class="flex items-center gap-1" onsubmit={save}>
      <Button variant="ghost" size="icon-sm" aria-label="Discard edits" title="Discard edits" disabled={frozen}
        busy={app.working(`${busyKey}:reload`)} onclick={reload}>
        <RotateCcw aria-hidden="true" />
      </Button>
      <Button type="submit" size="sm" class="max-sm:size-8 max-sm:px-0" aria-label="Save guidance"
        busy={app.working(`${busyKey}:save`)} disabled={frozen || over}
        title={global ? 'Save immediately for all workspaces' : 'Save immediately for this workspace'}>
        <Save aria-hidden="true" /><span class="hidden sm:inline">Save guidance</span>
      </Button>
    </form>
  {/if}
{/snippet}

{#snippet metadata(source: Board)}
  <div class="space-y-3 text-xs text-muted-foreground">
    <p class="text-sm font-semibold text-foreground">{source.revision ? `Revision ${source.revision}` : 'Not yet published'}</p>
    {#if source.publisher}
      {@const publisher = source.publisher}
      <dl class="grid gap-2">
        <div><dt>Published</dt><dd class="text-foreground">{stamp(publisher.recorded_at)}</dd></div>
        <div><dt>Publisher ({publisher.actor_kind})</dt><dd class="font-mono text-[11px] break-all text-foreground">{publisher.actor_id}</dd></div>
        <div><dt>Principal ID</dt><dd class="font-mono text-[11px] break-all text-foreground">{publisher.principal_id}</dd></div>
      </dl>
    {/if}
  </div>
{/snippet}

{#snippet boardDetails()}
  <Popover label={editable ? `${title} details` : `Why ${title.toLowerCase()} are read-only`}
    class="max-h-[60dvh] w-80 max-w-[calc(100vw-2rem)] overflow-y-auto"
    triggerClass="grid size-8 place-items-center rounded-lg text-muted-foreground hover:bg-accent hover:text-foreground aria-expanded:bg-accent">
    {#snippet trigger()}
      {#if editable}
        <Info class="size-4" aria-hidden="true" />
      {:else}
        <LockKeyhole class="size-4" aria-hidden="true" />
      {/if}
    {/snippet}
    {#snippet children()}
      <div class="space-y-4 text-sm leading-relaxed [&_strong]:font-semibold">
        {#if !editable}
          {#if global}
            <p>
              These instructions apply to <strong>every workspace</strong>.
              {#if app.instanceScope}
                Open <strong>Global guidance</strong> to edit them.
              {:else}
                Use an <strong>instance admin key</strong> to edit them in <strong>Global guidance</strong>.
              {/if}
            </p>
          {:else if app.workspace?.archived}
            <p><strong>Reactivate this workspace</strong> before editing its instructions.</p>
          {:else if !app.instanceScope}
            <p>You need permission to <strong>publish guidance</strong> in this workspace.</p>
          {:else}
            <p>Use an <strong>owner or admin key</strong> for this workspace to edit its instructions.</p>
          {/if}
        {/if}
        {#if !needsRefresh}{@render metadata(board)}{/if}
        {#if editable}
          <p class="text-xs text-muted-foreground tabular">{format.format(size)} / {format.format(MAX_BYTES)} bytes</p>
        {/if}
      </div>
    {/snippet}
  </Popover>
{/snippet}

{#snippet readerActions(reference: Board)}
  {#if reference.text}
    <Button variant="ghost" size="icon-sm" class="text-muted-foreground" aria-label="Copy text" title="Copy text" onclick={() => copyText(reference.text)}>
      <Copy aria-hidden="true" />
    </Button>
  {/if}
  {#if global && workspaceId && app.instanceScope}
    <Button variant="ghost" size="icon-sm" class="text-muted-foreground" aria-label="Edit global guidance" title="Edit global guidance"
      onclick={() => app.run(() => app.navigate('global-guidance'), 'nav:global-guidance')}>
      <ArrowUpRight aria-hidden="true" />
    </Button>
  {/if}
{/snippet}

<section class="@container/board min-w-0 [overflow-wrap:anywhere]" aria-labelledby={`${id}-title`}>
  <div class={['grid grid-cols-1 items-start gap-x-8 gap-y-4',
    standalone && '@min-[44rem]/board:grid-cols-2',
    (intent || needsRefresh) && '[--pane-height:clamp(14rem,40dvh,24rem)]']}>
    <div class="flex min-h-9 flex-wrap items-center justify-between gap-2">
      <h2 id={`${id}-title`} class="flex items-center gap-3 section-heading @max-[21rem]/board:gap-2 @max-[21rem]/board:text-base">
        {#if board.scope.kind === 'workspace'}
          <WorkspaceAvatar id={board.scope.workspace_id} class="size-8 @max-[21rem]/board:size-6" />
        {:else}
          <svg viewBox="0 0 16 16" class="size-8 shrink-0 rounded-[24%] text-sky-700 dark:text-sky-300 @max-[21rem]/board:size-6" fill="currentColor" aria-hidden="true">
            <rect width="16" height="16" opacity=".12" />
            <g shape-rendering="crispEdges">
              <path d="M6 2h4v1h2v1h1v2h1v4h-1v2h-1v1h-2v1H6v-1H4v-1H3v-2H2V6h1V4h1V3h2z" opacity=".42" />
              <path d="M6 2h3v1h1v1H8v1H7v2H5v1h2v1h2v2H8v2H7v1H6v-2H5V9H4V8H3V5h1V4h1V3h1zM11 5h2v1h1v4h-1v2h-1v-2h-1V9H9V7h2z" />
            </g>
          </svg>
        {/if}
        <span>{global ? 'Global' : 'Workspace'} <span class="@max-[27rem]/board:sr-only">instructions</span></span>
      </h2>
      <div class="flex items-center gap-1">
        {#if editable}
          <div class={['flex @max-[27rem]/board:[&_[role=tab]]:px-2', standalone && '@min-[44rem]/board:hidden']}>
            <Tabs label={`${title} view`} bind:value={mode}
              items={[{value: 'source', label: 'Write'}, {value: 'preview', label: 'Preview'}]} />
          </div>
        {:else}
          {@render readerActions(board)}
        {/if}
        {@render boardDetails()}
      </div>
    </div>
    {#if standalone}
      <h2 class="hidden min-h-9 items-center gap-3 section-heading @min-[44rem]/board:flex">
        <Eye aria-hidden="true" class="size-5" /> Markdown preview
      </h2>
    {/if}

    <!-- Keep the editable source mounted across view changes for selection and undo. -->
    {#if editable}
      <div class={['relative min-w-0', mode !== 'source' && 'hidden', standalone && '@min-[44rem]/board:block']}>
        <textarea {id} bind:this={editor} form={`${id}-form`} value={text} rows={12} readonly={frozen} oninput={event => updateDraft(event.currentTarget.value)} onscroll={followEditor} dir="auto"
          aria-labelledby={`${id}-title`} aria-invalid={over || undefined} aria-describedby={`${id}-size`}
          placeholder={global ? 'What should agents do in every workspace?' : 'What should agents know about this workspace?'}
          class="block h-(--pane-height) w-full resize-none scroll-mt-28 rounded-2xl border border-input bg-muted/30 p-[calc(1rem-1px)] font-mono text-base leading-7 outline-none placeholder:font-sans placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-2 focus-visible:ring-ring aria-invalid:border-destructive sm:p-[calc(1.5rem-1px)] sm:text-sm sm:leading-6"></textarea>
        {#if !text && !edited && !board.revision}
          <Button size="sm" class="absolute bottom-4 left-4 sm:bottom-6 sm:left-6" variant="secondary" disabled={frozen} onclick={useExample}>
            <Lightbulb aria-hidden="true" /> Use example
          </Button>
        {/if}
      </div>
    {/if}

    <!-- This pane scrolls independently, so keyboard users need to focus it even when the text contains no links. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div id={`${id}-preview`} bind:this={preview} role={editable && !standalone ? 'tabpanel' : 'region'} aria-label={`${title} preview`} tabindex="0"
      class={['h-(--pane-height) min-w-0 overflow-auto rounded-2xl bg-muted/65 p-4 outline-none focus-visible:ring-2 focus-visible:ring-ring sm:p-6 dark:bg-muted/50',
        editable && mode !== 'preview' && 'hidden', standalone && '@min-[44rem]/board:block']}>
      {#if text.trim()}
        <Markdown {text} />
      {:else}
        <div class="grid h-full place-items-center">
          <Empty art={editable ? 'book' : 'letter'} title={editable ? 'Nothing to preview yet' : board.revision ? 'Instructions cleared' : 'No instructions yet'} />
        </div>
      {/if}
    </div>

    {#if editable}
      <p id={`${id}-size`} class={['col-span-full text-xs tabular', size < MAX_BYTES * 0.9 && 'sr-only', over ? 'text-destructive' : 'text-muted-foreground']}>
        {#if over}
          <span role="alert">Shorten the instructions by {format.format(size - MAX_BYTES)} {size - MAX_BYTES === 1 ? 'byte' : 'bytes'} to save.</span>
        {:else}
          {format.format(size)} / {format.format(MAX_BYTES)} bytes
        {/if}
      </p>
    {/if}
  </div>

  {#if intent}
    {@const original = intent}
    <Alert tone="warning" title={conflict ? 'Revision conflict' : 'Save not confirmed'} live class="mt-4">
      <div id={`${id}-unconfirmed`} tabindex="-1" class="scroll-mt-28 space-y-3 rounded focus-visible:ring-2 focus-visible:ring-ring">
        {#if conflict}
          <p>Compare your draft with the latest revision. Your save may already have gone through.</p>
        {:else}
          <p>Your draft is intact. CCP won’t retry automatically.</p>
        {/if}
        <div class="flex flex-wrap gap-2 [&_button]:h-auto [&_button]:min-h-8 [&_button]:max-w-full [&_button]:whitespace-normal">
          <Button size="sm" variant={conflict ? 'default' : 'outline'} busy={app.working(`${busyKey}:compare`)} onclick={() => compare(original)}>
            <GitCompare aria-hidden="true" /> Compare current guidance
          </Button>
          <Button size="sm" variant={conflict ? 'outline' : 'default'} disabled={!editable} busy={app.working(`${busyKey}:retry`)}
            onclick={() => editable && app.run(() => send(original), `${busyKey}:retry`)}>Retry exact save</Button>
          <Button size="sm" variant="ghost" onclick={() => copyText(JSON.parse(original.body).text)}><Copy aria-hidden="true" /> Copy draft</Button>
          <Button size="sm" variant="ghost" busy={app.working(`${busyKey}:forget`)} onclick={forget}>Forget local attempt</Button>
        </div>
        <details>
          <summary class="w-fit cursor-pointer rounded text-xs font-medium outline-none focus-visible:ring-2 focus-visible:ring-ring">Save details</summary>
          {#if failure}<p class="my-2">{failure}</p>{/if}
          <Field id={`${id}-original`} label="Original guidance save">
            <Textarea id={`${id}-original`} readonly rows={5} value={original.body} class="font-mono text-xs text-foreground" />
          </Field>
        </details>
      </div>
    </Alert>
    {#if comparison}
      <div role="status" class="mt-5 space-y-2">
        <h3 class="text-sm font-semibold">Current server instructions</h3>
        <p class="rounded-xl bg-muted/65 p-4 text-base leading-7 whitespace-pre-wrap" dir="auto">{comparison.text || 'No instructions.'}</p>
        {@render metadata(comparison)}
      </div>
    {/if}
  {:else if forgotten}
    <Alert tone="warning" title="Local attempt forgotten" live class="mt-4">
      <p>Your draft still uses revision {board.revision}. Copy it before reloading to merge your changes.</p>
    </Alert>
  {:else if needsRefresh}
    <Alert tone="success" title={`Saved revision ${confirmedRevision}`} live class="mt-4">
      <p>{failure} Reload to check the current instructions before editing again.</p>
      <Button class="mt-2" size="sm" variant="outline" busy={app.working(`${busyKey}:reload`)} onclick={reload}>
        <RefreshCw aria-hidden="true" /> Reload guidance
      </Button>
    </Alert>
  {/if}
  {#if !editable && edited && !intent}
    <div class="mt-3 flex flex-wrap items-center gap-2 text-sm text-muted-foreground">
      <span>Local draft only. Publishing is unavailable.</span>
      <Button size="sm" variant="outline" onclick={() => copyText(text)}><Copy aria-hidden="true" /> Copy draft</Button>
      <Button size="sm" variant="ghost" busy={app.working(`${busyKey}:reload`)} onclick={reload}>Discard and reload</Button>
    </div>
  {/if}
</section>
