// SPDX-License-Identifier: AGPL-3.0-or-later
// Instance-only server updates: status verification, the actions each mode
// and state permits, busy-only polling, and the real view callbacks running
// against the real App session/CSRF request path with a stubbed transport.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {UPDATES_PATH, UPDATE_MODES, UPDATE_STATES, POLL_INTERVAL_MS, POLL_BACKOFF_MAX_MS, POLL_FAILURE_LIMIT, ERROR_LIMIT,
  MODE_DETAILS, isPlainSemver, updateStatus, updateBusy, canCheck, canInstall, canChangeMode, installBlocked, updateRequest,
  installConfirmation, pollDelay, updateFailure, runUpdateAction, updateSummary, actionNotice}
  from '../crates/server/web/src/lib/serverUpdates.js';
import {INSTANCE_VIEWS, isInstanceView} from '../crates/server/web/src/lib/instanceViews.js';
import {ReadTask} from '../crates/server/web/src/lib/readTask.js';
import {panelAppClass, componentCallback, runtime, answerConfirmation} from './helpers/panelApp.mjs';

const read = path => readFile(new URL(`../crates/server/web/src/${path}`, import.meta.url), 'utf8');
const status = (fields = {}) => ({current: '0.2.1', latest: null, available: false, mode: 'manual', state: 'idle', error: null, ...fields});
const available = (fields = {}) => status({latest: '0.3.0', available: true, ...fields});

test('update status accepts the exact schema with plain semver and freezes it', () => {
  const value = updateStatus({...available({mode: 'automatic'}), extra: 'ignored'});
  assert.deepEqual(value, available({mode: 'automatic'}));
  assert.ok(Object.isFrozen(value));
  assert.equal('extra' in value, false);
  for (const version of ['0.2.1', '10.20.30', '1.0.0-rc.1', '1.0.0-alpha.beta.1', '1.0.0+build.7', '1.0.0-0.3.7+sha.1']) {
    assert.equal(isPlainSemver(version), true, version);
  }
  for (const version of ['v0.2.1', '0.2', '01.2.3', '1.02.3', '1.2.3-01', '1.2.3-', '1.2.3+', ' 1.2.3', '1.2.3\n', '', 1, null,
    '1.2.3-' + 'a'.repeat(130)]) {
    assert.equal(isPlainSemver(version), false, String(version));
  }
});

test('update status refuses malformed or inconsistent responses instead of guessing', () => {
  for (const value of [null, undefined, [], 'idle', {}, status({current: 'v0.2.1'}), status({latest: 'v0.3.0'}),
    status({available: 'true'}), status({mode: 'nightly'}), status({mode: undefined}), status({mode_editable: 'true'}), status({state: 'done'}),
    status({error: 7}), {...status(), error: undefined}, status({available: true}), available({latest: '0.2.1'})]) {
    assert.throws(() => updateStatus(value), /could not be verified/);
  }
});

test('server error reports are trimmed, blank reports dropped and long reports capped', () => {
  assert.equal(updateStatus(status({state: 'failed', error: '  Installation failed.  '})).error, 'Installation failed.');
  assert.equal(updateStatus(status({error: '   '})).error, null);
  const long = updateStatus(status({state: 'failed', error: 'x'.repeat(ERROR_LIMIT + 50)})).error;
  assert.equal(long.length, ERROR_LIMIT + 1);
  assert.ok(long.endsWith('…'));
});

test('every mode may check; only manual and automatic may install, and only an available idle or failed status', () => {
  for (const mode of UPDATE_MODES) {
    for (const state of UPDATE_STATES) {
      for (const value of [status({mode, state}), available({mode, state})]) {
        const accepting = state === 'idle' || state === 'failed';
        assert.equal(canCheck(value), accepting, `${mode}/${state} check`);
        assert.equal(canInstall(value), accepting && value.available && mode !== 'disabled', `${mode}/${state} install`);
      }
    }
  }
  assert.equal(canCheck(null), false); assert.equal(canInstall(null), false);
  assert.equal(installBlocked(available({mode: 'disabled'})), 'disabled');
  assert.equal(installBlocked(status({mode: 'disabled'})), 'none');
  assert.equal(installBlocked(available({state: 'restart_required'})), 'restart');
  assert.equal(installBlocked(available({state: 'installing'})), 'busy');
  assert.equal(installBlocked(null), 'unknown');
});

test('restart_required blocks both check and install until the server restarts', () => {
  const restart = status({latest: '0.3.0', state: 'restart_required'});
  assert.equal(canCheck(restart), false); assert.equal(canInstall(restart), false);
  assert.throws(() => updateRequest('check', restart), /Restart the server/);
  assert.throws(() => updateRequest('install', restart), /Restart the server/);
  assert.match(updateSummary(restart).text, /0\.3\.0 is installed\. Restart the server/);
  assert.equal(updateSummary(restart).label, 'Restart required');
});

