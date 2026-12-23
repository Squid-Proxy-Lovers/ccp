// SPDX-License-Identifier: AGPL-3.0-or-later

import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { generateKeyPairSync, randomBytes, randomUUID, sign } from 'node:crypto';
import { once } from 'node:events';
import { chmodSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:https';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { link } from './bot.mjs';
import { seconds } from './config.mjs';
import { interactions } from './interactions.mjs';
import { State } from './state.mjs';

process.umask(0o077);

let sequence = 1310000000000000000n;
export const id = () => String(++sequence);
const app = id();
const guild = id();
const user = id();
const commandID = id();

export function candidate(name = 'alpha') {
  return {
    name, user_id: user, guild_id: guild, channel_id: id(), workspace_id: randomUUID(),
    principal_id: randomUUID(), owner_id: randomUUID(), key_id: randomUUID(),
  };
}

export function event(route, name = 'ccp-status', code) {
  const { guild_id, channel_id, user_id } = route;
  const options = code ? [{ type: 3, name: 'code', value: code }] : [];
  return {
    id: id(), version: 1, type: 2, application_id: app, token: 'private-interaction-token',
    context: 0, guild_id, channel_id, channel: { id: channel_id, type: 0 },
    authorizing_integration_owners: { 0: guild_id },
    member: {
      roles: [id()], permissions: '8', nick: 'private',
      user: { id: user_id, username: 'sample', global_name: '@everyone' },
    },
    data: { id: commandID, type: 1, guild_id, name, options },
  };
}

export function content(response) {
  assert.equal(response.status, 200);
  const text = response.body.data.content;
  assert.equal(typeof text, 'string');
  assert.ok(text.length < 200 && !/@|<|https?:|ccp_admin_|private|token|\d{17}/.test(text));
  assert.deepEqual(response.body, {
    type: 4, data: { content: text, flags: 64, allowed_mentions: { parse: [] } },
  });
  return text;
}

export function denied(response) {
  assert.equal(content(response), 'CCP is unavailable for this request.');
}

async function listen(t, server) {
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  t.after(() => {
    server.close();
    server.closeAllConnections();
  });
  return '127.0.0.1:' + server.address().port;
}

function fakeCCP(dir, cfg, keys, fixture) {
  const ca = join(dir, 'ca.pem');
  const key = join(dir, 'tls.key');
  execFileSync('openssl', ['req', '-x509', '-newkey', 'ec', '-pkeyopt',
    'ec_paramgen_curve:prime256v1', '-nodes', '-days', '1', '-subj', '/CN=localhost',
    '-addext', 'subjectAltName=IP:127.0.0.1', '-keyout', key, '-out', ca], { stdio: 'ignore' });
  return createServer({ key: readFileSync(key), cert: readFileSync(ca) }, async (req, res) => {
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    const raw = Buffer.concat(chunks).toString();
    const auth = req.headers.authorization;
    res.setHeader('content-type', 'application/json');
    const health = req.url === '/api/v1/health';
    fixture.calls.push(req.url);
    let data = { instance_id: cfg.instance_id };
    if (health) {
      assert.equal(req.method, 'GET');
      assert.ok(!raw && !auth);
    } else {
      assert.equal(req.method, 'POST');
      assert.equal(req.url, '/api/v1/admin/workspaces/read-summary');
      const body = JSON.parse(raw);
      const index = cfg.links.findIndex(r => r.key_id === body.key_id);
      const { name, workspace_id, principal_id, key_id, owner_id } = cfg.links[index];
      assert.ok(auth === 'Bearer ' + keys.get(name));
      assert.deepEqual(body, { instance_id: cfg.instance_id, workspace_id, principal_id, key_id, owner_id });
      data = {
        ...data, workspace_id, expires_at: seconds() + 3600,
        shelves: 2 + index, books: 3, entries: 29, archived_entries: 4,
        extra: '@everyone private-interaction-token <@123> https://example.invalid',
      };
    }
    if (fixture.change?.({ health, res, data })) return;
    res.end(JSON.stringify({ api_version: 1, data }));
  });
}

export async function setup(t, links = [candidate()]) {
  const dir = mkdtempSync(join(tmpdir(), 'ccp-discord-'));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const { privateKey, publicKey } = generateKeyPairSync('ed25519');
  const cfg = {
    application_id: app, instance_id: randomUUID(), links,
    public_key: Buffer.from(publicKey.export({ format: 'jwk' }).x, 'base64url').toString('hex'),
  };
  const save = () => writeFileSync(join(dir, 'config.json'), JSON.stringify(cfg));
  const keys = new Map();
  function rotate(route) {
    const value = 'ccp_admin_' + randomBytes(32).toString('hex');
    keys.set(route.name, value);
    writeFileSync(join(dir, route.name + '.key'), value + '\n');
  }
  links.forEach(rotate);
  const f = { dir, cfg, save, rotate, calls: [], route: links[0] };
  f.ccp = fakeCCP(dir, cfg, keys, f);
  cfg.origin = 'https://' + await listen(t, f.ccp);
  chmodSync(join(dir, 'ca.pem'), 0o600);
  save();
  const state = new State(dir);
  f.operator = new State(dir);
  t.after(() => { state.close(); f.operator.close(); });
  const url = 'http://' + await listen(t, interactions(dir, state)) + '/interactions';
  f.send = async (payload, opts = {}) => {
    const raw = opts.raw ?? JSON.stringify(payload, null, 2);
    const timestamp = String(opts.time ?? seconds());
    const signature = sign(null, Buffer.from(timestamp + raw), opts.signer ?? privateKey).toString('hex');
    const response = await fetch(url, {
      method: 'POST', redirect: 'error',
      headers: {
        'content-type': 'application/json; charset=utf-8',
        'x-signature-ed25519': signature, 'x-signature-timestamp': timestamp,
        ...opts.headers,
      },
      body: opts.body ?? raw,
    });
    const text = await response.text();
    assert.equal(response.headers.get('cache-control'), 'no-store');
    return { status: response.status, body: text ? JSON.parse(text) : null };
  };
  f.prove = async (code, route = f.route) => {
    const response = await f.send(event(route, 'ccp-link', code));
    assert.equal(content(response), 'Discord verified. Finish approval in the local terminal.');
  };
  f.approve = (route = f.route) => link(dir, f.operator, route.name, code => f.prove(code, route), () => true);
  return f;
}
