// SPDX-License-Identifier: AGPL-3.0-or-later
// Guidance boards: shared types and the verified read used by the view and its editors.
import {guidanceBundle} from '../../lib/model.js';
import type {ViewApp} from '../../lib/app.svelte';

export type GuidanceScope = {kind: 'global'} | {kind: 'workspace'; workspace_id: string};
export interface Publisher { recorded_at: number; actor_kind: string; actor_id: string; principal_id: string }
export interface Board { scope: GuidanceScope; revision: number; text: string; publisher: Publisher | null }
export interface Bundle { precedence: 'global_first'; global: Board; workspace: Board | null }

export const MAX_BYTES = 8192;
export const bytes = (text: string): number => new TextEncoder().encode(text).length;

export async function readGuidance(app: ViewApp, workspaceId: string | null): Promise<Bundle> {
  return guidanceBundle(await app.read('/api/v1/guidance/get', {workspace_id: workspaceId}), workspaceId) as Bundle;
}

/** Match the newest compatible edit, leaving older or conflicting copies available for recovery. */
export function savedGuidanceDraft(drafts: ViewApp['drafts'], board: Board) {
  const {scope, revision} = board;
  const view = scope.kind === 'global' ? 'global-guidance' : 'guidance';
  const workspaceId = scope.kind === 'workspace' ? scope.workspace_id : undefined;
  for (const [key, record] of Object.entries(drafts).reverse()) {
    if (!key.startsWith('saved:') || record.view !== view || record.workspaceId !== (workspaceId ?? '')) continue;
    const original = record.text;
    if (!original) continue;
    let draft: {scope?: {kind?: string; workspace_id?: string}; base_revision?: number; text?: string} | null;
    try { draft = JSON.parse(original); }
    catch { continue; }
    if (draft?.scope?.kind !== scope.kind || draft.scope.workspace_id !== workspaceId) continue;
    if (draft.base_revision !== revision || typeof draft.text !== 'string') continue;
    return {key, original, text: draft.text};
  }
}
