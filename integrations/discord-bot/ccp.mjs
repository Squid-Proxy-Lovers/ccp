// SPDX-License-Identifier: AGPL-3.0-or-later

import { request } from 'node:https';
import { byName, requireValid, seconds } from './config.mjs';

async function json(target, signal, authenticated) {
  const path = authenticated ? '/api/v1/admin/workspaces/read-summary' : '/api/v1/health';
  const payload = authenticated ? JSON.stringify(target.body) : undefined;
  const headers = authenticated ? {
    authorization: 'Bearer ' + target.key,
    'content-type': 'application/json',
    'content-length': Buffer.byteLength(payload),
  } : {};
  // A direct connection using only the operator's CA. No redirect, proxy,
  // retry, cookie jar or caller-controlled URL components.
  const response = await new Promise((resolve, reject) => {
    const req = request(target.origin + path, {
      agent: false, ca: target.ca, rejectUnauthorized: true, signal,
      headers, method: authenticated ? 'POST' : 'GET',
    }, resolve);
    req.once('error', reject);
    req.end(payload);
  });
  try {
    requireValid(response.statusCode === 200 && response.headers['content-type'] === 'application/json');
    const chunks = [];
    let size = 0;
    for await (const chunk of response) {
      size += chunk.length;
      requireValid(size <= 4096);
      chunks.push(chunk);
    }
    const result = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(Buffer.concat(chunks)));
    requireValid(result.api_version === 1 && result.data.instance_id === target.body.instance_id);
    return result.data;
  } finally {
    response.destroy();
  }
}

export async function readSummary(target, signal = AbortSignal.timeout(2000)) {
  // Check the server identity before disclosing even a read-only credential.
  await json(target, signal, false);
  const data = await json(target, signal, true);
  requireValid(data.workspace_id === target.body.workspace_id);
  requireValid(Number.isSafeInteger(data.expires_at) && data.expires_at > seconds());
  for (const value of [data.shelves, data.books, data.entries, data.archived_entries]) {
    requireValid(Number.isSafeInteger(value) && value >= 0);
  }
  return data;
}

// Re-read the allowlist and credential after network I/O, before publishing
// a proof, approval or response. Only the originally authorized tuple matches.
export async function current(dir, selected, signal) {
  const data = await readSummary(selected, signal);
  requireValid(byName(dir, selected.name).binding === selected.binding);
  return data;
}
