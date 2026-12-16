// SPDX-License-Identifier: AGPL-3.0-or-later
// Instance-only server updates. The server checks, downloads and installs;
// this page reads its status and sends explicit check or install requests.
// An install needs confirmation, is sent at most once and is never retried.
// The panel never restarts the server. It polls only while the server
// reports a busy state.

/**
 * @typedef {Readonly<{current: string, latest: string | null, available: boolean,
 *   mode: 'manual' | 'automatic' | 'disabled',
 *   state: 'idle' | 'checking' | 'installing' | 'failed' | 'restart_required', error: string | null}>} UpdateStatus
 * @typedef {'check' | 'install'} UpdateAction
 */

export const UPDATES_PATH = '/api/v1/admin/updates';
/** @type {ReadonlyArray<UpdateStatus['mode']>} */
export const UPDATE_MODES = Object.freeze(['manual', 'automatic', 'disabled']);
/** @type {ReadonlyArray<UpdateStatus['state']>} */
export const UPDATE_STATES = Object.freeze(['idle', 'checking', 'installing', 'failed', 'restart_required']);
export const POLL_INTERVAL_MS = 2000;
export const POLL_BACKOFF_MAX_MS = 15_000;
export const POLL_FAILURE_LIMIT = 4;
export const ERROR_LIMIT = 2000;

const IDENTIFIER = '(?:0|[1-9]\\d*|\\d*[A-Za-z-][0-9A-Za-z-]*)';
const BUILD = '[0-9A-Za-z-]+';
const SEMVER = new RegExp('^(?:0|[1-9]\\d*)\\.(?:0|[1-9]\\d*)\\.(?:0|[1-9]\\d*)'
  + `(?:-${IDENTIFIER}(?:\\.${IDENTIFIER})*)?(?:\\+${BUILD}(?:\\.${BUILD})*)?$`);

/**
 * Plain Semantic Versioning text, without a leading `v`.
 * @param {unknown} value
 */
export function isPlainSemver(value) {
  return typeof value === 'string' && value.length <= 128 && SEMVER.test(value);
}

function unverified() {
  return new Error('The server update status could not be verified. Refresh before acting on it.');
}

function reportedError(value) {
  if (value === null) return null;
  if (typeof value !== 'string') throw unverified();
  const text = value.trim();
  if (!text) return null;
  return text.length > ERROR_LIMIT ? `${text.slice(0, ERROR_LIMIT)}…` : text;
}

/**
 * Verifies a status response field by field. Unknown extra fields are
 * ignored so a newer server stays readable.
 * @param {any} value
 * @returns {UpdateStatus}
 */
export function updateStatus(value) {
  if (!value || typeof value !== 'object' || Array.isArray(value)) throw unverified();
  const {current, latest, available, mode, state} = value;
  if (!isPlainSemver(current) || (latest !== null && !isPlainSemver(latest)) || typeof available !== 'boolean'
    || !UPDATE_MODES.includes(mode) || !UPDATE_STATES.includes(state)) throw unverified();
  if (available && (latest === null || latest === current)) throw unverified();
  return Object.freeze({current, latest, available, mode, state, error: reportedError(value.error)});
}

/** @param {UpdateStatus | null} status */
export const updateBusy = status => status?.state === 'checking' || status?.state === 'installing';

/** The server accepts a new task only from idle or failed. */
/** @param {UpdateStatus | null} status */
const accepting = status => status?.state === 'idle' || status?.state === 'failed';

/** @param {UpdateStatus | null} status */
export const canCheck = status => accepting(status);

/**
 * Why this page cannot install right now, or null when it can.
 * @param {UpdateStatus | null} status
 * @returns {'unknown' | 'busy' | 'restart' | 'none' | 'disabled' | null}
 */
export function installBlocked(status) {
  if (!status) return 'unknown';
  if (updateBusy(status)) return 'busy';
  if (status.state === 'restart_required') return 'restart';
  if (!accepting(status) || !status.available || status.latest === null) return 'none';
  if (status.mode === 'disabled') return 'disabled';
  return null;
}

/** @param {UpdateStatus | null} status */
export const canInstall = status => installBlocked(status) === null;

const BLOCKED = {
  unknown: 'Read the server update status first.',
  busy: 'Wait for the server to finish its current update task.',
  restart: 'Restart the server to finish the installed update first.',
  none: 'No newer release is available. Check for updates first.',
  disabled: 'Installs are disabled here. Run ccp-server update on the host, or pull and recreate the container.',
};

/**
 * The exact request body for one action. Install names the reported release.
 * @param {UpdateAction} action
 * @param {UpdateStatus | null} status
 */
export function updateRequest(action, status) {
  if (action === 'check') {
    if (!canCheck(status)) throw new Error(BLOCKED[status?.state === 'restart_required' ? 'restart' : status ? 'busy' : 'unknown']);
    return {action: 'check'};
  }
  if (action === 'install') {
    const blocked = installBlocked(status);
    if (blocked) throw new Error(BLOCKED[blocked]);
    return {action: 'install', version: /** @type {UpdateStatus} */ (status).latest};
  }
  throw new Error('Unknown update action.');
}

