/**
 * X Client totem: a 16×16 pixel-art X in the user's accent colour with a black outline.
 * Two sparks of accent light run around the outline, baked as a vertical animation strip
 * (Minecraft plays it via totem_of_undying.png.mcmeta).
 */
const { writePngRgba } = require('./elytraBake.cjs');

const SIZE = 16;
const FRAMES = 16;
/** Empty pixels around the X arms (the outline sits in the ring just inside this). */
const INSET = 3;
/** Bump when the artwork changes so already-applied totems get re-baked. */
const VERSION = 2;
const MCMETA = JSON.stringify({ animation: { frametime: 2, interpolate: true } }, null, 2);

function hexToRgb(hex) {
  const m = String(hex || '').replace('#', '').match(/^([0-9a-f]{6})$/i);
  const n = m ? parseInt(m[1], 16) : 0xa855f7;
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

const mix = (a, b, t) => a.map((v, i) => Math.round(v + (b[i] - v) * t));
const WHITE = [255, 255, 255];
const OUTLINE = [12, 11, 16];

/** Which pixels are the X body: two 2px diagonals, inset so the X sits small in the sprite. */
function bodyMask() {
  const mask = new Uint8Array(SIZE * SIZE);
  for (let y = INSET; y < SIZE - INSET; y++) {
    for (let x = INSET; x < SIZE - INSET; x++) {
      // 2px staircase arms: crisper than 3px at this size, and the crossing stays an X.
      const d1 = x - y;
      const d2 = x + y - (SIZE - 1);
      if (d1 === 0 || d1 === 1 || d2 === 0 || d2 === -1) mask[y * SIZE + x] = 1;
    }
  }
  return mask;
}

function outlineMask(body) {
  const out = new Uint8Array(SIZE * SIZE);
  for (let y = 0; y < SIZE; y++) {
    for (let x = 0; x < SIZE; x++) {
      if (body[y * SIZE + x]) continue;
      let near = false;
      for (let dy = -1; dy <= 1 && !near; dy++) {
        for (let dx = -1; dx <= 1; dx++) {
          const nx = x + dx;
          const ny = y + dy;
          if (nx >= 0 && ny >= 0 && nx < SIZE && ny < SIZE && body[ny * SIZE + nx]) {
            near = true;
            break;
          }
        }
      }
      if (near) out[y * SIZE + x] = 1;
    }
  }
  return out;
}

/**
 * @param {string} accentHex e.g. "#f43f5e"
 * @returns {{ png: Buffer, mcmeta: string, frames: number }}
 */
function generateXTotem(accentHex) {
  const accent = hexToRgb(accentHex);
  const light = mix(accent, WHITE, 0.22);
  const shine = mix(accent, WHITE, 0.6);
  const dark = accent.map((v) => Math.round(v * 0.62));
  const deep = accent.map((v) => Math.round(v * 0.35));
  const body = bodyMask();
  const outline = outlineMask(body);
  const isBody = (x, y) => x >= 0 && y >= 0 && x < SIZE && y < SIZE && body[y * SIZE + x] === 1;
  const center = (SIZE - 1) / 2;

  const rgba = Buffer.alloc(SIZE * SIZE * FRAMES * 4);
  for (let f = 0; f < FRAMES; f++) {
    const phase = (f / FRAMES) * Math.PI * 2;
    const pulse = 0.5 + 0.5 * Math.sin(phase * 2);
    for (let y = 0; y < SIZE; y++) {
      for (let x = 0; x < SIZE; x++) {
        const i = y * SIZE + x;
        let c = null;
        if (body[i]) {
          // Light from the top-left: lit top/left edges, shaded bottom/right edges.
          const t = (x + y) / (2 * (SIZE - 1));
          c = mix(light, dark, t);
          if (!isBody(x, y - 1) || !isBody(x - 1, y)) c = mix(c, shine, 0.55);
          if (!isBody(x, y + 1) || !isBody(x + 1, y)) c = mix(c, deep, 0.55);
          // Glowing core where the arms cross.
          const core = Math.max(Math.abs(x - center), Math.abs(y - center));
          if (core <= 0.5) c = mix(c, shine, 0.35 + 0.45 * pulse);
        } else if (outline[i]) {
          // Two sparks circling the outline, opposite each other.
          const a = Math.atan2(y - center, x - center);
          const spark = Math.max(0, Math.cos(a - phase)) ** 5 + Math.max(0, Math.cos(a - phase - Math.PI)) ** 5;
          c = mix(OUTLINE, spark > 0.6 ? shine : accent, Math.min(1, spark * 1.6));
        }
        const o = ((f * SIZE + y) * SIZE + x) * 4;
        if (c) {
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
