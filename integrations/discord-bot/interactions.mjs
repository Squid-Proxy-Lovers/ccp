// SPDX-License-Identifier: AGPL-3.0-or-later

import { createServer } from 'node:http';
import { verifyKey } from 'discord-interactions';
import { current } from './ccp.mjs';
import { configuration, digest, requireValid, seconds, snowflake, target } from './config.mjs';

const MAX_BODY = 64 * 1024;
const unavailable = 'CCP is unavailable for this request.';

function ephemeral(content) {
  return { type: 4, data: { content, flags: 64, allowed_mentions: { parse: [] } } };
}

function route(cfg, event) {
  const { guild_id, channel_id, member, data } = event;
  if (event.type !== 2 || event.context !== 0 || event.user !== undefined ||
      event.authorizing_integration_owners?.['0'] !== guild_id ||
      data?.type !== 1 || !snowflake(data.id) || data.guild_id !== guild_id ||
      !['ccp-link', 'ccp-status', 'ccp-summary'].includes(data.name) ||
      member?.user?.bot || member?.user?.system || member?.pending ||
      (event.channel && event.channel.id !== channel_id) ||
      (event.guild && event.guild.id !== guild_id)) return;
  return cfg.links.find(link => link.guild_id === guild_id
    && link.channel_id === channel_id && link.user_id === member?.user?.id);
}

async function command(dir, state, selected, data, signal) {
  const options = data.options === undefined ? [] : data.options;
  requireValid(Array.isArray(options));
  if (data.name === 'ccp-link') {
    const [code] = options;
    requireValid(options.length === 1 && code.name === 'code' && code.type === 3
      && typeof code.value === 'string' && /^[a-f0-9]{32}$/.test(code.value));
    requireValid(state.lookup(selected, 'pending') === digest(code.value));
    await current(dir, selected, signal);
    signal.throwIfAborted();
    state.prove(selected, code.value);
    return 'Discord verified. Finish approval in the local terminal.';
  }
  requireValid(options.length === 0);
  const approval = state.lookup(selected, 'approved');
  requireValid(approval);
  const summary = await current(dir, selected, signal);
  requireValid(state.lookup(selected, 'approved') === approval);
  signal.throwIfAborted();
  if (data.name === 'ccp-status') return 'CCP is reachable. Workspace active.';
  const { shelves, books, entries, archived_entries } = summary;
  return `Active shelves: ${shelves} · Books: ${books}\n`
    + `Active entries: ${entries} · Archived entries: ${archived_entries}`;
}

function reply(res, status, body) {
  res.writeHead(status, {
    'content-type': 'application/json', 'cache-control': 'no-store', connection: 'close',
  });
  res.end(JSON.stringify(body));
}

async function handle(req, res, dir, state, app) {
  const signal = AbortSignal.timeout(2200);
  if (req.method !== 'POST' || req.url !== '/interactions') return reply(res, 404);
  if (req.headers['content-encoding'] ||
      req.headers['content-type']?.split(';')[0].trim().toLowerCase() !== 'application/json') {
    return reply(res, 415);
  }
  const signature = req.headers['x-signature-ed25519'];
  const timestamp = req.headers['x-signature-timestamp'];
  if (!/^[0-9a-f]{128}$/i.test(signature) || !/^[1-9]\d{9}$/.test(timestamp)
      || Math.abs(seconds() - Number(timestamp)) > 60) return reply(res, 401);
  const chunks = [];
  let size = 0;
  if (Number(req.headers['content-length']) > MAX_BODY) return reply(res, 413);
  for await (const chunk of req) {
    size += chunk.length;
    if (size > MAX_BODY) return reply(res, 413);
    chunks.push(chunk);
  }
  const raw = Buffer.concat(chunks);
  if (!await verifyKey(raw, signature, timestamp, app.public_key)) return reply(res, 401);
  const event = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(raw));
  if (event?.application_id !== app.application_id || event.version !== 1 ||
      !snowflake(event.id) || signal.aborted) return reply(res, 400);
  const cfg = configuration(dir);
  requireValid(cfg.public_key === app.public_key && cfg.application_id === app.application_id);
  const link = route(cfg, event);
  const admission = state.admit(event.id, link);
  if (admission === 'rejected') return reply(res, 409);
  if (admission === 'limited') return reply(res, 200, ephemeral(unavailable));
  if (event.type === 1) return reply(res, 200, { type: 1 });
  if (event.type !== 2) return reply(res, 400);
  try {
    requireValid(link);
    const selected = target(dir, cfg, link);
    const content = await command(dir, state, selected, event.data, signal);
    reply(res, 200, ephemeral(content));
  } catch {
    // No reflection of user input, CCP errors, credentials or interaction tokens.
    reply(res, 200, ephemeral(unavailable));
  }
}

export function interactions(dir, state) {
  const { application_id, public_key } = configuration(dir);
  const app = { application_id, public_key };
  const server = createServer({
    maxHeaderSize: 16384, headersTimeout: 3000, requestTimeout: 3000,
    connectionsCheckingInterval: 1000,
  }, (req, res) => {
    handle(req, res, dir, state, app).catch(() => {
      if (!res.headersSent) reply(res, 400);
    });
  });
  server.maxConnections = 32;
  server.maxRequestsPerSocket = 1;
  server.on('clientError', (_error, socket) => socket.destroy());
  return server;
}
