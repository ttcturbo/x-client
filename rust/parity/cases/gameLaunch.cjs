/**
 * launchGame.cjs's Play button (launchXClientGame) and a second account's game
 * (launchSecondInstance) vs xclient_core::launch_flow: the order of every step, the log and
 * progress lines, the arguments each step gets, the options minecraft-launcher-core is started
 * with, every early exit (busy, a leftover game, sign-in, Java, Fabric), cancelling at each
 * step, the 8 s "still starting" answer, early crashes, the official launcher fallback and the
 * launch setup a second game reuses.
 *
 * The other modules are recorded stubs on both sides, answering from `world`; the launcher's own
 * folder work (game folders, counting and disabling mod jars, the running-games file, a second
 * account's mods folder) runs for real on the fixture. Time is virtual: the 8 s timer, the 200 ms
 * cancel check and a stub's delayed answer fire in time order once nothing else is left to run.
 * Args are [dir, steps, world]; each step answers [result, events].
 */
const path = require('path');

const ROOT = path.resolve(__dirname, '..', '..', '..');
const NOW = 1_760_000_000_000;
const E = (f) => path.join(ROOT, 'electron', f);

async function run(_m, [dir, steps, world]) {
  const events = [];
  const ev = (...e) => events.push(e);
  const copy = (v) => (v === undefined ? null : JSON.parse(JSON.stringify(v)));
  const alive = { ...(world.alive || {}) };
  const findPids = [...(world.findPids || [])];
  const launches = [...(world.launches || [])];
  const electronPath = require.resolve('electron', { paths: [E('')] });
  const mclcPath = require.resolve('minecraft-launcher-core', { paths: [E('')] });
  const win = {
    webContents: {
      send: (ch, p) => {
        if (ch === 'game-log') ev('log', p.text, p.level);
        else if (ch === 'launch-progress') ev('progress', p.percent ?? null, p.message ?? null);
        else ev('send', ch, p ?? null);
      },
    },
    isDestroyed: () => false,
    isMinimized: () => false,
    restore() {},
    show: () => ev('keepOpen'),
    focus() {},
  };
  const app = { getPath: () => path.join(dir, 'appdata') };
  let m;
  let authN = 0;
  const cancelAt = (name) => {
    if (world.cancelAt === name) m.cancelLaunch();
  };
  // A stub step: record it, maybe cancel there, then throw or answer as the world says.
  const step = (name, args, spec) => {
    ev(name, ...args.map(copy));
    cancelAt(name);
    if (spec && spec.throw) throw new Error(spec.throw);
    return spec ? spec.result : undefined;
  };
  const W = (k) => world[k] || {};
  const perfW = W('perf');
  const realPerf = require(E('performance.cjs'));
  const realModOps = require(E('modOps.cjs'));
  const realSanitize = require(E('modSanitize.cjs'));
  const realShaders = require(E('shaders.cjs'));
  const realHud = require(E('hudBridgeInject.cjs'));
  // Virtual timers: the launch's 8 s timeout and 200 ms cancel check, and stub answers.
  let now = NOW;
  let seq = 0;
  const timers = [];
  const later = (ms, fn, every = 0, stub = false) => {
    const t = { at: now + ms, fn, every, stub, seq: seq++ };
    timers.push(t);
    return t;
  };
  const clientsClose = [];
  const procs = {};
  class Client {
    constructor() {
      this.listeners = { debug: [], close: [] };
    }
    on(e, fn) {
      (this.listeners[e] = this.listeners[e] || []).push(fn);
      if (e === 'close') clientsClose.push(fn);
    }
    launch(opts) {
      const spec = launches.shift() || { mode: 'hang' };
      ev('launch', copy(opts));
      for (const d of spec.debug || []) for (const fn of this.listeners.debug) fn(d);
      if (spec.cancel) m.cancelLaunch();
      if (spec.close != null) for (const fn of this.listeners.close) fn(spec.close);
      const answer = () => {
        if (spec.mode === 'pid') {
          const listeners = [];
          procs[spec.pid] = listeners;
          return { pid: spec.pid, once: (_e, fn) => listeners.push(fn), unref() {} };
        }
        if (spec.mode === 'reject') throw new Error(spec.msg || 'boom');
        return null;
      };
      if (spec.mode === 'hang') return new Promise(() => {});
      if (spec.delay) {
        return new Promise((res, rej) =>
          later(
            spec.delay,
            () => {
            try {
              res(answer());
            } catch (e) {
              rej(e);
            }
          },
          0,
          true,
          ),
        );
      }
      try {
        return Promise.resolve(answer());
      } catch (e) {
        return Promise.reject(e);
      }
    }
  }
  const stubs = {
    [electronPath]: { app, BrowserWindow: { getAllWindows: () => [win] }, clipboard: { writeText() {} } },
    [mclcPath]: { Client },
    [E('auth.cjs')]: { getLaunchAuth: async (_a, o) => step('auth', [o.accountId ?? null], { result: (world.auths || [])[authN++] || world.auth }) },
    [E('performance.cjs')]: {
      ...realPerf,
      loadSettings() {},
      // isProtectedGameMod asks with no app: that reads FPS Boost's real settings file.
      isEnabled: (a) => (a ? Boolean(perfW.enabled) : realPerf.isEnabled()),
      shouldInstallMods: () => Boolean(perfW.installMods),
      getStatus: () => ({ applyVideoSettings: perfW.applyVideo }),
      boostedMaxMemory: (c) => (ev('boostedMax', c), perfW.max ?? c),
      boostedMinMemory: (mx, mn) => (ev('boostedMin', mx, mn), perfW.min ?? mn),
      mergeJvmArgs: (args, o) => (ev('mergeJvm', copy(args), o.enabled, o.javaMajor ?? null), [...args, ...(o.enabled ? ['-XX:+UseZGC', '-XX:+AlwaysPreTouch'] : []), ...(perfW.extraArgs || [])]),
      boostEnv: (env, o) => (ev('boostEnv', copy(env), o.enabled), o.enabled ? { ...env, __GL_THREADED_OPTIMIZATIONS: '0' } : env),
      applyVideoOptions: (d) => step('video', [d], W('video')),
      applyCameraStutterFixes: (d) => step('stutter', [d], W('stutter')),
      boostGamePriority: (pid) => (ev('boost', pid), null),
      pinLauncherToQuietCores: () => (ev('pin'), Promise.resolve(null)),
      idleLauncherPriority: () => ev('idle'),
      shouldMinimizeLauncher: () => false,
      minimizeLauncherWindows() {},
      restoreLauncherPriority: () => ev('restorePriority'),
      restoreLauncherWindows: () => ev('restoreWindows'),
      unpinLauncher: () => (ev('unpin'), Promise.resolve()),
    },
    [E('capeSync.cjs')]: {
      startPresenceHeartbeat: (_a, uuid) => ev('presenceStart', uuid ?? null),
      stopPresenceHeartbeat: (_a, uuid) => ev('presenceStop', uuid ?? null),
      republishActiveCape: async (_a, uuid, d, player) => step('publish', [uuid, d, player ?? null], W('publish')),
    },
    [E('capeProviderInject.cjs')]: { ensureCapeProvider: async (_a, d, mc) => step('capeProvider', [d, mc], W('cape')) },
    [E('totem.cjs')]: { ensureTotemPack: (_a, d) => step('totem', [d], W('totem')) },
    [E('discs.cjs')]: { ensureDiscPack: async (_a, d) => step('discs', [d], W('discs')) },
    [E('hudBridgeInject.cjs')]: { ...realHud, ensureHudBridgeMods: (_a, d, o) => step('hud', [d, o.mcVersion, o.loader], W('hud')) },
    [E('modMenu.cjs')]: {
      onGameStarted: () => ev('modMenuStarted'),
      onGameClosed: () => ev('modMenuClosed'),
      setLaunchContext: (c) => ev('launchContext', c.mcVersion, c.loader, c.fabricHud),
      setConnectedServer: (a) => ev('connectedServer', a ?? null),
    },
    [E('discordPresence.cjs')]: { updateActivity: (a) => ev('discord', Boolean(a?.inGame)) },
    [E('optionsVault.cjs')]: { ...require(E('optionsVault.cjs')), restoreOptions: (_d, onLog) => (world.restore || []).forEach((l) => onLog(l)) },
    [E('modOps.cjs')]: { ...realModOps, applyPendingModOps: (_d, o) => (world.pendingOps || []).forEach((l) => o.onLog(l)) },
    [E('modSanitize.cjs')]: { ...realSanitize, sanitizeModsForVersion: (d, mc) => step('sanitize', [d, mc], W('sanitize')) },
    [E('perfMods.cjs')]: {
      syncPerformanceMods: async (_a, d, o) => step('perfMods', [d, o.mcVersion, o.loader, o.wantedMods ?? null, o.enabled], W('perfMods')),
      ensureFabricApiForVersion: async (_a, d, o) => step('fabricApi', [d, o.mcVersion, o.loader], W('fabricApi')),
    },
    [E('shaders.cjs')]: { ...realShaders, ensureShaderLoader: async (_a, d, o) => step('shaders', [d, o.mcVersion, o.loader], W('shaders')) },
    [E('javaRuntime.cjs')]: {
      requiredJavaMajor: (mc) => (ev('requiredJava', mc), world.javaMajor ?? 21),
      getJavaRequirement: (_a, mc) => step('javaReq', [mc], { result: world.javaReq || {} }),
      ensureTemurin25: async () => step('temurin', [], {}),
    },
    [E('servers.cjs')]: {
      normalizeAddress: (a) => (typeof a === 'string' && a.trim() ? a.trim().toLowerCase() : null),
      ensureServerListed: async (_a, addr, name) => step('serverListed', [addr, name], W('server')),
      saveLastServer: (_a, addr) => ev('saveServer', addr),
      quickPlayForVersion: (mc, addr) => (ev('quickPlay', mc, addr), world.quickPlay ?? null),
    },
  };
  const saved = {};
  for (const [k, v] of Object.entries(stubs)) {
    saved[k] = require.cache[k];
    require.cache[k] = { id: k, filename: k, loaded: true, exports: v };
  }
  const cp = require('child_process');
  const os = require('os');
  const real = { spawn: cp.spawn, execFile: cp.execFile, kill: process.kill, Date: global.Date, setInterval: global.setInterval, clearInterval: global.clearInterval, setTimeout: global.setTimeout, clearTimeout: global.clearTimeout, random: Math.random, freemem: os.freemem };
  cp.spawn = (cmd, args) => {
    if (cmd === 'taskkill') ev('kill', Number(args[1]));
    else if (args && args[0] === '--workDir') {
      ev('spawnOfficial', cmd, args[1]);
      return { pid: world.officialPid, unref() {}, on() {} };
    } else ev('hook', cmd);
    return { unref() {}, on() {} };
  };
  cp.execFile = (_exe, args, _opts, cb) => {
    const script = args[args.length - 1];
    if (script.includes('--gamedir')) {
      ev('findPids');
      cb(null, (findPids.shift() || []).join('\r\n'));
    } else {
      const launcher = Number((/\$launcher = (\d+)/.exec(script) || [])[1] || 0);
      ev('findJava', launcher || null);
      cb(null, '');
    }
  };
  process.kill = (pid, sig) => {
    if (sig === undefined) {
      ev('term', pid);
      return true;
    }
    if (sig !== 0) return true;
    ev('alive', pid);
    const n = alive[pid];
    if (n === -1) return true;
    if (n > 0) {
      alive[pid] = n - 1;
      return true;
    }
    throw new Error('ESRCH');
  };
  global.Date = class extends real.Date {
    constructor(...a) {
      super(...(a.length ? a : [now]));
    }
    static now() {
      return now;
    }
  };
  global.setInterval = (fn, ms) => {
    if (ms === 200) return later(200, fn, 200);
    return { fn, unref() {} };
  };
  global.clearInterval = (h) => {
    const i = timers.indexOf(h);
    if (i >= 0) timers.splice(i, 1);
  };
  global.setTimeout = (fn, ms) => {
    if (ms === 8000) return later(8000, fn);
    if (ms === 90000) return { fn, unref() {} };
    if (process.env.GL_TRACE) console.error('setTimeout', ms, new Error().stack.split('\n').slice(2, 4).join(' | '));
    // The leftover-game wait passes time; a debounced write (modSanitize's meta cache) just runs.
    if (ms === 900) now += ms;
    return setImmediate(fn);
  };
  global.clearTimeout = (h) => {
    const i = timers.indexOf(h);
    if (i >= 0) timers.splice(i, 1);
  };
  Math.random = () => 0.5;
  os.freemem = () => world.freemem ?? 8 * 1024 ** 3;
  // Idle: nothing new happened across a short real wait (file I/O included).
  const flush = async () => {
    for (let quiet = 0; quiet < 2; ) {
      const before = events.length;
      for (let i = 0; i < 30; i++) await new Promise((res) => setImmediate(res));
      await new Promise((res) => real.setTimeout(res, 5));
      quiet = events.length === before ? quiet + 1 : 0;
    }
  };
  // Run until the call settles and no stub answer is still due; timers fire in time order.
  let settledMs = null;
  const drive = async (p) => {
    let settled = false;
    let value;
    const start = now;
    // When the call settled, in virtual ms: the button must unstick at the right moment.
    p.then(
      (v) => ((settled = true), (value = { v }), (settledMs = now - start)),
      (e) => ((settled = true), (value = { e }), (settledMs = now - start)),
    );
    for (let guard = 0; guard < 500; guard++) {
      await flush();
      if (settled && !timers.some((t) => t.stub)) break;
      if (!timers.length) break;
      timers.sort((a, b) => a.at - b.at || a.seq - b.seq);
      const t = timers.shift();
      if (process.env.GL_TRACE) console.error('fire', t.at - NOW, t.every, t.stub, settled);
      now = t.at;
      if (t.every) {
        t.at += t.every;
        timers.push(t);
      }
      t.fn();
    }
    await flush();
    if (!settled) return { pending: true };
    return value.e ? { threw: value.e.message } : value.v ?? null;
  };
  const fresh = ['launchGame.cjs', 'playtime.cjs'].map(E);
  for (const f of fresh) delete require.cache[f];
  m = require(E('launchGame.cjs'));
  const steps0 = m.__test.launchSteps;
  steps0.syncLibraryFiles = async (_a, d, library, o) => {
    ev('sync', copy(library), o.mcVersion, o.loader);
    // A jar the sync downloads into a folder that had none.
    for (const j of W('sync').writes || []) {
      require('fs').mkdirSync(path.join(d, 'mods'), { recursive: true });
      require('fs').writeFileSync(path.join(d, 'mods', j), 'x');
    }
    for (const l of W('sync').log || []) o.onLog(l);
    cancelAt('sync');
    if (W('sync').cancel) {
      m.cancelLaunch();
      throw Object.assign(new Error('Launch cancelled'), { code: 'LAUNCH_CANCELLED' });
    }
    if (W('sync').throw) throw new Error(W('sync').throw);
    return { ...(W('sync').result || { resourcePacks: 0, packsInstalled: 0, copied: 0, wantedMods: [] }) };
  };
  steps0.findJava = (major) => (ev('findJavaPath', major ?? null), world.javaPath ?? null);
  steps0.javaMajorVersion = (p) => (ev('javaVersion', p), world.javaVersion ?? 21);
  steps0.ensureFabricProfile = async (d, mc) => step('fabricProfile', [d, mc], W('fabric'));
  steps0.findOfficialMinecraftLauncher = () => (ev('findOfficial'), world.official ?? null);
  const s = m.__test.session;
  const out = [];
  const handled = {};
  try {
    for (const st of steps) {
      let r = null;
      switch (st.op) {
        case 'main':
          r = { r: await drive(m.launchXClientGame(app, st.payload)), ms: settledMs };
          break;
        case 'second':
          r = { r: await drive(m.launchSecondInstance(app, st.payload)), ms: settledMs };
          break;
        case 'exit':
          if (!handled[st.pid]) {
            handled[st.pid] = true;
            for (const fn of procs[st.pid] || []) fn(st.code ?? null);
          }
          break;
        case 'launcherClose':
          for (const fn of clientsClose) fn(st.code ?? null);
          break;
        case 'cancel':
          r = m.cancelLaunch();
          break;
        case 'close':
          r = m.closeGame();
          break;
        case 'games':
          r = m.listGames();
          break;
        case 'running':
          r = m.isGameRunning();
          break;
        case 'set':
          s.set({ ...st.o, ...(st.o.app ? { app } : {}) });
          break;
        case 'mods': {
          const fs = require('fs');
          const d = path.join(dir, 'appdata', '.xclient', 'mods');
          r = fs.existsSync(d) ? fs.readdirSync(d).sort() : null;
          break;
        }
        default:
          throw new Error(`unknown op ${st.op}`);
      }
      await flush();
      out.push([r ?? null, events.splice(0)]);
    }
  } finally {
    cp.spawn = real.spawn;
    cp.execFile = real.execFile;
    process.kill = real.kill;
    global.Date = real.Date;
    global.setInterval = real.setInterval;
    global.clearInterval = real.clearInterval;
    global.setTimeout = real.setTimeout;
    global.clearTimeout = real.clearTimeout;
    Math.random = real.random;
    os.freemem = real.freemem;
    for (const k of Object.keys(steps0)) delete steps0[k];
    for (const f of fresh) delete require.cache[f];
    for (const [k, v] of Object.entries(saved)) {
      if (v) require.cache[k] = v;
      else delete require.cache[k];
    }
  }
  return out;
}

