/**
 * modMigrate.cjs vs xclient_core::mod_migrate, against a fake Modrinth: looking up jars by
 * SHA-1 (current/update/missing/unknown, loader and resource-pack splits, lookups by project id
 * for jars not on disk, failing and dropped hash lookups) and moving mods to the new builds
 * (checksum checks, reuse of a good copy, removing old jars unless another profile keeps them).
 */
const crypto = require('crypto');
const { bytes } = require('../lib/mockServer.cjs');

const sha = (buf) => crypto.createHash('sha1').update(buf).digest('hex');
const JARS = Object.fromEntries('ABCDEFGH'.split('').map((k) => [k, `jar ${k} `.repeat(40)]));
const H = Object.fromEntries(Object.entries(JARS).map(([k, v]) => [k, sha(Buffer.from(v))]));
// Download bodies the mock serves at /dl/file/<n>/<seed>, and their hashes.
const DL = { good: [3000, 5], other: [2500, 9] };
const DLH = Object.fromEntries(Object.entries(DL).map(([k, [n, s]]) => [k, sha(bytes(n, s))]));
const dlUrl = (k) => `$HOST/dl/file/${DL[k][0]}/${DL[k][1]}`;

const version = (project_id, version_number, game_versions, file, extra = {}) => ({
  project_id,
  version_number,
  game_versions,
  files: file ? [file] : [],
  ...extra,
});
const file = (filename, k, primary = true) => ({ filename, url: dlUrl(k), hashes: { sha1: DLH[k] }, primary });

const MOCK = {
  __current: {
    [H.A]: version('P1', '1.0', ['26.2'], null),
    [H.B]: version('P2', '2.0', ['26.2'], null),
    [H.C]: version('RP1', 'r1', ['26.2'], null),
    [H.E]: version('P5', '5.0', ['26.3'], null),
    [H.H]: { version_number: 'no project', game_versions: ['26.2'] },
  },
  __update: {
    [H.A]: {
      '26.3': version('P1', '1.1', ['26.3'], file('a-1.1.jar', 'good'), { loaders: ['fabric'] }),
      '26.3.1': version('P1', '1.1', ['26.3'], file('a-1.1.jar', 'good'), { loaders: ['fabric'] }),
    },
    [H.B]: { '26.3': version('P2', '2.1', ['26.3', '26.2'], file('b-2.1.jar', 'other'), { loaders: ['quilt'] }) },
    [H.C]: { '26.3': version('RP1', 'r2', ['26.3'], file('pack-r2.zip', 'good'), { loaders: ['minecraft'] }) },
    [H.E]: { '26.3': version('P5', '5.0', ['26.3'], { filename: 'e.jar', url: 'x', hashes: { sha1: H.E }, primary: true }, { loaders: ['fabric'] }) },
    [H.H]: { '26.3': version(undefined, null, ['26.3'], { filename: 'h.jar', url: dlUrl('good') }, { loaders: ['fabric'] }) },
  },
  __fail: { [H.F]: '500', [H.G]: 'reset', P9: '503' },
  P3: { '26.3': [version('P3', '3.0', ['26.3'], file('p3-3.0.jar', 'good'), { loaders: ['fabric'] })], '26.3.1': [] },
  P4: { '26.3': '500' },
  P6: { '26.3': [version('P6', '6', ['26.2'], file('p6.jar', 'good'))] },
  P7: { '26.3': [version('P7', '7', ['26.3'], null), version('P7', '7b', ['26.3'], file('p7.jar', 'good'))] },
  P8: { '26.3': [{ project_id: 'P8', version_number: '8', game_versions: ['26.3'], files: [file('p8-a.jar', 'good', false), file('p8-b.jar', 'other', 1)] }] },
  P9: { '26.3': [version('P9', '9', ['26.3'], file('p9.jar', 'good'))] },
  __projects: {
    P1: { id: 'P1', title: 'Sodium Pro' },
    P2: { id: 'P2', title: '' },
    P3: { id: 'P3', title: 'Third' },
    RP1: { id: 'RP1', title: 'Faithful' },
    P5: { id: 'P5', title: 'Five' },
    P8: { id: 'P8', title: 'Eight' },
  },
};

