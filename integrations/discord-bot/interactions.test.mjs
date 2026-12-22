// SPDX-License-Identifier: AGPL-3.0-or-later

import assert from 'node:assert/strict';
import { generateKeyPairSync, randomUUID } from 'node:crypto';
import { chmodSync, readFileSync, symlinkSync, unlinkSync } from 'node:fs';
import { join } from 'node:path';
import test from 'node:test';
import { link } from './bot.mjs';
import { byName, configuration, seconds } from './config.mjs';
import { candidate, content, denied, event, id, setup } from './fixtures.mjs';
import { State } from './state.mjs';

test('signed PING checks the exact original bytes, public key, timestamp, app and replay ID', async t => {
  const f = await setup(t);
  const ping = { id: id(), application_id: f.cfg.application_id, type: 1, version: 1 };
  for (const opts of [
    { body: JSON.stringify(ping) },
    { signer: generateKeyPairSync('ed25519').privateKey },
    { time: seconds() - 62 },
    { time: seconds() + 62 },
    { time: seconds() - 10, headers: { 'x-signature-timestamp': String(seconds()) } },
    { headers: { 'x-signature-ed25519': '' } },
    { headers: { 'x-signature-timestamp': 'not-a-time' } },
  ]) assert.equal((await f.send(ping, opts)).status, 401);
  assert.equal((await f.send({ ...ping, application_id: id() })).status, 400);
  assert.equal((await f.send(ping, { raw: '{' })).status, 400);
  assert.equal((await f.send(ping, { raw: 'x'.repeat(65537) })).status, 413);
  assert.deepEqual(await f.send(ping), { status: 200, body: { type: 1 } });
  assert.equal((await f.send(ping)).status, 409);
  assert.equal(f.calls.length, 0);
});

test('a configured member still needs live CCP, signed proof and explicit same-session approval', async t => {
  const f = await setup(t);
  const { dir, operator, route } = f;
  denied(await f.send(event(route)));
  assert.equal(f.calls.length, 0);
  let used;
  await link(dir, operator, route.name, async code => {
    used = code;
    denied(await f.send(event({ ...route, user_id: id() }, 'ccp-link', code)));
    denied(await f.send(event({ ...route, channel_id: id() }, 'ccp-link', code)));
    assert.equal(f.calls.length, 2);
    await f.prove(code);
    denied(await f.send(event(route, 'ccp-link', code)));
  }, async () => {
    denied(await f.send(event(route)));
    assert.equal(f.calls.length, 4);
    return true;
  });
  assert.equal(f.calls.length, 6);
  assert.throws(() => operator.confirm(byName(dir, route.name), used, seconds() + 60));
  assert.equal(content(await f.send(event(route))), 'CCP is reachable. Workspace active.');
  assert.equal(f.calls.length, 8);
  assert.equal(operator.unlink(route.name), true);
  denied(await f.send(event(route)));
  assert.equal(f.calls.length, 8);
});

test('cancellation, stale challenges, relinking and expiry leave no reusable proof', async t => {
  const f = await setup(t);
  const { dir, operator, route } = f;
  const selected = byName(dir, route.name);
  await assert.rejects(link(dir, operator, route.name, f.prove, () => false));
  denied(await f.send(event(route)));
  const expired = operator.start(selected, seconds() - 1);
  denied(await f.send(event(route, 'ccp-link', expired)));
  const old = operator.start(selected, seconds() + 60);
  const code = operator.start(selected, seconds() + 60);
  denied(await f.send(event(route, 'ccp-link', old)));
  await f.prove(code);
  assert.throws(() => operator.confirm(selected, old, seconds() + 60));
  operator.confirm(selected, code, seconds() + 60);
  operator.db.exec('UPDATE approvals SET expires=0');
  denied(await f.send(event(route)));
});

test('current access is mandatory before and after signed proof', async t => {
  const f = await setup(t);
  const refuse = ({ health, res }) => { if (!health) res.statusCode = 403; };
  f.change = refuse;
  await assert.rejects(f.approve());
  assert.equal(f.operator.lookup(byName(f.dir, f.route.name), 'pending'), undefined);
  f.change = undefined;
  await assert.rejects(link(f.dir, f.operator, f.route.name, f.prove, () => {
    f.change = refuse;
    return true;
  }));
  f.change = undefined;
  denied(await f.send(event(f.route)));
});

