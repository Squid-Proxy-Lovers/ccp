<script lang="ts">
  // Keep the current list next to its parent on desktop. Hidden panes stay
  // mounted so going back preserves the page, filter, scroll and draft.
  // Selection is kept by ID, so a selected or newly created item stays visible
  // even when it is not on the page currently shown.
  import {onMount, tick} from 'svelte';
  import {Archive, ChevronRight} from '@lucide/svelte';
  import Delayed from '../lib/ui/Delayed.svelte';
  import EntrySkeleton from './context/EntrySkeleton.svelte';
  import Badge from '../lib/ui/Badge.svelte';
  import Alert from '../lib/ui/Alert.svelte';
  import Textarea from '../lib/ui/Textarea.svelte';
  import {captureContextRecovery, discardContextRecovery, nextContextRecovery, focusAfterContextDiscard, announceContextRecovery, focusRetiredContext} from '../lib/contextRecovery.js';
  import {ReadTask} from '../lib/readTask.js';
  import {hasPermission} from '../lib/model.js';
  import {reloadContextSelection} from '../lib/contextReload.js';
  import Button from '../lib/ui/Button.svelte';
  import {app as panelApp} from '../lib/app.svelte';
  import {mountedView, reloadView} from '../lib/viewLifecycle.js';
  import {hasDraftContent, shelfBadgeLabel} from '../lib/drafts.js';
  import {submitDraftCreate, reportCreateFailure} from '../lib/draftCreate.js';
  import {shelfDraftKey, bookDraftKey} from '../lib/draftKeys.js';
  import {creationConfirmedText} from './context/creationConfirm.js';
  import {creatorLabel} from './context/creator';
  import ListPane from './context/ListPane.svelte';
  import CreateNodeForm from './context/CreateNodeForm.svelte';
  import EntryEditor from './context/EntryEditor.svelte';
  import ArchivedEntry from './context/ArchivedEntry.svelte';
  import ArchivedShelves from './context/ArchivedShelves.svelte';
  import ShelfState from './context/ShelfState.svelte';
  import ArchiveOperation from './context/ArchiveOperation.svelte';
  import {Pager} from './context/pager.svelte';
  import {savedEntryDraft, readEntryDraftTarget, type EntryDraft} from './context/entryDraft.js';
  import {contentPath, focusId, focusRow, message, outcomeUnknown,
    type Book, type EntryReceipt, type EntrySummary, type Shelf, type Snapshot} from './context/content';
  import {canWriteEntry, type EntryChange} from './context/entryWrite';
  import {canManageArchive, type AdminIntent, type ArchiveOutcome} from './context/archiveWrite';

  const app = mountedView(panelApp);
  const {notice} = app;

  type Stage = 'shelves' | 'books' | 'entries' | 'detail';
  type Detail =
    | {kind: 'none'}
    | {kind: 'loading'}
    | {kind: 'entry'; snapshot: Snapshot; restored?: EntryDraft}
    | {kind: 'new-entry'; bookId: string; restored?: EntryDraft}
    | {kind: 'archived-entry'; entry: EntrySummary}
    | {kind: 'archived-shelves'}
    | {kind: 'shelf-state'; shelfId: string}
    | {kind: 'archive-op'; intent: AdminIntent; outcome: ArchiveOutcome}
    | {kind: 'message'; title: string; text: string};

  const workspaceId = app.workspace?.id ?? '';
  const canCreateShelf = $derived(app.writable() && hasPermission(app.session, app.workspace, 'create_shelf'));
  const canCreateBook = $derived(app.writable() && hasPermission(app.session, app.workspace, 'create_book'));
  const canCreateEntry = $derived(canWriteEntry(app, 'create'));
  const canPurge = $derived(canManageArchive(app, 'purge_entry'));
  const readOnly = $derived(!canPurge && !canCreateShelf && !canCreateBook && !canCreateEntry
    && !canWriteEntry(app, 'revise') && !canWriteEntry(app, 'append') && !canWriteEntry(app, 'archive') && !canWriteEntry(app, 'restore')
    && !canManageArchive(app, 'archive_shelf') && !canManageArchive(app, 'restore_shelf'));

  let shelf = $state.raw<Shelf | null>(null);
  let book = $state.raw<Book | null>(null);
  let entry = $state.raw<EntrySummary | null>(null);
  let archivedEntries = $state(false);
  let created = $state.raw<Set<string>>(new Set());
  let stage = $state<Stage>('shelves');
  let detail = $state.raw<Detail>({kind: 'none'});
  let detailSerial = $state(0);
  let detailFrom = $state<Stage>('shelves');
  let inactiveNotice = $state('');
  let recoveryAnnouncement = $state('');
  let detailElement = $state<HTMLElement>();
  const recoveryPrefix = `context-recovery:${workspaceId}:`;
  const recoveries = $derived(Object.entries(app.drafts).filter(([key, record]) => key.startsWith(recoveryPrefix) && record.text));

  const shelves = new Pager<Shelf>(app, (after, limit, readApp) => readApp.read(contentPath('shelves/list'), {workspace_id: workspaceId, after, limit}));
  const books = new Pager<Book>(app, (after, limit, readApp) => readApp.read(contentPath('books/list'), {workspace_id: workspaceId, shelf_id: shelf?.id, after, limit}));
  const entries = new Pager<EntrySummary>(app, (after, limit, readApp) => readApp.read(contentPath('entries/list'), {workspace_id: workspaceId, book_id: book?.id, archived: archivedEntries, after, limit}));

  const pinnedEntry = $derived(entry && entry.book_id === book?.id && entry.archived === archivedEntries ? entry : null);
  const isNew = (item: {id: string}) => (created.has(item.id) ? 'New' : undefined);
  // A shelf's own create-form shows its kept draft once selected; this badge
  // makes a kept book draft under a shelf discoverable before that shelf is
  // reselected, since Context.svelte remounts with `shelf` reset to null.
  // peekFormDraft (not formDraft) so rendering the list never creates a draft.
  const shelfBadge = (item: Shelf) => shelfBadgeLabel(created.has(item.id), app.peekFormDraft(bookDraftKey(workspaceId, item.id)));
  const parent = $derived(stage === 'detail' ? detailFrom : stage === 'entries' ? 'books' : stage === 'books' ? 'shelves' : null);
  const paneClass = (pane: Stage) => stage === pane ? (parent ? 'flex md:pt-4' : 'flex') : parent === pane
    ? 'hidden self-start rounded-2xl bg-muted/60 p-4 dark:bg-card md:flex' : 'hidden';
  const activeList = $derived(stage === 'detail' ? detailFrom : stage);
  const crumb = 'min-h-9 min-w-0 max-w-48 cursor-pointer truncate rounded text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring';
  const hasDraft = (key: string) => hasDraftContent(app.peekFormDraft(key));

  // ---- detail -------------------------------------------------------------
  function show(next: Detail, from: Stage) {
    detail = next;
    detailSerial += 1;
    detailFrom = from;
    stage = 'detail';
    void focusId(app, 'context-detail-title');
  }

  function closeDetail() {
    detail = {kind: 'none'};
    detailSerial += 1;
  }

  async function openEntry(id: string) {
    const snapshot = await app.read<Snapshot>(contentPath('entries/get'), {workspace_id: workspaceId, entry_id: id, revision: null});
    entry = snapshot.entry;
    show({kind: 'entry', snapshot}, 'entries');
  }

  // ---- selection ------------------------------------------------------------
  function selectShelf(next: Shelf) {
    void app.run(async () => {
      if (!app.mayLeave()) return;
      inactiveNotice = '';
      shelf = next; book = null; entry = null; archivedEntries = false;
      books.clear(); entries.clear(); closeDetail();
      stage = 'books';
      void focusId(app, 'books-title');
      await books.first();
    }, 'select-shelf');
  }

  function selectBook(next: Book) {
    void app.run(async () => {
      if (!app.mayLeave()) return;
      inactiveNotice = '';
      book = next; entry = null; archivedEntries = false;
      entries.clear(); closeDetail();
      stage = 'entries';
      void focusId(app, 'entries-title');
      await entries.first();
    }, 'select-book');
  }

  function selectEntry(next: EntrySummary) {
    void app.run(async () => {
      if (!app.mayLeave()) return;
      inactiveNotice = '';
      if (next.archived) { entry = next; show({kind: 'archived-entry', entry: next}, 'entries'); }
      else {
        detail = {kind: 'loading'};
        stage = 'detail'; detailFrom = 'entries';
        detailSerial += 1;
        try { await openEntry(next.id); } catch (error) {
          closeDetail();
          stage = 'entries';
          void focusRow(app, `entry:${next.id}`, 'entries-title');
          throw error;
        }
      }
    }, 'select-entry');
  }

  function toggleArchived() {
    void app.run(async () => {
      if (!app.mayLeave()) return;
      stage = 'entries';
      archivedEntries = !archivedEntries;
      entries.clear();
      entry = null;
      closeDetail();
      void focusId(app, 'entries-title');
      await entries.first();
    }, 'toggle-archived');
  }

  function newEntry() {
    if (!book || !canCreateEntry || archivedEntries) return;
    const bookId = book.id;
    void app.run(async () => {
      if (!app.mayLeave()) return;
      entry = null;
      show({kind: 'new-entry', bookId}, 'entries');
    }, 'new-entry');
  }

  function back(to: Stage) {
    if (!app.mayLeave()) return;
    if (stage === 'detail') closeDetail();
    stage = to;
    const row = to === 'shelves' && shelf ? `shelf:${shelf.id}` : to === 'books' && book ? `book:${book.id}` : to === 'entries' && entry ? `entry:${entry.id}` : '';
    void (row ? focusRow(app, row, `${to}-title`) : focusId(app, `${to}-title`));
  }

  // ---- creation (shelf and book) ---------------------------------------------
  // The acknowledged create and the following list read are reported apart:
  // a failed refresh never turns a confirmed create into an unknown outcome.
  // If the session check after the write fails, the create is still known to have
  // happened: the lock message says so (like entryWrite.ts) and the draft that
  // would otherwise be offered back as unsaved work is dropped. submitDraftCreate
  // (lib/draftCreate.js) makes both the drop and the "draft is kept" claim below
  // identity-safe: a draft discarded or replaced while this request was in
  // flight is never the one dropped, and never the one claimed "kept".
  async function create<T extends Shelf>(kind: 'shelf' | 'book', path: string, body: Record<string, unknown>,
    draftKey: string, submitted: Record<string, string>, reveal: (item: T) => Promise<string>): Promise<boolean> {
    if (!(kind === 'shelf' ? canCreateShelf : canCreateBook) || !app.mayLeave()) return false;
    const outcome = await submitDraftCreate({
      drafts: app.drafts, key: draftKey, submitted,
      request: confirmed => app.request<T>(contentPath(path), {workspace_id: workspaceId, ...body}, confirmed),
      confirmedText: data => creationConfirmedText(kind, data as T),
    });
    if (!outcome.ok) {
      reportCreateFailure({locked: app.locked, outcome, kind, message, outcomeUnknown, notify: notice});
      return false;
    }
    const item = outcome.result as T;
    created = new Set([...created, item.id]);
    const failure = await reveal(item);
    if (failure) notice(`${kind === 'shelf' ? 'Shelf' : 'Book'} “${item.name}” created and selected. The list refresh failed: ${failure} Use refresh to try again.`, 'warning');
    else recoveryAnnouncement = `${kind === 'shelf' ? 'Shelf' : 'Book'} “${item.name}” created.`;
    void focusId(app, kind === 'shelf' ? 'books-title' : 'entries-title');
    return true;
  }

  // Runs every read; returns the first failure message, or '' when all succeeded.
  const refreshed = async (...loads: (() => Promise<void>)[]): Promise<string> => {
    let failure = '';
    for (const load of loads) {
      try { await load(); } catch (error) { if (app.locked) return ''; failure ||= message(error); }
    }
    return failure;
  };

  const createShelf = (submitted: Record<string, string>) => create<Shelf>('shelf', 'shelves/create',
    {name: submitted.name ?? '', description: submitted.description ?? ''}, shelfDraftKey(workspaceId), submitted, item => {
    shelf = item; book = null; entry = null; archivedEntries = false;
    books.clear(); entries.clear(); closeDetail();
    stage = 'books';
    return refreshed(() => shelves.reload(), () => books.first());
  });

  const createBook = (submitted: Record<string, string>) => {
    const parent = shelf;
    if (!parent) return Promise.resolve(false);
    return create<Book>('book', 'books/create', {shelf_id: parent.id, name: submitted.name ?? '', description: submitted.description ?? ''},
      bookDraftKey(workspaceId, parent.id), submitted, item => {
      book = item; entry = null; archivedEntries = false;
      entries.clear(); closeDetail();
      stage = 'entries';
      return refreshed(() => books.reload(), () => entries.first());
    });
  };

  // ---- entry writes -----------------------------------------------------------
  async function written(action: EntryChange['action'], receipt: EntryReceipt) {
    if (action === 'create') created = new Set([...created, receipt.entry_id]);
    // A restored entry is active again: show the active list it now belongs to.
    if (action === 'restore') {
      archivedEntries = false;
      entry = null;
      entries.clear();
    }
    const failure = await refreshed(() => entries.reload());
    if (action === 'archive') {
      entry = null;
      show({kind: 'message', title: 'Entry archived', text: 'Check Archived entries for its status. If enabled, timed cleanup can permanently delete the entry and its history after the retention period.'}, 'entries');
    } else {
      try { await openEntry(receipt.entry_id); }
      catch (error) {
        if (app.locked) return;
        show({kind: 'message', title: 'Write confirmed', text: `Entry ${receipt.entry_id} is at revision ${receipt.revision}. Reading the current entry failed: ${message(error)} Select it from the list to try again. Do not repeat the write.`}, 'entries');
        return;
      }
    }
    if (failure) notice(`Write confirmed at revision ${receipt.revision}. The entry list refresh failed: ${failure}`, 'warning');
  }

  async function reloadEntry() {
    if (detail.kind === 'entry') await openEntry(detail.snapshot.entry.id);
  }

  // ---- shelf archive state, archived shelves and purge -------------------------
  function browseArchived() {
    void app.run(async () => {
      if (!app.mayLeave()) return;
      show({kind: 'archived-shelves'}, 'shelves');
    }, 'archived-shelves');
  }

  function inspectShelf(shelfId: string) {
    void app.run(async () => {
      if (!app.mayLeave()) return;
      show({kind: 'shelf-state', shelfId}, detail.kind === 'archived-shelves' ? 'shelves' : 'books');
    }, 'shelf-state');
  }

  function archived(intent: AdminIntent, outcome: ArchiveOutcome) {
    show({kind: 'archive-op', intent, outcome}, detailFrom);
    if (outcome.state === 'confirmed') void confirmedArchive(intent, outcome);
  }

  async function confirmedArchive(intent: AdminIntent, outcome: {text: string}) {
    let failure: string;
    if (intent.action === 'shelf') {
      if (shelf?.id === intent.target_id && JSON.parse(intent.body).archived) {
        shelf = null; book = null; entry = null; books.clear(); entries.clear();
        detailFrom = 'shelves';
      }
      failure = await refreshed(() => shelves.reload());
    } else {
      if (entry?.id === intent.target_id) entry = null;
      failure = await refreshed(() => entries.reload());
    }
    if (failure) notice(`${outcome.text} The list refresh failed: ${failure}`, 'warning');
  }

  async function readAfterArchive(intent: AdminIntent) {
    if (intent.action === 'shelf') { show({kind: 'shelf-state', shelfId: intent.target_id}, detailFrom); return; }
    await entries.reload();
    closeDetail();
    back('entries');
  }

  async function returnToBrowser() {
    closeDetail();
    back(detailFrom);
    await shelves.reload();
  }

  const selectionRead = new ReadTask(app);
  // Leave a saved copy available for review if any part cannot be submitted.
  // In particular, never restore only half of a combined edit and append.
  const writable = $derived.by(() => {
    const draft = savedEntryDraft(app.drafts, workspaceId)?.draft;
    if (!draft || !app.writable()) return false;
    if (!draft.entry_id) return canCreateEntry;
    return (!draft.entry || canWriteEntry(app, 'revise')) && (!draft.append_note || canWriteEntry(app, 'append'));
  });
  async function restoreEntry() {
    if (!writable || app.dirty || app.pending) return;
    const saved = savedEntryDraft(app.drafts, workspaceId);
    if (!saved) return;
    await selectionRead.run(readApp => readEntryDraftTarget(readApp, saved.draft), {
      receive: target => {
        // A different selection or a discarded copy wins over the in-flight read.
        if (!target || shelf || detail.kind !== 'none' || app.dirty || app.pending || !writable) return;
        const current = app.drafts[saved.key];
        if (app.workspace?.id !== workspaceId || current !== saved.record || current.text !== saved.text
          || current.view !== 'context' || current.workspaceId !== workspaceId) return;
        shelf = target.shelf;
        book = target.book;
        entry = target.snapshot?.entry ?? null;
        app.setDraft(saved.text);
        app.dropFormDraft(saved.key);
        show(target.snapshot
          ? {kind: 'entry', snapshot: target.snapshot, restored: saved.draft}
          : {kind: 'new-entry', bookId: book.id, restored: saved.draft}, 'entries');
        // Each pager exposes its own loading and retry controls.
        void Promise.allSettled([books.first(), entries.first()]);
      },
    });
  }

  async function reload() {
    await selectionRead.run(readApp => reloadContextSelection({
      selection: {shelf, book, entry}, pages: {shelf: shelves, book: books, entry: entries},
      read: async (kind: string, id: string) => kind === 'entry'
        ? (await readApp.read<Snapshot>(contentPath('entries/get'), {workspace_id: workspaceId, entry_id: id, revision: null})).entry
        : readApp.read(contentPath(`${kind === 'shelf' ? 'shelves' : 'books'}/get`), {workspace_id: workspaceId, node_id: id}),
    }), {
      receive: result => {
        shelf = result.shelf; book = result.book; entry = result.entry;
        if (result.missing) {
          const hadFocus = Boolean(detailElement?.contains(document.activeElement));
          captureContextRecovery(app, recoveryPrefix + crypto.randomUUID(), entry?.name ?? '');
          const label = result.missing.charAt(0).toUpperCase() + result.missing.slice(1);
          inactiveNotice = `${label} is no longer active (archived or removed).`;
          void announceContextRecovery(app, inactiveNotice, tick, (text: string) => { recoveryAnnouncement = text; });
          if (result.missing === 'shelf') { shelf = null; books.clear(); }
          if (result.missing !== 'entry') { book = null; entries.clear(); }
          entry = null;
          // The closed editor is now held by its own recovery record.
          closeDetail(); stage = result.missing === 'shelf' ? 'shelves' : result.missing === 'book' ? 'books' : 'entries';
          void focusRetiredContext(app, hadFocus, tick, document);
        }
        if (!result.missing && !recoveries.length) inactiveNotice = '';
        if (entry && detail.kind === 'archived-entry') detail = {...detail, entry};
      }, rethrow: true,
    });
  }
  reloadView(app, reload);
  onMount(() => {
    shelves.first().catch(() => {});
    void restoreEntry();
  });
