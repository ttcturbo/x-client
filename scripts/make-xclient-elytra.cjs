/**
 * Paints a hand-designed elytra into both X Client cape textures.
 *
 * Elytra UVs (vanilla texOffs 22,0, 10×20×2 box):
 *   top 24,0 10×2 · bottom 34,0 10×2 · inner side 22,2 2×20
 *   outer face 24,2 10×20 · outer side 34,2 2×20 · inner face 36,2 10×20
 *
 * The wing reuses the cape's own X emblem and trim rows, so the elytra reads
 * as the same cosmetic. A marker pixel tells elytraBake.cjs to keep it.
 *
 * Usage: node scripts/make-xclient-elytra.cjs
 */
const fs = require('fs');
const path = require('path');
const { readPngRgba, writePngRgba, ELYTRA_MARKER } = require('../electron/elytraBake.cjs');

const ASSETS = path.join(__dirname, '..', 'electron', 'assets');

const CAPES = [
  {
    file: path.join(ASSETS, 'x-client-cape.png'),
    bgTop: [30, 12, 55],
    bgBottom: [45, 20, 80],
  },
  {
    file: path.join(ASSETS, 'capes', 'x-client.png'),
    bgTop: [58, 24, 107],
    bgBottom: [104, 39, 202],
  },
];

const TRIM = [109, 40, 217, 255];
const EDGE = [168, 85, 247, 255];
const W = 10;
const H = 20;
// Opaque columns per wing row, counted from the spine (col 0) outward.
// The lower outer corner rounds off like a real elytra.
const WIDTH = [10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 10, 9, 8, 7, 5];

const lerp = (a, b, t) => a.map((v, i) => Math.round(v + (b[i] - v) * t));
const shade = (c, m) => [...c.slice(0, 3).map((v) => Math.max(0, Math.min(255, Math.round(v * m)))), c[3]];

function capePixel(cape, x, y) {
  const o = (y * cape.width + x) * 4;
  return [...cape.rgba.subarray(o, o + 4)];
}

/** One cape front-face row (cape x 1..10), spine-first. */
function capeRow(cape, y) {
  return Array.from({ length: W }, (_, i) => capePixel(cape, 1 + i, y));
}

function buildWing(cape, cfg) {
  const bg = (row) => [...lerp(cfg.bgTop, cfg.bgBottom, row / (H - 1)), 255];
  const flat = (c) => Array.from({ length: W }, () => c);
  const rows = [
    flat(TRIM),
    capeRow(cape, 2),
    capeRow(cape, 3),
    flat(bg(3)),
    ...Array.from({ length: 10 }, (_, i) => capeRow(cape, 4 + i)),
    flat(bg(14)),
    capeRow(cape, 14),
    capeRow(cape, 15),
    flat(bg(17)),
    flat(EDGE),
    flat(TRIM),
  ];

  return rows.map((row, y) =>
    row.map((c, x) => {
      const width = WIDTH[y];
      if (x >= width) return [0, 0, 0, 0];
      // Leading (outer) edge highlight, spine-side shadow
      if (x === width - 1) return y >= 16 ? EDGE : shade(c, 1.25);
      if (x === 0) return shade(c, 0.72);
      return c;
    }),
  );
}

function put(rgba, texW, x, y, c) {
  const o = (y * texW + x) * 4;
  rgba[o] = c[0];
  rgba[o + 1] = c[1];
  rgba[o + 2] = c[2];
  rgba[o + 3] = c[3];
}

function paint(cfg) {
  const cape = readPngRgba(fs.readFileSync(cfg.file));
  const { width, height } = cape;
  const out = Buffer.from(cape.rgba);

  // Wipe the old auto-baked elytra so nothing bleeds through the cutout
  for (let y = 0; y < 22; y++) for (let x = 22; x < 64; x++) put(out, width, x, y, [0, 0, 0, 0]);

  const wing = buildWing(cape, cfg);
  // Outer face: spine on the right so the leading edge faces outward in-game
  for (let y = 0; y < H; y++) {
    for (let x = 0; x < W; x++) {
      put(out, width, 24 + (W - 1 - x), 2 + y, wing[y][x]);
      // Inner face shows from behind while flying, keep it near full brightness
      put(out, width, 36 + x, 2 + y, wing[y][x][3] ? shade(wing[y][x], 0.9) : wing[y][x]);
    }
    const outer = WIDTH[y] === W ? EDGE : [0, 0, 0, 0];
    for (let d = 0; d < 2; d++) {
      put(out, width, 22 + d, 2 + y, outer);
      put(out, width, 34 + d, 2 + y, shade(wing[y][0], 0.6));
    }
  }
  for (let x = 0; x < W; x++) {
    put(out, width, 24 + x, 0, TRIM);
    put(out, width, 24 + x, 1, shade(TRIM, 0.85));
    put(out, width, 34 + x, 0, shade(TRIM, 0.6));
    put(out, width, 34 + x, 1, shade(TRIM, 0.5));
  }

  put(out, width, ELYTRA_MARKER.x, ELYTRA_MARKER.y, ELYTRA_MARKER.color);
  fs.writeFileSync(cfg.file, writePngRgba(width, height, out));
  console.log(`Painted elytra into ${path.relative(process.cwd(), cfg.file)}`);
}

CAPES.forEach(paint);
