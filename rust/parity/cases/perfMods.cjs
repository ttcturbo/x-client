/**
 * perfMods.cjs vs xclient_core::perf_mods: FPS Boost on and off over random mods folders
 * (live/disabled/wrong-version/blocked copies of each family, X Client's managed list, the
 * removed-mods blocklist), against a fake Modrinth with good, missing, failing and dead builds.
 */
const fs = require('fs');
const os = require('os');
const path = require('path');
const { install, uninstall, setNow, fakeApp } = require('../lib/fakeTime.cjs');

const NOW = 1_760_000_000_000;
let n = 0;
const dl = () => `$HOST/dl/file/${2000 + (++n % 7) * 100}/${n % 11}`;
const ver = (version_number, filename, url = dl()) => ({ version_number, version_type: 'release', files: [{ filename, url, primary: true }] });

const MOCK = {
  'fabric-api': {
    '26.3.1': [ver('0.130.0+26.3.1', 'fabric-api-0.130.0+26.3.1.jar')],
    '26.3': [ver('0.129.0+26.3', 'fabric-api-0.129.0+26.3.jar')],
    '26.2': [ver('0.120.0+26.2', 'fabric-api-0.120.0+26.2.jar')],
  },
  sodium: {
    '26.3.1': '500',
    '26.3': [ver('0.7.0+mc26.3', 'sodium-fabric-0.7.0+mc26.3.jar')],
    '26.2': [ver('0.6.13+mc26.2', 'sodium-fabric-0.6.13+mc26.2.jar')],
  },
  lithium: { '26.3': [ver('0.16', 'lithium-fabric-0.16+26.3.jar')], '26.2': [ver('0.15', 'lithium-fabric-0.15+26.2.jar')] },
  'ferrite-core': { '26.3.1': [ver('8.0', 'ferritecore-8.0-fabric.jar')], '26.2': [ver('7.0', 'ferritecore-7.0.jar')] },
  entityculling: { '26.3': [ver('1.8', 'entityculling-fabric-1.8-26.3.jar')] },
  immediatelyfast: { '26.3.1': [ver('1.5', 'ImmediatelyFast-Fabric-1.5+26.3.1.jar', 'http://127.0.0.1:1/dead.jar')] },
  badoptimizations: { '26.3': [ver('2.4.1', 'badoptimizations-2.4.1-26.2-26.3.jar')], '26.2': [ver('2.4.0', 'BadOptimizations-2.4.0-26.2.jar')] },
  'dynamic-fps': { '26.3': [ver('3.9', 'dynamic-fps-3.9+26.3.jar', '$HOST/dl/status/404')] },
  embeddium: { '26.3': [ver('1.0', 'embeddium-1.0+mc26.3.jar')] },
};

const MC = ['26.3.1', '26.3', '26.3', '26.2', '26.2.1', '', null, undefined, '1.21.11'];
const LOADERS = ['fabric', 'fabric', 'Fabric', 'quilt', 'forge', 'NeoForge', '', null, undefined, 'vanilla'];
const FAMILY_NAMES = [
  'fabric-api-0.120.0+26.2.jar', 'fabric-api-0.129.0+26.3.jar', 'fabric_api-1.jar', 'sodium-fabric-0.6.13+mc26.2.jar',
  'sodium-fabric-0.7.0+mc26.3.jar', 'Sodium-0.5.jar', 'embeddium-0.3+mc26.3.jar', 'lithium-fabric-0.15+26.2.jar',
  'ferritecore-7.0.jar', 'entityculling-fabric-1.8-26.3.jar', 'immediatelyfast-1.4+26.2.jar', 'badoptimizations-2.4.1-26.2.jar',
  'BadOptimizations-2.4.0-26.1-26.3.jar', 'dynamic-fps-3.9+26.3.jar', 'dynamic-fps-3.8.jar', 'other-mod-1.0.jar', 'sodiumextra-1.jar',
];
const RANGES = ['26.2', '26.3', '>=26.2', '>=26.3', '*', '~26.3', '1.21.x', null];

function jar(rng) {
  const r = rng.int(12);
  if (r === 0) return 'not a zip';
  const j = { id: rng.pick(['sodium', 'lithium', 'fabric-api', 'other']), version: '1.0' };
  const range = rng.pick(RANGES);
  if (range) j.depends = { minecraft: range };
  return { zip: { 'fabric.mod.json': JSON.stringify(j) } };
}

