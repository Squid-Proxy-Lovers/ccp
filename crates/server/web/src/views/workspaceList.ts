// SPDX-License-Identifier: AGPL-3.0-or-later
import type {Workspace} from '../lib/types';

export type WorkspaceFilter = 'all' | 'active' | 'archived';

// Filters apply only to the loaded page. Preserve the server's cursor order.
export function workspaceList(rows: Workspace[], filter: WorkspaceFilter, search: string) {
  const query = search.trim().toLowerCase();
  const matches = rows.filter(row => !query || row.name.toLowerCase().includes(query) || row.id.toLowerCase().includes(query));
  const archived = matches.filter(row => row.archived).length;
  return {
    rows: matches.filter(row => filter === 'all' || row.archived === (filter === 'archived')),
    counts: {all: matches.length, active: matches.length - archived, archived},
  };
}
