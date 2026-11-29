/**
 * modDownload.cjs vs xclient_core::mod_download, against a fake Modrinth: version picks per
 * loader, required dependencies (by project and by version id, cycles, chains past the depth
 * limit, ones that don't exist), failed/dead downloads and the offline counter, placing jars in
 * a mods folder without resurrecting disabled or blocked ones, retiring older copies of a mod,
 * and finding missing mods by Fabric id (slug, mod_ prefix, search hits that must match).
 *
 * Version and title lookups are cached for the life of each process, on both sides alike.
 */
const fs = require('fs');
const os = require('os');
const path = require('path');
const { zipBuffer } = require('../lib/fixtures.cjs');

const fabricJar = (id, version, minecraft = '26.3') =>
  zipBuffer({ 'fabric.mod.json': JSON.stringify({ id, version, depends: { minecraft } }) }).toString('base64');

const BLOBS = {
  'sodium-0.7.jar': fabricJar('sodium', '0.7.0'),
  'fabric-api-0.130.jar': fabricJar('fabric-api', '0.130.0'),
  'lithium-0.16.jar': fabricJar('lithium', '0.16'),
  'modmenu-15.jar': fabricJar('modmenu', '15.0'),
  'iris-1.9.jar': fabricJar('iris', '1.9', '26.2'),
  'pack.zip': Buffer.from('a resource pack, not a jar').toString('base64'),
};
const blob = (name) => `$HOST/dl/blob/${name}`;
const req = (project_id) => ({ dependency_type: 'required', project_id });
const v = (version_number, filename, url, extra = {}) => ({
  version_number,
  loaders: ['fabric'],
  files: [{ filename, url, primary: true }],
  dependencies: [],
  ...extra,
});

const MOCK = {
  SOD: { '26.3': [v('0.7.0', 'sodium-0.7.jar', blob('sodium-0.7.jar'), { dependencies: [req('FAPI'), { dependency_type: 'optional', project_id: 'IRIS' }, { dependency_type: 'required', version_id: 'v-lith' }, { dependency_type: 'required', version_id: 'v-bad' }] })] },
  FAPI: { '26.3': [v('0.130.0', 'fabric-api-0.130.jar', blob('fabric-api-0.130.jar'))], '26.2': [v('0.120', 'fabric-api-0.120.jar', '$HOST/dl/file/3000/2')] },
  LITH: { '26.3': [v('0.16', 'lithium-0.16.jar', blob('lithium-0.16.jar'), { dependencies: [req('SOD'), null, { dependency_type: 'required' }] })] },
  MM: { '26.3': [v('15.0', 'modmenu-15.jar', blob('modmenu-15.jar'), { dependencies: [req('GHOST'), req('FAPI')] })] },
  IRIS: { '26.3': [v('1.9', 'iris-1.9.jar', blob('iris-1.9.jar'), { dependencies: [req('SOD')] })] },
  BROKEN: { '26.3': [v('1', 'broken.jar', '$HOST/dl/status/404')] },
  DEAD: { '26.3': [v('1', 'dead.jar', 'http://127.0.0.1:1/dead.jar')] },
  CUT: { '26.3': [v('1', 'cut.jar', '$HOST/dl/cut/5000')] },
  NOFILE: { '26.3': [v('1', 'x.jar', '', { files: [] }), { version_number: '2', files: [{ filename: 'nourl.jar', primary: true }] }] },
  S500: { '26.3': '500' },
  QUILT: { '26.3': [v('q', 'quilt-only.jar', '$HOST/dl/file/2000/3', { loaders: ['quilt'] }), v('f', 'fabric-one.jar', '$HOST/dl/file/2100/4')] },
  RP: { '26.3': [v('r1', 'pack.zip', blob('pack.zip'), { loaders: ['minecraft'] })] },
  NONAME: { '26.3': [{ version_number: '3.1', loaders: ['fabric'], files: [{ url: '$HOST/dl/file/2200/5', primary: false }, { url: '$HOST/dl/file/9/9' }] }] },
  NOVER: { '26.3': [{ loaders: ['fabric'], files: [{ url: '$HOST/dl/file/2300/6' }] }] },
  BADDEP: { '26.3': [v('1', 'baddep.jar', '$HOST/dl/file/2400/7', { dependencies: [req('BROKEN'), req('DEAD')] })] },
  ...Object.fromEntries(
    Array.from({ length: 15 }, (_, i) => [`D${i}`, { '26.3': [v(String(i), `d${i}.jar`, `$HOST/dl/file/${1000 + i}/${i}`, { dependencies: i < 14 ? [req(`D${i + 1}`)] : [] })] }]),
  ),
  __blobs: BLOBS,
  __versions: { 'v-lith': { id: 'v-lith', project_id: 'LITH' }, 'v-sod': { project_id: 'SOD' } },
  __projects: {
    SOD: { id: 'SOD', slug: 'sodium', title: 'Sodium' },
    sodium: { id: 'SOD', slug: 'sodium', title: 'Sodium' },
    FAPI: { id: 'FAPI', slug: 'fabric-api', title: 'Fabric API' },
    LITH: { id: 'LITH', title: '' },
    lithium: { id: 'LITH', title: 'Lithium' },
    MM: { id: 'MM', slug: 'modmenu', title: 'Mod Menu' },
    IRIS: { id: 'IRIS', slug: 'iris', title: 'Iris Shaders' },
    noid: { slug: 'noid', title: 'No id' },
    D0: { id: 'D0', title: 'Deep start' },
  },
  __search: {
    modmenu: { hits: [{ slug: 'ModMenu', project_id: 'MM', title: 'Mod Menu' }] },
    Iris_Shaders: { hits: [{ slug: 'iris-x', title: 'Iris Shaders', project_id: 'IRIS' }] },
    api: { hits: [{ slug: 'fabric-api', title: 'Fabric API', project_id: 'FAPI' }] },
    deep: { hits: [{ slug: 'D0' }] },
    ghost: '500',
    gone: 'reset',
  },
};

