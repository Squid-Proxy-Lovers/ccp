// SPDX-License-Identifier: AGPL-3.0-or-later

import { once } from 'node:events';
import { createInterface } from 'node:readline/promises';
import { setTimeout as delay } from 'node:timers/promises';
import { current } from './ccp.mjs';
import { byName, digest, requireValid } from './config.mjs';
import { interactions } from './interactions.mjs';
import { State } from './state.mjs';

// Only this local invocation can finalize its challenge. Never install a
// remotely callable approval route or store an admin key in the database.
export async function link(dir, state, name, showCode, approve) {
  const selected = byName(dir, name);
  const initial = await current(dir, selected);
  const code = state.start(selected, initial.expires_at);
  try {
    const signal = AbortSignal.timeout(180000);
    await showCode(code);
    while (state.lookup(selected, 'pending') === digest(code)) {
      await delay(250, undefined, { signal });
    }
    requireValid(state.lookup(selected, 'verified') === digest(code));
    requireValid(await approve(signal));
    const check = await current(dir, selected);
    state.confirm(selected, code, check.expires_at);
  } finally {
    state.cancel(name, code);
  }
}

async function main([action, dir, name, ...extra]) {
  process.umask(0o077);
  const validAction = action === 'serve' ? name === undefined : name && ['link', 'unlink'].includes(action);
  if (!dir || extra.length || !validAction) {
    console.error('Usage: node bot.mjs serve DIR | link DIR NAME | unlink DIR NAME');
    process.exitCode = 2;
    return;
  }
  const state = new State(dir);
  try {
    if (action === 'serve') {
      const server = interactions(dir, state);
      server.listen(8787, '127.0.0.1');
      await once(server, 'listening');
      console.log('Listening on 127.0.0.1:8787/interactions');
      await once(server, 'close');
    } else if (action === 'unlink') {
      console.log(state.unlink(name) ? 'Link removed.' : 'No link under that name.');
    } else {
      requireValid(process.stdin.isTTY && process.stdout.isTTY);
      await link(dir, state, name, code => {
        console.log('Within three minutes, use the configured Discord account and channel.');
        console.log('/ccp-link code:' + code);
      }, async signal => {
        const prompt = createInterface({ input: process.stdin, output: process.stdout });
        try {
          return await prompt.question('Discord verified. Type approve for ' + name + ' to link: ',
            { signal }) === 'approve';
        } finally {
          prompt.close();
        }
      });
      console.log('Link approved.');
    }
  } finally {
    state.close();
  }
}

if (import.meta.main) {
  main(process.argv.slice(2)).catch(() => {
    console.error('Operation failed. Check private files, permissions, CCP access and link expiry.');
    process.exitCode = 1;
  });
}
