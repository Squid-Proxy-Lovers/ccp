// SPDX-License-Identifier: AGPL-3.0-or-later
import {isStrictUuid} from '../../lib/model.js';
export const choices = [
  ['enrollment', 'Client enrollment'],
  ['work', 'Reported work changes'],
  ['guidance', 'Guidance revisions'],
  ['update', 'Server updates available'],
] as const;

export const labels = {
  ready: 'Saved · no delivery yet',
  checking: 'Checking channel',
  delivered: 'Delivered',
  retrying: 'Discord unavailable · retry scheduled',
  rate_limited: 'Rate limited · retry scheduled',
  failed: 'Delivery failed after four attempts',
  unconfirmed: 'Delivery unconfirmed · check Discord before testing again',
  revoked: 'Webhook unavailable · replace the URL',
  wrong_channel: 'Channel mismatch · check the channel ID and webhook',
  rejected: 'Discord refused delivery · replace the webhook',
  storage_error: 'Webhook could not be read · enter a new URL',
};

type Events = Record<typeof choices[number][0], boolean>;
export interface Route {
  revision: string;
  channel_id: string;
  enabled: boolean;
  events: Events;
  include_panel: boolean;
  status: keyof typeof labels;
  status_at: number;
  next_at: number;
  pending: number;
}

export function editor(route?: Route) {
  return {
    channel_id: route?.channel_id ?? '',
    revision: route?.revision ?? null,
    events: route ? {...route.events} : {enrollment: false, work: false, guidance: false, update: false},
    include_panel: route?.include_panel ?? false,
  };
}

export function selection(events: Events) {
  return choices.filter(([key]) => events[key]).map(([, title]) => title).join(' · ') || 'Test messages only';
}

export function validWebhook(value: string): boolean {
  const match = /^https:\/\/discord\.com\/api\/(?:v10\/)?webhooks\/([1-9][0-9]{14,19})\/[A-Za-z0-9_-]{32,200}$/.exec(value);
  return !!match?.[1] && BigInt(match[1]) <= 18446744073709551615n;
}

// Keep IDs as strings. Reject unverified data before enabling any action.
export function readRoutes(result: {workspace_id: string; routes: Route[]}, workspace: string): Route[] {
  const routes = result?.routes;
  if (result?.workspace_id !== workspace || !Array.isArray(routes) || routes.length > 8
    || !routes.every(r => r && typeof r.channel_id === 'string' && /^[1-9][0-9]{14,19}$/.test(r.channel_id)
      && isStrictUuid(r.revision)
      && typeof r.enabled === 'boolean' && typeof r.include_panel === 'boolean'
      && Object.hasOwn(labels, r.status) && [r.status_at, r.next_at, r.pending].every(Number.isSafeInteger)
      && r.pending >= 0 && r.pending <= 5 && choices.every(([k]) => typeof r.events?.[k] === 'boolean'))
    || new Set(routes.map(r => r.channel_id)).size !== routes.length
    || new Set(routes.map(r => r.revision)).size !== routes.length) {
    throw new Error('Discord settings could not be verified.');
  }
  return routes;
}
