/**
 * Generates X Client's animated gallery capes: 64×32 frames stacked top to bottom (Cape
 * Provider's "sprite" format, one frame every 100 ms). Every effect is periodic in time, so
 * each cape loops seamlessly, and colors are blended per pixel instead of stepped bands.
 *
 *   node scripts/make-animated-capes.cjs
 */
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');

const OUT = path.join(__dirname, '..', 'electron', 'assets', 'capes');
const W = 64;
const H = 32;
const FRAMES = 48;
const TAU = Math.PI * 2;

// ---------- PNG ----------
const CRC = new Uint32Array(256).map((_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
function crc32(buf) {
  let c = 0xffffffff;
  for (const b of buf) c = CRC[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
function chunk(type, data) {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const td = Buffer.concat([Buffer.from(type, 'ascii'), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(td));
  return Buffer.concat([len, td, crc]);
}
function encodePng(w, h, rgba) {
  const stride = w * 4;
  const raw = Buffer.alloc((stride + 1) * h);
  for (let y = 0; y < h; y++) {
    // Filter "up": smooth animations compress far better than unfiltered rows.
    const o = y * (stride + 1);
    raw[o] = y === 0 ? 0 : 2;
    for (let i = 0; i < stride; i++) {
      const v = rgba[y * stride + i];
      raw[o + 1 + i] = y === 0 ? v : (v - rgba[(y - 1) * stride + i]) & 0xff;
    }
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', zlib.deflateSync(raw, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

// ---------- color helpers ----------
const clamp = (v, a = 0, b = 1) => Math.max(a, Math.min(b, v));
const mix = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
const smooth = (t) => t * t * (3 - 2 * t);
const hex = (s) => [parseInt(s.slice(1, 3), 16), parseInt(s.slice(3, 5), 16), parseInt(s.slice(5, 7), 16)];
/** Smoothly blended palette lookup, t wraps around 0..1. */
function ramp(stops, t) {
  t = ((t % 1) + 1) % 1;
  const n = stops.length;
  const f = t * n;
  const i = Math.floor(f) % n;
  return mix(stops[i], stops[(i + 1) % n], smooth(f - Math.floor(f)));
}
/** Smooth, seamlessly looping value noise from a few sine waves (no hard edges). */
function flow(x, y, p) {
  return (
    Math.sin(x * 1.7 + p) * 0.5 +
    Math.sin(y * 1.3 - p * 1.0 + Math.sin(x * 0.9 + p) * 0.8) * 0.35 +
    Math.sin((x + y) * 0.8 + p * 2.0) * 0.15
  );
}
const add = (c, k) => [c[0] + k, c[1] + k, c[2] + k];
/** Tiny twinkling sparkles from a hash: each one fades in and out once per loop. */
function sparkle(px, py, frame, density, seed) {
  const h = Math.sin(px * 127.1 + py * 311.7 + seed * 74.7) * 43758.5453;
  const r = h - Math.floor(h);
  if (r > density) return 0;
  const phase = (r / density) * TAU * 3.0;
  const v = Math.sin((frame / FRAMES) * TAU + phase);
  return Math.pow(clamp(v), 6);
}

/**
 * Where a texture pixel sits on the cape, so a design lines up on the visible back panel
 * (10×16 at 1,1), the inner side (12,1) and each elytra wing (22,0 and 34,0, 12×22).
 */
function local(x, y) {
  if (y >= 1 && y < 17 && x >= 1 && x < 11) return [(x - 1 + 0.5) / 10, (y - 1 + 0.5) / 16];
  if (y >= 1 && y < 17 && x >= 12 && x < 22) return [1 - (x - 12 + 0.5) / 10, (y - 1 + 0.5) / 16];
  if (x >= 22 && x < 34 && y < 22) return [(x - 22 + 0.5) / 12, (y + 0.5) / 22];
  if (x >= 34 && x < 46 && y < 22) return [1 - (x - 34 + 0.5) / 12, (y + 0.5) / 22];
  // Edges, top and bottom: take the nearest panel color so the sides blend with the front.
  return [clamp((x % 11) / 10), clamp((y - 1) / 16)];
}

// ---------- designs: (u, v, phase 0..1, frame, x, y) -> [r,g,b] ----------
const DESIGNS = {
  aurora: {
    title: 'Aurora',
    draw(u, v, t) {
      const p = t * TAU;
      const sky = mix(hex('#050816'), hex('#0b1033'), v);
      const curtain = Math.sin(u * 5.0 + Math.sin(v * 3.0 + p) * 1.6 + p) * 0.5 + 0.5;
      const band = Math.pow(clamp(1 - Math.abs(v - 0.42 - Math.sin(u * 3 + p) * 0.18) * 1.5), 1.2) * (0.35 + 0.65 * curtain);
      const col = ramp([hex('#22f5a8'), hex('#22d3ee'), hex('#a855f7'), hex('#22f5a8')], u * 0.6 + v * 0.3 + t);
      return mix(sky, col, clamp(band * 1.15));
    },
  },
  nebula: {
    title: 'Nebula',
    draw(u, v, t, f, x, y) {
      const p = t * TAU;
      const n = flow(u * 3.2, v * 3.2, p) * 0.5 + 0.5;
      const m = flow(v * 2.6 + 4, u * 2.4 - 2, p + 1.7) * 0.5 + 0.5;
      let c = ramp([hex('#12052e'), hex('#4c1d95'), hex('#db2777'), hex('#2563eb'), hex('#12052e')], n * 0.8 + m * 0.4);
      c = mix(hex('#07020f'), c, clamp(0.25 + n * 0.85));
      return add(c, sparkle(x, y, f, 0.05, 1) * 200);
    },
  },
  lava: {
    title: 'Lava Flow',
    draw(u, v, t) {
      const p = t * TAU;
      const heat = flow(u * 3.0, v * 4.0 + p * 0.7, p) * 0.5 + 0.5;
      const crack = Math.pow(clamp(1 - Math.abs(Math.sin(u * 3.2 + Math.sin(v * 3.0 - p) * 1.2)) * 1.3), 2.5);
      const glow = clamp(heat * 0.65 + crack * 0.5);
      return ramp([hex('#1a0603'), hex('#7f1d1d'), hex('#ea580c'), hex('#fbbf24'), hex('#fef3c7')], glow * 0.8);
    },
  },
  tide: {
    title: 'Tide',
    draw(u, v, t) {
      const p = t * TAU;
      const wave = Math.sin(v * 9.0 - p * 2 + Math.sin(u * 4.0 + p) * 1.2) * 0.5 + 0.5;
      const deep = mix(hex('#031b3a'), hex('#0369a1'), clamp(1 - v * 0.9));
      const crest = Math.pow(wave, 6);
      return mix(mix(deep, hex('#06b6d4'), wave * 0.45), hex('#e0f2fe'), crest * 0.75);
    },
  },
  sunset: {
    title: 'Sunset',
    draw(u, v, t) {
      const drift = Math.sin(t * TAU) * 0.08 + Math.sin(u * 2.0 + t * TAU) * 0.04;
      const c = ramp([hex('#1e1b4b'), hex('#7c3aed'), hex('#ec4899'), hex('#fb923c'), hex('#fde68a')], clamp(v * 0.78 + drift) * 0.8);
      const sun = Math.pow(clamp(1 - Math.hypot(u - 0.5, (v - 0.72 - Math.sin(t * TAU) * 0.05) * 1.6) * 3.0), 1.5);
      return mix(c, hex('#fff7d6'), sun * 0.8);
    },
  },
  neon: {
    title: 'Neon Pulse',
    draw(u, v, t) {
      const d = Math.hypot(u - 0.5, (v - 0.5) * 1.6);
      const ring = Math.exp(-Math.pow((d - ((t * 1.2) % 1.2)) * 9, 2));
      const ring2 = Math.exp(-Math.pow((d - (((t + 0.5) * 1.2) % 1.2)) * 9, 2));
      const col = ramp([hex('#22d3ee'), hex('#d946ef'), hex('#22d3ee')], t + d * 0.4);
      const base = mix(hex('#07070c'), hex('#151528'), 1 - d);
      const edge = Math.pow(clamp(Math.max(Math.abs(u - 0.5), Math.abs(v - 0.5)) * 2 - 0.82) * 5.5, 1.5);
      return add(mix(base, col, clamp(ring + ring2 + edge * 0.6)), 0);
    },
  },
  frost: {
    title: 'Frost',
    draw(u, v, t, f, x, y) {
      const p = t * TAU;
      const sheen = Math.pow(clamp(Math.sin((u + v) * 3.0 - p) * 0.5 + 0.5), 8);
      let c = mix(hex('#0c2340'), hex('#7dd3fc'), clamp(0.35 + (flow(u * 2.5, v * 2.5, p) * 0.5 + 0.5) * 0.45));
      c = mix(c, hex('#f0f9ff'), sheen * 0.7);
      return add(c, sparkle(x, y, f, 0.08, 7) * 160);
    },
  },
  void: {
    title: 'Void Pulse',
    draw(u, v, t, f, x, y) {
      const p = t * TAU;
      const swirl = Math.sin(Math.atan2(v - 0.5, u - 0.5) * 3 + Math.hypot(u - 0.5, v - 0.5) * 14 - p * 2);
      const d = Math.hypot(u - 0.5, (v - 0.5) * 1.4);
      const core = Math.pow(clamp(1 - d * 2.2), 1.4) * (0.65 + 0.35 * Math.sin(p));
      let c = mix(hex('#030008'), hex('#3b0764'), clamp((swirl * 0.5 + 0.5) * (1 - d) * 1.2));
      c = mix(c, hex('#c084fc'), core);
      return add(c, sparkle(x, y, f, 0.04, 3) * 150);
    },
  },
};

// ---------- render ----------
const gallery = JSON.parse(fs.readFileSync(path.join(OUT, 'gallery.json'), 'utf8')).filter((e) => e.id !== 'rainbow');
for (const [id, d] of Object.entries(DESIGNS)) {
  const rgba = new Uint8Array(W * H * FRAMES * 4);
  for (let f = 0; f < FRAMES; f++) {
    const t = f / FRAMES;
    for (let y = 0; y < H; y++) {
      for (let x = 0; x < W; x++) {
        const o = ((f * H + y) * W + x) * 4;
        // Unused texture space stays transparent, like Mojang's capes.
        if (x >= 46 || (y >= 17 && x < 22) || y >= 22) continue;
        const [u, v] = local(x, y);
        const c = d.draw(u, v, t, f, x, y);
        rgba[o] = Math.round(clamp(c[0], 0, 255));
        rgba[o + 1] = Math.round(clamp(c[1], 0, 255));
        rgba[o + 2] = Math.round(clamp(c[2], 0, 255));
        rgba[o + 3] = 255;
      }
    }
  }
  const file = `anim-${id}.png`;
  const png = encodePng(W, H * FRAMES, rgba);
  fs.writeFileSync(path.join(OUT, file), png);
  console.log(file, `${(png.length / 1024).toFixed(1)} KB`);
  const entry = { id: `anim-${id}`, title: d.title, file, animated: true };
  const i = gallery.findIndex((e) => e.id === entry.id);
  if (i >= 0) gallery[i] = entry;
  else gallery.push(entry);
}
// Animated capes first after the X Client cape.
gallery.sort((a, b) => (a.id === 'x-client' ? -1 : b.id === 'x-client' ? 1 : (b.animated ? 1 : 0) - (a.animated ? 1 : 0)));
fs.writeFileSync(path.join(OUT, 'gallery.json'), JSON.stringify(gallery, null, 2) + '\n');
const old = path.join(OUT, 'rainbow.png');
if (fs.existsSync(old)) fs.unlinkSync(old);
