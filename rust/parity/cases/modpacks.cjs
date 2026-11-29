/**
 * modpacks.cjs vs xclient_core::modpacks: installing random .mrpack, CurseForge, Prism/MultiMC
 * and plain zip packs against a fake Modrinth / CurseForge API / CDN (mirrors, SHA-1 fallback,
 * dropped connections, files already there, client-unsupported files, unsafe paths and names,
 * nested manifests and overrides, packs that need another loader).
 *
 * Downloads run six at a time, so the order of requests and of the per-file log lines varies:
 * both are compared as sorted lists.
 */
const crypto = require('crypto');
const { zipBuffer } = require('../lib/fixtures.cjs');

const b64 = (text) => Buffer.from(text).toString('base64');
const sha = (text) => crypto.createHash('sha1').update(text).digest('hex');
const BLOB_TEXT = {
  'a.jar': 'jar a '.repeat(30),
  'b.jar': 'jar b '.repeat(30),
  'c.jar': 'jar c '.repeat(30),
  'rp.zip': null, // a real resource pack zip, below
  'shader.zip': 'shader zip',
  'empty.jar': '',
  'mirror.jar': 'from the modrinth mirror',
};
const RP_ZIP = zipBuffer({ 'pack.mcmeta': JSON.stringify({ pack: { pack_format: 80, description: 'x' } }) });
const BLOBS = Object.fromEntries(Object.entries(BLOB_TEXT).map(([k, v]) => [k, v == null ? RP_ZIP.toString('base64') : b64(v)]));
const H = { mirror: sha('mirror-key'), nomirror: sha('no-mirror'), broken: sha('broken-mirror') };
const blob = (n) => `$HOST/dl/blob/${n}`;

const MOCK = {
  __blobs: BLOBS,
  __byHash: {
    [H.mirror]: { files: [{ url: blob('mirror.jar'), hashes: { sha1: H.mirror } }, { url: blob('b.jar') }] },
    [H.broken]: { files: 'not a list' },
  },
  __curse: {
    '100/1001': { data: { fileName: 'cf-mod-1.jar', downloadUrl: blob('a.jar'), hashes: [{ algo: 1, value: H.mirror }] } },
    '100/1002': { data: { fileName: 'fallback.jar', downloadUrl: '$HOST/dl/status/404' } },
    '100/1003': { data: { fileName: 'cdn.jar', downloadUrl: null } },
    '100/1004': { data: { fileName: 'mirror-only.jar', downloadUrl: '$HOST/dl/status/500', hashes: [{ algo: 2, value: 'x' }, { algo: 1, value: H.mirror }] } },
    '100/1005': { data: { fileName: '..\\..\\escape.jar', downloadUrl: blob('c.jar') } },
    '100/1006': { data: { fileName: 'Cool Shaders v2.zip', downloadUrl: blob('shader.zip') } },
    '100/1007': { data: { fileName: 'Faithful.zip', downloadUrl: blob('rp.zip') } },
    '100/1008': { fileName: 'no-data-wrapper.jar', downloadUrl: blob('b.jar') },
    '100/1009': '500',
    '100/1010': { data: { fileName: 'dead.jar', downloadUrl: 'http://127.0.0.1:1/dead.jar' } },
    '100/1011': { data: { fileName: 'cut.jar', downloadUrl: '$HOST/dl/cut/6000' } },
    '100/1012': { data: { downloadUrl: blob('a.jar') } },
    '100/2345': { data: { fileName: 'padded.jar', downloadUrl: '$HOST/dl/status/404' } },
    '100/1013': { data: { fileName: 'string-id.jar', downloadUrl: blob('c.jar') } },
  },
  __hosts: {
    'www.curseforge.com/api/v1/mods/100/files/1002/download': 'redirect:$HOST/dl/blob/b.jar',
    'edge.forgecdn.net/files/1/3/cdn.jar': 'reset',
    'mediafilez.forgecdn.net/files/1/3/cdn.jar': 'c.jar',
    'media.forgecdn.net/files/2/345/padded.jar': 'a.jar',
  },
};