test('signed commands cannot route by channel membership, roles, DMs, options or other users', async t => {
  const f = await setup(t);
  await f.approve();
  const normal = event(f.route);
  const forged = await f.send(normal, { body: JSON.stringify({ ...normal, token: 'changed' }) });
  assert.equal(forged.status, 401);
  for (const override of [
    { context: 1, user: normal.member.user, member: undefined },
    { member: undefined }, { member: { user: { id: id() }, permissions: '8' } },
    { member: { user: { ...normal.member.user, bot: true } } },
    { authorizing_integration_owners: { 1: normal.member.user.id } },
    { data: { ...normal.data, name: 'ccp-edit' } },
    { data: { ...normal.data, type: 2 } },
    { data: { ...normal.data, guild_id: id() } },
    { data: { ...normal.data, options: [{ name: 'workspace', type: 3, value: randomUUID() }] } },
  ]) denied(await f.send({ ...event(f.route), ...override }));
  denied(await f.send(event({ ...f.route, guild_id: id() })));
  denied(await f.send(event({ ...f.route, channel_id: id() })));
  assert.equal(f.calls.length, 6);
});

test('approved routes get exact per-workspace counts and fresh independent reads', async t => {
  const a = candidate(), b = candidate('beta');
  const f = await setup(t, [a, b]);
  await f.approve(a);
  denied(await f.send(event(b, 'ccp-summary')));
  await f.approve(b);
  for (const [route, shelves] of [[a, 2], [b, 3]]) {
    const result = await f.send(event(route, 'ccp-summary'));
    assert.equal(content(result), `Active shelves: ${shelves} · Books: 3\nActive entries: 29 · Archived entries: 4`);
  }
  assert.equal(f.calls.length, 16);
});

test('replacement key and changed workspace invalidate approvals before contacting CCP', async t => {
  const a = candidate(), b = candidate('beta');
  const f = await setup(t, [a, b]);
  await f.approve(a);
  await f.approve(b);
  f.rotate(a);
  denied(await f.send(event(a)));
  f.cfg.links[1].workspace_id = randomUUID();
  f.save();
  denied(await f.send(event(b)));
  assert.equal(f.calls.length, 12);
});

test('one concurrent call wins, also after reopening, and unlink during a read withholds data', async t => {
  const f = await setup(t);
  await f.approve();
  const request = event(f.route, 'ccp-summary');
  const replies = await Promise.all([f.send(request), f.send(request)]);
  assert.deepEqual(replies.map(r => r.status).sort(), [200, 409]);
  const reopened = new State(f.dir);
  assert.equal(reopened.admit(request.id, f.route), 'rejected');
  reopened.close();
  assert.equal(f.calls.length, 8);
  f.change = ({ health }) => { if (!health) f.operator.unlink(f.route.name); };
  denied(await f.send(event(f.route, 'ccp-summary')));
  assert.equal(f.calls.length, 10);
});

test('ambiguous channels, shared keys, insecure access, symlinks and missing config fail closed', async t => {
  const f = await setup(t);
  await f.approve();
  const second = candidate('beta');
  for (const change of [
    { name: f.route.name }, { key_id: f.route.key_id },
    { channel_id: f.route.channel_id, user_id: id() },
    { name: '../outside' }, { user_id: 42 },
    { workspace_id: f.route.workspace_id, principal_id: f.route.principal_id, user_id: id() },
  ]) {
    f.cfg.links = [f.route, { ...second, ...change }];
    f.save();
    assert.throws(() => configuration(f.dir));
  }
  f.cfg.links = [f.route];
  f.save();
  const path = join(f.dir, f.route.name + '.key');
  chmodSync(path, 0o644);
  denied(await f.send(event(f.route)));
  unlinkSync(path);
  symlinkSync('ca.pem', path);
  assert.throws(() => byName(f.dir, f.route.name));
  unlinkSync(join(f.dir, 'config.json'));
  assert.equal((await f.send(event(f.route))).status, 400);
  assert.equal(f.calls.length, 6);
});

test('command definitions agree with the accepted surface', () => {
  const commands = JSON.parse(readFileSync(new URL('./commands.json', import.meta.url)));
  assert.deepEqual(commands.map(command => command.name), ['ccp-link', 'ccp-status', 'ccp-summary']);
  assert.deepEqual(commands.map(command => command.options?.length ?? 0), [1, 0, 0]);
  assert.equal(commands[0].options[0].name, 'code');
});

test('a link alias and a different route’s key ID occupy independent namespaces', async t => {
  const f = await setup(t);
  const keyId = 'abbcccdd-abc1-4042-8987-cc1c09f018cd';
  f.cfg.links = [{ ...f.route, key_id: keyId }, candidate(keyId)];
  f.save();
  assert.equal(configuration(f.dir).links.length, 2);
  f.cfg.links[1].key_id = keyId;
  f.save();
  assert.throws(() => configuration(f.dir));
});