const ITEMS = [
  () => ({ id: 'local-a', kind: 'mod', filePath: '$DIR\\lib\\a.jar' }),
  () => ({ id: 'mr-P1', title: 'Sodium', kind: 'mod', filePath: '$DIR\\lib\\a.jar', fileName: 'a.jar' }),
  () => ({ id: 'b.jar', kind: 'mod', filePath: '$DIR\\lib\\b.jar' }),
  () => ({ id: 'mrrp-RP1', kind: 'resourcepack', filePath: '$DIR\\lib\\pack.zip', title: 'Faithful pack' }),
  () => ({ id: 'local-d', kind: 'mod', filePath: '$DIR\\lib\\d.jar' }),
  () => ({ id: 'local-e', kind: 'mod', filePath: '$DIR\\lib\\e.jar', fileName: 'E.JAR' }),
  () => ({ id: 'local-f', filePath: '$DIR\\lib\\f.jar' }),
  () => ({ id: 'local-g', filePath: '$DIR\\lib\\g.jar' }),
  () => ({ id: 'h', filePath: '$DIR\\lib\\h.jar' }),
  () => ({ id: 'mr-P3', title: 'Third mod', kind: 'mod' }),
  () => ({ id: 'mr-P3', filePath: '$DIR\\lib\\missing.jar' }),
  () => ({ id: 'mr-P4', kind: 'mod' }),
  () => ({ id: 'mrrp-P3', kind: 'resourcepack' }),
  () => ({ id: 'mr-P6' }),
  () => ({ id: 'mr-P7' }),
  () => ({ id: 'mr-P8', fileName: 'p8-old.jar' }),
  () => ({ id: 'mr-P9' }),
  () => ({ id: 'mr-Pnone' }),
  () => ({ id: 'modpack-x', kind: 'modpack', filePath: '$DIR\\lib\\a.jar' }),
  () => ({ id: 'hud', fileName: 'xclient-hud-1.2.jar', filePath: '$DIR\\lib\\a.jar' }),
  () => ({ id: 'dir', filePath: '$DIR\\lib\\folder.jar' }),
  () => ({}),
  () => ({ title: 'just a title' }),
  () => null,
  () => 5,
];

function libFixture(rng) {
  const fx = { 'lib/.keep': '' };
  for (const [name, k] of [['a.jar', 'A'], ['b.jar', 'B'], ['pack.zip', 'C'], ['d.jar', 'D'], ['e.jar', 'E'], ['f.jar', 'F'], ['g.jar', 'G'], ['h.jar', 'H']]) {
    if (rng.chance(0.85)) fx[`lib/${name}`] = JARS[k];
  }
  if (rng.chance(0.3)) fx['lib/folder.jar/'] = { dir: true };
  return fx;
}

function checkCase(rng) {
  const items = [];
  for (let i = 0, n = rng.int(7); i < n; i++) items.push(rng.pick(ITEMS)());
  const payload = { items };
  if (rng.chance(0.95)) payload.mcVersion = rng.pick(['26.3', '26.3', '26.3.1', ' 26.3 ', '', null, '26.4']);
  if (rng.chance(0.7)) payload.loader = rng.pick(['fabric', 'quilt', 'quilt', 'forge', null]);
  return { fn: 'check', args: [payload], fixture: libFixture(rng) };
}

