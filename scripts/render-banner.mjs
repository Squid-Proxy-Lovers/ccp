// SPDX-License-Identifier: AGPL-3.0-or-later
// Rebuild the README artwork from the repository root with Node 24.
//   npm ci --prefix crates/server/web --ignore-scripts
//   npm install --prefix .lint-tools/banner --no-save --package-lock=false playwright@1.66.1
//   .lint-tools/banner/node_modules/.bin/playwright install chromium
//   NODE_PATH="$PWD/.lint-tools/banner/node_modules" node scripts/render-banner.mjs
// A second run with --check compares the PNG in the same rendering environment.
import {readFile, writeFile} from 'node:fs/promises';
import {createRequire} from 'node:module';
import {rare} from '../crates/server/web/src/components/creatures/rare.js';

const {chromium} = createRequire(import.meta.url)('playwright');
const web = new URL('../crates/server/web/', import.meta.url);
const output = new URL('../.github/ccp-banner.png', import.meta.url);
const component = name => readFile(new URL(`src/components/${name}.svelte`, web), 'utf8');
const logo = await component('Logo');
const outline = logo.match(/<path d="([^"]+)"/)?.[1];
const eye = logo.match(/<circle cx="([\d.]+)" cy="([\d.]+)" r="([\d.]+)"/)?.slice(1).map(Number);
const name = (await component('Wordmark')).match(/const name = '([^']+)'/)?.[1];
if (!outline || !eye || !name) throw new Error('Check the panel logo and wordmark geometry.');
const font = await readFile(new URL(
  'node_modules/@fontsource-variable/instrument-sans/files/instrument-sans-latin-wght-normal.woff2', web,
), 'base64');

