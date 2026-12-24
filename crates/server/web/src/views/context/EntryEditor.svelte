<script lang="ts">
  // Entry detail: read, revise, append, archive, or create a new entry.
  // The entry fields and the separate append note are tracked apart; the
  // recovery copy (app.draft) is recomputed from both on every change.
  import {untrack} from 'svelte';
  import {Archive, ChevronDown, Copy, DatabaseZap, History, MessageSquarePlus, Pencil, Send, TriangleAlert} from '@lucide/svelte';
  import Button from '../../lib/ui/Button.svelte';
  import Field from '../../lib/ui/Field.svelte';
  import Input from '../../lib/ui/Input.svelte';
  import Textarea from '../../lib/ui/Textarea.svelte';
  import {relative, stamp} from '../../lib/notify.svelte';
  import {app as panelApp} from '../../lib/app.svelte';
  import {mountedView, reloadView} from '../../lib/viewLifecycle.js';
  import {ReadTask} from '../../lib/readTask.js';
  import {exactRevision} from '../../lib/model.js';
  import PendingWrite from './PendingWrite.svelte';
  import LibraryMark from './LibraryMark.svelte';
  import EntryMeta from './EntryMeta.svelte';
  import EntryHistory from './EntryHistory.svelte';
  import NativeHistory from './NativeHistory.svelte';
  import {contentPath, focusId, type EntryReceipt, type HeldIntent, type Snapshot} from './content';
  import {actionOf, canWriteEntry, sendEntryWrite, startEntryWrite, type EntryChange} from './entryWrite';
  import type {EntryDraft} from './entryDraft.js';

  const app = mountedView(panelApp);
  const {notice, confirmAction} = app;

  let {snapshot, bookId, restored, onwritten, onreload, oncancel}: {
    snapshot: Snapshot | null; bookId: string; restored?: EntryDraft;
    onwritten: (action: EntryChange['action'], receipt: EntryReceipt) => Promise<void>;
    onreload: () => Promise<void>; oncancel?: () => void;
  } = $props();

  const initial = untrack(() => snapshot);
  let entry = $state.raw(initial?.entry ?? null);
  let original = $state({
    description: initial?.content.description ?? '',
    labels: (initial?.content.labels ?? []).join('\n'),
    text: initial?.content.text ?? '',
  });
  const canSave = $derived(canWriteEntry(app, entry ? 'revise' : 'create'));
  const canAppend = $derived(canWriteEntry(app, 'append'));
  const canArchive = $derived(canWriteEntry(app, 'archive'));
  const archiveWarning = 'If timed cleanup is enabled, archiving starts the retention period. After it ends, cleanup can permanently delete this entry and its revision history.';

  // Keep the fresh server snapshot as the baseline for edits and discards.
  const draft = untrack(() => restored);
  let editing = $state(!initial || Boolean(draft?.entry));
  let name = $state(draft?.entry?.name ?? '');
  let description = $state(draft?.entry?.description ?? untrack(() => original.description));
  let labels = $state(draft?.entry?.labels ?? untrack(() => original.labels));
  let text = $state(draft?.entry?.text ?? untrack(() => original.text));
  let note = $state(draft?.append_note ?? '');
  let noteOpen = $state(Boolean(draft?.append_note));
  let unconfirmed = $state.raw<{intent: HeldIntent; error: string} | null>(null);
  let forgotten = $state(false);
  let history = $state<'revisions' | 'source' | null>(null);

  const reader = new ReadTask(app);
  async function reloadMounted() {
    const current = entry;
    if (!current) return;
    await reader.run(readApp => readApp.read<Snapshot>(contentPath('entries/get'),
      {workspace_id: app.workspace?.id, entry_id: current.id, revision: null}), {
      receive: value => {
        if (app.dirty || app.pending) return;
        entry = value.entry;
        original = {description: value.content.description, labels: value.content.labels.join('\n'), text: value.content.text};
        description = original.description; labels = original.labels; text = original.text;
      },
      rethrow: true,
    });
  }
  reloadView(app, reloadMounted);

  const frozen = $derived(app.pending !== null || app.working('entry-save') || app.working('entry-append')
    || app.working('entry-reload') || app.working('entry-pending-retry') || app.working('entry-archive'));
  const entryChanged = $derived(entry
    ? description !== original.description || labels !== original.labels || text !== original.text
    : Boolean(name || description || labels || text));

  // Recompute the recovery copy from both the entry fields and the note.
  function sync() {
    const hasNote = note.trim() !== '';
    if (!entryChanged && !hasNote) { app.clean(); return; }
    app.setDraft(JSON.stringify({
      workspace_id: app.workspace?.id, book_id: bookId, entry_id: entry?.id ?? null, base_revision: entry?.revision ?? null,
      ...(entryChanged ? {entry: {name: entry?.name ?? name, description, labels, text}} : {}),
      ...(hasNote ? {append_note: note} : {}),
    }, null, 2));
  }

  async function write(change: EntryChange) {
    if (forgotten && !await confirmAction({title: 'Send another write?', body: 'The earlier write may already have succeeded. Check the saved entry first to avoid a duplicate.', confirm: 'Send another write'})) return;
    const intent = await startEntryWrite(app, change);
    await send(intent);
  }

  async function send(intent: HeldIntent) {
    if (!canWriteEntry(app, actionOf(intent))) return;
    const outcome = await sendEntryWrite(app, intent);
    if (!outcome) return;
    if (!outcome.ok) {
      unconfirmed = {intent, error: outcome.message};
      void focusId(app, 'entry-pending');
      notice(`${outcome.message} The original write is kept in the editor.`, 'warning');
      return;
    }
    unconfirmed = null;
    forgotten = false;
    app.clean();
    notice(`Write confirmed at revision ${outcome.receipt.revision}.`, 'success');
    await onwritten(actionOf(intent), outcome.receipt);
  }

  function save(event: SubmitEvent) {
    event.preventDefault();
    if (!canSave || frozen || (entry && !entryChanged)) return;
    void app.run(async () => {
      if (note.trim()) throw new Error('Append or discard your separate note before saving entry edits.');
      const content = {description, labels: labels.split('\n').filter(Boolean), text};
      await write(entry
        ? {action: 'revise', entry_id: entry.id, expected_revision: exactRevision(entry.revision), content}
        : {action: 'create', book_id: bookId, name, content});
    }, 'entry-save');
  }

  function append(event: SubmitEvent) {
    event.preventDefault();
    const target = entry;
    if (!target || !canAppend || frozen || !note.trim()) return;
    void app.run(async () => {
      // A full edit and a separate append must not silently discard each other.
      if (entryChanged) throw new Error('Save or discard entry edits before appending.');
      await write({action: 'append', entry_id: target.id, expected_revision: exactRevision(target.revision), text: note});
    }, 'entry-append');
  }

  function archive() {
    const target = entry;
    if (!target || !canArchive || frozen) return;
    void app.run(async () => {
      if (!app.mayLeave()) return;
      const ok = await confirmAction({
        title: 'Archive this entry?',
        body: `Archiving hides the entry text and history. ${archiveWarning}`,
        confirm: 'Archive entry', destructive: true,
      });
      if (ok && canArchive) await write({action: 'archive', entry_id: target.id, expected_revision: exactRevision(target.revision)});
    }, 'entry-archive');
  }

  function discard() {
    if (entry && !entryChanged && !forgotten && !app.pending) {
      editing = false;
      void focusId(app, canSave ? 'entry-edit' : 'context-detail-title');
      return;
    }
    void app.run(async () => {
      if (app.pending) { notice('Resolve or explicitly forget the uncertain write first.', 'warning'); return; }
      if (entry && editing && note.trim()) {
        if (entryChanged && !await confirmAction({title: 'Discard entry edits?', body: 'Your separate note will stay here.', confirm: 'Discard edits', destructive: true})) return;
        description = original.description;
        labels = original.labels;
        text = original.text;
        editing = false;
        noteOpen = true;
        sync();
        void focusId(app, 'entry-note');
        return;
      }
      if (app.dirty) {
        const ok = await confirmAction(entry
          ? {title: 'Discard edits and reload?', body: 'Replace local changes with the latest saved revision.', confirm: 'Discard and reload', destructive: true}
          : {title: 'Discard this new entry?', body: 'This removes your draft from this tab.', confirm: 'Discard', destructive: true});
        if (!ok) return;
      }
      if (entry) {
        // A successful reload can remount this pane before the await returns.
        // Clear only the matching draft, never a later edit or another session.
        const session = app.forSession(), submitted = app.draft;
        await onreload();
        if (session.isCurrent() && !session.locked && !session.pending && session.draft === submitted) session.clean();
        return;
      }
      name = ''; description = ''; labels = ''; text = ''; note = '';
      forgotten = false;
      app.clean();
      oncancel?.();
    }, 'entry-reload');
  }

  async function discardNote() {
    if (frozen) return;
    if (note && !(await confirmAction({title: 'Discard the append note?', body: 'The unsaved note is removed. Entry edits are kept.', confirm: 'Discard note', destructive: true}))) return;
    note = '';
    noteOpen = false;
    sync();
    void focusId(app, canAppend ? 'entry-note-summary' : 'context-detail-title');
  }

  async function copyBody() {
    if (await app.copyText(original.text)) return;
    app.effect(() => {
      const body = document.getElementById('entry-body');
      if (body) window.getSelection()?.selectAllChildren(body);
    });
  }

  function edit() {
    if (!canSave || frozen) return;
    editing = true;
    void focusId(app, 'entry-text');
  }

  function toggleNote() {
    if ((!canAppend && !note.trim()) || frozen) return;
    noteOpen = !noteOpen;
    if (noteOpen) void focusId(app, 'entry-note');
  }

  function retry() {
    const held = unconfirmed;
    if (held && app.pending === held.intent) void app.run(() => send(held.intent), 'entry-pending-retry');
  }

  async function forget() {
    const held = unconfirmed;
    if (!held || app.busy || app.pending !== held.intent) return;
    const ok = await confirmAction({title: 'Forget this local attempt?', body: 'It may already have completed, and forgetting does not cancel it. Copy the original request first if you need it.', confirm: 'Forget attempt', destructive: true});
    if (!ok || app.busy || app.pending !== held.intent) return;
    app.pending = null;
    unconfirmed = null;
    forgotten = true;
    // Keep local text until an explicit discard or reload.
    sync();
    if (!app.dirty) app.setDraft(held.intent.body);
    void focusId(app, 'entry-forgotten');
  }
