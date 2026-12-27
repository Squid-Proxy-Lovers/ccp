// SPDX-License-Identifier: AGPL-3.0-or-later
import type {GrantPage} from '../access/actions';

export interface ActivityDay { day: number; create: number; append: number; revise: number; archive: number; restore: number }
export interface Writer { client_id: string | null; label: string; writes: number; last_write_at: number }
export interface Overview {
  workspace_id: string;
  generated_at: number;
  days: number;
  totals: {shelves: number; books: number; entries: number; archived_entries: number};
  activity: ActivityDay[];
  writers: Writer[];
  access: {active_clients: number; credentials_expiring_within_7d: number; pending_invitations: number};
}

export type {Report, ReportPage} from '../reported/reports';

export const ACTIONS = [
  {key: 'create', label: 'Created'},
  {key: 'append', label: 'Appended'},
  {key: 'revise', label: 'Revised'},
  {key: 'archive', label: 'Archived'},
  {key: 'restore', label: 'Restored'},
] as const;
export type Measure = 'all' | (typeof ACTIONS)[number]['key'];
export const MEASURES = [{key: 'all', label: 'Entry writes'}, ...ACTIONS] as const;
export const total = (d: ActivityDay): number => d.create + d.append + d.revise + d.archive + d.restore;
export const value = (d: ActivityDay, measure: Measure): number => measure === 'all' ? total(d) : d[measure];
export const compact = new Intl.NumberFormat(undefined, {notation: 'compact', maximumFractionDigits: 1});
export const whole = new Intl.NumberFormat();
const percent = new Intl.NumberFormat(undefined, {style: 'percent', maximumFractionDigits: 1});
const shortDate = new Intl.DateTimeFormat(undefined, {month: 'short', day: 'numeric', timeZone: 'UTC'});
const longDate = new Intl.DateTimeFormat(undefined, {weekday: 'short', month: 'short', day: 'numeric', timeZone: 'UTC'});
export const dayLabel = (day: number, long = false): string => (long ? longDate : shortDate).format(day * 1000);

export function lastActiveDay(days: ActivityDay[] | null) {
  return days ? [...days].reverse().find(day => total(day) > 0) : undefined;
}

// A grant page includes revoked history. Show only current grants and
// keep the full list in Clients & access, including subsequent pages.
export function accessPreview(page: GrantPage) {
  return page.grants.filter(grant => grant.revoked_at === null && grant.client_disabled === false
    && (grant.role === 'read' || grant.role === 'read_write')).slice(0, 6);
}

export function summarize(days: ActivityDay[], measure: Measure = 'all') {
  const counts = days.map(day => value(day, measure));
  const peak = Math.max(0, ...counts);
  return {
    counts, sum: counts.reduce((sum, count) => sum + count, 0),
    active: counts.filter(count => count > 0).length,
    today: counts.at(-1) ?? 0,
    peak, peakIndex: peak ? counts.lastIndexOf(peak) : -1,
  };
}

export function share(count: number, all: number): string {
  if (!all) return '0%';
  return count > 0 && count / all < 0.0005 ? '<0.1%' : percent.format(count / all);
}

// The longer request is a separate snapshot. Ignore it if midnight UTC
// moved the window, or if the server cannot cover the entire prior period.
export function priorDays(current: Overview, wider: Overview | null): ActivityDay[] | null {
  const n = current.days;
  if (!wider || n * 2 > 90 || wider.workspace_id !== current.workspace_id
    || wider.days !== n * 2 || wider.activity.length !== n * 2 || current.activity.length !== n) return null;
  const start = current.activity[0]?.day;
  if (start === undefined || !wider.activity.every((day, i) => day.day === start + (i - n) * 86400)) return null;
  return wider.activity.slice(0, n);
}

export function activityScale(max: number) {
  const raw = Math.max(1, max / 4);
  const base = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 1.5, 2, 2.5, 3, 4, 5, 7.5, 10].map(f => Math.ceil(f * base)).find(s => s >= raw) ?? Math.ceil(raw);
  return {max: step * 4, ticks: [0, step, step * 2, step * 3, step * 4]};
}
