// SPDX-License-Identifier: AGPL-3.0-or-later
export interface Report {
  workspace_id: string; status_id: string; client_id: string; client_name: string; client_disabled: boolean;
  agent: string | null; message: string; revision: number; updated_at: number; stale: boolean;
}
export interface ReportPage {
  items: Report[]; next_cursor: string | null; observed_at: number; stale_after_seconds: number;
}
export type ReportFilter = 'all' | 'fresh' | 'stale';

// The server owns both the cursor order and freshness at observation time.
// Multiple reports by the same client are distinct slots.
export function reportList(items: Report[], filter: ReportFilter, search: string) {
  const query = search.trim().toLowerCase();
  const matches = items.filter(item => !query || [item.client_name, item.agent, item.message, item.client_id, item.status_id]
    .some(value => value?.toLowerCase().includes(query)));
  const stale = matches.filter(item => item.stale).length;
  return {
    rows: matches.filter(item => filter === 'all' || item.stale === (filter === 'stale')),
    counts: {all: matches.length, fresh: matches.length - stale, stale},
  };
}

export function freshnessWindow(seconds: number): string {
  if (seconds % 3600 === 0) return seconds === 3600 ? '1 hour' : `${seconds / 3600} hours`;
  if (seconds % 60 === 0) return seconds === 60 ? '1 minute' : `${seconds / 60} minutes`;
  return seconds === 1 ? '1 second' : `${seconds} seconds`;
}
