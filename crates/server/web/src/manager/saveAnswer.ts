// SPDX-License-Identifier: AGPL-3.0-or-later
import type {App, ViewApp} from '../lib/app.svelte';
import {isInstanceView} from '../lib/instanceViews.js';
import {canWrite, hasPermission, Intent, isStrictUuid} from '../lib/model.js';
import type {Book, ContentPage, EntryReceipt, Shelf} from '../views/context/content';
import {readEntryDraftTarget} from '../views/context/entryDraft.js';

export function canSaveAnswer(app: App, held?: Intent): boolean {
  const {workspace, session} = app;
  return !!session && (session.manager === 'local' || session.manager === 'connector')
    && !!workspace && !isInstanceView(app.view) && !app.locked && !app.activating
    && canWrite(session, workspace) && Array.isArray(session.identity.permissions)
    && hasPermission(session, workspace, 'create_entry')
    && (held ? app.pending === held : !app.pending) && !app.dirty && !app.draft
    && !app.workspaceCreates && !app.accessWrites && !app.createdWorkspace && !app.accessSecret;
}

function matches(node: Shelf, workspace: string, shelf?: string) {
  return node?.workspace_id === workspace && isStrictUuid(node.id)
    && typeof node.name === 'string' && !!node.name.trim()
    && (shelf === undefined || ('shelf_id' in node && node.shelf_id === shelf));
}

export async function destinations<T extends Shelf>(app: ViewApp, after: string | null, limit: number, shelf?: string) {
  if (!canSaveAnswer(app) || (shelf !== undefined && !isStrictUuid(shelf))) throw new Error('Unavailable.');
  const workspace_id = app.workspace!.id;
  const page = await app.read<ContentPage<T>>(shelf ? '/api/v1/content/books/list' : '/api/v1/content/shelves/list',
    {workspace_id, ...(shelf && {shelf_id: shelf}), after, limit});
  if (!Array.isArray(page?.items) || page.items.length > limit
    || !page.items.every(item => matches(item, workspace_id, shelf))
    || new Set(page.items.map(item => item.id)).size !== page.items.length
    || (page.next_cursor !== null && (!isStrictUuid(page.next_cursor) || page.next_cursor === after))) {
    throw new Error('Invalid destination list.');
  }
  return page;
}

export function draftError(title: string, text: string) {
  const name = title.trim(), bytes = new TextEncoder();
  if (!name || bytes.encode(name).length > 256 || /[\p{Cc}\p{Cf}]/u.test(name)) {
    return 'Use a title of 1 to 256 bytes without control or formatting characters.';
  }
  if (!text.trim()) return 'Enter some text to save.';
  if (bytes.encode(text).length > 256 * 1024) return 'Shorten the entry to 256 KiB or less.';
  return '';
}

function confirmed(receipt: EntryReceipt) {
  return isStrictUuid(receipt?.entry_id) && receipt.revision === 1;
}

// Freeze the exact reviewed operation. A docked Manager can share the page
// with a Context editor, so acknowledgement must never clear that editor's draft.
export function reviewAnswer(app: ViewApp, shelf: Shelf, book: Book, title: string, text: string) {
  if (!app.isCurrent() || !canSaveAnswer(app) || draftError(title, text)) return null;
  const workspace_id = app.workspace!.id, generation = app.generation;
  if (!matches(shelf, workspace_id) || !matches(book, workspace_id, shelf.id)) return null;
  const owner = app.forSession();
  const name = title.trim(), shelfId = shelf.id, shelfName = shelf.name, book_id = book.id, bookName = book.name;
  const intent = new Intent(app.session, workspace_id, {
    action: 'create', book_id, name, content: {description: '', labels: [], text},
  });
  const current = () => app.isCurrent() && app.workspace?.id === workspace_id && app.generation === generation;
  let used = false;

  async function send(retrying = false) {
    if (!current() || !canSaveAnswer(app, intent)) return false;
    try {
      const {body} = intent.request(app.session);
      const result = await owner.request<EntryReceipt>('/api/v1/content/entries/mutate', JSON.parse(body), receipt => {
        if (!confirmed(receipt)) throw new Error('Invalid entry receipt.');
        return `Entry ${receipt.entry_id} saved. Sign in again to read it. Do not repeat the save.`;
      });
      if (!confirmed(result)) return false;
      if (owner.pending === intent) owner.pending = null;
      return true;
    } catch (cause) {
      const refusal = cause as {status?: number; code?: string} | null;
      if (!retrying && current() && owner.pending === intent
        && refusal?.status === 409 && refusal.code === 'content_conflict') {
        owner.pending = null;
        return 'conflict' as const;
      }
      // A lost response can mean the create committed. Keep its operation ID.
      return false;
    }
  }

  return Object.freeze({
    shelfName, bookName, name, text, intent,
    async confirm() {
      if (used || !current() || !canSaveAnswer(app)) return false;
      used = true;
      const target = await readEntryDraftTarget(app, {workspace_id, book_id, entry_id: null, base_revision: null});
      if (!current() || !canSaveAnswer(app) || target?.shelf.id !== shelfId
        || target.shelf.name !== shelfName || target.book.name !== bookName) return false;
      intent.request(app.session);
      app.pending = intent;
      return send();
    },
    retry: () => send(true),
  });
}