const A = '0123abcd456789abcdef0123456789ab';
const B = 'ffffffff000000000000000000000001';
const authFor = (uuid, name) => ({ ok: true, auth: { access_token: `tok-${name}`, uuid, name, selectedProfile: { id: uuid, name } }, profile: { uuid, name } });
const JAVA = 'C:\\java\\bin\\javaw.exe';
const BASE = {
  auth: authFor(A, 'Steve'),
  javaPath: JAVA,
  javaReq: { major: 21, label: 'Java 21', component: 'java-runtime-delta' },
  fabric: { result: { id: 'fabric-loader-0.16.9-1.21.4', loaderVersion: '0.16.9' } },
  sync: { result: { resourcePacks: 1, packsInstalled: 0, copied: 2, wantedMods: ['sodium-0.6.jar'] } },
  sanitize: { result: { disabled: 0, enabled: 0 } },
  shaders: { result: {} },
  hud: { result: { fabricHud: true } },
  launches: [{ mode: 'pid', pid: 4100 }],
  findPids: [[]],
  alive: { 4100: -1, 7200: -1, 5000: -1 },
};
const PAY = { mcVersion: '1.21.4', loader: 'fabric', library: [], profileId: 'p1', accountId: A, memoryMax: '6G', memoryMin: '2G' };
const jar = (id) => ({ zip: { 'fabric.mod.json': JSON.stringify({ id, version: '1.0', depends: { minecraft: '1.21.4' } }) } });
const MODS = {
  'appdata/.xclient/mods/sodium-0.6.jar': jar('sodium'),
  'appdata/.xclient/mods/fabric-api-0.1.jar': jar('fabric-api'),
  'appdata/.xclient/mods/random-1.jar': jar('random'),
  'appdata/.xclient/mods/iris-1.8.jar': jar('iris'),
  'appdata/.xclient/mods/notes.txt': 'x',
  'appdata/.minecraft/assets/indexes/x.json': '{}',
};
const CRASH = { 'appdata/.xclient/logs/latest.log': 'Incompatible mods found!\nA potential solution has been determined:\n\t - Install fabric-api, any version.\n' };

