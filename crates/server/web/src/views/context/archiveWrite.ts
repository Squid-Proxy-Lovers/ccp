// SPDX-License-Identifier: AGPL-3.0-or-later
// Shelf archive/restore and archived-entry purge. Each carries an operation ID
// and exact revision; the original stays in app.pending until a verified receipt.
import type {ViewApp} from '../../lib/app.svelte';
import {canManageInvitations, hasPermission} from '../../lib/model.js';
import {message, type HeldIntent} from './content';

export interface AdminIntent extends HeldIntent {
  action: 'shelf' | 'purge'; workspace_id: string; book_id: string | null; target_id: string; path: string;
  receipt(value: unknown): unknown;
}
export type ArchiveOutcome = {state: 'confirmed'; text: string; receipt: string} | {state: 'unconfirmed'; error: string};

export function canManageArchive(app: ViewApp, action: 'purge_entry' | 'archive_shelf' | 'restore_shelf'): boolean {
  const {session, workspace} = app;
  return Boolean(session && workspace && canManageInvitations(session, workspace)
    && (action === 'purge_entry' || !workspace.archived) && hasPermission(session, workspace, action));
}

export function canSendArchive(app: ViewApp, intent: AdminIntent): boolean {
  return app.workspace?.id === intent.workspace_id && canManageArchive(app, intent.action === 'purge'
    ? 'purge_entry' : JSON.parse(intent.body).archived ? 'archive_shelf' : 'restore_shelf');
}

/** Sends (or exactly re-sends) the operation. `null` means the session locked. */
export async function sendArchive(app: ViewApp, intent: AdminIntent): Promise<ArchiveOutcome | null> {
  await app.verify();
  if (!canSendArchive(app, intent)) throw new Error('Your current access doesn’t allow this archive action.');
  app.pending = intent;
  let receipt: unknown;
  try {
    const request = intent.request(app.session);
    const label = intent.action === 'purge' ? 'Entry purge' : 'Shelf transition';
    receipt = intent.receipt(await app.request(intent.path, JSON.parse(request.body),
      data => `${label} confirmed. Historical receipt: ${JSON.stringify(data)}. Sign in again to inspect current metadata; do not create a replacement operation.`));
  } catch (error) {
    if (app.locked) return null;
    app.notice('Archive action unconfirmed. The original operation is retained.', 'warning');
    return {state: 'unconfirmed', error: message(error)};
  }
  app.pending = null;
  app.clean();
  const text = `${intent.action === 'purge' ? 'Entry purge' : 'Shelf transition'} confirmed.`;
  const historical = JSON.stringify(receipt, null, 2);
  try { await app.verify(); } catch {
    app.lock(`${text} Historical receipt: ${JSON.stringify(receipt)}. Sign in again to inspect current metadata; do not create a replacement operation.`);
    return null;
  }
  app.notice(text, 'success');
  return {state: 'confirmed', text, receipt: historical};
}