const IDS = ['SOD', 'FAPI', 'LITH', 'MM', 'IRIS', 'BROKEN', 'DEAD', 'CUT', 'NOFILE', 'S500', 'QUILT', 'RP', 'NONAME', 'NOVER', 'BADDEP', 'D0', 'D9', 'GHOST', '', '  SOD  '];
const MODIDS = ['sodium', 'mod_sodium', 'Sodium', 'modmenu', 'Iris_Shaders', 'api', 'deep', 'ghost', 'gone', 'lithium', 'noid', 'nothing-here', ''];

function target(rng) {
  const o = {};
  const mc = rng.pick(['26.3', '26.3', '26.3', ' 26.3 ', '26.2', '', null, undefined]);
  if (mc !== undefined) o.mcVersion = mc;
  const loader = rng.pick(['fabric', 'fabric', 'quilt', null, '', undefined]);
  if (loader !== undefined) o.loader = loader;
  if (rng.chance(0.15)) o.kind = rng.pick(['resourcepack', 'mod', null]);
  return o;
}

function fixture(rng) {
  const fx = { '.keep': '' };
  const lib = 'appdata/.xclient/library-files';
  if (rng.chance(0.3)) fx[`${lib}/sodium-0.7.jar`] = rng.chance(0.5) ? 'tiny' : { bytes: BLOBS['sodium-0.7.jar'] };
  if (rng.chance(0.2)) fx[`${lib}/fabric-api-0.130.jar`] = 'x'.repeat(200);
  if (rng.chance(0.1)) fx[`${lib}/broken.jar`] = 'y'.repeat(100);
  fx['game/mods/.keep'] = '';
  const mods = 'game/mods';
  const pick = (name, content) => {
    if (rng.chance(0.35)) fx[`${mods}/${name}`] = content;
  };
  pick('sodium-0.6.jar', { bytes: fabricJar('sodium', '0.6.0') });
  pick('sodium-0.8.jar', { bytes: fabricJar('sodium', '0.8.0') });
  pick('fabric-api-0.130.jar', { bytes: rng.chance(0.5) ? fabricJar('fabric-api', '0.130.0', '26.2') : BLOBS['fabric-api-0.130.jar'] });
  pick('fabric-api-0.120.jar', { bytes: fabricJar('fabric-api', '0.120', '26.2') });
  pick('lithium-0.16.jar.disabled', { bytes: BLOBS['lithium-0.16.jar'] });
  pick('iris-1.9.jar', 'small');
  pick('modmenu-14.jar', { bytes: fabricJar('modmenu', '14.0') });
  pick('MODMENU-15.JAR.disabled', { bytes: BLOBS['modmenu-15.jar'] });
  if (rng.chance(0.3)) {
    const files = ['lithium-0.16.jar', 'iris-1.9.jar', 'fabric-api-0.130.jar'].filter(() => rng.chance(0.5));
    const ids = ['lithium', 'fapi', 'iris shaders'].filter(() => rng.chance(0.5));
    fx['game/removed-mods.json'] = JSON.stringify({ files, ids });
  }
  // Loose jars to place (a library entry pointing at them).
  fx['lib/a.jar'] = { bytes: fabricJar('alpha', '1.0') };
  fx['lib/b-big.jar'] = 'b'.repeat(500);
  fx['lib/c-small.jar'] = 'c';
  return fx;
}

const PLACE = [
  { filePath: '$DIR\\lib\\a.jar', fileName: 'a.jar' },
  { filePath: '$DIR\\lib\\b-big.jar', fileName: 'fabric-api-0.130.jar' },
  { filePath: '$DIR\\lib\\c-small.jar', fileName: 'lithium-0.16.jar' },
  { filePath: '$DIR\\lib\\a.jar', fileName: 'MODMENU-15.JAR' },
  { filePath: '$DIR\\game\\mods\\sodium-0.6.jar', fileName: 'sodium-0.6.jar' },
  { filePath: '$DIR\\lib\\missing.jar', fileName: 'm.jar' },
  { filePath: '$DIR\\lib\\a.jar' },
  null,
];

