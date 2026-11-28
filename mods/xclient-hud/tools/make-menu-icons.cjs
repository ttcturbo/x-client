/**
 * Draws the Right Shift menu icon atlas: flat white pixel glyphs with a soft drop shadow,
 * in the clean style of Lunar Client's mod tiles. Each icon is a small ASCII bitmap
 * ('#' white, 'o' grey), centered in a 16x16 grid and scaled to a 64px cell.
 *
 *   node mods/xclient-hud/tools/make-menu-icons.cjs
 *
 * ORDER must match MenuIcons.ORDER.
 */
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');

const ORDER = [
  'fps', 'armor', 'keystrokes', 'compass', 'clock', 'session', 'coords', 'ping',
  'potions', 'crosshair', 'direction', 'waypoints', 'death_waypoints', 'font', 'settings', 'all',
  'hud', 'gear', 'close', 'record', 'edit', 'tab_all', 'tab_hud', 'tab_waypoints',
  'tab_fonts', 'tab_settings', 'tab_visuals', 'chat_keys', 'fullbright', 'slow_swing', 'motionBlur', 'toggle_sprint',
  'hide_health', 'hide_hunger', 'always_day', 'always_night', 'memory', 'crystal', 'shaders', 'search',
  'saturation', 'reach', 'combo', 'speed', 'server', 'day', 'no_hurt_cam', 'clear_weather',
  'no_fov_effects', 'items', 'cooldowns', 'target', 'totem_pops', 'pearl_timer', 'pack', 'food',
];