const MR_FILES = [
  { path: 'mods/a.jar', downloads: [blob('a.jar')] },
  { path: 'mods/b.jar', downloads: ['$HOST/dl/status/404', blob('b.jar')] },
  { path: 'mods/m.jar', downloads: ['$HOST/dl/status/404'], hashes: { sha1: H.mirror } },
  { path: 'mods/m2.jar', downloads: [], hashes: { sha1: H.mirror.toUpperCase() } },
  { path: 'mods/nm.jar', downloads: ['$HOST/dl/status/410'], hashes: { sha1: H.nomirror } },
  { path: 'mods/bm.jar', downloads: ['$HOST/dl/status/404'], hashes: { sha1: H.broken } },
  { path: 'mods/same.jar', downloads: [blob('mirror.jar').replace('mirror.jar', 'missing.jar')], hashes: { sha1: H.mirror } },
  { path: 'mods/cut.jar', downloads: ['$HOST/dl/cut/6000'] },
  { path: 'mods/dead.jar', downloads: ['http://127.0.0.1:1/x.jar'] },
  { path: 'mods/empty.jar', downloads: [blob('empty.jar')] },
  { path: 'mods/redir.jar', downloads: ['$HOST/dl/redirect/3'] },
  { path: 'mods/loop.jar', downloads: ['$HOST/dl/loop'] },
  { path: 'resourcepacks/rp.zip', downloads: [blob('rp.zip')] },
  { path: 'shaderpacks/s.zip', downloads: [blob('shader.zip')], env: { client: 'optional', server: 'unsupported' } },
  { path: 'mods/server-only.jar', downloads: [blob('a.jar')], env: { client: 'unsupported' } },
  { path: '../evil.jar', downloads: [blob('a.jar')] },
  { path: 'mods\\back.jar', downloads: [blob('c.jar')] },
  { path: '/config/lead.txt', downloads: [blob('c.jar')] },
  { path: '', downloads: [blob('a.jar')] },
  { path: 'mods/nodl.jar' },
  { path: 'mods/falsy.jar', downloads: ['', null, blob('b.jar')] },
];

const CF_FILES = [
  { projectID: 100, fileID: 1001, required: true },
  { projectID: 100, fileID: 1002 },
  { projectID: 100, fileID: 1003 },
  { projectID: 100, fileID: 1004 },
  { projectID: 100, fileID: 1005 },
  { projectID: 100, fileID: 1006 },
  { projectID: 100, fileID: 1007 },
  { projectId: 100, fileId: 1008 },
  { projectID: 100, fileID: 1009 },
  { projectID: 100, fileID: 1010 },
  { projectID: 100, fileID: 1011 },
  { projectID: 100, fileID: 1012 },
  { projectID: 100, fileID: 2345 },
  { projectID: 100, fileID: 1001, required: false },
  { projectID: 0, fileID: 1001 },
  { projectID: null, projectId: 100, fileID: '1013' }, // `??` falls back; own file (two entries writing one file race in both)
];

function pickSome(rng, list, p) {
  return list.filter(() => rng.chance(p));
}

function mrpack(rng) {
  const nested = rng.chance(0.15) ? 'My Pack/' : '';
  const index = { formatVersion: 1, files: pickSome(rng, MR_FILES, 0.35) };
  if (rng.chance(0.8)) index.name = rng.pick(['Cool Pack', '', 7]);
  const r = rng.int(6);
  if (r === 0) index.dependencies = { minecraft: '26.3', 'fabric-loader': '0.16.9' };
  else if (r === 1) index.dependencies = { minecraft: '26.3', 'quilt-loader': '0.26' };
  else if (r === 2) index.dependencies = { minecraft: '26.2', neoforge: '21.1', forge: '50' };
  else if (r === 3) index.dependencies = { forge: '50' };
  const entries = { [`${nested}modrinth.index.json`]: rng.chance(0.04) ? 'not json' : JSON.stringify(index) };
  if (rng.chance(0.6)) entries[`${nested}overrides/config/a.txt`] = 'override a';
  if (rng.chance(0.4)) entries[`${nested}overrides/resourcepacks/Over.zip`] = { bytes: RP_ZIP.toString('base64') };
  if (rng.chance(0.3)) entries[`${nested}client-overrides/options.txt`] = 'lang:en_us';
  if (rng.chance(0.2)) entries[`${nested}overrides/../escape.txt`] = 'escape';
  if (rng.chance(0.2)) entries[`${nested}overrides/sub/`] = '';
  if (nested && rng.chance(0.5)) entries['overrides/root-level.txt'] = 'not under the nested index';
  return entries;
}

