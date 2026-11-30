/**
 * launchGame.cjs's library side vs xclient_core::library_sync: putting the launcher's library
 * into the game folder (mod packs first, mods and resource packs found on disk, in
 * library-files or on a fake Modrinth, dependency jars, one enable/disable pass per file), the
 * "only enabled mods" enforcement, uninstalling, the managed manifest, scanning the game folder,
 * and the small helpers (file stems, version-in-name, cached files, loaders).
 *
 * The fake Modrinth is modDownload's. Electron is a stub that records game-log lines.
 * Args are [dir, steps]; app data is `<dir>\appdata`, the game folder `<dir>\appdata\.xclient`.
 */
const fs = require('fs');
const os = require('os');
const path = require('path');
const { zipBuffer } = require('../lib/fixtures.cjs');
const md = require('./modDownload.cjs');

const ROOT = path.resolve(__dirname, '..', '..', '..');
const jar = (id, version, minecraft = '26.3', extra = {}) =>
  zipBuffer({ 'fabric.mod.json': JSON.stringify({ id, version, depends: { minecraft, ...extra.depends }, provides: extra.provides, name: extra.name }) }).toString('base64');
const b = (s) => ({ bytes: s });

async function run(_m, [dir, steps]) {
  const file = path.join(ROOT, 'electron', 'launchGame.cjs');
  const perfFile = path.join(ROOT, 'electron', 'performance.cjs');
  const electronPath = require.resolve('electron', { paths: [path.join(ROOT, 'electron')] });
  const gameLog = [];
  const electron = {
    app: { getPath: () => path.join(dir, 'appdata') },
    BrowserWindow: { getAllWindows: () => [{ webContents: { send: (ch, e) => ch === 'game-log' && gameLog.push(e.text) } }] },
  };
  const realElectron = require.cache[electronPath];
  require.cache[electronPath] = { id: electronPath, filename: electronPath, loaded: true, exports: electron };
  delete require.cache[file];
  delete require.cache[perfFile];
  const m = require(file);
  const t = m.__test;
  const app = electron.app;
  const root = path.join(dir, 'appdata', '.xclient');
  const out = [];
  try {
    for (const s of steps) {
      const logs = [];
      const onLog = (l) => logs.push(l);
      let r = null;
      try {
        switch (s.op) {
          case 'sync':
            m.ensureGameDirs(root);
            r = await m.syncLibraryFiles(app, root, s.library, { mcVersion: s.mcVersion, loader: s.loader, onLog });
            break;
          case 'syncGame':
            r = await m.syncGameLibrary(app, s.payload);
            break;
          case 'remove':
            r = m.removeGameLibraryFiles(app, s.payload);
            break;
          case 'forget':
            r = m.forgetRemovedMods(app, s.hints);
            break;
          case 'install':
            r = m.installResourcePackToGame(root, s.filePath, s.fileName, s.opts);
            break;
          case 'scan':
            r = m.scanGameLibraryFiles(app);
            break;
          case 'normalize':
            r = m.normalizeLaunchPayload(app, s.payload);
            break;
          case 'enforce':
            r = t.disableUnlistedModJars(path.join(root, 'mods'), s.wanted, s.withGameDir ? { gameDir: root, onLog } : { onLog });
            break;
          case 'findJars':
            r = s.raws.map((raw) => t.findDiskJarsForItem(path.join(root, 'mods'), raw));
            break;
          case 'cached':
            r = s.items.map(([item, base]) => t.findCachedLibraryFile(app, item, base));
            break;
          case 'pure':
            r = {
              stems: s.names.map((n) => t.fileStem(n)),
              hasMc: s.pairs.map(([n, mc]) => t.nameHasMcVersion(n, mc)),
              rp: s.items.map(([i, base]) => t.looksLikeResourcePack(i, base)),
              loader: s.loaders.map(([l, lib, n]) => t.resolveLaunchLoader(l, lib, n)),
              protected: s.names.map((n) => t.isProtectedGameMod(n)),
            };
            break;
          case 'state':
            r = { manifest: t.loadManagedManifest(root), selected: [...t.selectedResourcePacks(root)] };
            break;
          default:
            throw new Error(`unknown op ${s.op}`);
        }
      } catch (err) {
        r = { threw: err instanceof Error ? err.message : String(err) };
      }
      out.push({ r: r ?? null, logs, game: gameLog.splice(0) });
    }
  } finally {
    m.clearLogs();
    delete require.cache[file];
    delete require.cache[perfFile];
    if (realElectron) require.cache[electronPath] = realElectron;
    else delete require.cache[electronPath];
  }
  return out;
}

