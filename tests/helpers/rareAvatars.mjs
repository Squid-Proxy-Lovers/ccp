// SPDX-License-Identifier: AGPL-3.0-or-later
import test from 'node:test';
import assert from 'node:assert/strict';
import {rare} from '../../crates/server/web/src/components/creatures/rare.js';
import {rareAvatars, workspaceAvatar} from '../../crates/server/web/src/components/workspaceAvatar.js';

const avatar = suffix => workspaceAvatar('5a31cfe3-b9ed-47f3-951d-' + String(suffix).padStart(12, '0'));

test('workspace rarity is stable at each boundary of the 8,192 hash slots', () => {
  // These fixed IDs exercise slots 0, 1, 16, 17, 32, 33 and 8191, respectively.
  const ids = [7162, 3805, 1321, 2351, 39011, 9031, 520];
  const art = ids.map(avatar);
  assert.deepEqual([...ids].reverse().map(avatar).reverse(), art);
  assert.deepEqual(art.map(item => item.name), [
    'golden squid', 'lunar jellyfish', 'lunar jellyfish', 'aurora manta',
    'aurora manta', 'lanternfish', 'pufferfish',
  ]);
  assert.deepEqual(art.map(item => item.rarity), ['ultra rare', 'rare', 'rare', 'rare', 'rare', undefined, undefined]);
  assert.equal(art[5].color, 'text-blue-700 dark:text-blue-300');
  assert.equal(art[6].color, 'text-fuchsia-700 dark:text-fuchsia-300');
  assert.equal(avatar(100).name, 'sawfish');
  assert.equal(avatar(100).color, 'text-violet-700 dark:text-violet-300');
});

test('rare glyphs have distinct 12 by 12 silhouettes and three non-overlapping inks', () => {
  assert.deepEqual(rareAvatars.map(art => art.below), [1, 17, 33]);
  assert.equal(new Set(rareAvatars.map(art => art.path)).size, 3);
  assert.equal(new Set(rareAvatars.map(art => art.color)).size, 3);
  for (const art of rareAvatars) {
    const {rows} = rare.find(definition => definition.name === art.name);
    assert.equal(rows.length, 12);
    for (const row of rows) assert.match(row, /^[.#+*]{12}$/);
    assert.equal(new Set([art.color, art.accent, art.highlight]).size, 3);
    const cells = new Set();
    for (const [path, pixel] of [[art.path, '#'], [art.shade, '+'], [art.glint, '*']]) {
      assert.match(path, /^(M(?:\d|1[01]) (?:\d|1[01])h1v1h-1z)+$/);
      for (const [cell, x, y] of path.matchAll(/M(\d+) (\d+)h1v1h-1z/g)) {
        assert.equal(rows[y][x], pixel);
        assert.ok(!cells.has(cell));
        cells.add(cell);
      }
    }
    assert.equal(cells.size, rows.join('').replaceAll('.', '').length);
  }
});