function curse(rng) {
  const nested = rng.chance(0.2) ? 'Inner/' : '';
  const manifest = { manifestType: 'minecraftModpack', files: pickSome(rng, CF_FILES, 0.3) };
  if (rng.chance(0.8)) manifest.name = 'CF Pack';
  const loaders = rng.pick([[{ id: 'fabric-0.16.9', primary: true }], [{ id: 'forge-47.2' }], [{ id: 'neoforge-21.1' }, { id: 'Quilt-0.2' }], [], [5, { id: 'fabric' }], [{}, { id: 'FORGE-1' }]]);
  if (rng.chance(0.9)) manifest.minecraft = { version: rng.pick(['26.3', '1.20.1', '']), modLoaders: loaders };
  if (rng.chance(0.05)) manifest.minecraft = { version: '26.3', modLoaders: [null, { id: 'forge-1' }] };
  const entries = { [`${nested}manifest.json`]: JSON.stringify(manifest) };
  if (rng.chance(0.6)) entries[`${nested}overrides/config/c.txt`] = 'curse override';
  if (rng.chance(0.3)) entries['overrides/kubejs/script.js'] = 'root overrides';
  if (rng.chance(0.2)) entries[`${nested}override/x.txt`] = 'singular folder';
  if (rng.chance(0.3)) entries[`${nested}overrides/resourcepacks/CF.zip`] = { bytes: RP_ZIP.toString('base64') };
  if (rng.chance(0.1)) entries['modlist.html'] = '<ul></ul>';
  return entries;
}

function mmc(rng) {
  const root = rng.pick(['minecraft/', '.minecraft/', 'Instance/minecraft/', 'A/B/.Minecraft/']);
  const entries = {};
  entries[`${root}mods/a.jar`] = 'mmc jar';
  if (rng.chance(0.5)) entries[`${root}mods/B.JAR`] = 'mmc jar upper';
  if (rng.chance(0.5)) entries[`${root}resourcepacks/P.zip`] = { bytes: RP_ZIP.toString('base64') };
  if (rng.chance(0.5)) entries[`${root}config/x.json`] = '{}';
  if (rng.chance(0.3)) entries[`${root}mods/`] = '';
  if (rng.chance(0.2)) entries['other/file.txt'] = 'outside';
  if (rng.chance(0.85)) {
    const components = [
      { uid: 'net.minecraft', version: rng.pick(['26.3', '1.20.1']) },
      rng.pick([{ uid: 'net.fabricmc.fabric-loader', version: '0.16' }, { uid: 'net.neoforged', version: '21' }, { uid: 'org.quiltmc.quilt-loader' }, null, 5]),
      { uid: 'net.minecraftforge', version: '47' },
    ];
    entries[`${root.replace(/(minecraft|\.minecraft|\.Minecraft)\/$/i, '')}mmc-pack.json`] = rng.chance(0.1) ? 'broken' : JSON.stringify({ components: pickSome(rng, components, 0.8) });
  }
  if (rng.chance(0.25)) return { 'mmc-pack.json': '{}', 'readme.txt': 'no minecraft folder' };
  return entries;
}

function bundled(rng) {
  const entries = {};
  for (const [name, content] of [
    ['mods/x.jar', 'x'], ['MyPack/mods/y.jar', 'y'], ['MyPack/config/z.cfg', 'z'], ['overrides/config/o.txt', 'o'],
    ['MyPack/overrides/config/p.txt', 'p'], ['META-INF/MANIFEST.MF', 'm'], ['notes/readme.txt', 'r'], ['manifest.json', '{"not":"curse"}'],
    ['a/b/mods/deep.jar', 'deep'], ['resourcepacks/R.zip', { bytes: RP_ZIP.toString('base64') }], ['saves/World/level.dat', 'w'], ['../up.txt', 'up'],
  ]) {
    if (rng.chance(0.5)) entries[name] = content;
  }
  if (!Object.keys(entries).length) entries['mods/x.jar'] = 'x';
  return entries;
}