</script>

{#snippet details()}
  {#if entry}
    <details class="group">
      <summary class="flex min-h-8 cursor-pointer list-none items-center gap-3 rounded text-xs text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
        <span class="flex flex-wrap gap-x-4 gap-y-1">
          <span class="tabular">Revision {entry.revision}</span>
          <time class="group-open:hidden" title={stamp(entry.updated_at)} datetime={new Date(entry.updated_at * 1000).toISOString()}>Updated {relative(entry.updated_at)}</time>
        </span>
        <span class="ml-auto inline-flex shrink-0 items-center gap-1 font-medium">Details <ChevronDown class="size-3.5 group-open:rotate-180" aria-hidden="true" /></span>
      </summary>
      <div class="pt-2"><EntryMeta {entry} /></div>
    </details>
  {/if}
{/snippet}

{#snippet actionLabel(full: string, short: string)}
  <span class="@max-[26rem]/entry:sr-only">{full}</span>
  <span class="@min-[26rem]/entry:hidden" aria-hidden="true">{short}</span>
{/snippet}

<article class="@container/entry min-w-0 space-y-4 [overflow-wrap:anywhere]" aria-labelledby="context-detail-title">
  <header class="flex flex-wrap items-start justify-between gap-x-4 gap-y-2">
    <div class="min-w-0 flex-1 basis-40">
      <h2 id="context-detail-title" tabindex="-1" class="scroll-mt-24 rounded py-1 text-lg leading-7 font-semibold tracking-tight outline-none focus-visible:ring-2 focus-visible:ring-ring">
        {#if entry}<bdi>{entry.name}</bdi>{:else}New entry{/if}
      </h2>
      {#if !editing && original.description}
        <p class="mt-1 max-w-prose text-sm leading-relaxed whitespace-pre-wrap text-muted-foreground" dir="auto">{original.description}</p>
      {/if}
      {#if !editing && original.labels}
        <ul class="mt-3 flex flex-wrap gap-1.5" aria-label="Labels">
          {#each original.labels.split('\n') as label, i (i)}
            <li class="max-w-full rounded bg-muted px-2 py-1 text-xs font-medium"><bdi>{label}</bdi></li>
          {/each}
        </ul>
      {/if}
    </div>
    {#if entry && (canSave || canAppend || note.trim())}
      <div class="flex flex-wrap items-center gap-2">
        {#if !editing && canSave}
          <Button id="entry-edit" size="sm" class="min-h-9" onclick={edit} disabled={frozen}>
            <Pencil aria-hidden="true" /> Edit entry
          </Button>
        {/if}
        {#if canAppend || note.trim()}
          <Button id="entry-note-summary" variant="ghost" size="sm" class="min-h-9" aria-expanded={noteOpen}
            aria-controls={noteOpen ? 'entry-note-form' : undefined} onclick={toggleNote} disabled={frozen}>
            <MessageSquarePlus aria-hidden="true" />
            {note.trim() ? 'Unsaved note' : 'Append a note'}
            <ChevronDown class={['size-3.5', noteOpen && 'rotate-180']} aria-hidden="true" />
          </Button>
        {/if}
      </div>
    {/if}
  </header>

  {#if unconfirmed}
    <PendingWrite id="entry-pending" intent={unconfirmed.intent} error={unconfirmed.error} onretry={retry} onforget={forget} />
  {/if}
  {#if forgotten}
    <div id="entry-forgotten" tabindex="-1" class="space-y-2 text-sm text-warning-text outline-none">
      <p>The write may have succeeded. Copy your changes before reloading.</p>
      {#if entry && !editing}
        <Button variant="outline" busy={app.working('entry-reload')} onclick={discard}>Discard edits and reload</Button>
      {/if}
    </div>
  {/if}

  {#if entry && noteOpen}
    <form id="entry-note-form" class="grid grid-cols-1 gap-3" onsubmit={append} oninput={sync}>
      <Field id="entry-note" label="Note" hint="Appends exactly as typed. Start with a line break for a new paragraph.">
        <Textarea id="entry-note" bind:value={note} required readonly={frozen || !canAppend} rows={4} aria-describedby="entry-note-hint" />
      </Field>
      {#if !canAppend}
        <p role="status" class="text-sm text-muted-foreground">Appending is unavailable. You can copy or discard this note.</p>
      {:else if entryChanged}
        <p role="status" class="text-sm text-muted-foreground">{note.trim() ? 'Discard the entry edits to append this note.' : 'Save or discard your entry edits before appending.'}</p>
      {/if}
      <div class="flex flex-wrap justify-end gap-2">
        <Button variant="ghost" onclick={discardNote} disabled={frozen}>{note.trim() ? 'Discard note' : 'Cancel note'}</Button>
        {#if canAppend}
          <Button type="submit" busy={app.working('entry-append')} disabled={frozen || entryChanged || !note.trim()}>
            <Send aria-hidden="true" /> Append note
          </Button>
        {/if}
      </div>
    </form>
  {/if}

  {#if editing}
    {@render details()}
    <form class="grid grid-cols-1 gap-4" onsubmit={save} oninput={sync}>
      {#if !canSave}
        <p role="status" class="text-sm text-muted-foreground">Saving is unavailable. You can copy or discard these edits.</p>
      {/if}
      {#if !entry}
        <Field id="entry-name" label="Entry name">
          <Input id="entry-name" bind:value={name} required readonly={frozen || !canSave} autocomplete="off" />
        </Field>
      {/if}
      <Field id="entry-text" label="Entry text">
        <Textarea id="entry-text" bind:value={text} readonly={frozen || !canSave} rows={10} class="leading-relaxed" />
      </Field>
      <details class="group" open={Boolean(draft?.entry && (draft.entry.labels || draft.entry.description))}>
        <summary class="flex w-fit cursor-pointer list-none items-center gap-1.5 rounded text-sm text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
          Description and labels <ChevronDown class="size-4 group-open:rotate-180" aria-hidden="true" />
        </summary>
        <div class="mt-3 grid grid-cols-1 gap-4">
          <Field id="entry-description" label="Description">
            <Input id="entry-description" bind:value={description} readonly={frozen || !canSave} autocomplete="off" />
          </Field>
          <Field id="entry-labels" label="Labels" hint="One label per line.">
            <Textarea id="entry-labels" bind:value={labels} readonly={frozen || !canSave} rows={2} class="min-h-0" aria-describedby="entry-labels-hint" />
          </Field>
        </div>
      </details>
      {#if note.trim()}
        <p class="text-sm text-muted-foreground">Discard the separate note to save these edits.</p>
      {/if}
      <div class="flex flex-wrap items-center justify-end gap-2">
        <Button variant="ghost" busy={app.working('entry-reload')} disabled={frozen} onclick={discard}>
          {#if !entry}{entryChanged ? 'Discard draft' : 'Cancel'}{:else if !entryChanged && !forgotten}Cancel{:else if note.trim()}Discard edits{:else}Discard edits and reload{/if}
        </Button>
        {#if canSave}
          <Button type="submit" busy={app.working('entry-save')} disabled={frozen || Boolean(note.trim()) || Boolean(entry && !entryChanged)}>
            {entry ? 'Save new revision' : 'Create entry'}
          </Button>
        {/if}
      </div>
    </form>
  {:else if entry}
    <section class="space-y-4 rounded-2xl bg-muted/65 px-4 py-3 @min-[28rem]/entry:px-6 @min-[28rem]/entry:py-4 dark:bg-muted/50" aria-labelledby="entry-text-title">
      <div class="flex flex-wrap items-center justify-between gap-2">
        <h3 id="entry-text-title" class="flex items-center gap-2 text-sm font-semibold">
          <LibraryMark kind="entry" id={entry.id} inline /> Entry text
        </h3>
        {#if original.text}
          <Button variant="ghost" size="sm" class="-mr-2 min-h-9 px-2 text-muted-foreground" onclick={copyBody}>
            <Copy aria-hidden="true" /> Copy text
          </Button>
        {/if}
      </div>
      {#if original.text}
        <p id="entry-body" class="max-w-prose text-base leading-7 whitespace-pre-wrap" dir="auto">{original.text}</p>
      {:else}
        <p class="text-sm text-muted-foreground">No entry text.</p>
      {/if}
      {@render details()}
    </section>
  {/if}

  {#if entry}
    <div class="-mx-2 flex flex-wrap items-center gap-1">
      <Button variant="ghost" size="sm" class="min-h-9 px-2 text-muted-foreground" aria-expanded={history === 'revisions'}
        onclick={() => (history = history === 'revisions' ? null : 'revisions')}>
        <History aria-hidden="true" /> {@render actionLabel('Revision history', 'History')}
      </Button>
      <Button variant="ghost" size="sm" class="min-h-9 px-2 text-muted-foreground" aria-expanded={history === 'source'}
        onclick={() => (history = history === 'source' ? null : 'source')}>
        <DatabaseZap aria-hidden="true" /> {@render actionLabel('Source history', 'Source')}
      </Button>
      {#if canArchive}
        <Button variant="ghost" size="sm" class="ml-auto min-h-9 px-2 text-muted-foreground hover:text-destructive" aria-describedby="entry-archive-warning" busy={app.working('entry-archive')} disabled={frozen} onclick={archive}>
          <Archive aria-hidden="true" /> {@render actionLabel('Archive entry', 'Archive')}
        </Button>
      {/if}
    </div>
    {#if canArchive}
      <p id="entry-archive-warning" class="flex max-w-prose items-start gap-2 text-xs leading-5 text-warning-text">
        <TriangleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
        {archiveWarning}
      </p>
    {/if}
    {#if history}
      <div class="[&>section]:border-0 [&>section]:p-0">
        {#if history === 'revisions'}<EntryHistory entryId={entry.id} />{:else}<NativeHistory entryId={entry.id} />{/if}
      </div>
    {/if}
  {/if}
</article>