/** @param {UpdateStatus} status */
export function installConfirmation(status) {
  return {
    title: `Install CCP server ${status.latest}?`,
    body: `The server installs ${status.latest} and keeps running ${status.current} until you restart it. This request is sent once and never retried.`,
    confirm: `Install ${status.latest}`,
  };
}

/**
 * Delay before the next status read, or null when polling should stop.
 * @param {UpdateStatus | null} status
 * @returns {number | null}
 */
export function pollDelay(status, failures = 0) {
  if (!updateBusy(status) || failures >= POLL_FAILURE_LIMIT) return null;
  return Math.min(POLL_INTERVAL_MS * 2 ** failures, POLL_BACKOFF_MAX_MS);
}

const FAILURES = {
  400: {check: 'The server refused this update request.'},
  404: {check: 'This server does not offer panel updates. Update it on the host.'},
  409: {check: 'The update state changed. Review the current status first.'},
};

/**
 * @param {any} error
 * @param {UpdateAction | 'read'} action
 * @returns {string}
 */
export function updateFailure(error, action) {
  const known = FAILURES[error?.status];
  const text = known?.[action] ?? known?.check ?? error?.message ?? 'The update request failed.';
  if (action !== 'install' || known) return text;
  return `${text} Installs are never retried. Read the current status first.`;
}

/**
 * One explicit action. Install asks first; a decline sends nothing. Server
 * failures come back as a message so the caller can re-read status instead
 * of resending.
 * @param {{confirm: (options: {title: string, body: string, confirm: string}) => Promise<boolean>,
 *   request: (path: string, body: unknown) => Promise<unknown>}} deps
 * @param {UpdateAction} action
 * @param {UpdateStatus | null} status
 * @returns {Promise<{kind: 'declined'} | {kind: 'done', status: UpdateStatus} | {kind: 'failed', message: string}>}
 */
export async function runUpdateAction(deps, action, status) {
  const body = updateRequest(action, status);
  if (action === 'install' && !await deps.confirm(installConfirmation(status))) return {kind: 'declined'};
  try { return {kind: 'done', status: updateStatus(await deps.request(UPDATES_PATH, body))}; }
  catch (error) { return {kind: 'failed', message: updateFailure(error, action)}; }
}

/**
 * Headline for the current status: a badge tone, short label and sentence.
 * @param {UpdateStatus} status
 * @returns {{tone: 'neutral' | 'info' | 'success' | 'warning' | 'destructive', label: string, text: string}}
 */
export function updateSummary(status) {
  const {current, latest} = status;
  switch (status.state) {
  case 'checking': return {tone: 'info', label: 'Checking', text: 'Checking for a newer stable release.'};
  case 'installing': return {tone: 'info', label: 'Installing', text: `Installing ${latest ?? 'the update'}. ${current} keeps running meanwhile.`};
  case 'restart_required':
    if (latest === null) return {tone: 'warning', label: 'Restart required', text: 'The server executable changed on disk. Check it on the host and restart the server.'};
    return {tone: 'warning', label: 'Restart required', text: `${latest} is installed. Restart the server to run it. Checks and installs resume after that.`};
  case 'failed': return {tone: 'destructive', label: 'Failed', text: `The last update task failed. ${current} is still running.`};
  default:
    if (status.error) return {tone: 'warning', label: 'Manual upgrade required', text: 'This release needs a manual upgrade.'};
    if (status.available) return {tone: 'warning', label: 'Update available', text: `${latest} is available.`};
    if (latest === null) return {tone: 'neutral', label: 'Not checked', text: 'No check has finished yet.'};
    if (current !== latest) return {tone: 'info', label: 'Ahead of stable', text: 'No newer stable release is available.'};
    return {tone: 'success', label: 'Up to date', text: `${current} is the latest stable release.`};
  }
}

/**
 * Acknowledgement after an explicit action, as [message, tone].
 * @param {UpdateAction} action
 * @param {UpdateStatus} status
 * @returns {[string, 'info' | 'success' | 'warning']}
 */
export function actionNotice(action, status) {
  if (status.state === 'checking') return ['Checking for updates.', 'info'];
  if (status.state === 'installing') return [`Installing ${status.latest ?? 'the update'}.`, 'info'];
  if (status.state === 'restart_required') return ['Update installed. Restart the server to run it.', 'success'];
  if (status.state === 'failed') return [action === 'install' ? 'The install failed.' : 'The update check failed.', 'warning'];
  if (status.error) return ['The server reported a problem.', 'warning'];
  if (status.available) return [`CCP server ${status.latest} is available.`, 'success'];
  return [status.latest !== null && status.latest !== status.current ? 'No newer stable release is available.' : 'This server is up to date.', 'success'];
}

export const MODE_DETAILS = Object.freeze({
  manual: {label: 'Manual', detail: 'Check and install from this page.'},
  automatic: {label: 'Automatic', detail: 'Checks at startup and daily, and installs stable patch releases. Install other releases here.'},
  disabled: {label: 'Disabled', detail: 'Check only. Default mode. Check the server log if you requested another mode.'},
});
