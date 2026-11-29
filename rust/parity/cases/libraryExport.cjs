/**
 * libraryExport.cjs vs xclient_core::library_export: zipping the mods / resource packs library
 * for export (through a stubbed save dialog) or sharing (temp folder), over libraries with
 * every kind of name (dot files, temp names, X Client's own jars, Unicode, names that sort
 * differently by case), nested and empty folders, read-only files, file times from 1970 to
 * past 2107, and destinations that are folders, read-only, missing parents or blocked by a file.
 *
 * Zips are compared header by header (order, flags, method, DOS time, CRC, sizes, attributes,
 * data), all but the deflate bytes themselves. The stubbed dialog, clipboard and "show in
 * folder" calls are compared too.
 */
const fs = require('fs');
const path = require('path');
const zlib = require('zlib');
const { install, uninstall, setNow } = require('../lib/fakeTime.cjs');
const { ELECTRON } = require('../lib/loadAt.cjs');

const NOW = 1_760_000_000_000;
let stub = null;
let RealDate = null;

/** Every header field adm-zip sets, except the compressed bytes. */
function dumpZip(file) {
  const b = fs.readFileSync(file);
  let eocd = b.length - 22;
  while (eocd >= 0 && b.readUInt32LE(eocd) !== 0x06054b50) eocd--;
  if (eocd < 0) return { notZip: b.length };
  const n = b.readUInt16LE(eocd + 10);
  const out = { n, total: b.readUInt16LE(eocd + 8), disk: b.readUInt32LE(eocd + 4), comment: b.readUInt16LE(eocd + 20), cdAt: b.readUInt32LE(eocd + 16) === eocd - b.readUInt32LE(eocd + 12), entries: [] };
  let p = b.readUInt32LE(eocd + 16);
  for (let i = 0; i < n; i++) {
    const f = (o, w = 2) => (w === 2 ? b.readUInt16LE(p + o) : b.readUInt32LE(p + o));
    const nl = f(28);
    const loc = f(42, 4);
    const lnl = b.readUInt16LE(loc + 26);
    const lel = b.readUInt16LE(loc + 28);
    const csize = f(20, 4);
    const raw = b.subarray(loc + 30 + lnl + lel, loc + 30 + lnl + lel + csize);
    const method = f(10);
    const data = method === 8 ? zlib.inflateRawSync(raw) : raw;
    out.entries.push({
      name: b.subarray(p + 46, p + 46 + nl).toString('utf8'),
      made: f(4), need: f(6), flags: f(8), method, time: f(12, 4), crc: f(16, 4), usize: f(24, 4),
      extra: f(30), comment: f(32), disk: f(34), iattr: f(36), eattr: f(38, 4).toString(16),
      // The local header must agree with the central one.
      local: [b.readUInt32LE(loc) === 0x04034b50, b.readUInt16LE(loc + 4) === f(6), b.readUInt16LE(loc + 6) === f(8), b.readUInt16LE(loc + 8) === method, b.readUInt32LE(loc + 10) === f(12, 4), b.readUInt32LE(loc + 14) === f(16, 4), b.readUInt32LE(loc + 18) === csize, b.readUInt32LE(loc + 22) === f(24, 4), b.subarray(loc + 30, loc + 30 + lnl).equals(b.subarray(p + 46, p + 46 + nl)), lel].join(),
      data: data.length === f(24, 4) && zlib.crc32(data) === f(16, 4) ? data.toString('base64') : 'BAD DATA',
    });
    p += 46 + nl + f(30) + f(32);
  }
  return out;
}

function normalize(v) {
  const res = v?.ok?.result;
  if (res?.path && fs.existsSync(res.path) && fs.statSync(res.path).isFile()) return { ...v, zip: dumpZip(res.path) };
  return v;
}

async function exportZip(mod, [dir, opts, answer]) {
  stub = { answer, dialog: null, effects: [] };
  const prevTemp = process.env.TEMP;
  const prevTmp = process.env.TMP;
  process.env.TEMP = path.join(dir, 'tmp');
  process.env.TMP = path.join(dir, 'tmp');
  try {
    const app = { getPath: (k) => path.join(dir, { appData: 'appdata', documents: 'docs' }[k]) };
    const result = opts === '$undefined' ? await mod.exportLibraryZip(app) : await mod.exportLibraryZip(app, opts);
    return { result, dialog: stub.dialog, effects: stub.effects };
  } finally {
    process.env.TEMP = prevTemp;
    process.env.TMP = prevTmp;
  }
}

