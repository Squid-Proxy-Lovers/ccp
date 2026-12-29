// SPDX-License-Identifier: AGPL-3.0-or-later
import {starters, templateSelection, type Shelf, type Starter} from '../components/templateFields';
import type {App} from '../lib/app.svelte';
import {hasPermission, isStrictUuid} from '../lib/model.js';
import {activeWorkspace, canPropose, chatSafe, visit} from './manager';

export {detectTemplate} from '../components/templateFields';

const endpoint = '/api/v1/admin/workspaces/template-';

export function canUseTemplate(app: App): boolean {
  const workspace = activeWorkspace(app);
  return canPropose(app, 'create_shelf') && !app.draft && isStrictUuid(workspace?.id)
    && hasPermission(app.session, workspace, 'create_book')
    && hasPermission(app.session, workspace, 'create_entry');
}

type Preview = {
  name: string; version: number; workspace_id: string; expected_preview: string; shelves: Shelf[];
};
type Receipt = {workspace_id: string; shelf_id: string};

function validShelf(shelf: Shelf | undefined): shelf is Shelf {
  return !!shelf && typeof shelf.name === 'string' && !!shelf.name.trim() && typeof shelf.description === 'string'
    && Array.isArray(shelf.books) && shelf.books.length > 0 && shelf.books.every(book =>
      typeof book?.name === 'string' && !!book.name.trim() && typeof book.description === 'string'
      && Array.isArray(book.seed_entries) && book.seed_entries.every(note =>
        typeof note?.name === 'string' && typeof note.text === 'string' && typeof note.description === 'string'
        && Array.isArray(note.labels) && note.labels.every(label => typeof label === 'string')));
}

export function templateError(item: Starter, values: Record<string, string>) {
  for (const {key, required} of item.fields) {
    const value = values[key]?.trim();
    if (required && !value) return 'Enter an objective.';
    if (value && !chatSafe(value)) return 'Remove links, keys and private codes before previewing.';
    if (value && value.length > 256) return 'Keep each field to 256 characters or fewer.';
  }
  return '';
}

// Tie the entire form, including its read, to the opening session and view.
export function templateForm(app: App) {
  const task = visit(app);
  const current = () => task.current() && canUseTemplate(app);
  const workspace_id = activeWorkspace(app)?.id;

  async function preview(item: Starter, values: Record<string, string>) {
    if (!current() || !workspace_id || !starters.includes(item) || !item.fields.length || templateError(item, values)) {
      throw new Error('Unavailable.');
    }
    // Snapshot only declared inputs. Neither the brief nor the rendered plan
    // belongs in an apply request or the conversation history.
    const selection = templateSelection(item, values);
    Object.freeze(selection.variables);
    const body = {workspace_id, ...selection};
    const data = await app.read<Preview>(endpoint + 'preview', body, current);
    const shelf = data?.shelves?.[0];
    if (!current() || data?.workspace_id !== workspace_id || data.name !== item.name || data.version !== 1
      || typeof data.expected_preview !== 'string' || !/^[a-f0-9]{64}$/.test(data.expected_preview)
      || !Array.isArray(data.shelves) || data.shelves.length !== 1 || !validShelf(shelf)) {
      throw new Error('Invalid template preview.');
    }
    const request = {...body, expected_preview: data.expected_preview};
    const confirmed = (result: Receipt) => result?.workspace_id === workspace_id && isStrictUuid(result.shelf_id);
    let consumed = false;
    return {
      shelf, workspace_id, selection,
      async apply() {
        if (consumed || !current()) return 'retired';
        consumed = true;
        await app.verify();
        if (!current()) return 'retired';
        try {
          const result = await app.request<Receipt>(endpoint + 'apply', request, receipt => confirmed(receipt)
            ? 'Template applied. Check Context before applying it again.' : '');
          return confirmed(result) ? 'applied' : 'uncertain';
        } catch (error) {
          if ((error as {status?: number})?.status === 409) return 'conflict';
          return 'uncertain';
        }
      },
    };
  }
  return {current, preview, cancel: task.cancel};
}
