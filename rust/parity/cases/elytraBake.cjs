/**
 * elytraBake.cjs vs xclient_core::{png, elytra_bake}: the PNG reader on odd and broken files
 * (colour types, filters, palettes, short data, bad zlib, masked chunk names), and elytra
 * baking on capes of several sizes, with and without the hand-designed-elytra marker.
 */
const fs = require('fs');
const { validPng, oddPng, rgbaImage, summarize, errorClass } = require('../lib/pngTools.cjs');
const { writePngRgba } = require('../../../electron/elytraBake.cjs');

function cape(rng) {
  const [w, h] = rng.pick([[64, 32], [64, 32], [128, 64], [64, 64], [63, 32], [64, 31], [22, 17], [1, 1]]);
  const rgba = rgbaImage(rng, w, h);
  if (w >= 64 && h >= 32 && rng.chance(0.2)) rgba.set([88, 0, 88, rng.pick([1, 1, 2])], (31 * w + 63) * 4);
  return writePngRgba(w, h, rgba);
}

const b64 = (buf) => buf.toString('base64');

module.exports = {
  name: 'elytraBake',
  module: 'elytraBake.cjs',
  errorClass,
  node: {
    readPngRgba(mod, [data]) {
      const img = mod.readPngRgba(Buffer.from(data, 'base64'));
      return { width: img.width, height: img.height, rgba: b64(img.rgba) };
    },
    bakeElytraPng: (mod, [data]) => b64(mod.bakeElytraPng(Buffer.from(data, 'base64'))),
    bakeElytraFile: (mod, args) => mod.bakeElytraFile(...args),
  },
  normalize(r) {
    if (typeof r.ok === 'string' && r.ok.startsWith('iVBOR')) return { ok: summarize(r.ok) };
    return r;
  },
  cases(rng, count) {
    const out = [];
    for (let i = 0; i < Math.max(150, count / 2); i++) {
      const k = rng.int(10);
      if (k < 5) out.push({ fn: 'readPngRgba', args: [b64(rng.chance(0.8) ? oddPng(rng) : validPng(rng, rng.int(9) + 1, rng.int(9) + 1))] });
      else if (k < 9) out.push({ fn: 'bakeElytraPng', args: [b64(rng.chance(0.9) ? cape(rng) : oddPng(rng))] });
      else {
        const fixture = { '.keep': '', 'cape.png': { bytes: b64(rng.chance(0.85) ? cape(rng) : oddPng(rng)) } };
        const args = ['$DIR\\cape.png'];
        if (rng.chance(0.5)) args.push('$DIR\\baked.png');
        out.push({ fn: 'bakeElytraFile', args, fixture });
      }
    }
    return out;
  },
};
