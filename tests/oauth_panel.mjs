// SPDX-License-Identifier: AGPL-3.0-or-later
import test from 'node:test';
import assert from 'node:assert/strict';
import {enabledProviders, oauthPath, providerDestination, reviewProvider, startProvider} from '../crates/server/web/src/lib/oauth.js';
import {edit, preview, roleIds, serialize, validate} from '../crates/server/web/src/views/identity/roles.ts';
import {verifySession} from '../crates/server/web/src/lib/sessionRequests.js';
import {panelAppClass, runtime} from './helpers/panelApp.mjs';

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

test('expired Discord sessions point back to Discord', async () => {
  const state = {session: {discord: {member: true}}, generation: 1, locked: false};
  let prompt;
  await assert.rejects(verifySession(state, {
    wire: async () => { throw Object.assign(new Error('Expired'), {status: 401}); },
    lock: text => { prompt = text; },
  }), /Expired/);
  assert.equal(prompt, 'Sign in with Discord to continue.');
});

test('keyless sign-out and rejected sign-in notices reflect the current account', async t => {
  const App = await panelAppClass();
  const app = new App();
  const session = {
    instance_id: 'one', csrf_token: 'proof', discord: {name: 'Member', member: true, avatar: false},
    identity: {scope: {kind: 'workspace', workspace_id: 'w', role: 'admin'}, principal_id: 'user', key_id: 'internal'},
  };
  const stubs = {
    location: {hash: '#oauth-login'}, history: {replaceState() {}}, window: {addEventListener() {}},
    fetch: async path => {
      if (path === oauthPath + 'finish') return Response.json({api_version: 1}, {status: 403});
      const data = path.endsWith('/logout') ? {signed_out: true} : session;
      return Response.json({api_version: 1, data});
    },
  };
  for (const [key, value] of Object.entries(stubs)) {
    const old = Object.getOwnPropertyDescriptor(globalThis, key);
    Object.defineProperty(globalThis, key, {configurable: true, value});
    t.after(() => { if (old) Object.defineProperty(globalThis, key, old); else delete globalThis[key]; });
  }
  runtime.toasts.length = 0;
  t.after(() => { runtime.toasts.length = 0; });
  await app.boot();
  assert.equal(app.session, null);
  assert.match(runtime.toasts.at(-1).text, /declined.*workspace owner/);
  app.loadWorkspaces = async () => {};
  await app.activate(session);
  assert.equal(runtime.toasts.length, 0);
  await app.signOut();
  assert.equal(app.session, null);
  assert.equal(runtime.toasts.at(-1).text, 'Signed out of CCP.');
});

test('role editor keeps large Discord IDs intact and rejects conflicting or malformed requirements', () => {
  const role = '1234567891234567890';
  const login = {mode:'any',require:[role],block:['303']};
  const saved = {login,instance:login,minutes:5,rules:[{actions:['publish_guidance'],condition:login}]};
  const draft = edit(saved);
  draft.login.require = '<@&' + role + '>';
  draft.rules[0].actions.push('create_shelf');
  assert.deepEqual(saved.rules[0].actions, ['publish_guidance']);
  const policy = serialize(draft);
  assert.deepEqual(policy.login,login);
  assert.equal(validate(policy,'9988'),'');
  for (const ids of ['303', '9988', '12.3', '0', '0101', '18446744073709551616', '222 222', 'Editor']) {
    draft.login.require = ids;
    assert.ok(validate(serialize(draft),'9988'));
  }
  assert.ok(validate({...policy,rules:[{condition:login,actions:[]}]},'9988'));
});

test('Discord preview checks global, instance and all matching action conditions independently', () => {
  const login = {mode:'any',require:['202','404'],block:['303']};
  const instance = {mode:'all',require:['202','505'],block:[]};
  const rules = [
    {actions:['publish_guidance','create_shelf'],condition:instance},
    {actions:['publish_guidance'],condition:{mode:'any',require:[],block:['202']}},
  ];
  const policy = {minutes:15,login,instance,rules};
  assert.equal(preview(policy,[]).login,false);
  assert.equal(preview(policy,roleIds('202 505,303')).instance,false);
  assert.deepEqual(preview(policy,roleIds('404')), {login:true,instance:false,denied:['publish_guidance','create_shelf']});
  assert.deepEqual(preview(policy,roleIds('202, 505')), {login:true,instance:true,denied:['publish_guidance']});
});

test('Discord connection test reports role eligibility without linking or elevating the session', async () => {
  for (const [workspace, instance, message] of [[false,false,'block sign-in'],[true,false,'workspace sign-in only'],[true,true,'both sign-in checks']]) {
    const requests = [], notices = [];
    await reviewProvider({
      async request(path) {
        requests.push(path);
        return {intent:'test',provider:'discord',workspace_access:workspace,instance_access:instance};
      },
      notice(message) { notices.push(message); },
    });
    assert.deepEqual(requests,[oauthPath + 'finish']);
    assert.ok(notices[0].includes(message));
  }
});
