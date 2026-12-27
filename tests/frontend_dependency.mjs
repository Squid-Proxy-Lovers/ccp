// SPDX-License-Identifier: AGPL-3.0-or-later
import test from 'node:test';
import assert from 'node:assert/strict';
import {createRequire} from 'node:module';
import {readFileSync} from 'node:fs';
import {dirname, join} from 'node:path';
import vm from 'node:vm';
import {mergeCases} from './frontend_merge_cases.mjs';
import {markdownTokens, webLink} from '../crates/server/web/src/views/guidance/markdown.ts';

test('guidance Markdown exposes the block and inline tokens used by the preview', () => {
  const tokens = markdownTokens('# Update\n\n- [x] **Reviewed**\n- [ ] Test `key`\n\n|Item|Date|\n|---|---|\n|A|Today|');
  const blocks = tokens.filter(token => token.type !== 'space');
  assert.deepEqual(blocks.map(token => token.type), ['heading', 'list', 'table']);
  assert.equal(blocks[0].depth, 1);
  assert.deepEqual(blocks[1].items.map(item => item.checked), [true, false]);
  assert.equal(blocks[1].items[0].tokens[1].tokens[0].type, 'strong');
  assert.equal(blocks[1].items[1].tokens[1].tokens[1].type, 'codespan');
  assert.equal(blocks[2].rows[0][1].text, 'Today');
});

test('guidance preview links accept only absolute web destinations', () => {
  assert.equal(webLink('https://example.org/first step'), 'https://example.org/first%20step');
  assert.equal(webLink('http://localhost:5195/'), 'http://localhost:5195/');
  for (const value of ['#draft', '/admin/', '//example.org', 'not a URL', 'data:text/plain,test', 'file:///sample']) {
    assert.equal(webLink(value), null);
  }
});

// Resolve from the consuming plugin, including any nested installation. A clean
// npm audit alone cannot establish that the actual executed package is patched.
const web = createRequire(new URL('../crates/server/web/package.json', import.meta.url));
const plugin = createRequire(web.resolve('@sveltejs/vite-plugin-svelte'));
const entry = plugin.resolve('deepmerge');
const sandbox = vm.createContext({module: {exports: {}}});
sandbox.exports = sandbox.module.exports;
vm.runInContext(readFileSync(join(dirname(dirname(entry)), 'dist/umd.js'), 'utf8'), sandbox);
const artifacts = [
  {name: 'installed CJS', merge: plugin('deepmerge'), prototype: Object.prototype},
  {name: 'published UMD', merge: sandbox.module.exports, prototype: vm.runInContext('Object.prototype', sandbox)},
];
for (const artifact of artifacts) {
  for (const [name, check] of Object.entries(mergeCases)) {
    test(artifact.name + ': ' + name, () => check(artifact.merge, artifact.prototype));
  }
}
