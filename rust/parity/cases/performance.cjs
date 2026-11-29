/**
 * performance.cjs vs xclient_core::performance: FPS Boost settings (load, save scripts, the
 * side effects of turning mods or video options on/off), JVM argument merging, heap sizing,
 * the game environment, and the options.txt / Sodium tweaks over odd files (CRLF, lone CR,
 * repeated keys, broken values, BOM, JSON of every shape).
 *
 * Each case loads a fresh copy of the Node module: it caches the settings file path of the
 * first app it sees.
 */
const { loadAt, ELECTRON } = require('../lib/loadAt.cjs');
const { install, uninstall, setNow, fakeApp } = require('../lib/fakeTime.cjs');

const NOW = 1_760_000_000_000;
const fresh = () => loadAt('performance.cjs', ELECTRON);
const THREADS = Math.max(4, Math.min(8, Math.floor((require('os').cpus().length || 8) / 2)));
/** Already what the camera fixes write: nothing to change. */
const TUNED_OPTIONS = [
  'prioritizeChunkUpdates:0', 'enableVsync:false', 'maxFps:240', 'entityDistanceScaling:0.5', 'entityShadows:false',
  'particles:0', 'simulationDistance:10', 'renderClouds:"fast"', '',
].join('\n');
const TUNED_SODIUM = { chunk_build_defer_mode: 'ONE_FRAME', chunk_builder_threads: THREADS, animate_only_visible_textures: true, use_entity_culling: true, use_fog_occlusion: true, use_block_face_culling: true, use_no_error_g_l_context: false };

function optionsText(rng) {
  const lines = [];
  const add = (l) => rng.chance(0.5) && lines.push(l);
  add('version:4189');
  add(`simulationDistance:${rng.pick(['8', '12', '13', '32', '5 ', 'x', '', '0012', '1'.repeat(400)])}`);
  add(`maxFps:${rng.pick(['260', '29', '30', '0', 'abc', '144 ', '1'.repeat(400)])}`);
  add(`renderClouds:${rng.pick(['"true"', 'true', '"fast"', '"false"', 'true"', '"true', '""true', 'tr ue'])}`);
  add(`enableVsync:${rng.pick(['true', 'false'])}`);
  add('particles:2');
  add('prioritizeChunkUpdates:1');
  if (rng.chance(0.2)) lines.push('simulationDistance:20');
  if (rng.chance(0.2)) lines.push('renderClouds:"true"');
  add('resourcePacks:["vanilla","file/a$&b.zip"]');
  let text = lines.join(rng.pick(['\n', '\r\n', '\r', '\n']));
  if (rng.chance(0.4)) text += rng.pick(['\n', '\r\n', '\n\n \t', '']);
  if (rng.chance(0.05)) text = `﻿${text}`;
  return text;
}

function sodiumJson(rng) {
  const r = rng.int(10);
  if (r === 0) return rng.pick(['not json', 'null', '5', '"s"', '﻿{}']);
  if (r === 1) return JSON.stringify([1, 2]);
  if (r === 2) return JSON.stringify({ performance: TUNED_SODIUM }, null, 2);
  if (r === 3) return JSON.stringify({ performance: { ...TUNED_SODIUM, chunk_builder_threads: `${THREADS}.0` } });
  const perf = rng.pick([
    undefined,
    null,
    [true, false],
    'str',
    { chunk_build_defer_mode: 'ALWAYS', chunk_builder_threads: 0, extra: 1, '2': 'two', '1': 'one' },
    { chunk_build_defer_mode: 'ONE_FRAME', chunk_builder_threads: 'THREADS', animate_only_visible_textures: true, use_entity_culling: true, use_fog_occlusion: true, use_block_face_culling: true, use_no_error_g_l_context: false },
  ]);
  const raw = { quality: { weather: 'FAST' } };
  if (perf !== undefined) raw.performance = perf;
  if (rng.chance(0.2)) raw['10'] = 'numeric key';
  return JSON.stringify(raw, null, rng.pick([0, 2, 4]));
}

function settingsJson(rng) {
  const r = rng.int(8);
  if (r === 0) return rng.pick(['broken', 'null', '0', '[]', '"x"', '﻿{"enabled":false}']);
  if (r === 1) return JSON.stringify({ enabled: true, applyVideoSettings: true, videoChoice: true, highPriority: rng.chance(0.5) });
  const o = {};
  for (const k of ['enabled', 'installPerfMods', 'applyVideoSettings', 'highPriority', 'minimizeLauncher', 'pinLauncher', 'videoChoice']) {
    if (rng.chance(0.4)) o[k] = rng.pick([true, false, 'false', 0, null]);
  }
  return JSON.stringify(o, null, 2);
}

function fixture(rng) {
  const fx = { '.keep': '' };
  const x = 'appdata/.xclient';
  const s = rng.int(10);
  if (s < 7) fx[`${x}/performance.json`] = settingsJson(rng);
  else if (s === 7) fx[`${x}/performance.json/`] = { dir: true };
  const o = rng.int(10);
  if (o < 2) fx[`${x}/options.txt`] = TUNED_OPTIONS;
  else if (o < 7) fx[`${x}/options.txt`] = optionsText(rng);
  else if (o === 7) fx[`${x}/options.txt/`] = { dir: true };
  const j = rng.int(10);
  if (j < 6) fx[`${x}/config/sodium-options.json`] = sodiumJson(rng);
  else if (j === 6) fx[`${x}/config/sodium-options.json/`] = { dir: true };
  if (rng.chance(0.5)) {
    // FPS Boost's own jars, which turning mods off parks.
    fx[`${x}/mods/sodium-fabric-0.6.jar`] = 'jar';
    fx[`${x}/mods/lithium-fabric-0.15.jar`] = 'jar';
    fx[`${x}/perf-mods-managed.json`] = JSON.stringify({ files: ['sodium-fabric-0.6.jar', rng.pick(['lithium-fabric-0.15.jar', 'gone.jar'])] });
  }
  return fx;
}

