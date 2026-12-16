// SPDX-License-Identifier: AGPL-3.0-or-later
/**
 * @typedef {{workspace_id: string, book_id: string, entry_id: string | null,
 *   base_revision: number | null, append_note?: string,
 *   entry?: {name: string, description: string, labels: string, text: string}}} EntryDraft
 */

// Context recovery also holds unconfirmed operations and purge confirmations.
// Only a typed editor draft has both a specific target and editable fields.
/** @returns {EntryDraft | null} */
function parseDraft(text, workspaceId) {
  let draft;
  try { draft = JSON.parse(text); } catch { return null; }
  if (draft?.workspace_id !== workspaceId || typeof draft.book_id !== 'string' || !draft.book_id) return null;
  const {entry, append_note, entry_id, base_revision} = draft;
  if (entry !== undefined && !['name', 'description', 'labels', 'text'].every(field => typeof entry?.[field] === 'string')) return null;
  if (append_note !== undefined && (typeof append_note !== 'string' || !append_note.trim())) return null;
  if (!entry && !append_note) return null;
  if (entry_id === null) return base_revision === null && !append_note ? draft : null;
  if (typeof entry_id !== 'string' || !entry_id || !Number.isSafeInteger(base_revision) || base_revision < 1) return null;
  return draft;
}

/** @param {Record<string, Record<string, string>>} drafts */
export function savedEntryDraft(drafts, workspaceId) {
  for (const [key, record] of Object.entries(drafts).reverse()) {
    if (!key.startsWith('saved:') || record.view !== 'context' || record.workspaceId !== workspaceId || !record.text) continue;
    const text = record.text;
    const draft = parseDraft(text, workspaceId);
    if (draft) return {key, record, text, draft};
  }
  return null;
}

// Read by ID so a draft can reopen even when its parents are off the first page.
/**
 * @param {import('../../lib/app.svelte').ViewApp} app
 * @param {EntryDraft} draft
 * @returns {Promise<{shelf: import('./content').Shelf, book: import('./content').Book, snapshot: import('./content').Snapshot | null} | null>}
 */
export async function readEntryDraftTarget(app, draft) {
  const {workspace_id, book_id, entry_id, base_revision} = draft;
  const book = await app.read('/api/v1/content/books/get', {workspace_id, node_id: book_id});
  if (book.workspace_id !== workspace_id || book.id !== book_id) return null;
  const shelf = await app.read('/api/v1/content/shelves/get', {workspace_id, node_id: book.shelf_id});
  if (shelf.workspace_id !== workspace_id || shelf.id !== book.shelf_id) return null;
  if (entry_id === null) return {shelf, book, snapshot: null};
  const snapshot = await app.read('/api/v1/content/entries/get', {workspace_id, entry_id, revision: null});
  const {entry, revision} = snapshot;
  if (entry.workspace_id !== workspace_id || entry.book_id !== book_id || entry.id !== entry_id || entry.archived
    || entry.revision !== base_revision || revision.revision !== base_revision) return null;
  return {shelf, book, snapshot};
}
