/**
 * cosmetics.cjs vs xclient_core::cosmetics: the skins/capes library over library.json files of
 * every shape (missing files, duplicates by content, favorites, the 120-item trim, the built-in
 * cape), importing from disk, data URLs, https URLs (allowed/blocked hosts, redirects, failures,
 * not-a-PNG) and Modrinth projects (PNG files, zips with several textures), favorites, renames
 * and removal.
 *
 * Ids made from a file's path differ between the two case folders, so they compare as
 * "<kind>-<id>"; everything else, including library.json on disk, compares as is.
 */
const { loadAt } = require('../lib/loadAt.cjs');
const { install, uninstall, setNow, fakeApp } = require('../lib/fakeTime.cjs');
const { zipBuffer } = require('../lib/fixtures.cjs');
const { writePngRgba } = require('../../../electron/elytraBake.cjs');
const path = require('path');

const NOW = 1_760_000_000_000;
const png = (w, h, fill = 7) => writePngRgba(w, h, Buffer.alloc(w * h * 4, fill));
const b64 = (b) => Buffer.from(b).toString('base64');
const SKIN = png(64, 64, 1);
const SKIN2 = png(64, 32, 2);
const CAPE = png(64, 32, 3);
const BIG = png(64, 64, 9);
const ANIM = png(64, 96, 4);
const PACK = zipBuffer({
  'assets/minecraft/textures/entity/player/wide/steve.png': { bytes: b64(SKIN) },
  'pack.png': { bytes: b64(png(16, 16)) },
  'textures/cape.png': { bytes: b64(CAPE) },
  'readme.txt': 'x',
});
const ONLY_SMALL = zipBuffer({ 'a/b/c/icon.png': { bytes: b64(png(8, 8)) }, 'z.png': { bytes: b64(png(8, 8, 5)) } });

const blob = (n) => `$HOST/dl/blob/${n}`;
const MOCK = {
  __blobs: { 'skin.png': b64(SKIN), 'cape.png': b64(CAPE), 'pack.zip': b64(PACK), 'small.zip': b64(ONLY_SMALL), 'text.txt': b64('not a png'), 'anim.png': b64(ANIM) },
  __hosts: {
    'textures.minecraft.net/texture/abc': 'skin.png',
    'example.com/cape.png': 'cape.png',
    'example.com/moved': 'redirect:$HOST/dl/blob/skin.png',
    'example.com/text': 'text.txt',
    'example.com/cut': 'redirect:$HOST/dl/cut/5000',
    'example.com/gone': 'missing',
  },
  skinproj: { undefined: [{ name: 'Cool Skin', files: [{ filename: 'cool skin!.png', url: blob('skin.png'), primary: true }] }] },
  capezip: { undefined: [{ name: 'Cape Pack', files: [{ filename: 'pack.zip', url: blob('pack.zip') }] }] },
  smallzip: { undefined: [{ files: [{ url: blob('small.zip') }] }] },
  textproj: { undefined: [{ files: [{ filename: 'notes.txt', url: blob('text.txt') }] }] },
  nofile: { undefined: [{ files: [] }] },
  empty: { undefined: [] },
  down: { undefined: '500' },
};

const fresh = (dir) => loadAt('cosmetics.cjs', path.join(dir, 'electron'));

function entry(id, kind, file, extra = {}) {
  return { id, kind, title: id, filePath: `$DIR\\appdata\\.xclient\\cosmetics\\${kind === 'cape' ? 'capes' : 'skins'}\\${file}`, source: 'local', projectId: null, addedAt: 1, ...extra };
}

function fixture(rng) {
  const fx = { '.keep': '' };
  const root = 'appdata/.xclient/cosmetics';
  if (rng.chance(0.7)) fx['electron/assets/x-client-cape.png'] = { bytes: b64(CAPE) };
  const skins = [];
  const capes = [];
  const files = [['a.png', SKIN], ['b.png', SKIN2], ['c.png', SKIN], ['big.png', BIG]];
  for (const [name, data] of files) {
    if (!rng.chance(0.8)) continue;
    fx[`${root}/skins/${name}`] = { bytes: b64(data) };
    skins.push(entry(`skin-${name[0]}`, 'skin', name, rng.chance(0.3) ? { favorite: true } : rng.chance(0.2) ? { hash: 'stale' } : {}));
  }
  if (rng.chance(0.3)) skins.push(entry('skin-missing', 'skin', 'missing.png'));
  if (rng.chance(0.2)) for (let i = 0; i < 125; i++) skins.push(entry(`skin-x${i}`, 'skin', 'a.png'));
  if (rng.chance(0.6)) {
    fx[`${root}/capes/cape1.png`] = { bytes: b64(CAPE) };
    capes.push(entry('cape-1', 'cape', 'cape1.png'));
  }
  if (rng.chance(0.4)) capes.push({ ...entry('builtin-xclient-cape', 'cape', 'x-client-cape.png'), source: 'builtin', addedAt: 5, title: 'Old name' });
  const lib = rng.int(10);
  if (lib === 0) fx[`${root}/library.json`] = rng.pick(['broken', 'null', '{"skins":"x"}', '[]']);
  else if (lib === 1) fx[`${root}/library.json`] = JSON.stringify({ skins: [null, ...skins], capes });
  else if (lib < 9) fx[`${root}/library.json`] = JSON.stringify({ skins, capes }, null, 2).split('$DIR').join('$JDIR');
  if (rng.chance(0.8)) {
    fx['picked/My Skin (1).png'] = { bytes: b64(rng.pick([SKIN, png(64, 64, 6)])) };
    fx['picked/CAPE.PNG'] = { bytes: b64(CAPE) };
    fx['picked/notes.txt'] = 'x';
  }
  return fx;
}