const PATCHES = [
  { enabled: false },
  { enabled: true },
  { installPerfMods: false },
  { installPerfMods: true },
  { applyVideoSettings: true },
  { applyVideoSettings: false },
  { highPriority: true },
  { minimizeLauncher: false },
  { pinLauncher: false },
  { enabled: 'no', highPriority: 1 },
  {},
];

const JVM = ['-Xmx4G', '-Xms2G', '-xss8m', '-XX:+UseZGC', '-XX:+UseG1GC', '-XX:MaxGCPauseMillis=50', '-XX:-DisableExplicitGC', '-Xlog:gc*', '-XX:ErrorFile=x.log', '-Dfoo=bar', '  -XX:+ParallelRefProcEnabled  ', '', null, 7, '-XX:+useshenandoahgc'];

module.exports = {
  name: 'performance',
  module: 'performance.cjs',
  before() {
    install();
    setNow(NOW);
  },
  after: uninstall,
  errorClass: () => 'threw',
  node: {
    clientJvmArgs: () => fresh().clientJvmArgs(),
    isPerformanceModJar: (_, [n]) => fresh().isPerformanceModJar(n),
    loadSettings: (_, [dir]) => fresh().loadSettings(fakeApp(dir)),
    saveSettings: (_, [dir, patch]) => fresh().saveSettings(fakeApp(dir), patch),
    script(_, [dir, patches]) {
      const mod = fresh();
      return [mod.loadSettings(fakeApp(dir)), ...patches.map((p) => mod.saveSettings(fakeApp(dir), p))];
    },
    mergeJvmArgs: (_, [existing, opts]) => fresh().mergeJvmArgs(existing, opts),
    boostedMinMemory: (_, [v]) => fresh().boostedMinMemory(v),
    boostedMaxMemory: (_, [v, total]) => fresh().boostedMaxMemory(v, total),
    boostEnv: (_, [existing, opts]) => fresh().boostEnv(existing, opts),
    applyVideoOptions: (_, [dir, opts]) => fresh().applyVideoOptions(dir, opts),
    applySodiumStutterFixes: (_, [dir]) => fresh().applySodiumStutterFixes(dir),
    applyCameraStutterFixes: (_, [dir]) => fresh().applyCameraStutterFixes(dir),
  },
  cases(rng, count) {
    const out = [{ fn: 'clientJvmArgs', args: [] }];
    const app = '$DIR\\appdata';
    const game = '$DIR\\appdata\\.xclient';
    for (let i = 0; i < Math.max(200, Math.floor(count / 4)); i++) {
      const k = rng.int(20);
      if (k < 1) out.push({ fn: 'isPerformanceModJar', args: [rng.pick(['sodium-fabric-0.6.jar', 'Sodium-Extra-1.jar.DISABLED', 'modernfix_1.jar', 'lithium.jar', 'krypton-0.2.jar.disabled', 'iris-1.jar', ''])] });
      else if (k < 3) {
        const existing = rng.chance(0.1) ? rng.pick(['-Xmx4G', null, { a: 1 }]) : JVM.filter(() => rng.chance(0.25));
        out.push({ fn: 'mergeJvmArgs', args: [existing, { enabled: rng.pick([true, true, false, 1, undefined]) }] });
      } else if (k < 4) out.push({ fn: rng.pick(['boostedMinMemory', 'boostedMaxMemory']), args: [rng.pick(['4G', '8G', '9G', '16G', '12g', '24576M', '6000M', ' 10G ', '10.5G', '2T', '', null, 10, '1e3G']), rng.pick([8, 16, 32, 64, 7.5]) * 1024 ** 3] });
      else if (k < 5) out.push({ fn: 'boostEnv', args: [rng.pick([{ A: '1', __GL_THREADED_OPTIMIZATIONS: '1', B: '2' }, {}, null, 'str', ['x']]), { enabled: rng.chance(0.5) }] });
      else if (k < 8) out.push({ fn: 'loadSettings', args: [app], fixture: fixture(rng) });
      else if (k < 11) out.push({ fn: 'saveSettings', args: [app, rng.pick(PATCHES)], fixture: fixture(rng) });
      else if (k < 13) out.push({ fn: 'script', args: [app, Array.from({ length: rng.int(4) + 1 }, () => rng.pick(PATCHES))], fixture: fixture(rng) });
      else if (k < 15) out.push({ fn: 'applyVideoOptions', args: [game, rng.pick([{ enabled: true }, { enabled: true, applyVideo: false }, { enabled: false }, {}])], fixture: fixture(rng) });
      else if (k < 17) out.push({ fn: 'applySodiumStutterFixes', args: [game], fixture: fixture(rng) });
      else out.push({ fn: 'applyCameraStutterFixes', args: [game], fixture: fixture(rng) });
    }
    return out;
  },
};
