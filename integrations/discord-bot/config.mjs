// SPDX-License-Identifier: AGPL-3.0-or-later

import { createHash } from 'node:crypto';
import { closeSync, constants, fstatSync, lstatSync, openSync, readFileSync } from 'node:fs';
import { isAbsolute, join } from 'node:path';

export function requireValid(ok) {
  if (!ok) throw new Error('Request unavailable');
}

export const seconds = () => Math.floor(Date.now() / 1000);
export const digest = value => createHash('sha256').update(value).digest('hex');

export function snowflake(value) {
  return typeof value === 'string' && /^[1-9]\d{0,19}$/.test(value)
    && BigInt(value) <= 0xffff_ffff_ffff_ffffn;
}

function uuid(value) {
  return typeof value === 'string'
    && /^[a-f0-9]{8}-(?:[a-f0-9]{4}-){3}[a-f0-9]{12}$/.test(value);
}

function privateOwner(stat) {
  requireValid(stat.uid === process.getuid() && (stat.mode & 0o077) === 0);
}

function directory(dir) {
  requireValid(isAbsolute(dir));
  const stat = lstatSync(dir);
  privateOwner(stat);
  requireValid(stat.isDirectory());
}

function readPrivate(dir, file, maxBytes) {
  const fd = openSync(join(dir, file), constants.O_RDONLY | constants.O_NOFOLLOW | constants.O_NONBLOCK);
  try {
    const stat = fstatSync(fd);
    privateOwner(stat);
    requireValid(stat.isFile() && stat.nlink === 1 && stat.size > 0 && stat.size <= maxBytes);
    return new TextDecoder('utf-8', { fatal: true }).decode(readFileSync(fd));
  } finally {
    closeSync(fd);
  }
}

export function stateFile(dir) {
  directory(dir);
  const path = join(dir, 'bot.sqlite3');
  const file = lstatSync(path, { throwIfNoEntry: false });
  if (file) {
    privateOwner(file);
    requireValid(file.isFile() && file.nlink === 1);
  }
  return path;
}

function fields(object, expected) {
  const names = expected.split(' ');
  requireValid(Object.keys(object).length === names.length && names.every(name => Object.hasOwn(object, name)));
}

// One explicit tuple per route. No default workspace or anonymous credential.
export function configuration(dir) {
  directory(dir);
  const cfg = JSON.parse(readPrivate(dir, 'config.json', 128 * 1024));
  fields(cfg, 'application_id instance_id links origin public_key');
  const origin = new URL(cfg.origin);
  requireValid(origin.protocol === 'https:' && origin.origin === cfg.origin);
  requireValid(snowflake(cfg.application_id) && uuid(cfg.instance_id));
  requireValid(typeof cfg.public_key === 'string' && /^[a-fA-F0-9]{64}$/.test(cfg.public_key));
  requireValid(Array.isArray(cfg.links) && cfg.links.length <= 256);
  const unique = new Set();
  const bindings = new Map();
  function bind(id, value) {
    if (bindings.has(id)) requireValid(bindings.get(id) === value);
    bindings.set(id, value);
  }
  for (const link of cfg.links) {
    fields(link, 'channel_id guild_id key_id name owner_id principal_id user_id workspace_id');
    const { name, channel_id, guild_id, user_id, workspace_id, principal_id, owner_id, key_id } = link;
    requireValid(typeof name === 'string' && /^[a-z][a-z0-9_-]{0,47}$/.test(name));
    requireValid([channel_id, guild_id, user_id].every(snowflake));
    requireValid([workspace_id, principal_id, owner_id, key_id].every(uuid));
    for (const id of ['name/' + name, 'key/' + key_id, [guild_id, channel_id, user_id].join('/')]) {
      requireValid(!unique.has(id));
      unique.add(id);
    }
    bind(channel_id, guild_id + '/' + workspace_id);
    bind(workspace_id + '/' + principal_id, user_id);
    bind(user_id + '/' + workspace_id, principal_id);
  }
  return cfg;
}

// Only read the selected credential. Changing any binding, key, CA or origin
// invalidates the approval even if a local alias was reused.
export function target(dir, cfg, link) {
  const { application_id, public_key, origin, instance_id } = cfg;
  const { name, guild_id, channel_id, user_id, workspace_id, principal_id, owner_id, key_id } = link;
  const body = { instance_id, workspace_id, principal_id, owner_id, key_id };
  const ca = readPrivate(dir, 'ca.pem', 16384);
  const key = readPrivate(dir, name + '.key', 128).replace(/\r?\n$/, '');
  requireValid(/^ccp_admin_[0-9a-f]{64}$/.test(key));
  const binding = digest(JSON.stringify([
    application_id, public_key, origin, body, name, guild_id, channel_id, user_id, ca, key,
  ]));
  return { name, origin, body, ca, key, binding };
}

export function byName(dir, name) {
  const cfg = configuration(dir);
  return target(dir, cfg, cfg.links.find(link => link.name === name));
}