// All coordinates below are on a 600 by 200 pixel grid. Only the lettering and
// the pen-drawn logo are drawn at print resolution. No background image input.
async function render({outline, eye, name, font, rare}) {
  const face = new FontFace('Instrument Sans', `url(data:font/woff2;base64,${font})`, {weight: '400 700'});
  document.fonts.add(await face.load());
  const W = 600, H = 200, scale = 4;
  const sea = new OffscreenCanvas(W, H);
  const pen = sea.getContext('2d', {alpha: false});
  let seed = 20261226;
  function random() {
    seed = (Math.imul(1664525, seed) + 1013904223) >>> 0;
    return seed / 4294967296;
  }
  const int = n => Math.floor(random() * n);
  const {sin, cos, round, exp, abs} = Math;
  const bell = x => exp(-x * x);
  function block(x, y, color, w = 1, h = 1) {
    pen.fillStyle = color;
    pen.fillRect(round(x), round(y), w, h);
  }

  // Surface swell, two openings in the canopy, and light lost with depth.
  // Trace each ray up to its origin so the bright waves line up with the shafts.
  const water = pen.createImageData(W, H);
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      const u = (x - W / 2) / (1 + y / 490) + W / 2;
      const crest = .5 + .24 * sin(u / 7) + .16 * cos(u / 3) + .1 * sin(u / 1.7);
      const windows = bell((u - 148) / 73) + bell((u - 466) / 74);
      const rays = windows * (.2 + 1.15 * crest * crest) * exp(-y / 60);
      const haze = bell((y - 118) / 45) * (1 - bell((x - 300) / 134));
      const depth = .55 * exp(-y / 67) + .29 * haze + rays;
      const grain = (random() - .5) * 1.6;
      const i = 4 * (y * W + x);
      water.data[i] = 5 + depth * 5 + grain;
      water.data[i + 1] = 14 + depth * 56 + grain;
      water.data[i + 2] = 29 + depth * 65 + grain;
      water.data[i + 3] = 255;
    }
  }
  pen.putImageData(water, 0, 0);
  for (let i = 0; i < 340; i++) {
    const x = int(W), y = random() ** 2 * 14 + 1.5 * sin(x / 15);
    pen.globalAlpha = (.1 + .55 * random()) * (1 - y / 18);
    block(x, y, ['#05243b', '#177287', '#388fa3', '#70ddd9'][int(4)], 2 + int(17), 1 + int(2));
  }
  pen.globalAlpha = 1;

  // Slivers of light on the underside of the surface.
  for (const x of [63, 116, 141, 155, 183, 212, 367, 412, 440, 465, 512, 552]) {
    for (let i = 0; i < 13; i++) {
      const dx = int(30) - 15;
      pen.globalAlpha = (.22 + random() * .6) * (1 - abs(dx) / 18);
      block(x + dx, 3 + cos(x / 17) * 2 + sin(dx / 5) + int(3), '#69cad7', 2 + int(6));
    }
  }
  pen.globalAlpha = 1;

  // Stepped canyon walls. Each shelf receives a broken rim of reflected light.
  function ridge(profile, rock, face, rim, relief) {
    const heights = [];
    let segment = 1, drift = 0;
    for (let x = 0; x < W; x++) {
      if (x > profile[segment][0]) segment++;
      const [x0, y0] = profile[segment - 1], [x1, y1] = profile[segment];
      if (random() < .27) drift = .72 * drift + (random() - .5) * relief;
      const y = round(y0 + (y1 - y0) * (x - x0) / (x1 - x0) + drift);
      heights.push(y);
      block(x, y, rock, 1, H);
      const ledge = 3 + sin(x / 4) + cos(x / 9);
      block(x, y, face, 1, round(ledge + int(3)));
      if (random() < .74) block(x, y, rim, 1, 1 + int(2));
      if (random() < .25) block(x, y + ledge + int(9), face, 2 + int(5), 1 + int(3));
    }
    return heights;
  }
  ridge([[0,73],[44,86],[76,121],[125,130],[178,158],[235,168],[300,192],
    [339,177],[385,175],[424,153],[481,138],[539,102],[600,66]], '#091931','#0a2037','#0b2740',8);
  ridge([[0,83],[32,103],[57,106],[69,128],[111,143],[174,172],[227,178],[276,203],
    [336,204],[378,188],[414,184],[464,157],[521,138],[558,90],[600,81]], '#051326','#0b2339','#10364a',5);

  function kelp(x, y, height, color, light) {
    const phase = random() * 6;
    for (let i = 0; i < height; i++) {
      const dx = 3 * sin(i / 8 + phase) + 2 * sin(i / 17) + i * .05;
      block(x + dx, y - i, color, i > height - 5 ? 1 : 2, 2);
      if (i % 7 === 0) {
        const dir = i % 14 ? -1 : 1;
        const length = 3 + int(6);
        for (let j = 1; j < length; j++) {
          block(x + dx + dir * j * .66, y - i - j, j < length - 2 ? color : light, 2, 2);
        }
      }
    }
  }
  for (const [x, y, h] of [[9,116,81],[30,116,52],[45,125,27],[561,111,49],[582,112,77],[594,97,57]]) {
    kelp(x, y, h, '#0a3544', '#13606a');
    kelp(x - 6, y, h * .76, '#0b243a', '#104155');
  }

  ridge([[0,103],[36,109],[42,129],[84,133],[92,161],[126,162],[148,174],
    [155,190],[207,201],[401,203],[450,182],[486,177],[500,151],[545,143],
    [553,123],[578,117],[600,101]], '#050e20','#0e2b41','#17506a',4);

  function coral(x, y, length, angle, depth, colors) {
    const width = depth > 1 ? 2 : 1;
    for (let i = 0; i < length; i++) {
      x += sin(angle);
      y -= cos(angle);
      block(x, y, colors[depth], width, width + 1);
      angle *= .965;
    }
    if (depth) {
      coral(x, y, length * .72, angle - .48 - random() * .55, depth - 1, colors);
      coral(x, y, length * .77, angle + .42 + random() * .58, depth - 1, colors);
    } else block(x, y, colors[0], 2);
  }
  const violet = ['#aa8eca','#746099','#503f77','#322f5e'];
  const lagoon = ['#5bd4c5','#20878c','#165367','#10334e'];
  for (const [x, y, h, tint] of [[24,112,12,violet],[64,137,7,lagoon],[85,137,5,violet],
    [148,176,5,lagoon],[502,154,6,lagoon],[561,125,10,violet],[591,112,8,lagoon]]) {
    coral(x, y, h, -.2, 3, tint);
    coral(x + 1, y, h * .7, .45, 3, tint);
  }
  ridge([[0,128],[32,137],[45,161],[78,167],[113,188],[161,202],[427,205],
    [466,193],[506,178],[556,160],[590,140],[600,132]], '#040b1a','#0b1e35','#11334a',6);
  for (const x of [5,12,18,34,49,72,78,546,553,570,578,596]) {
    const y = 144 + Math.min(x, W - x) * .47;
    kelp(x, y, 13 + int(31), '#10435a', '#1a6371');
  }
  for (const x of [20,61,89,478,540,584]) {
    const y = 165 + Math.min(x, W - x) * .26;
    coral(x, y, 8 + int(4), 0, 3, x % 2 ? lagoon : violet);
    coral(x, y, 6, .6, 3, x % 2 ? lagoon : violet);
  }

  // One last outcrop anchors the sea fans. Colonies of luminous tube sponges
  // grow on its lip, so changing the profile also moves their roots.
  const bed = ridge([[0,157],[26,162],[55,177],[86,184],[119,186],[137,204],
    [432,204],[482,186],[543,173],[562,161],[600,152]], '#030b17','#091c2b','#0f3241',5);
  for (const x of [6,39,72,104,493,520,566,590]) {
    for (let i = 0; i < 6; i++) {
      const px = x + int(13) - 6;
      const length = int(9) + 3;
      for (let j = 0; j < length; j++) {
        const dx = round((i - 2.5) * .15 * j);
        block(px + dx, bed[px] - j, j > length * .55 ? '#106179' : '#0b3e54', 2);
      }
      block(px + round((i - 2.5) * .15 * length), bed[px] - length, '#57d5dc', 2, 2);
    }
  }

  // Suspended plankton, little four-point glints and air bubbles.
  for (let i = 0; i < 370; i++) {
    const x = int(W), y = int(H);
    if (abs(x - 300) < 127 && y > 42 && y < 155) continue;
    pen.globalAlpha = .18 + random() * .53;
    block(x, y, y > 155 ? '#35c5c7' : '#58b2c7', random() < .12 ? 2 : 1);
  }
  pen.globalAlpha = 1;
  for (const [x,y,size] of [[79,48,2],[133,73,1],[189,89,1],[223,33,2],[357,22,1],
    [476,51,2],[527,92,1],[428,133,1],[217,155,1],[102,126,1],[454,154,2]]) {
    const ink = x === 476 ? '#ffe8a3' : '#87cedb';
    block(x - size, y, ink, size * 2 + 1);
    block(x, y - size, ink, 1, size * 2 + 1);
  }
  for (const [x, y] of [[66,82],[121,49],[135,127],[443,103],[464,94],[533,63],[529,149]]) {
    block(x, y - 1, '#74b4c4', 2);
    block(x - 1, y, '#589ab2', 1, 2);
    block(x + 2, y, '#376483', 1, 2);
    block(x, y + 2, '#376483', 2);
  }

  // Align every sprite to the output pixels, including half-size companions.
  const canvas = document.createElement('canvas');
  canvas.width = W * scale;
  canvas.height = H * scale;
  const ctx = canvas.getContext('2d', {alpha: false});
  ctx.scale(scale, scale);
  ctx.imageSmoothingEnabled = false;
  ctx.drawImage(sea, 0, 0);
  function sprite(rows, x, y, size, colors) {
    const inks = {'#': colors[0], '+': colors[1], '*': colors[2]};
    rows.forEach((row, j) => [...row].forEach((pixel, i) => {
      if (pixel === '.') return;
      ctx.fillStyle = inks[pixel];
      ctx.fillRect(x + size * i, y + size * j, size, size);
    }));
  }
  function avatar(name, x, y, size) {
    const {rows, color, accent, highlight} = rare.find(item => item.name === name);
    const inks = [color, accent, highlight].map(token => token.match(/dark:text-\[(#[\da-f]{6})\]/)[1]);
    sprite(rows, x, y, size, inks);
  }
  avatar('lunar jellyfish', 83, 54, 3);
  avatar('golden squid', 485, 55, 3);
  avatar('aurora manta', 419, 29, 2);
  ctx.globalAlpha = .55;
  avatar('lunar jellyfish', 58, 91, 1.5);
  ctx.globalAlpha = 1;

  // Companions on the two ledges, with shadow (+) and highlight (*) pixels.
  sprite([
    '.*.*.....*.*.',
    '.###.....###.',
    '.+++.....+++.',
    '..#.*####.#..',
    '...##.#.##...',
    '.###########.',
    '#..+######+.#',
    '..#+.+++.+#..',
    '.+..+...+..+.',
  ], 109, 139, 2.5, ['#ff906b','#d55554','#ffcab0']);
  sprite([
    '......#......',
    '.....*##.....',
    '.....###.....',
    '....*####....',
    '*############',
    '.+###.#.###+.',
    '..+#######+..',
    '...########..',
    '...###++##...',
    '..##+...+##..',
    '..#+.....+#..',
    '..+.......+..',
  ], 511, 124, 2, ['#ff95bd','#cb608c','#ffc7d8']);
  sprite([
    '..#..#.......',
    '...##........',
    '.............',
    '...#####..#.#',
    '..*######.###',
    '.#*######..#.',
    '##########.#.',
    '##.#########.',
    '##########+..',
    '.*****++#+...',
    '...+++##+....',
  ], 442, 106, 2.25, ['#71baff','#3479c7','#acdeff']);
  sprite([
    '....##....',
    '....##....',
    '.#.####.#.',
    '##*##+####',
    '#.#####+.#',
    '...####...',
    '...#++#...',
    '..#+..+#..',
    '..+....+..',
  ], 151, 36, 1.75, ['#63d5b3','#32a7a0','#a7f0c7']);
  const fish = ['...##...','+.####..','+#*##.#.','+######+','..++++..','...+....'];
  for (const [x, y, size] of [[137,105,1],[154,112,1.5],[139,117,1],[164,104,.75]]) {
    sprite(fish, x, y, size, ['#568db4','#386a8c','#85bbd8']);
  }
  ctx.save();
  ctx.translate(W, 0);
  ctx.scale(-1, 1);
  for (const [x, y, size] of [[200,156,1],[216,165,1.5],[190,167,.75]]) {
    sprite(fish, x, y, size, ['#4fb6af','#2b7e8a','#94ddd4']);
  }
  ctx.restore();

  // The native 32-unit mark and the capitals are centered by their ink bounds.
  const initials = name.split(' ').map(word => word[0]).join('');
  ctx.fillStyle = '#ffffff';
  ctx.font = '575 68px "Instrument Sans"';
  ctx.letterSpacing = '-2px';
  const cap = ctx.measureText(initials);
  const centerY = 86, markWidth = 61, gap = 14;
  const left = (W - markWidth - gap - cap.actualBoundingBoxLeft - cap.actualBoundingBoxRight) / 2;
  ctx.fillText(initials, left + markWidth + gap + cap.actualBoundingBoxLeft, centerY + cap.actualBoundingBoxAscent / 2);
  ctx.save();
  ctx.translate(left, centerY);
  ctx.scale(markWidth / 23.3, markWidth / 23.3);
  ctx.translate(-4.8, -16.1);
  ctx.fill(new Path2D(outline));
  ctx.beginPath();
  ctx.arc(...eye, 0, Math.PI * 2);
  ctx.fill();
  ctx.restore();
  ctx.font = '510 14px "Instrument Sans"';
  ctx.letterSpacing = '-.35px';
  ctx.fillStyle = '#cfe4ed';
  ctx.textAlign = 'center';
  ctx.fillText(name, W / 2, 141);
  return canvas.toDataURL('image/png').split(',')[1];
}

const browser = await chromium.launch();
try {
  const page = await browser.newPage();
  const png = Buffer.from(await page.evaluate(render, {outline, eye, name, font, rare}), 'base64');
  if (process.argv.includes('--check')) {
    if (!png.equals(await readFile(output))) throw new Error('Rebuild .github/ccp-banner.png in the same Chromium version.');
  } else {
    await writeFile(output, png);
  }
  console.log(`${output.pathname}: ${png.length} bytes`);
} finally {
  await browser.close();
}