module.exports = {
  name: 'gameLaunch',
  module: 'launchGame.cjs',
  before() {
    process.env.APPDATA = require('fs').mkdtempSync(path.join(require('os').tmpdir(), 'xclient-parity-appdata-'));
  },
  normalizeText: (s) => s.replace(/("id":\s*\\*"\d+-\d+-)[0-9a-z]*/g, '$1<r>'),
  node: { run },
  cases(r, count) {
    const out = [];
    const add = (steps, world = {}, fixture = MODS) => out.push({ fn: 'run', args: ['$DIR', steps, { ...BASE, ...world }], fixture });
    const main = (payload = {}) => ({ op: 'main', payload: { ...PAY, ...payload } });
    const AFTER = [{ op: 'games' }, { op: 'running' }, { op: 'mods' }];

    // Started, then the game ends (its process / the launcher's close) or is closed.
    add([main(), ...AFTER, { op: 'exit', pid: 4100, code: 0 }, { op: 'running' }]);
    add([main(), { op: 'launcherClose', code: 1 }, { op: 'exit', pid: 4100, code: 1 }, { op: 'running' }], {}, { ...MODS, ...CRASH });
    add([main(), { op: 'close' }, { op: 'exit', pid: 4100, code: 0 }]);
    add([main(), { op: 'cancel' }, { op: 'running' }]);
    add([main(), main()]);
    add([main({ mcVersion: undefined, loader: undefined, library: undefined, profileId: undefined, accountId: undefined, memoryMax: undefined, memoryMin: undefined })]);
    add([{ op: 'main', payload: {} }], {}, {});
    add([main({ mcVersion: '', loader: 'vanilla' })], {}, {});
    add([main({ loader: 'vanilla' })]);
    add([main({ loader: 'quilt' })]);
    add([main({ loader: 'forge', library: [{ kind: 'mod', fileName: 'a.jar' }] })], {}, {});
    // Every option the Play button passes on.
    add([main({ serverAddress: ' Play.Example.NET ', serverName: 'Example', javaArgs: '-Xss4M -Dfoo="a b"', envVars: 'A=1\nB=two', wrapperCommand: '  gamemoderun ', preLaunchHook: 'echo pre', postExitHook: ' echo post ' }), { op: 'exit', pid: 4100, code: 0 }], { quickPlay: { type: 'multiplayer', identifier: 'play.example.net' } });
    add([main({ serverAddress: 'mc.x', javaArgs: '-Dfabric.noGui=false' })], { server: { throw: 'servers.dat locked' } });
    add([main({ serverAddress: '   ' })]);
    // FPS Boost: RAM, its mods, video settings, JVM args and env.
    for (const perf of [
      { enabled: true, installMods: true, applyVideo: true, max: '4G', min: '4G', extraArgs: ['-Dx=1'] },
      { enabled: true, installMods: false, applyVideo: false },
      { enabled: false, installMods: true, applyVideo: true },
      { enabled: true, installMods: true, applyVideo: 'yes', max: 'junk' },
    ]) {
      add([main(), { op: 'mods' }], {
        perf,
        perfMods: { result: { installed: ['ferritecore-1.jar'], parked: ['sodium-0.6.jar'], managed: ['sodium-0.6.jar', 'lithium-1.jar', ''] } },
        stutter: { result: { optionsChanged: true } },
      });
    }
    // FPS Boost off: the mods it parked leave the wanted list, so they get disabled.
    add([main(), { op: 'mods' }], {
      perf: { enabled: false },
      sync: { result: { copied: 0, wantedMods: ['random-1.jar', 'sodium-0.6.jar'] } },
      perfMods: { result: { parked: ['random-1.jar'] } },
    });
    // Shader packs on disk keep Iris / Sodium enabled even when nothing asked for them.
    add([main(), { op: 'mods' }], { sync: { result: { copied: 0, wantedMods: [] } } }, { ...MODS, 'appdata/.xclient/shaderpacks/Complementary.zip': 'x' });
    add([main(), { op: 'mods' }], { sync: { result: { copied: 0, wantedMods: [] } } });
    add([main()], { perf: { enabled: true, applyVideo: true }, video: { throw: 'options.txt locked' }, stutter: { throw: 'no sodium' } });
    add([main()], { perf: { enabled: true, applyVideo: true }, stutter: { result: { sodium: { changed: true } } } });
    add([main()], { perf: { enabled: true, applyVideo: true }, stutter: { result: {} } });
    // Each step's answers and failures.
    add([main()], { restore: ['[X Client] Restored 3 keybinds'], pendingOps: ['[X Client] Deleted old.jar'], sync: { log: ['copied a'], result: { resourcePacks: 0, packsInstalled: 2, copied: 0, downloaded: 3, depsInstalled: 1, wantedMods: ['random-1.jar'], packMinecraft: '1.20.1', packLoader: 'quilt' } } });
    add([main()], { sync: { result: { resourcePacks: 0, packsInstalled: 1, copied: 5, packMinecraft: '1.21.4', packLoader: 'fabric' } } });
    add([main({ loader: 'vanilla' })], { sync: { result: { copied: 1, wantedMods: [], packLoader: 'vanilla' } } }, {});
    add([main({ loader: 'vanilla' }), { op: 'mods' }], { sync: { writes: ['new-1.jar'], result: { copied: 1, wantedMods: ['new-1.jar'] } } }, {});
    add([main()], { sync: { throw: 'disk full' } });
    add([main()], { sync: { cancel: true } });
    add([main()], { cape: { throw: 'cape jar missing' }, totem: { throw: 'totem broke' }, discs: { throw: 'ffmpeg missing' } });
    add([main()], { publish: { result: { ok: true, title: 'Ember' } }, totem: { result: { enabled: true } }, discs: { result: { enabled: true, count: 1 } } });
    add([main()], { publish: { result: { ok: true, skipped: true } }, discs: { result: { enabled: true, count: 0 } } });
    add([main()], { publish: { result: { ok: true } }, discs: { result: { enabled: true, count: 4 } } });
    add([main()], { publish: { throw: 'offline' }, auth: { ok: true, auth: { access_token: 't', selectedProfile: { id: B, name: 'Alex' } }, profile: { uuid: 'zz', name: 'P' } } });
    add([main()], { auth: { ok: true, auth: { access_token: 't' }, profile: { name: 'OnlyProfile' } } });
    add([main()], { hud: { throw: 'hud jar locked' }, sanitize: { throw: 'zip broken' }, perfMods: { throw: 'modrinth down' }, shaders: { throw: 'iris missing' }, fabricApi: { throw: 'no api' } });
    add([main()], { hud: { result: null }, sanitize: { result: { disabled: 2, enabled: 1 } }, shaders: { result: { message: 'Iris needs Sodium', installed: ['iris-1.8.jar', 'sodium-0.6.jar'] } }, fabricApi: { result: { installed: 'fabric-api-0.2.jar' } } });
    add([main()], { fabricApi: { result: { kept: 'fabric-api-0.1.jar' } }, sanitize: { result: { disabled: 0, enabled: 3 } } });
    // Sign-in.
    add([main()], { auth: { ok: false, message: 'Your sign-in expired' } });
    add([main()], { auth: { ok: false, transient: true } });
    add([main()], { auth: { ok: true } });
    // Java.
    add([main()], { javaPath: null });
    add([main()], { javaPath: null, javaReq: { major: 25, label: 'Java 25', component: 'java-runtime-epsilon', message: 'Get Java 25' }, javaMajor: 25 });
    add([main()], { javaReq: { major: 17, javaPath: 'C:\\rt\\java17\\bin\\javaw.exe' } });
    add([main({ mcVersion: '26.1' })], { javaMajor: 25, javaVersion: 25 });
    add([main({ mcVersion: '1.21.5-pre1' })]);
    add([main({ mcVersion: '24w14a' })]);
    // Fabric.
    add([main()], { fabric: { throw: 'meta.fabricmc.net timed out' } });
    add([main()], { fabric: { throw: 'meta.fabricmc.net timed out' } }, {});
    add([main({ loader: 'vanilla' })], { fabric: { throw: 'x' } }, {});
    add([main()], { fabric: { result: { id: 'fabric-loader-x', loaderVersion: '0.1', fromCache: true } } });
    add([main()], { fabric: { result: {} } });
    // A leftover game in the folder.
    add([main()], { findPids: [[5555]] });
    add([{ op: 'set', o: { app: true } }, main()], { findPids: [[4100], []] });
    // How minecraft-launcher-core answers.
    for (const launch of [
      { mode: 'null' },
      { mode: 'reject', msg: 'Java exited' },
      { mode: 'hang' },
      { mode: 'hang', debug: ['[MCLC]: Launching', '  ', 'Unable to find asset', 'Download failed'] },
      { mode: 'pid', pid: 4100, delay: 10000 },
      { mode: 'pid', pid: 4100, delay: 3000 },
      { mode: 'reject', msg: 'late', delay: 9000 },
      { mode: 'null', close: 1 },
      { mode: 'null', close: 0 },
      { mode: 'pid', pid: 4100, close: -1073741819 },
      { mode: 'hang', cancel: true },
      { mode: 'pid', pid: 4100, cancel: true },
      { mode: 'null', cancel: true, close: 1 },
      { mode: 'reject', cancel: true },
    ]) {
      for (const official of [null, 'C:\\MC\\MinecraftLauncher.exe']) {
        add([main(), { op: 'games' }, { op: 'running' }, { op: 'exit', pid: 4100, code: 0 }], { launches: [launch], official, officialPid: 5000 });
      }
    }
    add([main(), { op: 'launcherClose', code: 1 }], { launches: [{ mode: 'hang' }] }, { ...MODS, ...CRASH });
    add([main(), { op: 'cancel' }, { op: 'running' }], { launches: [{ mode: 'pid', pid: 4100, delay: 20000 }] });
    add([main()], { launches: [{ mode: 'null', close: 2 }] }, { ...MODS, ...CRASH });
    // Cancelled at each step.
    for (const at of ['auth', 'capeProvider', 'publish', 'totem', 'discs', 'hud', 'sanitize', 'perfMods', 'shaders', 'fabricApi', 'temurin', 'javaReq', 'fabricProfile', 'serverListed', 'sync']) {
      add([main({ serverAddress: 'mc.x' }), { op: 'running' }], { cancelAt: at, javaMajor: 25 });
    }
    // Another account's game next to it.
    const SEC = (payload = {}) => ({ op: 'second', payload: { mcVersion: '1.21.4', accountId: B, profileId: 'p1', library: [], ...payload } });
    const TWO = { auths: [authFor(A, 'Steve'), authFor(B, 'Alex')], launches: [{ mode: 'pid', pid: 4100 }, { mode: 'pid', pid: 7200, debug: ['ok', 'Failed to load x'] }] };
    add([SEC()], TWO);
    add([main(), SEC(), { op: 'games' }, { op: 'mods' }, { op: 'exit', pid: 7200, code: 3 }, { op: 'exit', pid: 7200, code: 0 }, { op: 'games' }], TWO);
    add([main(), SEC({ serverAddress: 'Mc.X', mcVersion: undefined })], { ...TWO, quickPlay: { type: 'multiplayer', identifier: 'mc.x' }, freemem: 3 * 1024 ** 3 });
    add([main({ loader: 'quilt', javaArgs: '-Xmx8G -Dloader.modsDir=old -Dkeep=1' }), SEC()], { ...TWO, perf: { enabled: true } });
    add([main({ loader: 'vanilla' }), SEC()], TWO, {});
    add([main(), SEC({ mcVersion: '1.20.1' })], TWO);
    add([main(), SEC({ accountId: A })], { ...TWO, auths: [authFor(A, 'Steve'), authFor(A, 'Steve')] });
    add([main(), SEC()], { ...TWO, auths: [authFor(A, 'Steve'), { ok: false }] });
    add([main(), SEC()], { ...TWO, auths: [authFor(A, 'Steve'), { ok: false, message: 'Expired' }] });
    add([main(), SEC()], { ...TWO, auths: [authFor(A, 'Steve'), { ok: true, auth: { uuid: B } }] });
    add([main(), SEC()], { ...TWO, launches: [{ mode: 'pid', pid: 4100 }, { mode: 'null' }] });
    add([main(), SEC()], { ...TWO, launches: [{ mode: 'pid', pid: 4100 }, { mode: 'reject', msg: 'no java' }] });
    add([main(), SEC(), { op: 'running' }], { ...TWO, launches: [{ mode: 'pid', pid: 4100 }, { mode: 'pid', pid: 7200, cancel: true }] });
    add([main(), SEC(), SEC()], TWO);

    // Random worlds.
    const steps = ['auth', 'capeProvider', 'publish', 'totem', 'discs', 'hud', 'sanitize', 'perfMods', 'shaders', 'fabricApi', 'fabricProfile', 'video', 'stutter', 'server'];
    for (let i = 0; i < Math.max(25, Math.floor(count / 10)); i++) {
      const world = {
        perf: { enabled: r.chance(0.5), installMods: r.chance(0.5), applyVideo: r.chance(0.5) },
        javaPath: r.pick([JAVA, JAVA, null]),
        javaMajor: r.pick([17, 21, 25]),
        launches: [r.pick([{ mode: 'pid', pid: 4100 }, { mode: 'null' }, { mode: 'reject' }, { mode: 'hang' }, { mode: 'pid', pid: 4100, delay: 9000 }, { mode: 'null', close: 1 }])],
        official: r.pick([null, 'C:\\MC\\MinecraftLauncher.exe']),
        officialPid: 5000,
        quickPlay: r.pick([null, { type: 'x' }]),
      };
      if (r.chance(0.3)) world.cancelAt = r.pick(steps);
      for (const k of ['cape', 'publish', 'totem', 'discs', 'video', 'stutter', 'server', 'perfMods', 'fabricApi']) if (r.chance(0.15)) world[k] = { throw: `${k} failed` };
      if (r.chance(0.15)) world.fabric = { throw: 'no fabric' };
      const payload = { loader: r.pick(['fabric', 'quilt', 'vanilla', undefined]), serverAddress: r.pick([undefined, 'mc.x']), javaArgs: r.pick([undefined, '-Xss2M']), wrapperCommand: r.pick([undefined, 'wrap']) };
      add([main(payload), { op: r.pick(['games', 'running', 'mods']) }, { op: 'exit', pid: 4100, code: r.pick([0, 1]) }], world, r.chance(0.7) ? MODS : {});
    }
    return out;
  },
};