test('changing installation mode needs an idle or failed server, with an opt-out before restart', () => {
  for (const state of UPDATE_STATES) {
    for (const mode of UPDATE_MODES) {
      const snapshot = updateStatus(status({state, mode, mode_editable: true}));
      const accepting = state === 'idle' || state === 'failed';
      assert.equal(canChangeMode(snapshot), accepting);
      assert.equal(canChangeMode(status({mode, state})), false);
      assert.equal(canChangeMode(status({mode, state, mode_editable: false})), false);
      for (const next of [...UPDATE_MODES, undefined, 'typo']) {
        const request = () => updateRequest('set_mode', snapshot, next);
        const stop = state === 'restart_required' && next === 'disabled';
        if ((accepting || stop) && UPDATE_MODES.includes(next) && next !== mode) {
          assert.deepEqual(request(), {action: 'set_mode', mode: next, expected_mode: mode});
        } else assert.throws(request);
      }
    }
  }
  assert.equal(canChangeMode(null), false);
  assert.throws(() => updateRequest('set_mode', available(), 'disabled'));
  assert.throws(() => updateRequest('set_mode', available({mode_editable: false}), 'automatic'));
});

test('a suspended setting can be cleared without enabling installs or changing the active mode', async () => {
  const current = status({mode: 'disabled', mode_editable: false});
  const clear = {action: 'set_mode', mode: 'disabled', expected_mode: 'disabled'};
  for (const suspended_mode of ['manual', 'automatic']) {
    const saved = updateStatus({...current, suspended_mode});
    assert.equal(saved.suspended_mode, suspended_mode);
    assert.deepEqual(updateRequest('set_mode', saved, 'disabled'), clear);
    assert.throws(() => updateRequest('set_mode', saved, 'automatic'));
    assert.throws(() => updateRequest('set_mode', {...saved, state: 'checking'}, 'disabled'));
    const unchanged = await runUpdateAction({request: async () => saved}, 'set_mode', saved, 'disabled');
    assert.equal(unchanged.kind, 'failed');
    const removed = await runUpdateAction({request: async () => current}, 'set_mode', saved, 'disabled');
    assert.equal(removed.kind, 'done');
  }
  assert.throws(() => updateRequest('set_mode', current, 'disabled'));
  assert.throws(() => updateStatus({...current, suspended_mode: 'disabled'}));
  assert.throws(() => updateStatus({...current, suspended_mode: 'automatic', mode_editable: true}));
});

test('a directory sync warning allows an explicit retry and never claims a confirmed save', async () => {
  const initial = status({mode: 'automatic', mode_editable: true});
  const pending = status({mode: 'disabled', mode_editable: true, mode_sync_pending: true});
  let writes = 0;
  const deps = {request: async () => { writes++; return pending; }};
  const saved = await runUpdateAction(deps, 'set_mode', initial, 'disabled');
  assert.equal(saved.kind, 'done');
  assert.equal(saved.status.mode_sync_pending, true);
  assert.equal(actionNotice('set_mode', saved.status)[1], 'warning');
  assert.equal(writes, 1);
  assert.equal(updateRequest('set_mode', saved.status, 'disabled').expected_mode, 'disabled');
  assert.throws(() => updateRequest('set_mode', {...pending, state: 'installing'}, 'disabled'));
  assert.throws(() => updateStatus({...pending, mode_sync_pending: 'false'}));
  assert.throws(() => updateRequest('set_mode', {...pending, mode_sync_pending: false}, 'disabled'));
});

test('request bodies are exact; install names the reported release and disabled mode points to the host', () => {
  assert.deepEqual(updateRequest('check', status({mode: 'disabled'})), {action: 'check'});
  assert.deepEqual(updateRequest('check', status({state: 'failed'})), {action: 'check'});
  assert.deepEqual(updateRequest('install', available()), {action: 'install', version: '0.3.0'});
  assert.deepEqual(updateRequest('install', available({mode: 'automatic', latest: '1.0.0-rc.1'})), {action: 'install', version: '1.0.0-rc.1'});
  assert.throws(() => updateRequest('install', available({mode: 'disabled'})), /ccp-server update.*recreate the container/);
  assert.throws(() => updateRequest('install', status()), /No newer release/);
  assert.throws(() => updateRequest('check', status({state: 'checking'})), /Wait for the server/);
  assert.throws(() => updateRequest('check', null), /Read the server update status/);
  assert.throws(() => updateRequest('restart', available()), /Unknown update action/);
  const confirmation = installConfirmation(available());
  assert.equal(confirmation.confirm, 'Install 0.3.0');
  assert.match(confirmation.title, /0\.3\.0/);
  assert.match(confirmation.body, /keeps running 0\.2\.1 until you restart it.*never retried/);
});