function migrateCase(rng) {
  const fx = { '.keep': '' };
  const lib = 'appdata/.xclient/library-files';
  const libAbs = '$DIR\\appdata\\.xclient\\library-files';
  const olds = ['old-a.jar', 'old-b.jar', 'keep-me.jar'];
  for (const o of olds) if (rng.chance(0.7)) fx[`${lib}/${o}`] = 'old jar';
  if (rng.chance(0.2)) fx[`${lib}/old-dir.jar/`] = { dir: true };
  if (rng.chance(0.3)) fx[`${lib}/new-good.jar`] = { bytes: bytes(...DL.good).toString('base64') };
  if (rng.chance(0.2)) fx[`${lib}/new-other.jar`] = 'stale copy';
  for (const name of ['old-a.jar', 'old-b.jar.disabled', 'pack-old.zip', 'Old-A.jar']) {
    if (rng.chance(0.4)) fx[`appdata/.xclient/${name.endsWith('.zip') ? 'resourcepacks' : 'mods'}/${name}`] = 'in game';
  }
  fx['elsewhere/old-c.jar'] = 'outside the library';
  const mods = [];
  for (let i = 0, n = rng.int(5) + 1; i < n; i++) {
    const m = {};
    if (rng.chance(0.9)) m.id = rng.pick(['m1', 'm2', 'm3', '']);
    if (rng.chance(0.6)) m.title = rng.pick(['Sodium', '', 'Lithium']);
    const r = rng.int(10);
    m.url = r === 0 ? '' : r === 1 ? '$HOST/dl/status/404' : r === 2 ? 'http://127.0.0.1:1/dead.jar' : r === 3 ? '$HOST/dl/cut/4000' : dlUrl(rng.pick(['good', 'good', 'other']));
    m.toFile = rng.pick(['new-good.jar', 'new-good.jar', 'new-other.jar', 'sub\\new-good.jar', '', 'old-a.jar']);
    const s = rng.int(5);
    if (s < 2) m.sha1 = DLH.good;
    else if (s === 2) m.sha1 = DLH.other;
    else if (s === 3) m.sha1 = 'deadbeef';
    if (rng.chance(0.7)) {
      m.fromPath = rng.pick([`${libAbs}\\old-a.jar`, `${libAbs}\\OLD-B.jar`, `${libAbs}\\keep-me.jar`, `${libAbs}\\old-dir.jar`, `${libAbs}\\new-good.jar`, '$DIR\\elsewhere\\old-c.jar', `${libAbs}\\sub\\..\\old-a.jar`]);
    }
    if (rng.chance(0.7)) m.fromFile = rng.pick(['old-a.jar', 'old-b.jar', 'pack-old.zip', 'new-good.jar', 'Old-A.jar']);
    if (rng.chance(0.2)) m.kind = rng.pick(['resourcepack', 'mod']);
    if (rng.chance(0.5)) m.toVersion = rng.pick(['1.1', '', null]);
    mods.push(m);
  }
  const payload = { mods };
  if (rng.chance(0.6)) payload.keepPaths = [`${libAbs}\\KEEP-me.jar`, `${libAbs}\\old-a.jar\\`].filter(() => rng.chance(0.6));
  return { fn: 'migrate', args: ['$DIR\\appdata', payload], fixture: fx };
}

/** Transport errors are worded by each HTTP stack; compare only that one happened. */
function normalize(v) {
  return JSON.parse(
    JSON.stringify(v)
      .replace(/connect ECONNREFUSED [\d.:]+|error sending request for url \([^)]*\)|aborted|error decoding response body|request or response body error|socket hang up/g, 'TRANSPORT'),
  );
}

module.exports = {
  name: 'modMigrate',
  module: 'modMigrate.cjs',
  mock: MOCK,
  normalize,
  node: {
    reset: () => require('../../../electron/httpGet.cjs').resetNetState(),
    check: (mod, [payload]) => mod.checkModsForVersion({}, payload),
    async migrate(mod, [appData, payload]) {
      const logs = [];
      try {
        const result = await mod.migrateModsToVersion({ getPath: () => appData }, { ...payload, onLog: (l) => logs.push(l) });
        return { result, logs };
      } catch {
        return { error: 'threw', logs };
      }
    },
    removeOutdated: (mod, [appData, names]) => mod.removeOutdatedFromGame({ getPath: () => appData }, names),
  },
  cases(rng, count) {
    const out = [{ fn: 'reset', args: [] }];
    for (let i = 0; i < Math.max(100, Math.floor(count / 4)); i++) {
      const k = rng.int(12);
      if (k === 0) out.push({ fn: 'reset', args: [] });
      else if (k === 1) out.push({ fn: 'isBundledXClientMod', args: [rng.pick(['xclient-hud-1.jar', 'XCLIENT-VIDEO-2.JAR', 'armor-hud-1.jar', 'fps-hud.jar', 'xclient-hud-1.jar.disabled', 'sodium.jar', ''])] });
      else if (k === 2) {
        const { fixture } = migrateCase(rng);
        out.push({ fn: 'removeOutdated', args: ['$DIR\\appdata', ['old-a.jar', 'old-b.jar', 'missing.jar', ''].filter(() => rng.chance(0.6))], fixture });
      } else if (k < 7) out.push(checkCase(rng));
      else out.push(migrateCase(rng));
    }
    return out;
  },
};