const G = {
  fps: `
....######....
..##......##..
.#.#......#.#.
#............#
#.........#..#
#........#...#
#.....###....#
#.....##.....#
#............#
.############.`,
  armor: `
####....####
#####..#####
############
############
..########..
..########..
..########..
..########..
..########..`,
  keystrokes: `
.....####.....
.....#..#.....
.....#..#.....
.....####.....
..............
####.####.####
#..#.#..#.#..#
#..#.#..#.#..#
####.####.####
..............
##############
#............#
##############`,
  compass: `
....######....
..##......##..
.#....##....#.
.#....##....#.
#....####....#
#....####....#
#...######...#
#...oooooo...#
#....oooo....#
#....oooo....#
.#....oo....#.
.#....oo....#.
..##......##..
....######....`,
  clock: `
....######....
..##......##..
.#..........#.
.#....#.....#.
#.....#......#
#.....#......#
#.....#......#
#.....#####..#
#............#
#............#
.#..........#.
.#..........#.
..##......##..
....######....`,
  session: `
##########
.#......#.
.#......#.
..#....#..
...#oo#...
....##....
...#..#...
..#.oo.#..
.#.oooo.#.
.#oooooo#.
##########`,
  coords: `
...####...
..#....#..
.#..##..#.
.#.#..#.#.
.#.#..#.#.
.#..##..#.
..#....#..
..#....#..
...#..#...
...#..#...
....##....`,
  ping: `
.........##
.........##
......##.##
......##.##
...##.##.##
...##.##.##
##.##.##.##
##.##.##.##
##.##.##.##`,
  potions: `
...####...
....##....
....##....
...#..#...
..#....#..
.#......#.
#........#
#oooooooo#
#oooooooo#
#oooooooo#
.#oooooo#.
..######..`,
  crosshair: `
......#......
......#......
......#......
......#......
.............
.............
####..#..####
.............
.............
......#......
......#......
......#......
......#......`,
  direction: `
....##....
...####...
..######..
.########.
##########
...####...
...####...
...####...
...####...
...####...`,
  waypoints: `
##.........
########...
##########.
##########.
########...
##.........
##.........
##.........
##.........
##.........
##.........`,
  death_waypoints: `
..######..
.########.
##########
##..##..##
##..##..##
##########
####..####
.########.
..#.##.#..
..######..`,
  font: `
....##....
...####...
...#..#...
..##..##..
..#....#..
.########.
.##....##.
##......##
##......##`,
  gear: `
.....##.....
.##.####.##.
.##########.
..###..###..
.###....###.
####....####
####....####
.###....###.
..###..###..
.##########.
.##.####.##.
.....##.....`,
  all: `
####.####
####.####
####.####
####.####
.........
####.####
####.####
####.####
####.####`,
  hud: `
##############
#............#
#.##.......#.#
#..........#.#
#............#
#............#
#.####.......#
#............#
##############
.....####.....
...########...`,
  close: `
##......##
###....###
.###..###.
..######..
...####...
...####...
..######..
.###..###.
###....###
##......##`,
  record: `
...####...
.##....##.
.#......#.
#...##...#
#..####..#
#..####..#
#...##...#
.#......#.
.##....##.
...####...`,
  edit: `
.........##.
........####
.......####.
......####..
.....####...
....####....
...####.....
..####......
.###........
##..........`,
  eye: `
....######....
..##......##..
.#....##....#.
#....####....#
#....####....#
.#....##....#.
..##......##..
....######....`,
  chat_keys: `
.############.
#............#
#.########...#
#............#
#.#####......#
#............#
.############.
..##..........
.#............`,
  fullbright: `
...####...
.##....##.
#........#
#........#
#........#
.#......#.
..#....#..
...####...
...####...
....##....`,
  slow_swing: `
...........##
..........###
.........###.
........###..
.......###...
......###....
.#...###.....
..#.###......
...###.......
..#.#........
.#...#.......
#............`,
  motionBlur: `
....########
............
..##########
............
############
............
..##########
............
....########`,
  toggle_sprint: `
.......##.
.......##.
....####..
...#.###.#
..#..##...
....###...
....#..#..
...#....#.
..#.....#.
.#........`,
  heart: `
.###..###.
##########
##########
##########
.########.
..######..
...####...
....##....`,
  drumstick: `
.....####.
....######
...#######
...#######
...######.
..#.####..
.#........
##........
##........`,
  sun: `
......#......
..#...#...#..
...#.....#...
.....###.....
....#####....
##..#####..##
....#####....
.....###.....
...#.....#...
..#...#...#..
......#......`,
  moon: `
...####...
.####.....
####......
###.......
###.......
###.......
####......
.####...##
..#######.
....###...`,
  memory: `
.#.#.#.#.#.#.
#############
#...........#
#.###...###.#
#.###...###.#
#...........#
#############
.#.#.#.#.#.#.`,
  crystal: `
....##....
...#..#...
..#....#..
.#..##..#.
#..####..#
#..####..#
.#..##..#.
..#....#..
...#..#...
....##....`,
  shaders: `
...#.......
...#.......
..###......
#######....
..###....#.
...#....###
...#.....#.
.......#...
......###..
.......#...`,
  search: `
..####....
.#....#...
#......#..
#......#..
#......#..
#......#..
.#....#...
..####.#..
.......##.
........##`,
  saturation: `
....#o....
...##oo...
..###ooo..
.####oooo.
#####ooooo
#####ooooo
#####ooooo
.####oooo.
..###ooo..`,
  reach: `
..#.......#..
.##.......##.
#############
.##.......##.
..#.......#..`,
  combo: `
....#####
...#####.
..#####..
.########
....####.
...####..
..###....
.##......`,
  speed: `
#...#.....
##..##....
.##..##...
..##..##..
...##..##.
..##..##..
.##..##...
##..##....
#...#.....`,
  server: `
############
#.##.......#
############
............
############
#.##.......#
############
............
############
#.##.......#
############`,
  camera: `
...####.....
############
#....##....#
#...#..#...#
#...#..#...#
#....##....#
############`,
  items: `
..########..
.#........#.
############
#..........#
#....##....#
#....##....#
#..........#
#..........#
############`,
  cooldowns: `
....####....
.....##.....
...######...
.##......##.
.#....#...#.
#.....#....#
#.....###..#
#..........#
.#........#.
.##......##.
...######...`,
  target: `
....######....
..##......##..
.#....##....#.
.#..######..#.
#...#....#...#
#..##.##.##..#
#..##.##.##..#
#...#....#...#
.#..######..#.
.#....##....#.
..##......##..
....######....`,
  totem_pops: `
...######...
..#.#..#.#..
..########..
...#.##.#...
#..######..#
############
#..######..#
...######...
...##..##...
..###..###..`,
  pearl_timer: `
...####...
.##oooo##.
#oo####oo#
#o##..##o#
#o#....#o#
#o#....#o#
#o##..##o#
#oo####oo#
.##oooo##.
...####...`,
  pack: `
############
#..........#
#.##.......#
#.##....#..#
#......###.#
#..#..#####
#.###.#####
############`,
  food: `
.....##.....
......#.....
..###.#.###.
.##########.
############
############
############
############
.##########.
..########..
...##..##...`,
  cloud: `
....####....
...#....#...
.###.....##.
#..........#
#..........#
.##########.`,
};