const T = (text, mtime, extra = {}) => ({ text, mtime, ...extra });
const TIMES = [1_700_000_000, 1_700_000_001, 1_700_000_001.999, 0, 315_532_799, 315_532_800, 4_102_444_800, 4_354_819_201, 4_370_000_000, 1_741_510_800, 1_762_074_000, 946_684_799];
const TOP_FILES = [
  'sodium.jar', 'Iris.jar', 'lithium.jar.disabled', '.hidden.jar', '.xclient-state', 'x.tmp', 'y.TEMP', 'notes.temp.txt',
  'cape-provider-1.2.jar', 'Cape-Provider.jar.DISABLED', 'xclient-hud-1.jar.disabled', 'fps-hud-2.jar', 'fps-hud.jar', 'armor-hud-.jar',
  'keystrokes-hud-1.jar.disabled.bak', 'crosshair-hud-x.JAR', 'xclient-title-a.jar', 'xclient-viewmodel-b.jar', 'xclient-other.jar',
  'ünïcode.jar', 'émoji 😀.jar', 'Ärger.jar', 'Z.jar', 'a.jar', 'B.jar', '_under.jar', '-dash.jar', '10.jar', '9.jar', 'İstanbul.jar', 'ß.jar', 'temp2', 'mytmp',
];
const TOP_DIRS = ['temp', 'TMP', 'Cache', 'Pack Folder', 'pack folder 2', 'Faithful', 'émoji dir 😀', '.git', 'zzz'];
const INNER = ['pack.mcmeta', '.hidden', 'temp', 'x.tmp', 'assets/minecraft/textures/a.png', 'assets/minecraft/sounds/B.ogg', 'Assets2/Ü.txt', 'deep/a/b/c/d/e.txt', 'cape-provider-1.jar'];

function library(rng, folder) {
  const fx = {};
  const root = `appdata/.xclient/${folder}`;
  const n = rng.int(7);
  for (let i = 0; i < n; i++) {
    const name = rng.pick(TOP_FILES);
    const body = rng.chance(0.15) ? '' : rng.chance(0.3) ? 'x'.repeat(rng.int(3000)) : `${name} ${rng.int(1000)}`;
    fx[`${root}/${name}`] = T(body, rng.pick(TIMES), rng.chance(0.15) ? { readonly: true } : {});
  }
  const d = rng.int(3);
  for (let i = 0; i < d; i++) {
    const dname = rng.pick(TOP_DIRS);
    if (fx[`${root}/${dname}`]) continue;
    if (rng.chance(0.2)) {
      fx[`${root}/${dname}/`] = { dir: true };
      continue;
    }
    for (let j = 0, m = 1 + rng.int(4); j < m; j++) {
      const rel = rng.pick(INNER);
      if (Object.keys(fx).some((k) => k.startsWith(`${root}/${dname}/${rel}/`) || `${root}/${dname}/${rel}`.startsWith(`${k}/`))) continue;
      fx[`${root}/${dname}/${rel}`] = T(rng.chance(0.2) ? '' : `${rel}\n`, rng.pick(TIMES), rng.chance(0.1) ? { readonly: true } : {});
    }
    if (rng.chance(0.3)) fx[`${root}/${dname}/empty sub/`] = { dir: true };
  }
  return fx;
}

const OPTS = [{ kind: 'mods' }, { kind: 'resourcepacks' }, { kind: 'RESOURCEPACKS' }, {}, '$undefined', 'str', 7, [], { mode: 'share' }, { mode: 'SHARE' }, { kind: 'resourcepacks', mode: 'share' }, { kind: 'mods', mode: 'export' }];
const ANSWERS = [
  { canceled: true },
  { canceled: false, filePath: '' },
  { canceled: true, filePath: '$DIR\\out\\c.zip' },
  { canceled: false, filePath: '$DIR\\out\\x.zip' },
  { canceled: false, filePath: '$DIR\\out\\x' },
  { canceled: false, filePath: '$DIR\\out\\x.ZIP' },
  { canceled: false, filePath: '$DIR\\out\\x.zip.bak' },
  { canceled: false, filePath: '$DIR\\new\\deep\\er\\x.zip' },
  { canceled: false, filePath: '$DIR\\docs\\isdir.zip' },
  { canceled: false, filePath: '$DIR\\docs\\ro.zip' },
  { canceled: false, filePath: '$DIR\\docs\\existing.zip' },
  { canceled: false, filePath: '$DIR\\afile\\x.zip' },
];

