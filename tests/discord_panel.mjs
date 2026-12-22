// SPDX-License-Identifier: AGPL-3.0-or-later
import test from 'node:test';
import assert from 'node:assert/strict';
import {editor, selection, readRoutes, validWebhook} from '../crates/server/web/src/views/settings/discord.ts';

const route = {
  channel_id: '123456789123456789',
  revision: '10000000-0000-4000-8000-000000000001',
  events: {enrollment: true, work: false, guidance: false, update: false},
  enabled: true, include_panel: true, status: 'delivered', status_at: 123, next_at: 126, pending: 0,
};

test('Discord form defaults to tests only and never copies secrets into editable settings', () => {
  assert.equal(selection(editor().events), 'Test messages only');
  assert.equal(editor().include_panel, false);
  const next = editor({...route, webhook_url: 'discard-me'});
  assert.equal(next.channel_id, route.channel_id);
  assert.equal(next.revision, route.revision);
  assert.ok(!('webhook_url' in next));
  next.events.work = true;
  assert.equal(selection(next.events), 'Client enrollment · Reported work changes');
  assert.equal(selection(route.events), 'Client enrollment');
});

test('Discord settings require matching scope, unique channels, known statuses and complete consent flags', () => {
  const validate = (...routes) => readRoutes({workspace_id: 'a', routes}, 'a');
  assert.deepEqual(validate(route), [route]);
  assert.throws(() => readRoutes({workspace_id: 'b', routes: [route]}, 'a'));
  assert.throws(() => validate(route, route));
  for (const change of [{channel_id: 1234}, {events: {}}, {include_panel: 'true'}, {status: 'unexpected'},
    {pending: -1}, {status: 'constructor'}, {revision: 'invalid'}]) {
    assert.throws(() => validate({...route, ...change}));
  }
});

test('Discord form checks the raw URL before submit without normalizing alternative paths', () => {
  const url = 'https://discord.com/api/webhooks/100000000000000001/' + 'x'.repeat(64);
  assert.ok(validWebhook(url));
  assert.ok(validWebhook(url.replace('/api/', '/api/v10/')));
  for (const invalid of [url + '?thread_id=12', url.replace('/api/', '/../api/'), url.replace('https:', 'http:'),
    url.replace('discord.com', 'discord.com@another.example'), url.replace('100000000000000001', '18446744073709551616')]) {
    assert.equal(validWebhook(invalid), false);
  }
});
