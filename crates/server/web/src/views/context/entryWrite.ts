// SPDX-License-Identifier: AGPL-3.0-or-later
// Entry writes carry an operation ID and an exact revision. The intent stays in
// app.pending until the server confirms it or the user explicitly forgets it, so
// a lost response is never silently replaced by a new write.
import {hasPermission, Intent} from '../../lib/model.js';
import type {ViewApp} from '../../lib/app.svelte';
import {contentPath, message, type EntryReceipt, type HeldIntent} from './content';

export type EntryChange = Record<string, unknown> & {action: 'create' | 'append' | 'revise' | 'archive' | 'restore'};
export type WriteOutcome = {ok: true; receipt: EntryReceipt} | {ok: false; message: string} | null;

const permissions = {
  create: 'create_entry', append: 'append_entry', revise: 'revise_entry', archive: 'archive_entry', restore: 'restore_entry',
};
export function canWriteEntry(app: ViewApp, action: EntryChange['action']): boolean {
  return app.writable() && hasPermission(app.session, app.workspace, permissions[action]);
}

export async function startEntryWrite(app: ViewApp, change: EntryChange): Promise<HeldIntent> {
  if (app.pending) throw new Error('Resolve or explicitly forget the previous uncertain write first.');
  await app.verify();
  if (!canWriteEntry(app, change.action)) throw new Error('You don’t have permission to make this entry change.');
  const intent: HeldIntent = new Intent(app.session, app.workspace?.id, change);
  app.pending = intent;
  return intent;
}

/** Sends (or exactly re-sends) the held intent. `null` means the session locked. */
export async function sendEntryWrite(app: ViewApp, intent: HeldIntent): Promise<WriteOutcome> {
  try {
    const request = intent.request(app.session);
    const session = app.forSession();
    const submitted = app.draft;
    const receipt = await app.request<EntryReceipt>(contentPath('entries/mutate'), JSON.parse(request.body), data => {
      // The server has already committed. A subsequent session check can lock
      // and unmount the editor before its normal success handler runs.
      if (session.pending === intent && session.draft === submitted) session.clean();
      return `Entry ${actionOf(intent)} confirmed at revision ${data.revision} (entry ${data.entry_id}). Sign in again to read it; do not repeat the write.`;
    });
    if (app.locked) return null;
    app.pending = null;
    return {ok: true, receipt};
  } catch (error) {
    if (app.locked) return null;
    return {ok: false, message: message(error)};
  }
}

export const actionOf = (intent: HeldIntent): EntryChange['action'] => JSON.parse(intent.body).change.action;