// Which glyph each slot uses, and whether it gets a "turned off" slash.
const MAP = {
  settings: 'gear', tab_all: 'all', tab_hud: 'hud', tab_waypoints: 'waypoints', tab_fonts: 'font',
  tab_settings: 'gear', tab_visuals: 'eye', hide_health: 'heart', hide_hunger: 'drumstick',
  always_day: 'sun', day: 'sun', always_night: 'moon', no_hurt_cam: 'camera', clear_weather: 'cloud',
  no_fov_effects: 'eye',
};
const SLASHED = new Set(['hide_health', 'hide_hunger', 'no_hurt_cam', 'clear_weather', 'no_fov_effects']);

function grid(name) {
  const src = G[name];
  if (!src) throw new Error(`No glyph for ${name}`);
  const rows = src.split('\n').filter((r) => r.length);
  const w = Math.max(...rows.map((r) => r.length));
  const h = rows.length;
  if (w > 14 || h > 14) throw new Error(`${name} is ${w}x${h}; max 14x14`);
  const out = Array.from({ length: 16 }, () => Array(16).fill(0));
  const ox = Math.floor((16 - w) / 2);
  const oy = Math.floor((16 - h) / 2);
  rows.forEach((r, y) =>
    [...r].forEach((c, x) => {
      if (c === '#') out[oy + y][ox + x] = 1;
      else if (c === 'o') out[oy + y][ox + x] = 2;
    }),
  );
  return out;
}

function slash(g) {
  for (let i = 1; i < 15; i++) {
    g[i][i + 1] = 0; // gap so the slash reads over the glyph
    g[i][i] = 1;
  }
}

const CELL = 64;
const COLS = 8;
const S = CELL / 16;
const W = CELL * COLS;
const H = CELL * Math.ceil(ORDER.length / COLS);
const px = Buffer.alloc(W * H * 4);
const WHITE = [242, 242, 245, 255];
const GREY = [150, 150, 162, 255];
const SHADOW = [0, 0, 0, 120];

function put(x, y, [r, g, b, a]) {
  if (x < 0 || y < 0 || x >= W || y >= H) return;
  const i = (y * W + x) * 4;
  const ea = px[i + 3] / 255;
  const na = a / 255;
  const oa = na + ea * (1 - na);
  if (oa <= 0) return;
  px[i] = Math.round((r * na + px[i] * ea * (1 - na)) / oa);
  px[i + 1] = Math.round((g * na + px[i + 1] * ea * (1 - na)) / oa);
  px[i + 2] = Math.round((b * na + px[i + 2] * ea * (1 - na)) / oa);
  px[i + 3] = Math.round(oa * 255);
}

ORDER.forEach((id, n) => {
  const g = grid(MAP[id] || id);
  if (SLASHED.has(id)) slash(g);
  const cx = (n % COLS) * CELL;
  const cy = Math.floor(n / COLS) * CELL;
  for (const pass of ['shadow', 'fill']) {
    for (let y = 0; y < 16; y++) {
      for (let x = 0; x < 16; x++) {
        const v = g[y][x];
        if (!v) continue;
        const col = pass === 'shadow' ? SHADOW : v === 1 ? WHITE : GREY;
        const off = pass === 'shadow' ? 2 : 0;
        for (let dy = 0; dy < S; dy++) {
          for (let dx = 0; dx < S; dx++) put(cx + x * S + dx + off, cy + y * S + dy + off, col);
        }
      }
    }
  }
});

function png(w, h, rgba) {
  const table = Array.from({ length: 256 }, (_, n) => {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    return c >>> 0;
  });
  const crc = (buf) => {
    let c = 0xffffffff;
    for (const b of buf) c = table[(c ^ b) & 0xff] ^ (c >>> 8);
    return (c ^ 0xffffffff) >>> 0;
  };
  const chunk = (type, data) => {
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length);
    const td = Buffer.concat([Buffer.from(type), data]);
    const c = Buffer.alloc(4);
    c.writeUInt32BE(crc(td));
    return Buffer.concat([len, td, c]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  const raw = Buffer.alloc((w * 4 + 1) * h);
  for (let y = 0; y < h; y++) rgba.copy(raw, y * (w * 4 + 1) + 1, y * w * 4, (y + 1) * w * 4);
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', zlib.deflateSync(raw)),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

const out = path.join(__dirname, '..', 'src/main/resources/assets/xclienthud/textures/gui/menu_icons.png');
fs.writeFileSync(out, png(W, H, px));
console.log(`Wrote ${ORDER.length} icons · ${W}x${H} → ${out}`);
