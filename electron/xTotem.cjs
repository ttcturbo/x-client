/**
 * X Client totem: a slim 32×32 pixel-art X in the user's accent colour with a thin dark
 * outline. The arms flare towards flat-cut tips like the logo. A glint sweeps across it,
 * baked as a vertical animation strip (Minecraft plays it via totem_of_undying.png.mcmeta).
 */
const { writePngRgba } = require('./elytraBake.cjs');

const SIZE = 32;
const FRAMES = 16;
/** Bump when the artwork changes so already-applied totems get re-baked. */
const VERSION = 3;
const MCMETA = JSON.stringify({ animation: { frametime: 2, interpolate: true } }, null, 2);
/** Left arm, from the crossing outwards: [first column, one past the last]. Mirrored for the rest. */
const ARM = [[14, 17], [13, 17], [12, 16], [11, 15], [11, 15], [10, 14], [9, 13], [8, 13], [7, 12], [6, 11], [6, 11], [5, 10]];

function hexToRgb(hex) {
  const m = String(hex || '').replace('#', '').match(/^([0-9a-f]{6})$/i);
  const n = m ? parseInt(m[1], 16) : 0xa855f7;
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

const mix = (a, b, t) => a.map((v, i) => Math.round(v + (b[i] - v) * t));
const WHITE = [255, 255, 255];
const OUTLINE = [12, 11, 16];
const EMPTY = 0;
const LIT = 1;
const FLAT = 2;
const SHADED = 3;

/** Every arm is lit on its left edge and shaded on its right, like a chiselled bar. */
function bodyFaces() {
  const face = new Uint8Array(SIZE * SIZE);
  ARM.forEach(([from, to], r) => {
    for (const y of [SIZE / 2 - 1 - r, SIZE / 2 + r]) {
      for (const [a, b] of [[from, to], [SIZE - to, SIZE - from]]) {
        for (let x = a; x < b; x++) {
          // Where the arms meet they are one shape, so only its outer edges are lit or shaded.
          const left = x === a && !face[y * SIZE + x];
          face[y * SIZE + x] = left ? LIT : x === b - 1 ? SHADED : FLAT;
        }
      }
    }
  });
  return face;
}

/**
 * @param {string} accentHex e.g. "#f43f5e"
 * @returns {{ png: Buffer, mcmeta: string, frames: number }}
 */
function generateXTotem(accentHex) {
  const accent = hexToRgb(accentHex);
  const light = mix(accent, WHITE, 0.55);
  const dark = accent.map((v) => Math.round(v * 0.58));
  const face = bodyFaces();
  const at = (x, y) => (x >= 0 && y >= 0 && x < SIZE && y < SIZE ? face[y * SIZE + x] : EMPTY);

  const rgba = Buffer.alloc(SIZE * SIZE * FRAMES * 4);
  for (let f = 0; f < FRAMES; f++) {
    // Diagonal glint, top left to bottom right. It starts and ends off the X, so the loop is seamless.
    const glint = -4 + f * 4.75;
    for (let y = 0; y < SIZE; y++) {
      for (let x = 0; x < SIZE; x++) {
        const k = at(x, y);
        let c = null;
        if (k) {
          c = k === LIT ? light : k === SHADED ? dark : accent;
          c = y < SIZE / 2 ? mix(c, WHITE, (SIZE / 2 - y) * 0.012) : mix(c, OUTLINE, (y - SIZE / 2) * 0.016);
          const near = 1 - Math.abs(x + y - glint) / 6;
          if (near > 0) c = mix(c, WHITE, near * 0.85);
        } else if (at(x - 1, y) || at(x + 1, y) || at(x, y - 1) || at(x, y + 1)) {
          c = OUTLINE;
        }
        if (c) {
          const o = ((f * SIZE + y) * SIZE + x) * 4;
          rgba[o] = c[0];
          rgba[o + 1] = c[1];
          rgba[o + 2] = c[2];
          rgba[o + 3] = 255;
        }
      }
    }
  }
  return { png: writePngRgba(SIZE, SIZE * FRAMES, rgba), mcmeta: MCMETA, frames: FRAMES };
}

module.exports = { generateXTotem, X_TOTEM_FRAMES: FRAMES, X_TOTEM_VERSION: VERSION };