const X = 'appdata/.xclient';
const LIBF = `${X}/library-files`;
const MRPACK = {
  zip: {
    'modrinth.index.json': JSON.stringify({ formatVersion: 1, game: 'minecraft', name: 'Tiny Pack', versionId: '1', files: [], dependencies: { minecraft: '26.3', 'fabric-loader': '0.16.0' } }),
    'overrides/mods/packmod-1.0.jar': { bytes: jar('packmod', '1.0') },
    'overrides/resourcepacks/packrp.zip': { bytes: Buffer.from('pack zip').toString('base64') },
  },
};
const BASE_FIXTURE = {
  'lib/alpha-1.0.jar': b(jar('alpha', '1.0', '26.3', { depends: { betalib: '*' } })),
  'lib/betalib-2.0.jar': b(jar('betalib', '2.0', '26.3', { provides: ['betalib', 'beta-api'] })),
  'lib/old-26.2.jar': b(jar('oldmod', '1.0', '26.2')),
  'lib/pack.zip': 'a resource pack',
  'lib/Tiny Pack.mrpack': MRPACK,
  'lib/notes.txt': 'not a mod',
};
const GAME = {
  none: {},
  mods: {
    [`${X}/mods/stray-3.0.jar`]: b(jar('stray', '3.0')),
    [`${X}/mods/betalib-1.0.jar`]: b(jar('betalib', '1.0', '26.3', { provides: ['betalib'] })),
    [`${X}/mods/fabric-api-0.1.jar`]: b(jar('fabric-api', '0.1')),
    [`${X}/mods/xclient-hud-1.jar`]: 'hud jar',
    [`${X}/mods/alpha-1.0.jar.disabled`]: b(jar('alpha', '1.0')),
    [`${X}/mods/iris-1.9.jar`]: b(jar('iris', '1.9')),
    [`${X}/mods/sodium-0.6.jar`]: b(jar('sodium', '0.6.0')),
    [`${X}/mods/needs-gone-1.jar`]: b(jar('needsgone', '1', '26.3', { depends: { 'gone-lib': '*' } })),
    [`${X}/resourcepacks/old.zip`]: 'old pack bytes that are long enough to count',
    [`${X}/mods/needs-beta-1.jar`]: b(jar('needsbeta', '1', '26.3', { depends: { betaonly: '*' } })),
    [`${X}/mods/betaonly-1.jar.disabled`]: b(jar('betaonly', '1')),
  },
  shaders: { [`${X}/shaderpacks/BSL.zip`]: 'shader', [`${X}/mods/iris-1.9.jar`]: b(jar('iris', '1.9')), [`${X}/mods/sodium-0.6.jar`]: b(jar('sodium', '0.6.0')) },
  blocked: { [`${X}/removed-mods.json`]: JSON.stringify({ files: ['alpha-1.0.jar', 'fabric-api-0.130.jar'], ids: ['lithium'] }) },
  pending: { [`${X}/mods/stray-3.0.jar`]: b(jar('stray', '3.0')), [`${X}/pending-mod-ops.json`]: JSON.stringify([{ op: 'delete', fileName: 'stray-3.0.jar', kind: 'mod' }]) },
  selected: { [`${X}/options.txt`]: 'version:1\nresourcePacks:["vanilla","file/pack.zip","file/Other.zip"]\n', [`${X}/resourcepacks/pack.zip`]: 'pack' },
  badOptions: { [`${X}/options.txt`]: 'resourcePacks:["file/pack.zip"\n' },
  manifest: { [`${X}/xclient-managed.json`]: JSON.stringify({ mods: ['b.jar', 'a.jar', 5, 'a.jar'], resourcepacks: 'x' }) },
  cache: {
    [`${LIBF}/sodium-0.7.jar`]: b(md.mock.__blobs['sodium-0.7.jar']),
    [`${LIBF}/Sodium-Extra-0.6.1+mc26.3.jar`]: b(jar('sodium-extra', '0.6.1')),
    [`${LIBF}/sodium-0.5.0+mc26.2.jar`]: b(jar('sodium', '0.5.0', '26.2')),
    [`${LIBF}/sodium-0.6.0+mc26.3-fabric.jar`]: b(jar('sodium', '0.6.0')),
    [`${LIBF}/Tiny Pack.mrpack`]: MRPACK,
    [`${LIBF}/lost.zip`]: 'cached pack',
  },
  // Only a longer-named relative of Sodium is cached for 26.3: equal stems only, so the 26.2 build.
  cacheExtra: { [`${LIBF}/Sodium-Extra-0.6.1+mc26.3.jar`]: b(jar('sodium-extra', '0.6.1')), [`${LIBF}/sodium-0.5.0+mc26.2.jar`]: b(jar('sodium', '0.5.0', '26.2')) },
  filesInWay: { [`${X}/mods`]: 'a file' },
};
const lib = (n) => `$DIR\\lib\\${n}`;
const ROWS = {
  local: { id: 'disk-mod-alpha', kind: 'mod', title: 'Alpha', fileName: 'alpha-1.0.jar', filePath: lib('alpha-1.0.jar') },
  localOff: { id: 'disk-mod-alpha', kind: 'mod', title: 'Alpha', fileName: 'alpha-1.0.jar', filePath: lib('alpha-1.0.jar'), enabled: false },
  beta: { id: 'disk-beta', kind: 'mod', fileName: 'betalib-2.0.jar', filePath: lib('betalib-2.0.jar') },
  oldJar: { id: 'mr-SOD', projectId: 'SOD', kind: 'mod', title: 'Sodium', fileName: 'old-26.2.jar', filePath: lib('old-26.2.jar'), version: '26.3' },
  sodium: { id: 'mr-SOD', projectId: 'SOD', kind: 'mod', title: 'Sodium', version: '26.2', fileName: 'sodium-0.6.jar', filePath: lib('missing.jar') },
  sodiumNew: { id: 'mr-SOD', kind: 'mod', title: 'Sodium', version: '26.3' },
  modmenu: { id: 'mr-MM', source: 'modrinth', kind: 'mod', title: 'Mod Menu' },
  broken: { id: 'mr-BROKEN', projectId: 'BROKEN', kind: 'mod', title: 'Broken' },
  baddep: { projectId: 'BADDEP', kind: 'mod', title: 'Bad dep' },
  fapiOff: { id: 'mr-FAPI', projectId: 'FAPI', kind: 'mod', owned: true, enabled: false, fileName: 'fabric-api-0.130.jar' },
  lithOff: { id: 'mr-LITH', kind: 'mod', owned: true, enabled: false },
  pack: { id: 'disk-pack', kind: 'resourcepack', fileName: 'pack.zip', filePath: lib('pack.zip') },
  packOff: { id: 'disk-pack', fileName: 'pack.zip', filePath: lib('pack.zip'), enabled: false },
  rpDownload: { id: 'mrrp-RP', kind: 'resourcepack', title: 'RP' },
  lostPack: { id: 'disk-lost', fileName: 'lost.zip', filePath: lib('lost.zip') },
  modpack: { id: 'mp-1', kind: 'modpack', fileName: 'Tiny Pack.mrpack', filePath: lib('Tiny Pack.mrpack') },
  modpackLost: { id: 'mp-2', kind: 'modpack', fileName: 'Tiny Pack.mrpack', title: 'Tiny Pack' },
  modpackMissing: { id: 'mp-3', kind: 'modpack', title: 'Nope' },
  modpackOff: { id: 'mp-1', kind: 'modpack', filePath: lib('Tiny Pack.mrpack'), enabled: false },
  modpackBad: { id: 'mp-4', kind: 'modpack', filePath: lib('notes.txt') },
  hud: { id: 'disk-hud', fileName: 'xclient-hud-9.jar', filePath: lib('alpha-1.0.jar') },
  irisOff: { id: 'disk-iris', fileName: 'iris-1.9.jar', enabled: false },
  nothing: { id: 'ghost', title: 'Ghost mod' },
  nothingOff: { id: 'ghost', enabled: false },
  cachedByTitle: { id: 'x', title: 'Sodium', version: '26.3' },
  dupOn: { fileName: 'betalib-2.0.jar', filePath: lib('betalib-2.0.jar') },
  dupOff: { fileName: 'BETALIB-2.0.JAR', enabled: false },
  zipMod: { kind: 'mod', fileName: 'weird.zip', filePath: lib('pack.zip') },
  numbers: { id: 5, title: 7, fileName: 'n.jar', projectId: 0 },
};