function gameFixture(rng) {
  const fx = { '.keep': '' };
  if (rng.chance(0.3)) fx['game/mods/a.jar'] = 'already here';
  if (rng.chance(0.2)) fx['game/mods/cf-mod-1.jar'] = 'already here';
  if (rng.chance(0.15)) fx['game/mods/b.jar'] = ''; // empty: downloaded again
  if (rng.chance(0.2)) fx['game/options.txt'] = 'resourcePacks:["vanilla"]\n';
  if (rng.chance(0.2)) fx['game/resourcepacks/Old.zip'] = { zip: { 'pack.mcmeta': '{"pack":{"pack_format":15}}' } };
  if (rng.chance(0.1)) fx['game/.xclient-pack-tmp/stale.txt'] = 'left over';
  return fx;
}

function normalize(v) {
  const out = JSON.parse(
    JSON.stringify(v).replace(/connect ECONNREFUSED [\d.:]+|error sending request for url \([^)]*\)|\baborted\b|socket hang up|error decoding response body|request or response body error/g, 'TRANSPORT'),
  );
  if (Array.isArray(out?.ok?.logs)) out.ok.logs.sort();
  return out;
}

const KNOWN = ['Missing modrinth.index.json', 'Missing manifest.json', 'MMC/Prism pack has no minecraft folder'];
const errorText = (err) => {
  const m = String(err?.message || err);
  return m.startsWith('Mod pack not found') || KNOWN.includes(m) ? m : 'threw';
};

module.exports = {
  name: 'modpacks',
  module: 'modpacks.cjs',
  mock: MOCK,
  normalize,
  unorderedRequests: true,
  errorClass: () => 'threw',
  node: {
    async installModpack(mod, [archive, game]) {
      const logs = [];
      try {
        return { result: await mod.installModpack(archive, game, (l) => logs.push(l)), logs };
      } catch (err) {
        return { error: errorText(err), logs };
      }
    },
    persistModpackArchive: (mod, [appData, file, name]) => mod.persistModpackArchive({ getPath: () => appData }, file, name),
  },
  cases(rng, count) {
    const out = [];
    for (let i = 0; i < Math.max(120, Math.floor(count / 6)); i++) {
      const k = rng.int(20);
      if (k === 0) {
        out.push({ fn: 'safeJoin', args: ['C:\\game', rng.pick(['mods/a.jar', '../x', 'a\\..\\b', '/abs/x', '', 'mods//b.jar', 'a..b.jar', 'x/./y', null])] });
        continue;
      }
      if (k === 1) {
        const names = rng.pick([['modrinth.index.json'], ['A/Modrinth.Index.JSON'], ['manifest.json'], ['x/mmc-pack.json'], ['inst/.minecraft/mods/a.jar'], ['mods/a.jar'], ['minecraftx/a']]);
        out.push({ fn: 'detectPackFormat', args: [names] });
        continue;
      }
      if (k === 2) {
        out.push({ fn: 'inferLoaderFromResult', args: [rng.pick([null, { minecraft: '26.3', quilt: '1', forge: '2' }, { neoforge: '1', forge: '2' }, { minecraft: '' }, {}])] });
        continue;
      }
      const fx = gameFixture(rng);
      if (k === 3) {
        if (rng.chance(0.8)) fx['picked/My Pack.mrpack'] = 'pack bytes';
        out.push({ fn: 'persistModpackArchive', args: ['$DIR\\appdata', '$DIR\\picked\\My Pack.mrpack', rng.pick(['', 'Renamed.mrpack'])], fixture: fx });
        continue;
      }
      const kind = rng.int(10);
      const entries = kind < 4 ? mrpack(rng) : kind < 7 ? curse(rng) : kind < 8 ? mmc(rng) : bundled(rng);
      const name = kind < 4 ? 'pack.mrpack' : 'pack.zip';
      const r = rng.int(30);
      if (r === 0) fx[`packs/${name}`] = 'not a zip at all';
      else if (r !== 1) fx[`packs/${name}`] = { zip: entries };
      out.push({ fn: 'installModpack', args: [`$DIR\\packs\\${name}`, '$DIR\\game'], fixture: fx });
    }
    return out;
  },
};