</script>

<div class="page-stack [overflow-wrap:anywhere]">
  <div class="flex min-h-9 min-w-0 flex-wrap items-center justify-between gap-3">
    <div class="flex flex-wrap items-center gap-3">
      <h1 id="page-title" tabindex="-1" class="rounded-sm page-heading outline-none focus-visible:ring-2 focus-visible:ring-ring">Context</h1>
      {#if app.workspace?.archived}<Badge tone="warning">{canPurge ? 'Archived' : 'Archived (read-only)'}</Badge>
      {:else if readOnly}<Badge tone="outline">Read-only</Badge>{/if}
    </div>
    <Button variant="ghost" size="sm" class="text-muted-foreground" busy={app.working('archived-shelves')} onclick={browseArchived}>
      <Archive /> Archived shelves
    </Button>
  </div>

  {#if stage !== 'shelves'}
    <nav aria-label="Context location" class="flex min-w-0 items-center gap-2 text-sm">
      <button type="button" class={[crumb, 'shrink-0']} disabled={app.busy} onclick={() => back('shelves')}>Shelves</button>
      {#if shelf && activeList !== 'shelves'}
        <ChevronRight class="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
        {#if stage === 'books'}
          <bdi class="truncate font-medium" aria-current="location">{shelf.name}</bdi>
        {:else}
          <button type="button" class={crumb} title={shelf.name} disabled={app.busy} onclick={() => back('books')}><bdi>{shelf.name}</bdi></button>
        {/if}
      {/if}
      {#if book && activeList === 'entries'}
        <ChevronRight class="size-3.5 shrink-0 text-muted-foreground" aria-hidden="true" />
        {#if stage === 'entries'}
          <bdi class="truncate font-medium" aria-current="location">{book.name}</bdi>
        {:else}
          <button type="button" class={crumb} title={book.name} disabled={app.busy} onclick={() => back('entries')}><bdi>{book.name}</bdi></button>
        {/if}
      {/if}
    </nav>
  {/if}

  <div class="sr-only" role="status" aria-live="polite" aria-atomic="true">{recoveryAnnouncement}</div>
  {#if inactiveNotice || recoveries.length}
    <div id="context-inactive-notice" role="region" aria-label={recoveries.length ? 'Recovered local work' : 'Selection no longer active'} tabindex="-1" class="outline-none focus-visible:ring-2 focus-visible:ring-ring">
      <Alert title={recoveries.length ? 'Recovered local work' : 'Selection no longer active'}>
        {#if inactiveNotice}<p>{inactiveNotice}</p>{/if}
        {#if recoveries.length}<p>Text from closed editors stays here until you explicitly discard it. Copying does not remove it.</p>{/if}
      </Alert>
    </div>
  {/if}
  {#each recoveries as [key, record] (key)}
    <section id={key} data-context-recovery tabindex="-1" aria-label={record.label || 'Recovered context text'} class="outline-none focus-visible:ring-2 focus-visible:ring-ring">
      <Alert title={record.label || 'Recovered context text'}>
        <div class="space-y-3">
          <p>Text kept from the closed editor. Copy it before explicitly discarding it.</p>
          <Textarea aria-label="Recoverable local work" value={record.text} readonly rows={6} />
          <div class="flex flex-wrap gap-2">
            <Button variant="outline" size="sm" onclick={() => app.copyText(record.text ?? '')}>Copy local work</Button>
            <Button variant="outline" size="sm" onclick={async () => {
              if (await app.confirmAction({title: 'Discard recovered local work?', body: 'This clears only the text captured from the closed editor. Copy it first if you need it.', confirm: 'Discard local work', destructive: true})) { const nextKey = nextContextRecovery(app, recoveryPrefix, key); if (discardContextRecovery(app, key, record)) await focusAfterContextDiscard(app, tick, document, {nextKey, headingId: stage === 'detail' ? 'context-detail-title' : `${stage}-title`}); }
            }}>Discard local work</Button>
          </div>
        </div>
      </Alert>
    </section>
  {/each}

  <div class={['grid grid-cols-1 gap-8', parent && 'md:grid-cols-[minmax(17rem,31%)_minmax(0,1fr)]']}>
    <ListPane id="shelves" kind="shelf" title="Shelves" pager={shelves} selectedId={shelf?.id ?? null} pinned={shelf}
      label={item => item.name} detail={item => item.description} creator={creatorLabel} badge={shelfBadge} onselect={selectShelf} time={item => item.created_at}
      emptyText="No active shelves" class={paneClass('shelves')}
      onretry={() => app.run(() => shelves.reload(), 'shelves-retry')}
      draft={hasDraft(shelfDraftKey(workspaceId))} create={canCreateShelf || hasDraft(shelfDraftKey(workspaceId)) ? shelfForm : undefined} />
    {#snippet shelfForm(done: () => void)}
      <CreateNodeForm kind="shelf" draftKey={shelfDraftKey(workspaceId)} allowed={canCreateShelf} oncreate={createShelf} oncreated={done} />
    {/snippet}

    {#if shelf}
      {#key shelf.id}
        <ListPane id="books" kind="book" title="Books" pager={books} selectedId={book?.id ?? null} pinned={book}
          label={item => item.name} detail={item => item.description} creator={creatorLabel} badge={isNew} onselect={selectBook} time={item => item.created_at}
          emptyText="No books yet" class={paneClass('books')} draft={hasDraft(bookDraftKey(workspaceId, shelf.id))}
          onretry={() => app.run(() => books.reload(), 'books-retry')}
          create={canCreateBook || hasDraft(bookDraftKey(workspaceId, shelf.id)) ? bookForm : undefined}>
          {#snippet actions()}
            {@const shelfId = shelf?.id ?? ''}
            <Button variant="ghost" size="sm" class="text-muted-foreground" title="Shelf status" aria-label="Shelf status"
              busy={app.working('shelf-state')} onclick={() => inspectShelf(shelfId)}>
              <Archive /><span class="hidden @min-[20rem]/pane:inline">Shelf status</span>
            </Button>
          {/snippet}
        </ListPane>
        {#snippet bookForm(done: () => void)}
          <CreateNodeForm kind="book" draftKey={bookDraftKey(workspaceId, shelf?.id ?? '')} allowed={canCreateBook} oncreate={createBook} oncreated={done} />
        {/snippet}
      {/key}
    {/if}

    {#if book}
      {#key book.id + archivedEntries}
        <ListPane id="entries" kind="entry" title={archivedEntries ? 'Archived entries' : 'Entries'}
          pager={entries} selectedId={entry?.id ?? null} pinned={pinnedEntry}
          label={item => item.name} detail={item => `Revision ${item.revision}`} badge={isNew} onselect={selectEntry} time={item => item.updated_at}
          emptyText={archivedEntries ? 'No archived entries' : 'No entries yet'}
          class={paneClass('entries')} onnew={canCreateEntry && !archivedEntries ? newEntry : undefined}
          onretry={() => app.run(() => entries.reload(), 'entries-retry')}>
          {#snippet actions()}
            <Button variant={archivedEntries ? 'secondary' : 'ghost'} size="sm" aria-label="Archived entries" aria-pressed={archivedEntries}
              title={archivedEntries ? 'Show active entries' : 'Show archived entries'}
              busy={app.working('toggle-archived')} onclick={toggleArchived}>
              <Archive /><span class="hidden @min-[20rem]/pane:inline">Archived entries</span>
            </Button>
          {/snippet}
        </ListPane>
      {/key}
    {/if}

    <section bind:this={detailElement} aria-label="Details" class={['min-w-0 md:pt-4 [overflow-wrap:anywhere]', stage === 'detail' ? 'block' : 'hidden']}>
      {#key detailSerial}
        {#if detail.kind === 'loading'}
          <Delayed><EntrySkeleton /></Delayed>
        {:else if detail.kind === 'entry'}
          <EntryEditor snapshot={detail.snapshot} bookId={detail.snapshot.entry.book_id} restored={detail.restored} onwritten={written} onreload={reloadEntry} />
        {:else if detail.kind === 'new-entry'}
          <EntryEditor snapshot={null} bookId={detail.bookId} oncancel={() => back('entries')} restored={detail.restored} onwritten={written} onreload={reloadEntry} />
        {:else if detail.kind === 'archived-entry'}
          <ArchivedEntry entry={detail.entry} onwritten={written} onarchive={archived} />
        {:else if detail.kind === 'archived-shelves'}
          <ArchivedShelves oninspect={inspectShelf} onreturn={() => void app.run(returnToBrowser, 'archive-return')} />
        {:else if detail.kind === 'shelf-state'}
          <ShelfState shelfId={detail.shelfId} onarchive={archived} onbrowse={browseArchived} />
        {:else if detail.kind === 'archive-op'}
          {@const intent = detail.intent}
          <ArchiveOperation {intent} outcome={detail.outcome} onconfirmed={outcome => confirmedArchive(intent, outcome)}
            onread={() => readAfterArchive(intent)} onreturn={returnToBrowser} />
        {:else if detail.kind === 'message'}
          <div class="space-y-2">
            <h2 id="context-detail-title" tabindex="-1" class="py-1 text-lg leading-7 font-semibold tracking-tight outline-none">{detail.title}</h2>
            <p class="text-sm text-muted-foreground" role="status">{detail.text}</p>
          </div>
        {/if}
      {/key}
    </section>
  </div>
</div>