module.exports = {
  name: 'libraryExport',
  module: 'libraryExport.cjs',
  normalize,
  before() {
    install();
    setNow(NOW);
    // dateStamp() calls `new Date()`, which doesn't read Date.now: freeze that too.
    RealDate = global.Date;
    global.Date = class extends RealDate {
      constructor(...args) {
        super(...(args.length ? args : [RealDate.now()]));
      }
    };
    const electronPath = require.resolve('electron', { paths: [ELECTRON] });
    require.cache[electronPath] = {
      id: electronPath,
      filename: electronPath,
      loaded: true,
      exports: {
        BrowserWindow: { getFocusedWindow: () => null },
        dialog: {
          showSaveDialog: async (_win, o) => {
            stub.dialog = { title: o.title, defaultPath: o.defaultPath };
            return stub.answer;
          },
        },
        clipboard: { writeText: (p) => stub.effects.push(['clipboard', p]) },
        shell: { showItemInFolder: (p) => stub.effects.push(['show', p]) },
      },
    };
  },
  after() {
    global.Date = RealDate;
    uninstall();
  },
  node: {
    exportLibraryZip: exportZip,
  },
  cases(rng, count) {
    const out = [];
    for (const n of [...TOP_FILES, ...TOP_DIRS, '', '.', '..', 'TEMP', 'a.Tmp', 'cape-provider.jar\n', 'fps-hud-\n.jar', null, 42]) {
      out.push({ fn: 'isBridgeOrInjectedJar', args: [n] });
      out.push({ fn: 'shouldSkipExportEntry', args: [n] });
    }
    const base = () => ({ 'docs/isdir.zip/': { dir: true }, 'docs/ro.zip': T('old', 1_700_000_000, { readonly: true }), 'docs/existing.zip': T('old zip', 1_700_000_000), afile: 'x' });
    const lib = { 'appdata/.xclient/mods/a.jar': T('a', 1_700_000_000), 'appdata/.xclient/mods/Pack/x.txt': T('x', 1_700_000_000) };
    const ok = { canceled: false, filePath: '$DIR\\out\\x.zip' };
    // Fixed cases.
    out.push({ fn: 'exportLibraryZip', args: ['$DIR', { kind: 'mods' }, ok], fixture: { ...base() } });
    out.push({ fn: 'exportLibraryZip', args: ['$DIR', { kind: 'mods' }, ok], fixture: { ...base(), 'appdata/.xclient/mods/.only-hidden': 'x', 'appdata/.xclient/mods/temp/a': 'x' } });
    out.push({ fn: 'exportLibraryZip', args: ['$DIR', { kind: 'mods' }, ok], fixture: { ...base(), 'appdata/.xclient/mods': 'a file' } });
    out.push({ fn: 'exportLibraryZip', args: ['$DIR', null, ok], fixture: { ...base(), ...lib } });
    // Only an empty folder: counted, but the zip has no entries.
    out.push({ fn: 'exportLibraryZip', args: ['$DIR', { kind: 'mods' }, ok], fixture: { ...base(), 'appdata/.xclient/mods/empty/': { dir: true } } });
    // A file in the way of a missing folder: adm-zip's error. Only once per run, since adm-zip
    // keeps the first path in that message for the life of the process (the port does too).
    out.push({ fn: 'exportLibraryZip', args: ['$DIR', { kind: 'mods' }, { canceled: false, filePath: '$DIR\\afile\\sub\\x.zip' }], fixture: { ...base(), ...lib } });
    for (const answer of ANSWERS) out.push({ fn: 'exportLibraryZip', args: ['$DIR', { kind: 'mods' }, answer], fixture: { ...base(), ...lib } });
    for (const opts of OPTS) out.push({ fn: 'exportLibraryZip', args: ['$DIR', opts, ok], fixture: { ...base(), ...lib, 'appdata/.xclient/resourcepacks/rp.zip': T('rp', 1_700_000_000) } });
    // Every name and time at once, both libraries.
    const all = {};
    TOP_FILES.forEach((n, i) => (all[`appdata/.xclient/mods/${n}`] = T(`${n}`, TIMES[i % TIMES.length])));
    TOP_DIRS.forEach((d, i) => INNER.forEach((rel, j) => (all[`appdata/.xclient/resourcepacks/${d}/${rel}`] = T(rel, TIMES[(i + j) % TIMES.length]))));
    out.push({ fn: 'exportLibraryZip', args: ['$DIR', { kind: 'mods' }, ok], fixture: { ...base(), ...all } });
    out.push({ fn: 'exportLibraryZip', args: ['$DIR', { kind: 'resourcepacks', mode: 'share' }, ok], fixture: { ...base(), ...all } });

    for (let i = 0; i < Math.max(30, Math.floor(count / 10)); i++) {
      const folder = rng.chance(0.5) ? 'mods' : 'resourcepacks';
      const opts = rng.chance(0.7) ? { kind: folder, ...(rng.chance(0.3) ? { mode: 'share' } : {}) } : rng.pick(OPTS);
      out.push({ fn: 'exportLibraryZip', args: ['$DIR', opts, rng.chance(0.8) ? ok : rng.pick(ANSWERS)], fixture: { ...base(), ...library(rng, folder), ...(rng.chance(0.3) ? library(rng, folder === 'mods' ? 'resourcepacks' : 'mods') : {}) } });
    }
    return out;
  },
};
