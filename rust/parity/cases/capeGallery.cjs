/**
 * capeGallery.cjs vs xclient_core::cape_gallery: gallery.json with missing files, odd fields
 * and titles that exercise the ICU sort (case, spaces, punctuation, digits), searched with
 * odd page/limit values.
 */
const path = require('path');
const { loadAt } = require('../lib/loadAt.cjs');

const WORDS = ['Aurora', 'aurora', 'AURORA', 'Nebula', 'Lava Flow', 'Lava-Flow', 'Lava_Flow', 'lava flow', 'Tide', 'Void Pulse', 'Neon 2', 'Neon 10', 'Neon-1', 'Frost', 'X Client', 'éclair', 'Zebra', 'zebra', 'a.b', 'a+b', '_under', ' lead'];

function gallery(rng) {
  const n = rng.int(14);
  const entries = [];
  const fx = {};
  const usedIds = new Set();
  for (let i = 0; i < n; i++) {
    let id = rng.chance(0.15) && !usedIds.has('x-client') ? 'x-client' : `cape-${rng.int(30)}`;
    if (rng.chance(0.05)) id = 17; // numeric id (title then always set)
    usedIds.add(id);
    const e = { id };
    if (rng.chance(0.85) || typeof id === 'number') e.title = rng.pick(WORDS);
    else if (rng.chance(0.3)) e.title = '';
    if (rng.chance(0.4)) e.file = rng.pick([`${id}.png`, `alt-${i}.png`, 'missing.png', 'sub/inner.png']);
    if (rng.chance(0.4)) e.animated = rng.pick([true, false, 1, 0, 'yes']);
    entries.push(e);
    const file = e.file || `${id}.png`;
    if (rng.chance(0.85)) fx[`electron/assets/capes/${file}`] = { bytes: Buffer.from(`png-${file}-${i}`).toString('base64') };
  }
  if (rng.chance(0.05)) entries.push(rng.pick([5, 'str', [1]]));
  const r = rng.int(20);
  if (r === 0) fx['electron/assets/capes/gallery.json'] = 'broken';
  else if (r === 1) fx['electron/assets/capes/gallery.json'] = '{"not":"array"}';
  else if (r !== 2) fx['electron/assets/capes/gallery.json'] = JSON.stringify(entries);
  if (rng.chance(0.05)) fx['electron/assets/capes/dir.png/'] = { dir: true };
  return fx;
}

function opts(rng) {
  const o = {};
  if (rng.chance(0.5)) o.query = rng.pick(['', 'a', 'AUR', 'lava', 'x-client', ' neon ', 'cape-1', 'zz', null, 5]);
  if (rng.chance(0.5)) o.page = rng.pick([1, 2, 3, 0, -1, 1.5, null, '2', 'abc', 1e9]);
  if (rng.chance(0.5)) o.limit = rng.pick([54, 3, 1, 0, 100, 2.5, -4, null, '5', 'x']);
  return o;
}

module.exports = {
  name: 'capeGallery',
  module: 'capeGallery.cjs',
  errorClass: () => 'TypeError',
  node: {
    searchCapeGallery: (_, [dir, o]) => loadAt('capeGallery.cjs', path.join(dir, 'electron')).searchCapeGallery(o),
  },
  cases(rng, count) {
    const out = [];
    for (let i = 0; i < Math.max(80, count / 6); i++) {
      out.push({ fn: 'searchCapeGallery', args: ['$DIR', opts(rng)], fixture: { '.keep': '', ...gallery(rng) } });
    }
    return out;
  },
};