function normalize(v) {
  return JSON.parse(
    JSON.stringify(v).replace(/connect ECONNREFUSED [\d.:]+|error sending request for url \([^)]*\)|\baborted\b|error decoding response body|request or response body error|socket hang up/g, 'TRANSPORT'),
  );
}

async function logged(fn) {
  const logs = [];
  try {
    return { result: await fn((l) => logs.push(l)), logs };
  } catch (err) {
    return { error: err?.message || String(err), logs };
  }
}

const app = (dir) => ({ getPath: () => dir });

module.exports = {
  name: 'modDownload',
  module: 'modDownload.cjs',
  mock: MOCK,
  normalize,
  before() {
    process.env.APPDATA = fs.mkdtempSync(path.join(os.tmpdir(), 'xclient-parity-appdata-'));
  },
  node: {
    reset: () => require('../../../electron/httpGet.cjs').resetNetState(),
    getProjectTitle: (mod, [id]) => logged(() => mod.getProjectTitle(id)),
    resolveModrinthVersion: (mod, [id, o]) => logged(() => mod.resolveModrinthVersion(id, o)),
    resolveProjectByModId: (mod, [id]) => logged(() => mod.resolveProjectByModId(id)),
    downloadModrinthProject: (mod, [dir, o]) => logged(() => mod.downloadModrinthProject(app(dir), o)),
    downloadModrinthWithDeps: (mod, [dir, o]) => logged((onLog) => mod.downloadModrinthWithDeps(app(dir), { ...o, onLog })),
    ensureRequiredDependencies: (mod, [dir, o]) =>
      logged((onLog) => mod.ensureRequiredDependencies(app(dir), { ...o, onLog, skip: (f) => (o.skipNames || []).includes(f.fileName) })),
    placeFilesInModsDir: (mod, [dir, files, o]) => logged((onLog) => mod.placeFilesInModsDir(dir, files, { ...o, onLog })),
    installMissingModsByIds: (mod, [dir, o]) => logged((onLog) => mod.installMissingModsByIds(app(dir), { ...o, onLog })),
  },
  cases(rng, count) {
    const out = [{ fn: 'reset', args: [] }];
    const appData = '$DIR\\appdata';
    const modsDir = '$DIR\\game\\mods';
    for (let i = 0; i < Math.max(120, Math.floor(count / 4)); i++) {
      const k = rng.int(24);
      if (k < 3) out.push({ fn: 'reset', args: [] });
      else if (k < 4) out.push({ fn: 'projectIdFromLibraryId', args: [rng.pick(['mr-SOD', 'mrrp-RP', 'cf-1', 'SOD', '', 'mr-'])] });
      else if (k < 5) out.push({ fn: 'jarPresentInMods', args: [modsDir, rng.pick(['sodium-0.6.jar', 'lithium-0.16.jar', 'iris-1.9.jar', 'none.jar', ''])], fixture: fixture(rng) });
      else if (k < 6) out.push({ fn: 'getProjectTitle', args: [rng.pick(IDS)] });
      else if (k < 8) out.push({ fn: 'resolveModrinthVersion', args: [rng.pick(IDS), target(rng)] });
      else if (k < 10) out.push({ fn: 'resolveProjectByModId', args: [rng.pick(MODIDS)] });
      else if (k < 12) out.push({ fn: 'downloadModrinthProject', args: [appData, { projectId: rng.pick(IDS), ...target(rng) }], fixture: fixture(rng) });
      else if (k < 15) out.push({ fn: 'downloadModrinthWithDeps', args: [appData, { projectId: rng.pick(IDS), ...target(rng) }], fixture: fixture(rng) });
      else if (k < 18) {
        const o = { projectIds: IDS.filter(() => rng.chance(0.2)), modsDir, ...target(rng) };
        if (rng.chance(0.3)) o.skipNames = ['fabric-api-0.130.jar', 'lithium-0.16.jar'].filter(() => rng.chance(0.6));
        out.push({ fn: 'ensureRequiredDependencies', args: [appData, o], fixture: fixture(rng) });
      } else if (k < 20) {
        out.push({ fn: 'placeFilesInModsDir', args: [modsDir, PLACE.filter(() => rng.chance(0.4)), { revive: rng.chance(0.5) }], fixture: fixture(rng) });
      } else {
        const fixes = MODIDS.filter(() => rng.chance(0.2)).map((id) => (rng.chance(0.5) ? { modId: id, kind: rng.pick(['missing', 'update']) } : { slug: id }));
        const o = { fixes, ...target(rng) };
        if (rng.chance(0.8)) o.modsDir = modsDir;
        out.push({ fn: 'installMissingModsByIds', args: [appData, o], fixture: fixture(rng) });
      }
    }
    return out;
  },
};