test('polling runs only while checking or installing, backs off on failures and stops at the limit', () => {
  assert.equal(updateBusy(status({state: 'checking'})), true);
  assert.equal(updateBusy(status({state: 'installing'})), true);
  for (const state of ['idle', 'failed', 'restart_required']) assert.equal(pollDelay(status({state})), null, state);
  assert.equal(pollDelay(null), null);
  const busy = status({state: 'installing'});
  assert.equal(pollDelay(busy), POLL_INTERVAL_MS);
  assert.equal(pollDelay(busy, 1), POLL_INTERVAL_MS * 2);
  assert.ok(pollDelay(busy, POLL_FAILURE_LIMIT - 1) <= POLL_BACKOFF_MAX_MS);
  assert.equal(pollDelay(busy, POLL_FAILURE_LIMIT), null);
});

test('failure messages are specific and installs never invite a blind retry', () => {
  assert.match(updateFailure({status: 409}, 'install'), /update state changed/);
  assert.match(updateFailure({status: 404}, 'read'), /does not offer panel updates/);
  assert.match(updateFailure({status: 400}, 'check'), /refused/);
  const uncertain = updateFailure(new Error('No confirmed response. Check your connection; the request may have completed.'), 'install');
  assert.match(uncertain, /may have completed\. Installs are never retried\. Read the current status first\.$/);
  assert.doesNotMatch(updateFailure(new Error('Server unavailable.'), 'check'), /never retried/);
  assert.equal(updateFailure(undefined, 'read'), 'The update request failed.');
});

test('install asks first, a decline sends nothing, and a confirmed install is sent exactly once', async () => {
  const sent = [], asked = [];
  const deps = answer => ({
    confirm: async options => { asked.push(options); return answer; },
    request: async (path, body) => { sent.push({path, body}); return status({latest: '0.3.0', state: 'installing'}); },
  });
  assert.deepEqual(await runUpdateAction(deps(false), 'install', available()), {kind: 'declined'});
  assert.equal(sent.length, 0); assert.equal(asked.length, 1);
  const done = await runUpdateAction(deps(true), 'install', available());
  assert.equal(done.kind, 'done'); assert.equal(done.status.state, 'installing');
  assert.deepEqual(sent, [{path: UPDATES_PATH, body: {action: 'install', version: '0.3.0'}}]);
  await runUpdateAction(deps(true), 'check', status());
  assert.equal(asked.length, 2, 'a check needs no confirmation');
  assert.deepEqual(sent.at(-1), {path: UPDATES_PATH, body: {action: 'check'}});
  await assert.rejects(runUpdateAction(deps(true), 'install', available({mode: 'disabled'})), /Installs are disabled/);
  assert.equal(sent.length, 2); assert.equal(asked.length, 2);
});

test('a failed or unverifiable action returns a message and is not resent', async () => {
  let calls = 0;
  const failing = {confirm: async () => true, request: async () => { calls += 1; throw Object.assign(new Error('The server is unavailable. The request outcome may be unknown.'), {status: 503}); }};
  const failed = await runUpdateAction(failing, 'install', available());
  assert.equal(failed.kind, 'failed'); assert.match(failed.message, /outcome may be unknown.*never retried/); assert.equal(calls, 1);
  const garbled = {confirm: async () => true, request: async () => { calls += 1; return {state: 'idle'}; }};
  const unverified = await runUpdateAction(garbled, 'check', status());
  assert.equal(unverified.kind, 'failed'); assert.match(unverified.message, /could not be verified/); assert.equal(calls, 2);
});

test('summaries, acknowledgements and mode copy match each state', () => {
  assert.deepEqual(updateSummary(available()), {tone: 'warning', label: 'Update available', text: '0.3.0 is available.'});
  assert.equal(updateSummary(status()).label, 'Not checked');
  assert.equal(updateSummary(status({latest: '0.2.1'})).label, 'Up to date');
  assert.equal(updateSummary(status({state: 'checking'})).label, 'Checking');
  assert.match(updateSummary(status({latest: '0.3.0', state: 'installing'})).text, /Installing 0\.3\.0\. 0\.2\.1 keeps running/);
  assert.equal(updateSummary(status({state: 'failed', error: 'x'})).tone, 'destructive');
  assert.deepEqual(actionNotice('check', status({state: 'checking'})), ['Checking for updates.', 'info']);
  assert.deepEqual(actionNotice('install', status({latest: '0.3.0', state: 'installing'})), ['Installing 0.3.0.', 'info']);
  assert.deepEqual(actionNotice('check', available()), ['CCP server 0.3.0 is available.', 'success']);
  assert.deepEqual(actionNotice('check', status({latest: '0.2.1'})), ['This server is up to date.', 'success']);
  assert.deepEqual(actionNotice('check', status({latest: '0.2.0'})), ['No newer stable release is available.', 'success']);
  assert.equal(actionNotice('check', status({error: 'x'}))[1], 'warning');
  assert.equal(actionNotice('install', status({state: 'failed'}))[0], 'The install failed.');
  assert.deepEqual(Object.keys(MODE_DETAILS), [...UPDATE_MODES]);
  assert.match(MODE_DETAILS.automatic.detail, /startup and daily.*stable patches in this series automatically.*approve other compatible releases/);
  assert.equal(MODE_DETAILS.disabled.label, 'Check only');
  assert.match(MODE_DETAILS.disabled.detail, /Check for updates here and install them on the host/);
});

