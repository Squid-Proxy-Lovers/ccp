// SPDX-License-Identifier: AGPL-3.0-or-later
// Session-bound request ordering, shared by the app and deferred-request tests.
import {releaseAction} from './actionOwner.js';
import {signature} from './model.js';
import {SupersededRead} from './readTask.js';

export async function verifySession(state, deps, isCurrent = () => true) {
  if (!isCurrent()) throw new SupersededRead();
  if (!state.session || state.locked) throw new Error('Sign in again before continuing.');
  const generation = state.generation;
  const session = state.session;
  let current;
  try { current = await deps.wire('/api/v1/admin/session'); }
  catch (error) {
    if (!isCurrent()) throw new SupersededRead();
    if (session === state.session && generation === state.generation) {
      const prompt = session.discord ? 'Sign in with Discord to continue.' : 'Use your admin key to continue.';
      deps.lock(error.status === 401 ? prompt : error.message);
    }
    throw error;
  }
  if (!isCurrent()) throw new SupersededRead();
  if (session !== state.session) throw new Error('The browser session changed.');
  if (generation !== state.generation) throw new Error('The view changed.');
  if (signature(current) !== signature(session)) {
    deps.lock('Another tab changed the session.');
    throw new Error('The browser session changed.');
  }
  // The same session can gain or lose actions, including on archive and
  // reactivation. Keep the session object stable for in-flight confirmations.
  const {permissions, key_restricted} = current.identity;
  if (session.identity.permissions !== undefined && !Array.isArray(permissions)) {
    deps.lock('Unable to verify workspace permissions.');
    throw new Error('Missing workspace permissions.');
  }
  if (JSON.stringify(session.identity.permissions) !== JSON.stringify(permissions)) {
    session.identity.permissions = permissions;
  }
  if (session.identity.key_restricted !== key_restricted) session.identity.key_restricted = key_restricted;
  return current;
}

export async function sessionRequest(state, deps, path, body, confirmed, readOnly = false, isCurrent = () => true) {
  // Capture before the first await: adoption can happen even between a
  // successful verify and this function's continuation. Never borrow its CSRF.
  const session = state.session;
  const generation = state.generation;
  await verifySession(state, deps, readOnly ? isCurrent : undefined);
  if (session !== state.session) throw new Error('The browser session changed.');
  if (state.locked || generation !== state.generation) throw new Error('The view changed.');
  state.inflight += 1;
  try {
    const data = await deps.wire(path, body === undefined ? undefined : JSON.stringify(body), session.csrf_token);
    if (session !== state.session) throw new Error('The browser session changed.');
    if (readOnly && (generation !== state.generation || !isCurrent())) throw new SupersededRead();
    // Acknowledgement is a fact about the write, independent of verification,
    // navigation, or a concurrent lock. Surface secrets and drop the submitted
    // draft synchronously, before any further await or stale-view rejection.
    const recovery = confirmed?.(data) || creationRecovery(path, data);
    try {
      await verifySession(state, deps, readOnly ? isCurrent : undefined);
      if (state.locked || generation !== state.generation) throw new Error('The view changed. Refresh before continuing.');
    } catch (error) {
      if (session === state.session && recovery) {
        state.pending = null;
        deps.lock(recovery);
        throw new Error(recovery);
      }
      throw error;
    }
    return data;
  } catch (error) {
    if (session === state.session && (error.status === 401 || error.status === 403)) {
      if (!readOnly || (generation === state.generation && isCurrent())) deps.lock(error.message);
    }
    throw error;
  } finally { state.inflight -= 1; }
}

export function adoptSession(state, session) {
  releaseAction(state);
  state.activationOwner = null;
  state.activating = false;
  state.generation += 1;
  state.sessionEpoch = (state.sessionEpoch ?? 0) + 1;
  state.session = session;
  state.locked = false;
  state.lockMessage = '';
  // Remount panes so callbacks from the replaced session have no live view.
  // Kept drafts and the owner key live in app state and survive the remount.
  state.refreshTick = (state.refreshTick ?? 0) + 1;
}

export const ownerKeyReminder = 'Workspace created. Save the owner key shown below before signing in again.';

export function creationRecovery(path, result) {
  if (path === '/api/v1/admin/workspaces/first-owner' && result?.workspace_id) {
    return 'Owner appointed. Save the owner key shown below before signing in again.';
  }
  if (path === '/api/v1/admin/workspaces/create' && result?.workspace_id) {
    return ownerKeyReminder;
  }
  return '';
}