function gameFixture(rng, fx) {
  fx['game/.keep'] = '';
  const used = new Set();
  const names = [];
  for (let i = 0, k = rng.int(9); i < k; i++) {
    let name = rng.pick(FAMILY_NAMES);
    if (rng.chance(0.25)) name += rng.pick(['.disabled', '.DISABLED']);
    const key = name.toLowerCase();
    if (used.has(key) || used.has(key.replace(/\.disabled$/, '')) || used.has(`${key}.disabled`)) {
      if (!rng.chance(0.3)) continue; // usually one copy; sometimes both live and disabled
    }
    if (used.has(key)) continue;
    used.add(key);
    names.push(name);
    fx[`game/mods/${name}`] = jar(rng);
  }
  if (rng.chance(0.1)) fx['game/mods/sodium-folder.jar/'] = { dir: true };
  if (rng.chance(0.08)) fx['game/mods/notes.txt'] = 'x';
  const m = rng.int(8);
  if (m === 0) fx['game/perf-mods-managed.json'] = 'not json';
  else if (m === 1) fx['game/perf-mods-managed.json'] = JSON.stringify({ files: 'sodium.jar' });
  else if (m === 2) fx['game/perf-mods-managed.json/'] = { dir: true };
  else if (m < 6) {
    const files = names.filter(() => rng.chance(0.6)).map((x) => (rng.chance(0.2) ? `C:\\old\\${x}` : x));
    if (rng.chance(0.2)) files.push(rng.pick(['lithium-fabric-0.15+26.2.jar', 'gone-1.jar', 5, null, 'dynamic-fps-3.8.jar.disabled']));
    fx['game/perf-mods-managed.json'] = JSON.stringify({ files, updatedAt: 1 }, null, 2);
  }
  if (rng.chance(0.35)) {
    const files = names.filter(() => rng.chance(0.4)).map((x) => x.toLowerCase().replace(/\.disabled$/, ''));
    const ids = rng.chance(0.5) ? ['fpsboost-sodium', 'lithium', 'fpsboost-dynamic-fps'].filter(() => rng.chance(0.6)) : [];
    fx['game/removed-mods.json'] = JSON.stringify({ files, ids });
  }
  if (rng.chance(0.3)) {
    // An earlier download in the FPS Boost cache: used when Modrinth fails.
    const slug = rng.pick(['sodium', 'immediatelyfast', 'dynamic-fps', 'fabric-api']);
    fx[`appdata/.xclient/perf-mods-cache/${slug}/${slug}-cached.jar`] = { text: 'c'.repeat(3000), mtime: 1_700_000_000 };
  }
  if (rng.chance(0.03)) {
    for (const k of Object.keys(fx)) if (k.startsWith('game/mods/')) delete fx[k];
    fx['game/mods'] = 'a file, not a folder';
  }
}

function opts(rng) {
  const o = {};
  const mc = rng.pick(MC);
  if (mc !== undefined) o.mcVersion = mc;
  const loader = rng.pick(LOADERS);
  if (loader !== undefined) o.loader = loader;
  return o;
}

async function logged(fn) {
  const logs = [];
  try {
    return { result: await fn((m) => logs.push(m)), logs };
  } catch (err) {
    return { error: err?.code === 'LAUNCH_CANCELLED' ? 'cancelled' : 'threw', logs };
  }
}

module.exports = {
  name: 'perfMods',
  module: 'perfMods.cjs',
  mock: MOCK,
  before() {
    process.env.APPDATA = fs.mkdtempSync(path.join(os.tmpdir(), 'xclient-parity-appdata-'));
    install();
    setNow(NOW);
  },
  after: uninstall,
  node: {
    reset: () => require('../../../electron/httpGet.cjs').resetNetState(),
    loadManaged: (mod, [dir]) => mod.loadManaged(dir),
    clearPerfModBlocklist: (mod, [appData, game, files]) => mod.clearPerfModBlocklist(fakeApp(appData), game, files),
    park: (mod, [appData, game]) => logged((onLog) => mod.parkPerformanceMods(fakeApp(appData), game, { onLog })),
    sync: (mod, [appData, game, o]) => logged((onLog) => mod.syncPerformanceMods(fakeApp(appData), game, { ...o, onLog })),
    ensureFabricApi: (mod, [appData, game, o]) => logged((onLog) => mod.ensureFabricApiForVersion(fakeApp(appData), game, { ...o, onLog })),
  },
  cases(rng, count) {
    const out = [{ fn: 'reset', args: [] }];
    for (let i = 0; i < Math.max(100, Math.floor(count / 5)); i++) {
      const k = rng.int(20);
      if (k < 3) {
        out.push({ fn: 'reset', args: [] });
        continue;
      }
      if (k < 4) {
        out.push({ fn: 'isPerfFamilyJar', args: [rng.pick([...FAMILY_NAMES, 'Sodium-1.jar.DISABLED', '', 'sodium.jar'])] });
        continue;
      }
      const fx = { '.keep': '' };
      gameFixture(rng, fx);
      const appData = '$DIR\\appdata';
      const game = '$DIR\\game';
      if (k < 5) out.push({ fn: 'loadManaged', args: [game], fixture: fx });
      else if (k < 6) out.push({ fn: 'clearPerfModBlocklist', args: [appData, game, FAMILY_NAMES.filter(() => rng.chance(0.2))], fixture: fx });
      else if (k < 8) out.push({ fn: 'park', args: [appData, game], fixture: fx });
      else if (k < 12) out.push({ fn: 'ensureFabricApi', args: [appData, game, opts(rng)], fixture: fx });
      else out.push({ fn: 'sync', args: [appData, game, { ...opts(rng), enabled: rng.chance(0.75) }], fixture: fx });
    }
    return out;
  },
};
