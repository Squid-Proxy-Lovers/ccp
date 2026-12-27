// SPDX-License-Identifier: AGPL-3.0-or-later
// No secret persistence, automatic claim retry, or server-controlled error text.
import {isStrictUuid} from './model.js';

// Discard fragments from old bookmarks without parsing or forwarding them.
export function clearSetupFragment(location, history) {
  if (location.hash) history.replaceState(null, '', '/admin/setup');
}

export class SetupError extends Error {
  constructor(message, status = 0, uncertain = false) { super(message); this.status = status; this.uncertain = uncertain; }
}
export async function setupRequest(action, body = {}) {
  if (!['status', 'preview', 'claim'].includes(action)) throw new SetupError('Invalid setup action.');
  const template = action === 'preview' ? body : body.template;
  // Never forward a rendered plan (or the operator's details) to a preview.
  const selection = template && {name: template.name, variables: template.variables};
  const payload = action === 'claim' ? {operator: body.operator, workspace: body.workspace, template: selection}
    : action === 'preview' ? selection : {};
  let response;
  try {
    response = await fetch('/api/v1/setup/' + action, {
      method: 'POST', credentials: 'same-origin', cache: 'no-store', redirect: 'error',
      headers: {'Content-Type': 'application/json', 'X-CCP-CSRF': 'setup'}, body: JSON.stringify(payload),
    });
  } catch { throw new SetupError('Couldn’t reach the server. Check your connection and try again.', 0, action === 'claim'); }
  let value;
  try { value = await response.json(); }
  catch { throw new SetupError('Couldn’t verify the server response. Try again.', response.status, action === 'claim'); }
  if (!response.ok || value?.api_version !== 1 || !value.data) {
    const messages = {
      400: action === 'status' ? 'Couldn’t check setup status.'
        : action === 'preview' ? 'Check the template fields. Try shorter values.'
        : 'Check your name and workspace name.',
      403: 'Setup must be opened on this server’s HTTPS address.',
      409: 'Setup is already complete. Use your saved admin key to sign in.',
      413: 'The setup request is too large.',
      503: 'The server is busy. Try again in a moment.',
    };
    throw new SetupError(messages[response.status] ?? 'Setup could not be verified.', response.status, action === 'claim' && ![400, 401, 403, 409, 410, 413, 429].includes(response.status));
  }
  if (action === 'status' && (value.data.pending !== true || !isStrictUuid(value.data.instance_id))) {
    throw new SetupError('Couldn’t confirm setup status. Check again.');
  }
  if (action === 'preview') {
    const data = value.data;
    if (data.name !== selection?.name || !Array.isArray(data.shelves) || data.shelves.length !== 1 ||
      !data.shelves.every(s => typeof s?.name === 'string' && Array.isArray(s.books) && s.books.length &&
        s.books.every(b => typeof b?.name === 'string' && Array.isArray(b.seed_entries) &&
          b.seed_entries.every(e => typeof e?.name === 'string' && typeof e.text === 'string')))) {
      throw new SetupError('Couldn’t verify the template preview. Try again.');
    }
  }
  return value.data;
}
export function validSetupName(value) {
  const name = value.trim();
  return name.length > 0 && new TextEncoder().encode(name).length <= 256 && !/\p{Cc}/u.test(name);
}
export function setupNameError(value) {
  if (validSetupName(value)) return '';
  if (!value.trim()) return 'Enter a name.';
  if (/\p{Cc}/u.test(value.trim())) return 'Remove control characters from the name.';
  return 'Use a shorter name (256 bytes maximum).';
}
export function setupKeys(value) {
  if (!value || !['instance_id', 'workspace_id', 'principal_id'].every(k => isStrictUuid(value[k]))
    || !['instance_admin_key', 'workspace_owner_key'].every(k => /^ccp_admin_[0-9a-f]{64}$/.test(value[k]?.secret ?? ''))) {
    throw new SetupError('Couldn’t confirm receipt of both keys. Check setup status.', 0, true);
  }
  return value;
}
