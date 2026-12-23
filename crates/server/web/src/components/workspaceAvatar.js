// SPDX-License-Identifier: AGPL-3.0-or-later
import {fish} from './creatures/fish.js';
import {coast} from './creatures/coast.js';
import {reef} from './creatures/reef.js';
import {deep} from './creatures/deep.js';
import {rare} from './creatures/rare.js';

// Draw each 12 × 12 creature once. # is solid ink, + is the lighter shade.
// Each path is reused across the workspace list, picker and detail views.
function pixels(rows, pixel) {
  return rows.map((row, y) =>
    [...row].map((cell, x) => cell === pixel ? `M${x} ${y}h1v1h-1z` : '').join(''),
  ).join('');
}

function sprite(name, rows) {
  return {name, path: pixels(rows, '#'), shade: pixels(rows, '+')};
}

export const rareAvatars = rare.map(({name, rows, ...ink}) => ({
  ...sprite(name, rows), ...ink, glint: pixels(rows, '*'),
}));

const creatures = [
  sprite('starfish', [
    '.....##.....',
    '.....##.....',
    '....+##+....',
    '....####....',
    '+##########+',
    '.##.####.##.',
    '..########..',
    '...##++##...',
    '..########..',
    '..##+..+##..',
    '.+#+....+#+.',
    '.+#......#+.',
  ]),
  sprite('fish', [
    '............',
    '....##+.....',
    '...+####....',
    '..#####++..#',
    '.##.###+#.+#',
    '#######+####',
    '.##+###+####',
    '.######+#.+#',
    '..+####++..#',
    '....##......',
    '............',
    '............',
  ]),
  sprite('turtle', [
    '.....##.....',
    '....####....',
    '....####....',
    '.##..##..##.',
    '############',
    '#.##+##+##.#',
    '...#+##+#...',
    '...##++##...',
    '...######...',
    '..##+##+##..',
    '..#..##..#..',
    '.....++.....',
  ]),
  sprite('seahorse', [
    '.....##.#...',
    '....#####...',
    '....#.####..',
    '.########+..',
    '....+###+...',
    '......###...',
    '.....####+..',
    '....#####+..',
    '..#+.####...',
    '.#..+.###...',
    '.#+...##....',
    '..#####.....',
  ]),
  sprite('anglerfish', [
    '....####....',
    '...#....#...',
    '..+#....#...',
    '.....####...',
    '....#####+.#',
    '..###.###+##',
    '.###########',
    '..#.#.####+#',
    '......###..#',
    '..#.#.##....',
    '..+####+....',
    '............',
  ]),
  sprite('whale', [
    '..#..#......',
    '...##.......',
    '.........#.#',
    '..#####..###',
    '.#######..#.',
    '#########.#.',
    '##.########.',
    '######+###..',
    '.++++##++...',
    '..+##+......',
    '............',
    '............',
  ]),
  sprite('octopus', [
    '....####....',
    '...######...',
    '..###+####..',
    '..##+#####..',
    '..########..',
    '..#.####.#..',
    '..########..',
    '...######...',
    '.###.##.###.',
    '#.#..##..#.#',
    '#.#.#..#.#.#',
    '.+.+....+.+.',
  ]),
  sprite('crab', [
    '............',
    '.#........#.',
    '##.#....#.##',
    '####.##.####',
    '.##.####.##.',
    '..##.##.##..',
    '.##########.',
    '#.########.#',
    '..#+####+#..',
    '.#..#..#..#.',
    '...#....#...',
    '............',
  ]),
  sprite('jellyfish', [
    '....####....',
    '...######...',
    '..##+#####..',
    '..#+######..',
    '.##########.',
    '.##.####.##.',
    '.+########+.',
    '..#+#..#.#..',
    '..#..#..#.#.',
    '.#...#.#..#.',
    '..#.#..#.#..',
    '....+...+...',
  ]),
  sprite('nautilus', [
    '............',
    '...#####....',
    '..##+++##...',
    '.##+###++#..',
    '.#+##.+#+#..',
    '.#+#++##+#..',
    '.#++####+#..',
    '..##++++##..',
    '..#########+',
    '##.###.#..#.',
    '.+####+#+##.',
    '............',
  ]),
  sprite('lobster', [
    '##........##',
    '##.#....#.##',
    '.###.##.###.',
    '..#.####.#..',
    '...#.##.#...',
    '.##########.',
    '...######...',
    '..#+####+#..',
    '.#..+##+..#.',
    '....####....',
    '...######...',
    '...##..##...',
  ]),
  sprite('ray', [
    '............',
    '....#..#....',
    '....####....',
    '##+######+##',
    '.##.####.##.',
    '.##########.',
    '..+######+..',
    '....####....',
    '.....##.....',
    '.....+......',
    '......+.....',
    '......+.....',
  ]),
  ...[...fish, ...coast, ...reef, ...deep].map(([name, rows]) => sprite(name, rows)),
];

const colors = [
  'text-orange-700 dark:text-orange-300',
  'text-amber-700 dark:text-amber-300',
  'text-emerald-700 dark:text-emerald-300',
  'text-indigo-700 dark:text-indigo-300',
  'text-fuchsia-700 dark:text-fuchsia-300',
  'text-teal-700 dark:text-teal-300',
  'text-sky-700 dark:text-sky-300',
  'text-violet-700 dark:text-violet-300',
  'text-rose-700 dark:text-rose-300',
  'text-pink-700 dark:text-pink-300',
  'text-lime-700 dark:text-lime-300',
  'text-blue-700 dark:text-blue-300',
  'text-purple-700 dark:text-purple-300',
  'text-red-700 dark:text-red-300',
  'text-cyan-700 dark:text-cyan-300',
  'text-yellow-700 dark:text-yellow-300',
];

// FNV-1a of the stable workspace ID. A rename or a different list order
// keeps the same creature. Use different bits for its ink.
export function workspaceAvatar(id) {
  let hash = 0x811c9dc5;
  for (let index = 0; index < id.length; index++) hash = Math.imul(hash ^ id.charCodeAt(index), 0x01000193);
  // Fold the high bits into the low ones before indexing power-of-two palettes.
  hash = Math.imul(hash ^ (hash >>> 16), 0x85ebca6b);
  hash = Math.imul(hash ^ (hash >>> 13), 0xc2b2ae35);
  const code = (hash ^ (hash >>> 16)) >>> 0;
  // Use 13 independent high bits so the original 64 × 16 mapping stays
  // unchanged outside the rare slots. Renaming never rerolls the glyph.
  const slot = code >>> 19;
  const special = rareAvatars.find(art => slot < art.below);
  if (special) return special;
  return {...creatures[code % creatures.length], color: colors[(code >>> 9) % colors.length]};
}