// ---- the real App and Updates.svelte callbacks ----
const PanelApp = await panelAppClass();
const instanceSession = () => ({instance_id: 'instance', csrf_token: 'csrf-updates', expires_at: 4102444800, identity: {
  key_id: 'key', key_name: 'Instance key', principal_id: 'admin', principal_name: 'Admin', scope: {kind: 'instance'}}});

function updatesHarness(t, replies) {
  const app = new PanelApp(), requests = [];
  app.session = instanceSession(); app.booted = true;
  runtime.confirmation = null; runtime.toasts.length = 0;
  const original = globalThis.fetch;
  t.after(() => { globalThis.fetch = original; });
  const reply = (ok, status, data) => ({ok, status, json: async () => ok ? {api_version: 1, data} : {api_version: 1, error: {code: 'test'}}});
  globalThis.fetch = async (path, options) => {
    if (path === '/api/v1/admin/session') return reply(true, 200, structuredClone(app.session));
    requests.push({path, method: options.method, body: options.body ?? null, csrf: options.headers?.['X-CCP-CSRF'] ?? null});
    if (path === '/api/v1/admin/workspaces/inspect') return reply(true, 200, {workspace: JSON.parse(options.body).workspace_id === 'w' ? {id: 'w', name: 'W', archived: false} : null, owner_id: null});
    if (path !== UPDATES_PATH) return reply(false, 404);
    const next = replies.shift();
    if (next === undefined) throw new Error('unexpected update request');
    return typeof next === 'number' ? reply(false, next) : reply(true, 200, next);
  };
  return {app, requests};
}

async function mountNotice(app) {
  return componentCallback('components/UpdateNotice.svelte', '  const app = mountedView(panelApp);', '\n  reloadView(', {
    panelApp: app, mountedView: target => target.forView(), document: {hidden: false},
    ReadTask, UPDATES_PATH, pollDelay, updateStatus, $state: value => value,
  }, 'load;');
}

test('the release notice reads only existing results, never checks or installs', async t => {
  const {app, requests} = updatesHarness(t, [available({mode: 'disabled'}), available({state: 'installing'}), 404]);
  const load = await mountNotice(app);
  await load();
  assert.equal(app.offeredUpdate, '0.3.0');
  await load();
  assert.equal(app.offeredUpdate, null);
  await load();
  assert.equal(app.serverUpdates, null);
  await load();
  assert.equal(app.locked, false);
  assert.deepEqual(requests.map(r => [r.path, r.method, r.body]), Array(3).fill([UPDATES_PATH, 'GET', null]));
});

test('notice discovery is silent for workspace sessions and defers to the updates page', async t => {
  const {app, requests} = updatesHarness(t, []);
  app.view = 'updates';
  await (await mountNotice(app))();
  app.view = 'overview';
  app.session.identity.scope = {kind: 'workspace', workspace_id: 'w', role: 'owner'};
  await (await mountNotice(app))();
  assert.deepEqual(requests, []);
  assert.equal(app.serverUpdates, null);
});

test('the notice re-arms a busy poll retired by a workspace switch', async t => {
  const {app} = updatesHarness(t, [available()]);
  app.view = 'overview';
  app.observeUpdate(updateStatus(status({state: 'checking'})));
  const effects = [], timers = [], tracked = new Set();
  const target = new Proxy(app.forView(), {
    get(view, key) { tracked.add(key); return view[key]; },
  });
  await componentCallback('components/UpdateNotice.svelte', '  const app = mountedView(panelApp);', '\n  function visibility', {
    panelApp: app, mountedView: () => target, document: {hidden: false}, reloadView() {},
    ReadTask, UPDATES_PATH, pollDelay, updateStatus, $state: value => value,
    $effect: effect => effects.push(effect), untrack: fn => fn(),
    setTimeout: (fn, delay) => timers.push({fn, delay}), clearTimeout() {},
  });
  const poll = effects.find(effect => { tracked.clear(); effect(); return timers.length > 0; });
  assert.ok(tracked.has('generation'), 'the polling effect must observe same-page workspace switches');
  const previous = Promise.withResolvers();
  const read = app.read.bind(app);
  app.read = (path, ...args) => path === UPDATES_PATH ? previous.promise : read(path, ...args);
  timers.shift().fn();
  await app.openWorkspace({id: 'w', name: 'W', archived: false}, 'overview');
  app.read = read;
  previous.resolve(status());
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(app.serverUpdates.state, 'checking');
  poll();
  assert.equal(timers[0].delay, POLL_INTERVAL_MS);
  timers.shift().fn();
  await new Promise(resolve => setImmediate(resolve));
  assert.equal(app.offeredUpdate, '0.3.0');
});

