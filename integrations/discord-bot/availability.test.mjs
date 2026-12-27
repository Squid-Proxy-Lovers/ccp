// SPDX-License-Identifier: AGPL-3.0-or-later

import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import test from 'node:test';
import { readSummary } from './ccp.mjs';
import { byName, seconds } from './config.mjs';
import { content, denied, event, id, setup } from './fixtures.mjs';

test('the wrong code and loss of access during proof cannot verify the pending link', async t => {
  const f = await setup(t);
  const target = byName(f.dir, f.route.name);
  const code = f.operator.start(target, seconds() + 60);
  const wrong = (code[0] === 'a' ? 'b' : 'a') + code.slice(1);
  denied(await f.send(event(f.route, 'ccp-link', wrong)));
  assert.equal(f.calls.length, 0);
  f.change = ({ health, res }) => { if (!health) res.statusCode = 401; };
  denied(await f.send(event(f.route, 'ccp-link', code)));
  assert.equal(f.calls.length, 2);
  assert.throws(() => f.operator.confirm(target, code, seconds() + 60));
});

test('failed instance preflight or TLS never receives a bearer request', async t => {
  const f = await setup(t);
  await f.approve();
  f.calls.length = 0;
  for (const change of [
    ({ data }) => { data.instance_id = randomUUID(); },
    ({ res }) => { res.statusCode = 503; },
    ({ res }) => { res.statusCode = 307; res.setHeader('location', '/private'); },
  ]) {
    f.change = change;
    denied(await f.send(event(f.route)));
  }
  assert.deepEqual(f.calls, Array(3).fill('/api/v1/health'));
  const target = byName(f.dir, f.route.name);
  await assert.rejects(readSummary({ ...target, ca: 'not a trusted certificate' }));
  assert.equal(f.calls.length, 3);
});

test('revocation, changed permissions, archive and outage never return cached counts or errors', async t => {
  const f = await setup(t);
  await f.approve();
  assert.match(content(await f.send(event(f.route, 'ccp-summary'))), /Books: 3/);
  for (const status of [401, 403, 404, 503]) {
    f.change = ({ health, res }) => {
      if (health) return;
      res.writeHead(status);
      res.end('private error @everyone');
      return true;
    };
    denied(await f.send(event(f.route, 'ccp-summary')));
  }
  assert.equal(f.calls.length, 16);
});

test('mismatched, expired, large or non-numeric CCP responses fail closed', async t => {
  const f = await setup(t);
  await f.approve();
  for (const change of [
    ({ data }) => { data.workspace_id = randomUUID(); },
    ({ data }) => { data.expires_at = seconds() - 1; },
    ({ data }) => { data.entries = '@everyone'; },
    ({ data }) => { data.books = Number.MAX_SAFE_INTEGER + 1; },
    ({ data }) => { data.extra = 'z'.repeat(5000); },
  ]) {
    f.change = args => { if (!args.health) change(args); };
    denied(await f.send(event(f.route, 'ccp-summary')));
  }
  assert.equal(f.calls.length, 16);
});

test('disconnect and stalled HTTPS read are bounded and consume the interaction', async t => {
  const f = await setup(t);
  await f.approve();
  f.change = ({ health, res }) => {
    if (!health) {
      res.destroy();
      return true;
    }
  };
  denied(await f.send(event(f.route)));
  f.change = () => true;
  const request = event(f.route, 'ccp-summary');
  const start = performance.now();
  denied(await f.send(request));
  assert.ok(performance.now() - start < 3000);
  assert.equal((await f.send(request)).status, 409);
  assert.equal(f.calls.length, 9);
});

test('key and allowlist changes during a read are checked again before replying', async t => {
  const f = await setup(t);
  await f.approve();
  f.change = ({ health }) => {
    if (!health) writeFileSync(join(f.dir, 'config.json'), JSON.stringify({ ...f.cfg, links: [] }));
  };
  denied(await f.send(event(f.route)));
  f.save();
  f.change = ({ health }) => { if (!health) f.rotate(f.route); };
  denied(await f.send(event(f.route)));
  assert.equal(f.calls.length, 10);
});

test('rolling per-user and workspace limits survive separate connections and remember denied IDs', async t => {
  const f = await setup(t);
  await f.approve();
  for (let i = 0; i < 5; i++) assert.match(content(await f.send(event(f.route))), /active/);
  const limited = event(f.route);
  denied(await f.send(limited));
  assert.equal(f.calls.length, 16);
  const now = seconds() + 61;
  assert.equal(f.operator.admit(limited.id, f.route, now), 'rejected');
  for (let i = 0; i < 30; i++) {
    assert.equal(f.operator.admit(id(), { ...f.route, user_id: id() }, now), 'accepted');
  }
  assert.equal(f.operator.admit(id(), f.route, now), 'limited');
  assert.equal(f.operator.admit(id(), f.route, now + 61), 'accepted');
});
