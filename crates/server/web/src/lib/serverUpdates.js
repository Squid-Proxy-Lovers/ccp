// SPDX-License-Identifier: AGPL-3.0-or-later
// Instance-only server updates. The server checks, downloads and installs;
// this page reads its status and sends explicit check or install requests.
// An install needs confirmation, is sent at most once and is never retried.
// The panel never restarts the server. It polls busy states and backs off
// after transient failures during discovery.

/**
 * @typedef {Readonly<{current: string, latest: string | null, available: boolean,
 *   mode: 'manual' | 'automatic' | 'disabled', mode_editable?: boolean,
 *   suspended_mode?: 'manual' | 'automatic', mode_sync_pending?: boolean,
 *   state: 'idle' | 'checking' | 'installing' | 'failed' | 'restart_required', error: string | null}>} UpdateStatus
 * @typedef {'check' | 'install' | 'set_mode'} UpdateAction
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
  const {current, latest, available, mode, mode_editable, suspended_mode, mode_sync_pending, state} = value;
  if (!isPlainSemver(current) || (latest !== null && !isPlainSemver(latest)) || typeof available !== 'boolean'
    || !UPDATE_MODES.includes(mode) || !UPDATE_STATES.includes(state)) throw unverified();
  if (available && (latest === null || latest === current)) throw unverified();
  if (mode_editable !== undefined && typeof mode_editable !== 'boolean') throw unverified();
  if (suspended_mode !== undefined && (mode_editable !== false || mode !== 'disabled'
    || !['manual', 'automatic'].includes(suspended_mode))) throw unverified();
  if (mode_sync_pending !== undefined && typeof mode_sync_pending !== 'boolean') throw unverified();
  return Object.freeze({current, latest, available, mode, state, error: reportedError(value.error),
    ...(suspended_mode === undefined ? {} : {suspended_mode}),
    ...(mode_sync_pending === undefined ? {} : {mode_sync_pending}),
    ...(mode_editable === undefined ? {} : {mode_editable})});
}

/** @param {UpdateStatus | null} status */
export const updateBusy = status => status?.state === 'checking' || status?.state === 'installing';

/** The server accepts a new task only from idle or failed. */
/** @param {UpdateStatus | null} status */
const accepting = status => status?.state === 'idle' || status?.state === 'failed';

/** @param {UpdateStatus | null} status */
export const canCheck = status => accepting(status);

/** @param {UpdateStatus | null} status */
export const canChangeMode = status => status?.mode_editable === true && accepting(status);

/** Only a switch to check-only can override the restart or host restriction.
 * @param {UpdateStatus} status */
export const canStopUpdates = status => !updateBusy(status) && (Boolean(status.suspended_mode)
  || (status.state === 'restart_required' && status.mode_editable === true && status.mode !== 'disabled'));

/** @param {UpdateStatus} status */
export const canResaveMode = status => status.mode_sync_pending === true && !updateBusy(status)
  && (canChangeMode(status) || (status.mode_editable !== undefined && status.mode === 'disabled'));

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
 * @param {UpdateStatus['mode']} [mode]
 */
export function updateRequest(action, status, mode) {
  if (action === 'set_mode') {
    if (!status || !mode || !UPDATE_MODES.includes(mode)) throw new Error('Choose a valid update mode.');
    const stopping = mode === 'disabled' && canStopUpdates(status);
    const retry = mode === status.mode && canResaveMode(status);
    if (!stopping && !retry && !canChangeMode(status)) throw new Error('Update mode cannot be changed right now.');
    if (!stopping && !retry && mode === status.mode) throw new Error('Choose a different update mode.');
    return {action, mode, expected_mode: status.mode};
  }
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
 * @param {number} [failures]
 * @param {boolean} [discovering] Retry a transient failure before the first verified status.
 * @returns {number | null}
 */
export function pollDelay(status, failures = 0, discovering = false) {
  const retry = discovering && !status && failures > 0;
  if ((!retry && !updateBusy(status)) || failures >= POLL_FAILURE_LIMIT) return null;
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
  if (action === 'set_mode') {
    if (error?.status === 409) return 'Update settings changed elsewhere. Review the current mode and try again.';
    if (error?.status === 403) return 'This server cannot enable installation from the panel.';
    return 'Couldn’t confirm the mode change. Check the current setting before trying again.';
  }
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
 * @param {UpdateStatus['mode']} [mode]
 * @returns {Promise<{kind: 'declined'} | {kind: 'done', status: UpdateStatus} | {kind: 'failed', message: string}>}
 */
export async function runUpdateAction(deps, action, status, mode) {
  const body = updateRequest(action, status, mode);
  if (action === 'install' && !await deps.confirm(installConfirmation(status))) return {kind: 'declined'};
  if (action === 'set_mode' && mode === 'automatic' && !await deps.confirm({
    title: 'Enable automatic updates?',
    body: 'CCP will install stable patches in the current release series without asking. Restart the server to use each installed version.',
    confirm: 'Enable automatic updates',
  })) return {kind: 'declined'};
  try {
    const next = updateStatus(await deps.request(UPDATES_PATH, body));
    if (action === 'set_mode' && (next.mode !== mode || next.suspended_mode)) throw unverified();
    return {kind: 'done', status: next};
  }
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
  if (action === 'set_mode' && status.mode_sync_pending) return ['Mode applied. Saving it to disk could not be confirmed.', 'warning'];
  if (action === 'set_mode') return [`Update mode saved as ${MODE_DETAILS[status.mode].label}.`, 'success'];
  if (status.state === 'checking') return ['Checking for updates.', 'info'];
  if (status.state === 'installing') return [`Installing ${status.latest ?? 'the update'}.`, 'info'];
  if (status.state === 'restart_required') return ['Update installed. Restart the server to run it.', 'success'];
  if (status.state === 'failed') return [action === 'install' ? 'The install failed.' : 'The update check failed.', 'warning'];
  if (status.error) return ['The server reported a problem.', 'warning'];
  if (status.available) return [`CCP server ${status.latest} is available.`, 'success'];
  return [status.latest !== null && status.latest !== status.current ? 'No newer stable release is available.' : 'This server is up to date.', 'success'];
}

export const MODE_DETAILS = Object.freeze({
  manual: {label: 'Manual', detail: 'Check for updates here and approve each installation.'},
  automatic: {label: 'Automatic', detail: 'CCP checks at startup and daily. It installs stable patches in this series automatically. You approve other compatible releases.'},
  disabled: {label: 'Check only', detail: 'Check for updates here and install them on the host.'},
});