module.exports = {
  name: 'librarySync',
  module: 'launchGame.cjs',
  mock: md.mock,
  // modDownload's transport wording, and a broken pack's zip error (adm-zip's words vs the zip
  // crate's; modpacks' own cases compare only that it failed).
  normalize: (v) => JSON.parse(JSON.stringify(md.normalize(v)).replace(/ADM-ZIP: [^"\\]*|Invalid or unsupported zip format: [^"\\]*/g, '<not a zip>')),
  before() {
    // performance.isEnabled() reads %APPDATA%, and modSanitize's cache writes there.
    process.env.APPDATA = fs.mkdtempSync(path.join(os.tmpdir(), 'xclient-parity-appdata-'));
  },
  node: { run },
  cases(r, count) {
    const out = [];
    const add = (steps, ...fixtures) => {
      const fixture = Object.assign({}, BASE_FIXTURE, ...fixtures);
      // A file can't also be a folder holding another fixture's files: the folder wins.
      for (const k of Object.keys(fixture)) if (Object.keys(fixture).some((o) => o.startsWith(`${k}/`))) delete fixture[k];
      out.push({ fn: 'run', args: ['$DIR', steps], fixture });
    };
    const rowsOf = (...keys) => keys.map((k) => ROWS[k]);
    const sync = (library, mcVersion = '26.3', loader) => ({ op: 'sync', library, mcVersion, loader });

    // Pure helpers.
    add([
      {
        op: 'pure',
        names: ['Sodium-Extra-0.6.1+mc1.21.jar', 'sodium-0.6.0+mc26.3-fabric.jar', 'iris_1.9.jar', 'mod-v2.0.0.zip', 'Pack.mrpack', 'plain.jar', 'fabric-api-0.130.jar', 'XCLIENT-HUD-1.JAR', 'keystrokes-hud-.jar', 'lithium-0.16.jar', 'a-forge.jar', ''],
        pairs: [['sodium-1.21.jar', '1.21'], ['sodium-1.21.1.jar', '1.21'], ['x1.21.jar', '1.21'], ['v.1.21', '1.21'], ['1.21.x', '1.21'], ['mc1.21-fabric', '1.21'], ['a', ''], ['26.3-x', '26.3'], ['1x21', '1.21']],
        items: [[{ kind: 'resourcepack' }, 'a.jar'], [{}, 'a.zip'], [{}, 'A.MRPACK'], [{ fileName: 'x.zip' }], [{ filePath: 'C:\\p\\y.ZIP' }], [{}, ''], [{ kind: 'mod' }, 'z.zip']],
        loaders: [['vanilla', [], 0], ['vanilla', [], 1], ['', [{ kind: 'mod' }], 0], [null, [], 0], ['QUILT', [], 0], ['weird', [], 0], ['vanilla', [{ kind: 'resourcepack' }], 0], ['vanilla', [{ fileName: 'x.mrpack', kind: 'other' }], 0], ['vanilla', [{ enabled: false, kind: 'mod' }], 0], ['vanilla', [{ title: 'a' }], 0], ['vanilla', [{ filePath: 'x' }], 0]],
      },
    ]);
    // Syncing single rows over every game-folder state.
    for (const [gname, g] of Object.entries(GAME)) {
      for (const key of Object.keys(ROWS)) add([sync(rowsOf(key)), { op: 'state' }], g, gname === 'cache' ? {} : GAME.none);
    }
    // Realistic libraries.
    const LIBS = [
      ['local', 'beta', 'pack', 'sodium', 'modmenu'],
      ['modpack', 'local', 'sodiumNew', 'lithOff', 'fapiOff'],
      ['dupOn', 'dupOff', 'packOff', 'irisOff', 'hud'],
      ['oldJar', 'broken', 'baddep', 'rpDownload'],
      ['modpackLost', 'modpackMissing', 'modpackOff', 'modpackBad', 'nothing', 'nothingOff', 'cachedByTitle', 'lostPack', 'zipMod', 'numbers'],
    ];
    for (const keys of LIBS) {
      for (const g of [GAME.none, GAME.mods, GAME.cache, GAME.selected, GAME.blocked, GAME.shaders]) {
        add([sync(rowsOf(...keys)), { op: 'state' }, { op: 'scan' }], g);
        add([{ op: 'syncGame', payload: { library: rowsOf(...keys), mcVersion: '26.3' } }, { op: 'scan' }], g);
      }
    }
    for (const mc of ['26.3', '26.2', '', ' 26.3 ', null, undefined]) for (const loader of [undefined, 'fabric', 'quilt', '', 'Fabric ']) add([sync(rowsOf('sodium', 'modmenu', 'local'), mc, loader)], GAME.cache);
    add([sync([]), { op: 'state' }], GAME.pending);
    add([sync(rowsOf('local'))], GAME.filesInWay);
    add([sync([null])], GAME.none);
    add([sync(rowsOf('local')), sync(rowsOf('localOff')), sync(rowsOf('local')), { op: 'scan' }], GAME.mods);
    // Enforcing "only these mods", uninstalling, installing packs, normalizing a launch.
    const WANTED = [['needs-beta-1.jar'], [], ['alpha-1.0.jar'], ['needs-gone-1.jar', 'STRAY-3.0.JAR.disabled'], ['stray-3.0.jar', 'betalib-1.0.jar', 5]];
    for (const wanted of WANTED) for (const withGameDir of [true, false]) add([{ op: 'enforce', wanted, withGameDir }, { op: 'scan' }], GAME.mods, r.chance(0.5) ? GAME.blocked : {});
    const REMOVE = [
      [{ fileName: 'stray-3.0.jar' }],
      [{ title: 'Alpha', id: 'disk-mod-alpha', filePath: lib('alpha-1.0.jar') }],
      [{ id: 'mr-betalib', fileName: 'betalib-9.jar' }],
      [{ kind: 'resourcepack', fileName: 'old.zip' }, { fileName: 'fabric-api-0.1.jar' }],
      [{ title: 'stray' }],
      [{ fileNames: ['stray-3.0.jar', 'iris-1.9.jar.disabled', 'x.txt'] }],
      [],
    ];
    for (const files of REMOVE) add([{ op: 'remove', payload: { files } }, { op: 'state' }, { op: 'scan' }], GAME.mods, GAME.manifest);
    add([{ op: 'remove', payload: {} }, { op: 'remove', payload: { files: 'x' } }], GAME.none);
    add([{ op: 'findJars', raws: [{ title: 'Stray' }, { id: 'mr-stray' }, { projectId: 'betalib' }, { filePath: lib('betalib-2.0.jar') }, { title: 'needs gone' }, {}, null] }], GAME.mods);
    for (const [fp, fn, opts] of [[lib('pack.zip'), undefined, undefined], [lib('pack.zip'), 'Renamed.zip', { enabled: false }], [lib('missing.zip'), 'm.zip', undefined], [undefined, 'x.zip', undefined], [lib('pack.zip'), '', { enabled: 0 }]]) {
      add([{ op: 'install', filePath: fp, fileName: fn, opts }, { op: 'state' }], GAME.selected);
    }
    add([{ op: 'forget', hints: { fileName: 'alpha-1.0.jar' } }, { op: 'state' }, sync(rowsOf('local'))], GAME.blocked);
    for (const payload of [{}, { loader: 'vanilla', library: [ROWS.local] }, { loader: 'vanilla' }, { loader: 'FORGE', extra: 1 }, { library: 'x', loader: '' }]) add([{ op: 'normalize', payload }], r.chance(0.5) ? GAME.mods : {});
    add([{ op: 'cached', items: [[{ title: 'Sodium', version: '26.3' }, ''], [{ fileName: 'sodium.jar' }, undefined]] }], GAME.cacheExtra);
    add([{ op: 'cached', items: [[ROWS.sodium, 'sodium-0.6.jar'], [{ title: 'Sodium', version: '26.3' }, ''], [{ title: 'Sodium', mcVersion: '26.2' }, ''], [{ fileName: 'SODIUM-0.7.JAR' }, undefined], [{ title: 'so' }, ''], [{ title: 'Sodium Extra' }, ''], [{}, 'Tiny Pack.mrpack']] }], GAME.cache);

    // Random libraries.
    const n = Math.max(20, Math.floor(count / 20));
    const keys = Object.keys(ROWS);
    const games = Object.values(GAME);
    for (let i = 0; i < n; i++) {
      const rows = Array.from({ length: 1 + r.int(6) }, () => ROWS[r.pick(keys)]);
      const op = r.chance(0.5) ? sync(rows, r.pick(['26.3', '26.3', '26.2'])) : { op: 'syncGame', payload: { library: rows, mcVersion: '26.3' } };
      add([op, { op: 'state' }, { op: 'scan' }], r.pick(games), r.chance(0.3) ? r.pick(games) : {});
    }
    return out;
  },
};