function normalize(v) {
  return JSON.parse(
    JSON.stringify(v).replace(/connect ECONNREFUSED [\d.:]+|error sending request for url \([^)]*\)|\baborted\b|socket hang up|error decoding response body|request or response body error/g, 'TRANSPORT'),
  );
}

module.exports = {
  name: 'cosmetics',
  module: 'cosmetics.cjs',
  mock: MOCK,
  normalize,
  normalizeText: (s) => s.replace(/(skin|cape)-[0-9a-f]{10}/g, '$1-<id>'),
  errorClass: () => 'threw',
  before() {
    install();
    setNow(NOW);
  },
  after: uninstall,
  node: {
    list: (_, [dir]) => fresh(dir).listCosmetics(fakeApp(path.join(dir, 'appdata'))),
    importFile: (_, [dir, o]) => fresh(dir).importCosmeticFile(fakeApp(path.join(dir, 'appdata')), o),
    update: (_, [dir, o]) => fresh(dir).updateCosmetic(fakeApp(path.join(dir, 'appdata')), o),
    remove: (_, [dir, o]) => fresh(dir).removeCosmetic(fakeApp(path.join(dir, 'appdata')), o),
    importUrl: (_, [dir, o]) => fresh(dir).importFromUrl(fakeApp(path.join(dir, 'appdata')), o).catch((e) => ({ threw: String(e?.message || e) })),
    importModrinth: (_, [dir, o]) => fresh(dir).importFromModrinth(fakeApp(path.join(dir, 'appdata')), o).catch((e) => ({ threw: /Download failed|TRANSPORT|aborted|Too many/.test(e?.message) ? e.message : 'threw' })),
  },
  cases(rng, count) {
    const out = [];
    for (let i = 0; i < Math.max(200, Math.floor(count / 6)); i++) {
      const k = rng.int(20);
      const kind = rng.pick(['skin', 'cape', undefined, 'other']);
      const fx = fixture(rng);
      if (k < 3) out.push({ fn: 'list', args: ['$DIR'], fixture: fx });
      else if (k < 6) {
        const o = { kind, filePath: rng.pick(['$DIR\\picked\\My Skin (1).png', '$DIR\\picked\\CAPE.PNG', '$DIR\\picked\\notes.txt', '$DIR\\picked\\missing.png', '']) };
        if (rng.chance(0.5)) o.title = rng.pick(['Mine', '', 'Ünï']);
        if (rng.chance(0.3)) o.variant = rng.pick(['slim', 'classic', 'weird']);
        if (rng.chance(0.2)) o.source = rng.pick(['library', null]);
        out.push({ fn: 'importFile', args: ['$DIR', o], fixture: fx });
      } else if (k < 9) {
        const o = { kind: rng.pick(['skin', 'skin', 'cape']), id: rng.pick(['skin-a', 'skin-b', 'skin-a', 'cape-1', 'builtin-xclient-cape', 'nope', undefined]) };
        if (rng.chance(0.5)) o.favorite = rng.pick([true, false, 'yes']);
        if (rng.chance(0.4)) o.variant = rng.pick(['slim', 'classic', 'x']);
        if (rng.chance(0.4)) o.title = rng.pick(['  New name  ', '', 'x'.repeat(60), '😀'.repeat(30)]);
        out.push({ fn: rng.chance(0.7) ? 'update' : 'remove', args: ['$DIR', o], fixture: fx });
      } else if (k < 15) {
        const o = { kind };
        o.url = rng.pick([
          `data:image/png;base64,${b64(SKIN)}`, `data:image/png;base64,${b64(CAPE)}`, 'data:image/png;base64,QUJD', `data:image/png;base64,${b64(SKIN).slice(0, 30)}==${b64(SKIN).slice(30)}`,
          'http://textures.minecraft.net/texture/abc', 'https://textures.minecraft.net/texture/abc', 'https://example.com/cape.png', 'https://example.com/moved',
          'https://example.com/text', 'https://example.com/cut', 'https://example.com/gone', 'http://example.com/x.png', 'https://localhost/x.png',
          'https://127.0.0.1/x.png', 'https://192.168.1.5/x.png', 'https://printer.local/x.png', 'https://[::1]/x.png', 'ftp://x/y.png', 'not a url', '',
          'https://172.16.0.1/a.png', 'https://172.32.0.1/a.png', '  https://example.com/cape.png  ', 'https://Example.COM/cape.png',
        ]);
        if (rng.chance(0.5)) o.title = rng.pick(['My skin', 'a/b\\c', 'x'.repeat(60), '']);
        if (rng.chance(0.3)) o.variant = rng.pick(['slim', 'classic']);
        out.push({ fn: 'importUrl', args: ['$DIR', o], fixture: fx });
      } else {
        const o = { kind, projectId: rng.pick(['skinproj', 'capezip', 'smallzip', 'textproj', 'nofile', 'empty', 'down', '', null]) };
        if (rng.chance(0.4)) o.title = 'Given title';
        out.push({ fn: 'importModrinth', args: ['$DIR', o], fixture: fx });
      }
    }
    return out;
  },
};
