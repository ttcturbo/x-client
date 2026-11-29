/**
 * totemTexture.cjs vs xclient_core::totem_texture: skins (classic/slim, 64×64 and legacy
 * 64×32), 16×16 sprites, big pictures with black or transparent backgrounds, and broken
 * files; with the shipped template, a missing one and a non-16×16 one.
 */
const fs = require('fs');
const path = require('path');
const { loadAt, ELECTRON } = require('../lib/loadAt.cjs');
const { validPng, oddPng, rgbaImage, summarize, errorClass } = require('../lib/pngTools.cjs');
const { writePngRgba } = require('../../../electron/elytraBake.cjs');

const TEMPLATE = fs.readFileSync(path.join(ELECTRON, 'assets', 'totem-item.png')).toString('base64');

function image(rng) {
  const k = rng.int(6);
  if (k === 0 || k === 1) {
    const h = rng.pick([64, 32]);
    const rgba = rgbaImage(rng, 64, h);
    if (h === 64 && rng.chance(0.5)) rgba[(16 * 64 + 50) * 4 + 3] = rng.pick([0, 63, 64]); // slim marker
    return writePngRgba(64, h, rgba);
  }
  if (k === 2) return validPng(rng, 16, 16);
  if (k === 3) return validPng(rng, rng.int(60) + 1, rng.int(60) + 1);
  if (k === 4) return validPng(rng, rng.pick([33, 64, 100]), rng.pick([20, 33, 48]));
  return oddPng(rng);
}

module.exports = {
  name: 'totemTexture',
  module: 'totemTexture.cjs',
  errorClass,
  node: {
    toTotemItemPng: (_, [dir, data]) => loadAt('totemTexture.cjs', dir).toTotemItemPng(Buffer.from(data, 'base64')).toString('base64'),
    needsTotemFix: (_, [dir, data]) => loadAt('totemTexture.cjs', dir).needsTotemFix(Buffer.from(data, 'base64')),
    punchTransparentPng: (_, [dir, data]) => loadAt('totemTexture.cjs', dir).punchTransparentPng(Buffer.from(data, 'base64')).toString('base64'),
  },
  normalize(r) {
    if (typeof r.ok === 'string') return { ok: summarize(r.ok) };
    return r;
  },
  cases(rng, count) {
    const out = [];
    for (let i = 0; i < Math.max(150, count / 3); i++) {
      const fixture = { '.keep': '' };
      const t = rng.int(10);
      if (t < 7) fixture['electron/assets/totem-item.png'] = { bytes: TEMPLATE };
      else if (t === 7) fixture['electron/assets/totem-item.png'] = { bytes: validPng(rng, 24, 20).toString('base64') };
      else if (t === 8) fixture['electron/assets/totem-item.png'] = { bytes: validPng(rng, 16, 16).toString('base64') };
      const fn = rng.pick(['toTotemItemPng', 'toTotemItemPng', 'toTotemItemPng', 'needsTotemFix', 'punchTransparentPng']);
      out.push({ fn, args: ['$DIR\\electron', image(rng).toString('base64')], fixture });
    }
    return out;
  },
};