test('busy, failed, ahead, incompatible and retired releases cannot produce an offer', async t => {
  const {app} = updatesHarness(t, []);
  for (const snapshot of [status({current: '0.4.0', latest: '0.3.0'}), available({error: 'Manual upgrade required.'}),
    ...['checking', 'installing', 'failed', 'restart_required'].map(state => available({state}))]) {
    app.observeUpdate(updateStatus(snapshot));
    assert.equal(app.offeredUpdate, null);
  }
  const old = app.forView();
  old.observeUpdate(updateStatus(available()));
  assert.equal(app.offeredUpdate, '0.3.0');
  app.sessionEpoch++;
  old.observeUpdate(updateStatus(available({latest: '0.3.1'})));
  assert.equal(app.serverUpdates, null);
  assert.equal(app.offeredUpdate, null);
});

test('the update popup defers to editors, secret recovery and explicit confirmations', async () => {
  const notice = await read('components/UpdateNotice.svelte');
  for (const guard of ['app.dirty', 'app.pending', 'app.createdWorkspace', 'app.accessSecret', 'app.deletion', 'confirmState.current']) {
    assert.ok(notice.includes(guard), guard);
  }
  assert.match(notice, /release !== dismissed && app\.view !== 'updates'/);
  assert.match(notice, /app\.navigate\('updates'\)/);
  assert.doesNotMatch(notice, /\.request\(|runUpdateAction\(|\.wire\(/);
});

test('the update squid swims for a current offer or install and respects reduced motion', async () => {
  const card = 'views/updates/StatusCard.svelte';
  const swims = (status, stale = false) => componentCallback(card, '  const swim =', '\n</script>',
    {status, stale, $derived: value => value}, 'swim;');
  assert.equal(await swims(available()), true);
  assert.equal(await swims(status({state: 'installing'})), true);
  assert.equal(await swims(available(), true), false);
  assert.equal(await swims(status({state: 'installing'}), true), false);
  assert.equal(await swims(status()), false);
  assert.equal(await swims(available({error: 'Manual upgrade required.'})), false);
  for (const state of ['failed', 'checking', 'restart_required']) {
    assert.equal(await swims(available({state})), false);
  }
  assert.match(await read(card), /<PixelArt scene \{swim\}/);
  assert.match(await read('components/UpdateNotice.svelte'), /<PixelArt swim /);
  const art = await read('components/PixelArt.svelte');
  assert.match(art, /swim = false/);
  assert.match(art, /@media \(prefers-reduced-motion: no-preference\)\s*\{\s*\.swimmer \{ animation:/);
});

async function mountUpdates(app) {
  const timers = [];
  let effect = null, cleanup;
  const context = {
    panelApp: app, mountedView: target => target.forView(), reloadView: () => {}, onMount: () => {},
    ReadTask, UPDATES_PATH, actionNotice, pollDelay, runUpdateAction, updateFailure, updateStatus,
    $effect: fn => { effect = fn; },
    setTimeout: (fn, delay) => { timers.push({fn, delay, cleared: false}); return timers.length; },
    clearTimeout: id => { const timer = timers[id - 1]; if (timer) timer.cleared = true; },
  };
  const view = await componentCallback('views/Updates.svelte', '  const app = mountedView(panelApp);', '\n</script>', context,
    '({load, act, get status() { return status; }, get failures() { return failures; }, get failed() { return failed; }, get unconfirmed() { return unconfirmed; }})',
    'const $state = Object.assign(value => value, {raw: value => value});\n');
  /** Re-run the polling effect as Svelte would after its dependencies change. */
  view.settle = () => { cleanup?.(); cleanup = effect?.(); return timers.filter(timer => !timer.cleared).at(-1) ?? null; };
  view.timers = timers;
  return view;
}

/** Fire a pending poll timer, then let its read settle (the callback discards the promise). */
async function settled(timer) {
  timer.cleared = true; timer.fn();
  await new Promise(resolve => setImmediate(resolve));
}

test('Updates view: confirmed install is sent once with CSRF, then polls only while installing', async t => {
  const {app, requests} = updatesHarness(t, [available(), status({latest: '0.3.0', state: 'installing'}),
    status({latest: '0.3.0', state: 'installing'}), status({latest: '0.3.0', state: 'restart_required'})]);
  const view = await mountUpdates(app);
  await view.load();
  assert.equal(view.status.state, 'idle'); assert.equal(view.settle(), null, 'idle status must not poll');
  const acting = view.act('install');
  await new Promise(resolve => setImmediate(resolve));
  assert.match(runtime.confirmation.body, /0\.3\.0/);
  answerConfirmation(true); await acting;
  const posts = requests.filter(request => request.method === 'POST');
  assert.deepEqual(posts, [{path: UPDATES_PATH, method: 'POST', body: '{"action":"install","version":"0.3.0"}', csrf: 'csrf-updates'}]);
  assert.deepEqual(runtime.toasts.at(-1), {text: 'Installing 0.3.0.', tone: 'info'});
  let timer = view.settle();
  assert.equal(timer.delay, POLL_INTERVAL_MS);
  await settled(timer);
  assert.equal(view.status.state, 'installing');
  timer = view.settle(); assert.equal(timer.delay, POLL_INTERVAL_MS);
  await settled(timer);
  assert.equal(view.status.state, 'restart_required');
  assert.equal(view.settle(), null, 'restart_required must stop polling');
  assert.equal(requests.filter(request => request.method === 'POST').length, 1);
  assert.deepEqual(requests.map(request => request.method), ['GET', 'POST', 'GET', 'GET']);
});

test('Updates view: automatic needs confirmation, saves once, and changes the instance without installing', async t => {
  const before = available({mode_editable: true});
  const {app, requests} = updatesHarness(t, [before, {...before, mode: 'automatic'}]);
  const view = await mountUpdates(app);
  await view.load();
  for (const approve of [false, true]) {
    const editing = view.act('set_mode', 'automatic');
    await new Promise(resolve => setImmediate(resolve));
    assert.match(runtime.confirmation.body, /stable patches.*without asking/);
    assert.equal(requests.length, 1);
    answerConfirmation(approve);
    await editing;
    assert.equal(view.status.mode, approve ? 'automatic' : 'manual');
  }
  assert.equal(app.serverUpdates.mode, 'automatic');
  assert.equal(app.offeredUpdate, '0.3.0');
  assert.equal(requests.length, 2);
  assert.equal(requests[1].csrf, 'csrf-updates');
  assert.deepEqual(JSON.parse(requests[1].body), {action:'set_mode', mode:'automatic', expected_mode:'manual'});
  assert.equal(view.settle(), null);
});

test('Updates view: rejected, mismatched and competing mode changes read back without retrying', async t => {
  const initial = available({mode_editable:true});
  const actual = {...initial, mode:'automatic'};
  const {app, requests} = updatesHarness(t, [initial, 409, actual, 503, actual, initial, actual]);
  const view = await mountUpdates(app);
  await view.load();
  for (const problem of [/changed elsewhere/, /confirm the mode/, /confirm the mode/]) {
    await view.act('set_mode', 'disabled');
    assert.match(view.unconfirmed, problem);
    assert.equal(view.status.mode, 'automatic');
    assert.equal(app.serverUpdates.mode, 'automatic');
    assert.equal(runtime.confirmation, null);
  }
  assert.deepEqual(requests.map(r => r.method), ['GET','POST','GET','POST','GET','POST','GET']);
});

test('Updates view: an unverified read and a workspace key cannot change the mode', async t => {
  const {app, requests} = updatesHarness(t, [available({mode_editable:true}), 503]);
  const view = await mountUpdates(app);
  await view.load();
  await view.load();
  await view.act('set_mode', 'disabled');
  app.session = {...app.session, identity:{...app.session.identity, scope:{kind:'workspace',workspace_id:'w',role:'owner'}}};
  const scoped = await mountUpdates(app);
  await scoped.act('set_mode', 'manual');
  assert.deepEqual(requests.map(r => r.method), ['GET','GET']);
});

test('Updates view: a declined install sends nothing', async t => {
  const {app, requests} = updatesHarness(t, [available()]);
  const view = await mountUpdates(app);
  await view.load();
  const acting = view.act('install');
  await new Promise(resolve => setImmediate(resolve));
  answerConfirmation(false); await acting;
  assert.deepEqual(requests.map(request => request.method), ['GET']);
  assert.equal(view.status.state, 'idle');
});

test('Updates view: a failed install re-reads status instead of resending', async t => {
  const {app, requests} = updatesHarness(t, [available(), 503, status({latest: '0.3.0', state: 'installing'})]);
  const view = await mountUpdates(app);
  await view.load();
  const acting = view.act('install');
  await new Promise(resolve => setImmediate(resolve));
  answerConfirmation(true); await acting;
  assert.deepEqual(requests.map(request => request.method), ['GET', 'POST', 'GET']);
  assert.match(view.unconfirmed, /never retried/);
  assert.equal(view.status.state, 'installing', 'the follow-up read shows what the server actually did');
  assert.equal(app.locked, false);
});

test('Updates view: a check polls while checking; failed polls back off and then stop', async t => {
  const {app, requests} = updatesHarness(t, [status(), status({state: 'checking'}), 503, 503, 503, 503]);
  const view = await mountUpdates(app);
  await view.load();
  await view.act('check');
  assert.deepEqual(JSON.parse(requests.at(-1).body), {action: 'check'});
  const delays = [];
  for (let timer = view.settle(); timer; timer = view.settle()) { delays.push(timer.delay); await settled(timer); }
  assert.deepEqual(delays, [0, 1, 2, 3].map(failures => pollDelay(status({state: 'checking'}), failures)));
  assert.equal(view.failures, POLL_FAILURE_LIMIT);
  assert.match(view.failed, /unavailable/);
  assert.equal(view.status.state, 'checking', 'the last verified status stays visible');
  assert.equal(app.locked, false);
});

test('Updates view: a confirmed action clears an earlier read failure', async t => {
  const {app} = updatesHarness(t, [status(), 503, status({state: 'checking'})]);
  const view = await mountUpdates(app);
  await view.load();
  await view.load();
  assert.match(view.failed, /unavailable/); assert.equal(view.failures, 1); assert.equal(view.status.state, 'idle');
  await view.act('check');
  assert.equal(view.failed, ''); assert.equal(view.failures, 0); assert.equal(view.status.state, 'checking');
});

test('Updates view: disabled mode checks but never sends or confirms an install', async t => {
  const {app, requests} = updatesHarness(t, [available({mode: 'disabled'}), status({mode: 'disabled', state: 'checking'})]);
  const view = await mountUpdates(app);
  await view.load();
  await assert.rejects(view.act('install'), /Installs are disabled/);
  assert.equal(runtime.confirmation, null);
  await view.act('check');
  assert.deepEqual(requests.map(request => request.body), [null, '{"action":"check"}']);
});

test('Updates view: restart_required sends neither a check nor an install', async t => {
  const {app, requests} = updatesHarness(t, [status({latest: '0.3.0', state: 'restart_required'})]);
  const view = await mountUpdates(app);
  await view.load();
  await assert.rejects(view.act('check'), /Restart the server/);
  await assert.rejects(view.act('install'), /Restart the server/);
  assert.equal(view.settle(), null);
  assert.deepEqual(requests.map(request => request.method), ['GET']);
});

test('Updates view: a workspace-scoped key never reads update status', async t => {
  const {app, requests} = updatesHarness(t, []);
  app.session = {...instanceSession(), identity: {...instanceSession().identity, scope: {kind: 'workspace', workspace_id: 'w', role: 'owner'}}};
  const view = await mountUpdates(app);
  await view.load();
  assert.equal(view.status, null); assert.deepEqual(requests, []);
});

test('updates is an instance view: no workspace inspection on entry, and opening a workspace leaves it', async t => {
  assert.deepEqual([...INSTANCE_VIEWS], ['workspaces', 'global-guidance', 'updates', 'server']);
  assert.equal(isInstanceView('server'), true);
  assert.equal(isInstanceView('updates'), true); assert.equal(isInstanceView('settings'), false);
  const {app, requests} = updatesHarness(t, []);
  app.workspace = {id: 'w', name: 'W', archived: false}; app.view = 'overview';
  await app.navigate('updates');
  assert.equal(app.view, 'updates'); assert.deepEqual(requests, []);
  await app.openWorkspace({id: 'w', name: 'W', archived: false});
  assert.equal(app.view, 'overview');
  assert.deepEqual(requests.map(request => request.path), ['/api/v1/admin/workspaces/inspect']);
});

test('[source] updates are routed without a workspace and offered only to instance keys', async () => {
  const [appSvelte, sidebar, noWorkspace, header, updates, card] = await Promise.all(['App.svelte', 'components/AppSidebar.svelte',
    'views/NoWorkspace.svelte', 'components/SiteHeader.svelte', 'views/Updates.svelte', 'views/updates/StatusCard.svelte'].map(read));
  const routed = appSvelte.indexOf("{:else if app.view === 'updates'}<Updates />");
  assert.ok(routed > 0 && routed < appSvelte.indexOf('{:else if !app.workspace}<NoWorkspace />'), 'updates must render without a workspace');
  assert.match(sidebar, /\{#if app\.instanceScope && \(app\.serverUpdates \|\| app\.view === 'updates'\)\}\s*\{@render destination\('updates', 'Server updates'/);
  assert.match(sidebar, /aria-current=\{app\.view === view \? 'page' : undefined\} onclick=\{\(\) => go\(view\)\}/);
  assert.match(noWorkspace, /\{#if app\.instanceScope && app\.serverUpdates\}\s*<Button[^>]*onclick=\{\(\) => go\('updates'\)\}/);
  assert.match(updates, /title="Server updates"/);
  assert.match(header, /const current = \$derived\(isInstanceView\(app\.view\) \? null : app\.workspace\)/);
  assert.match(updates, /reloadView\(app, load\);\s*onMount\(\(\) => \{ void load\(\); \}\);/);
  assert.match(updates, /\{#if !app\.instanceScope\}/);
  assert.match(card, /\{#if canInstall\(status\)\}\s*<Button/);
  assert.match(card, /disabled=\{!canCheck\(status\)/);
  assert.match(card, /\{#if ahead\}[\s\S]*\{:else\}\s*<ArrowRight/);
  assert.match(card, /ahead \? 'Latest stable'/);
  assert.match(card, /\{#if blocked === 'disabled' && status\.mode_editable\}[\s\S]*Manual[\s\S]*\{:else if blocked === 'disabled'\}[\s\S]*command="ccp-server update"/);
});

test('[source] client guidance separates the standalone CLI from managed installs', async () => {
  const clients = await read('views/updates/ClientCard.svelte');
  assert.match(clients, /command="ccp update"/);
  assert.match(clients, /command=\{'ccp-managed --store "\$STORE" update'\}/);
  assert.match(clients, /Only for a standalone CLI install\./);
  assert.match(clients, /Do not run <code[^>]*>ccp update<\/code> here/);
  assert.match(clients, /Activate the bootstrap environment[\s\S]*Set <code[^>]*>STORE<\/code>[\s\S]*ccp-managed --store/);
  const modes = await read('views/updates/ModeCard.svelte');
  assert.doesNotMatch(modes, /CCP_SERVER_UPDATES|Change mode on the host/);
  assert.match(modes, /\{#if status\.mode_editable\}[\s\S]*aria-pressed=\{option === status\.mode\}/);
  assert.match(modes, /busy \|\| stale \|\| !\(canChangeMode\(status\) \|\| \(option === 'disabled' && canStopUpdates\(status\)\)\)/);
  assert.match(modes, /status\.suspended_mode && canStopUpdates\(status\)[\s\S]*Clear saved mode/);
  assert.match(modes, /status\.mode_sync_pending[\s\S]*canResaveMode\(status\)[\s\S]*Retry save/);
  assert.match(modes, /!blocked && option !== status\.mode\) onmode\(option\)/);
  assert.match(modes, /MODE_DETAILS\[status\.mode\]\.detail/);
  assert.doesNotMatch(modes, /Current mode|<Check\b/);
  assert.match(modes, /status\.mode_editable === false[\s\S]*updated on the host/);
  assert.match(await read('views/Updates.svelte'), /act\('set_mode', mode\)/);
});

test('Updates view: a slow status read cannot undo a queued check', async t => {
  const {app} = updatesHarness(t, [status(), status({state: 'checking'})]);
  const view = await mountUpdates(app);
  await view.load();
  const pending = Promise.withResolvers();
  const read = app.read.bind(app);
  app.read = (path, ...args) => path === UPDATES_PATH ? pending.promise : read(path, ...args);
  const old = view.load();
  await view.act('check');
  pending.resolve(status());
  await old;
  assert.equal(view.status.state, 'checking');
  assert.equal(view.settle().delay, POLL_INTERVAL_MS);
});

test('Updates view: a read finishing after a workspace switch has no effects', async t => {
  const {app} = updatesHarness(t, [status()]);
  const view = await mountUpdates(app);
  await view.load();
  const pending = Promise.withResolvers();
  const read = app.read.bind(app);
  app.read = (path, ...args) => path === UPDATES_PATH ? pending.promise : read(path, ...args);
  const old = view.load();
  await app.openWorkspace({id: 'w', name: 'W', archived: false}, 'overview');
  pending.resolve(available());
  await old;
  assert.equal(app.view, 'overview');
  assert.equal(view.status.latest, null);
  assert.equal(view.settle(), null);
});

test('refreshing the instance update view does not inspect a selected workspace', async t => {
  const {app, requests} = updatesHarness(t, []);
  app.workspace = {id:'w', name:'W', archived:false};
  app.view = 'updates';
  let refreshes = 0;
  app.registerReload(async () => { refreshes += 1; });
  await app.refreshView();
  assert.equal(refreshes, 1);
  assert.deepEqual(requests, []);
});

test('upgrade guidance distinguishes incompatible versions and external replacements', () => {
  const manual = status({latest:'0.3.0', error:'Manual upgrade required.'});
  assert.equal(updateSummary(manual).label, 'Manual upgrade required');
  assert.equal(canInstall(manual), false);
  assert.match(updateSummary(status({state:'restart_required'})).text, /changed on disk/);
});

test('temporary discovery failure backs off, stops and allows normal polling on recovery', () => {
  assert.deepEqual([1,2,3,4,5].map(attempt => pollDelay(null, attempt, true)), [4000,8000,15000,null,null]);
  assert.equal(pollDelay(null, 1, false), null);
  assert.equal(pollDelay(null, 0, true), null);
  assert.equal(pollDelay(status({state: 'checking'})), 2000);
  assert.equal(pollDelay(status()), null);
});
