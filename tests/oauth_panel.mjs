// SPDX-License-Identifier: AGPL-3.0-or-later
import test from 'node:test';
import assert from 'node:assert/strict';
import {enabledProviders, oauthPath, providerDestination, reviewProvider, startProvider} from '../crates/server/web/src/lib/oauth.js';
import {panelAppClass} from './helpers/panelApp.mjs';

const origin = 'https://panel.example:8443';
const discord = 'https://discord.com/oauth2/authorize';
const slack = 'https://slack.com/openid/connect/authorize';
const destination = (endpoint, provider) => endpoint + '?redirect_uri=' + encodeURIComponent(origin + oauthPath + 'callback/' + provider);

test('provider discovery renders only supported enabled choices and checks the exact redirect on both sides', () => {
  assert.deepEqual(enabledProviders(null), []);
  assert.deepEqual(enabledProviders({providers: ['custom', 'slack', 'slack']}), ['slack']);
  assert.deepEqual(enabledProviders({providers: ['slack', 'discord']}), ['discord', 'slack']);
  for (const [provider, endpoint] of [['slack', slack], ['discord', discord]]) {
    const url = destination(endpoint, provider);
    assert.equal(providerDestination(provider, {url}, origin), url);
    for (const invalid of [url.replace('https:', 'http:'), url.replace('.com/', '.com.example/'),
      url.replace('https://', 'https://user@'), url + '#fragment', url + '&redirect_uri=other',
      destination(endpoint, 'other'), destination(endpoint + '/unexpected', provider), 'javascript:void(0)']) {
      assert.throws(() => providerDestination(provider, {url: invalid}, origin));
    }
  }
});

test('provider start respects kept work and separates anonymous from session-bound requests', async () => {
  const calls = [];
  const app = {
    request: (...args) => calls.push(['session', ...args]),
    wire: (...args) => calls.push(['anonymous', ...args]),
    effect() {}, // Simulate a retired view. No navigation in unit tests.
  };
  for (const flag of ['dirty', 'pending', 'deletion', 'hasUnsavedIdentityWork']) {
    await assert.rejects(startProvider({...app, [flag]: true}, 'slack', 'link'));
  }
  assert.deepEqual(calls, []);
  await startProvider(app, 'discord', 'login');
  await startProvider(app, 'slack', 'link');
  await startProvider(app, 'discord', 'test');
  assert.deepEqual(calls, [
    ['anonymous', oauthPath + 'start', JSON.stringify({provider: 'discord', intent: 'login'}), 'login'],
    ['session', oauthPath + 'start', {provider: 'slack', intent: 'link'}],
    ['session', oauthPath + 'start', {provider: 'discord', intent: 'test'}],
  ]);
});

test('a connection test or dismissed review cannot create a link and approval sends only the ticket', async () => {
  for (const [intent, approve] of [['test', true], ['link', false], ['link', true]]) {
    const calls = [], dialogs = [];
    const app = {
      session: {identity: {key_id: 'specific-key', key_name: 'Limited'}},
      async request(path, body) {
        calls.push([path, body]);
        return {intent, provider: 'slack', subject: 'U123', tenant: 'T456', ticket: 'one-use'};
      },
      async confirmAction(options) { dialogs.push(options); return approve; },
      notice() {},
    };
    await reviewProvider(app);
    const expected = [[oauthPath + 'finish', {}]];
    if (intent === 'link' && approve) expected.push([oauthPath + 'link', {ticket: 'one-use'}]);
    assert.deepEqual(calls, expected);
    assert.equal(dialogs.length, intent === 'test' ? 0 : 1);
    if (dialogs.length) assert.deepEqual(dialogs[0].details.map(detail => detail.value), ['U123', 'T456', 'Limited', 'specific-key']);
  }
});

test('the sign-in return removes the marker before exchange, then activates the existing key session', async t => {
  const App = await panelAppClass();
  const app = new App(), calls = [];
  const session = {instance_id: 'one', identity: {scope: {kind: 'instance'}, key_id: 'key', principal_id: 'admin'}, csrf_token: 'proof'};
  const stubs = {
    location: {hash: '#oauth-login'},
    history: {replaceState: (_state, _unused, path) => calls.push(path)},
    window: {addEventListener() {}},
    fetch: async (path, options) => {
      calls.push([path, options.method, options.headers['X-CCP-CSRF'], options.body, options.redirect]);
      const data = path.includes('/workspaces') ? {workspaces: [], next_cursor: null} : session;
      return Response.json({api_version: 1, data});
    },
  };
  for (const [key, value] of Object.entries(stubs)) {
    const old = Object.getOwnPropertyDescriptor(globalThis, key);
    Object.defineProperty(globalThis, key, {configurable: true, value});
    t.after(() => { if (old) Object.defineProperty(globalThis, key, old); else delete globalThis[key]; });
  }
  await app.boot();
  assert.deepEqual(calls.slice(0, 2), ['/admin', [oauthPath + 'finish', 'POST', 'login', '{}', 'error']]);
  assert.equal(app.session.identity.key_id, 'key');
  assert.equal(app.locked, false);
  app.workspace = {id: 'workspace', name: 'first'};
  const before = calls.length;
  await app.navigate('identity');
  assert.equal(app.view, 'identity');
  assert.equal(calls.length, before);
});
