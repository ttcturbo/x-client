/**
 * launchGame.cjs's running-game side vs xclient_core::game_session: tracking the game process
 * (or the official launcher until its Java shows up), exits and crashes in the log, playtime,
 * closing and cancelling, hooks, the FPS Boost priority once loaded, other accounts' games
 * (the running-games file, adopting them after a restart, routing a Play press, their own mods
 * folder and heap).
 *
 * Everything outside the launcher is a recorded stub on both sides: process liveness and
 * taskkill, PowerShell process searches, FPS Boost's priority calls, the presence heartbeat,
 * the mod menu, Discord and the windows. Time is virtual; the 2 s watch timers and the 90 s boost
 * fallback run only when a step says so. Args are [dir, steps, world].
 */
const path = require('path');

const ROOT = path.resolve(__dirname, '..', '..', '..');
const NOW = 1_760_000_000_000;
const E = (f) => path.join(ROOT, 'electron', f);

async function run(_m, [dir, steps, world]) {
  const events = [];
  const alive = { ...(world.alive || {}) };
  const findJava = [...(world.findJava || [])];
  const findPids = [...(world.findPids || [])];
  const electronPath = require.resolve('electron', { paths: [E('')] });
  const win = {
    webContents: { send: (ch, p) => (ch === 'game-log' ? events.push(['log', p.text, p.level]) : events.push(['send', ch, p ?? null])) },
    isDestroyed: () => false,
    isMinimized: () => false,
    restore() {},
    show: () => events.push(['keepOpen']),
    focus() {},
  };
  const app = { getPath: () => path.join(dir, 'appdata') };
  const realPerf = require(E('performance.cjs'));
  const stubs = {
    [electronPath]: { app, BrowserWindow: { getAllWindows: () => [win] }, clipboard: { writeText() {} } },
    [E('performance.cjs')]: {
      ...realPerf,
      boostGamePriority: (pid) => (events.push(['boost', pid]), world.boost ?? null),
      pinLauncherToQuietCores: () => (events.push(['pin']), Promise.resolve(world.pin ?? null)),
      idleLauncherPriority: () => events.push(['idle']),
      shouldMinimizeLauncher: () => Boolean(world.minimize),
      minimizeLauncherWindows: () => events.push(['minimize']),
      restoreLauncherPriority: () => events.push(['restorePriority']),
      restoreLauncherWindows: () => events.push(['restoreWindows']),
      unpinLauncher: () => (events.push(['unpin']), Promise.resolve()),
    },
    [E('capeSync.cjs')]: {
      startPresenceHeartbeat: (_a, uuid) => events.push(['presenceStart', uuid ?? null]),
      stopPresenceHeartbeat: (_a, uuid) => events.push(['presenceStop', uuid ?? null]),
    },
    [E('modMenu.cjs')]: { onGameStarted: () => events.push(['modMenuStarted']), onGameClosed: () => events.push(['modMenuClosed']), setLaunchContext() {}, setConnectedServer() {} },
    [E('discordPresence.cjs')]: { updateActivity: (a) => events.push(['discord', Boolean(a?.inGame)]) },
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
    if (cmd === 'taskkill') events.push(['kill', Number(args[1])]);
    else events.push(['hook', cmd]);
    return { unref() {}, on() {} };
  };
  cp.execFile = (_exe, args, _opts, cb) => {
    const script = args[args.length - 1];
    if (script.includes('--gamedir')) {
      events.push(['findPids']);
      cb(null, (findPids.shift() || []).join('\r\n'));
    } else {
      const launcher = Number((/\$launcher = (\d+)/.exec(script) || [])[1] || 0);
      events.push(['findJava', launcher || null]);
      const pid = findJava.shift();
      cb(null, pid ? String(pid) : '');
    }
  };
  process.kill = (pid, sig) => {
    if (sig !== 0) return true;
    events.push(['alive', pid]);
    const n = alive[pid];
    if (n === -1) return true;
    if (n > 0) {
      alive[pid] = n - 1;
      return true;
    }
    throw new Error('ESRCH');
  };
  let now = NOW;
  global.Date = class extends real.Date {
    constructor(...a) {
      super(...(a.length ? a : [now]));
    }
    static now() {
      return now;
    }
  };
  const intervals = [];
  const boosts = [];
  global.setInterval = (fn) => {
    const h = { fn, unref() {} };
    intervals.push(h);
    return h;
  };
  global.clearInterval = (h) => {
    const i = intervals.indexOf(h);
    if (i >= 0) intervals.splice(i, 1);
  };
  global.setTimeout = (fn, ms) => {
    if (ms === 90000) {
      const h = { fn, unref() {} };
      boosts.push(h);
      return h;
    }
    now += ms || 0;
    return setImmediate(fn);
  };
  global.clearTimeout = (h) => {
    const i = boosts.indexOf(h);
    if (i >= 0) boosts.splice(i, 1);
  };
  Math.random = () => 0.5;
  os.freemem = () => world.freemem ?? 8 * 1024 ** 3;
  const fresh = ['launchGame.cjs', 'playtime.cjs', 'optionsVault.cjs'].map(E);
  for (const f of fresh) delete require.cache[f];
  const m = require(E('launchGame.cjs'));
  const s = m.__test.session;
  const game = path.join(dir, 'game');
  const procs = {};
  const out = [];
  try {
    for (const st of steps) {
      let r = null;
      switch (st.op) {
        case 'set':
          s.set({ ...st.o, ...(st.o.app ? { app } : {}), ...(st.o.gameDir ? { gameDir: game } : {}) });
          break;
        case 'track': {
          const listeners = [];
          procs[st.pid] = { listeners, handled: false };
          r = s.trackProcess({ pid: st.pid, once: (_e, fn) => listeners.push(fn), unref() {} }, game);
          break;
        }
        case 'exit':
          for (const fn of procs[st.pid]?.listeners || []) fn(st.code ?? null);
          break;
        case 'official':
          r = s.trackOfficialLauncherFallback(st.launcherPid ? { pid: st.launcherPid } : null, game) ?? null;
          break;
        case 'running':
          r = m.isGameRunning();
          break;
        case 'pid':
          r = m.getGamePid();
          break;
        case 'close':
          r = m.closeGame();
          break;
        case 'cancel':
          r = m.cancelLaunch();
          break;
        case 'finalize':
          r = m.finalizePlaytime();
          break;
        case 'gameExit':
          s.handleGameExit(st.code ?? null, st.useDir ? game : undefined);
          break;
        case 'tick':
          for (const h of intervals.filter((x) => x.fn.name !== 'pruneSecondGames')) h.fn();
          for (const h of intervals.filter((x) => x.fn.name === 'pruneSecondGames')) h.fn();
          break;
        case 'fireBoost':
          for (const h of boosts.splice(0)) h.fn();
          break;
        case 'log':
          m.appendLog(st.text);
          break;
        case 'leftover':
          r = (await s.waitForLeftoverMinecraft(game)) ?? null;
          break;
        case 'busy':
          r = s.mainModsBusy();
          break;
        case 'games':
          r = m.listGames();
          break;
        case 'seconds':
          r = m.listSecondGames();
          break;
        case 'addSecond':
          s.addSecond(st.pid, st.g);
          break;
        case 'secondEnd':
          s.secondEnd(st.pid, st.code ?? null, st.tag);
          break;
        case 'route':
          r = m.routeLaunch(st.uuid);
          break;
        case 'closeAccount':
          r = m.closeAccountGame(st.uuid);
          break;
        case 'adopt':
          await m.adoptRunningGames(app);
          break;
        case 'prepare':
          r = m.prepareAccountMods({ ...st.setup, gameDir: game }, st.uuid, st.payload, (l) => events.push(['prep', l]));
          break;
        case 'heap':
          r = s.secondHeap(st.setup);
          break;
        case 'pure':
          r = { fmt: st.ms.map((x) => s.formatPlaytimeShort(x)), mem: st.mem.map((x) => s.normalizeMemory(x, 'FB')) };
          break;
        case 'advance':
          now += st.ms;
          break;
        default:
          throw new Error(`unknown op ${st.op}`);
      }
      await new Promise((res) => setImmediate(res));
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
const BASE_SET = { op: 'set', o: { app: true, profileId: 'p1', presenceUuid: A, mainAccount: { uuid: A, name: 'Steve' }, gameDir: true, startedAt: NOW - 1000 } };

module.exports = {
  name: 'gameSession',
  module: 'launchGame.cjs',
  before() {
    process.env.APPDATA = require('fs').mkdtempSync(path.join(require('os').tmpdir(), 'xclient-parity-appdata-'));
  },
  normalizeText: (s) => s.replace(/("id":\s*\\*"\d+-\d+-)[0-9a-z]*/g, '$1<r>'),
  node: { run },
  cases(r, count) {
    const out = [];
    const add = (steps, world = {}, fixture = {}) => out.push({ fn: 'run', args: ['$DIR', steps, world], fixture });
    const G = 'game';
    const CRASH = { [`${G}/crash-reports/crash-2025.txt`]: { text: '---- Minecraft Crash Report ----\nDescription: boom', mtime: NOW / 1000 } };
    const OLD_CRASH = { [`${G}/crash-reports/old.txt`]: { text: 'old', mtime: NOW / 1000 - 3600 } };
    const LATEST = { [`${G}/logs/latest.log`]: 'line 1\nline 2\nIncompatible mods found!\nA potential solution has been determined:\n\t - Install fabric-api, any version.\n' };
    const OPTIONS = { [`${G}/options.txt`]: 'key_key.jump:key.keyboard.space\nfov:0.5\n' };

    add([{ op: 'pure', ms: [0, 999, 1000, 59999, 60000, 61000, 3599999, 3600000, 7322000, -5], mem: [undefined, null, '', '4', '4g', ' 6G ', '4096m', '2.5G', '1.5', 'lots', 8, true] }]);
    // The main game: launched, exits normally / with a code / crashes / closed on purpose.
    for (const code of [0, 1, null, -1073741819]) {
      for (const fx of [{}, CRASH, OLD_CRASH, { ...CRASH, ...LATEST }, LATEST]) {
        add([BASE_SET, { op: 'track', pid: 4100 }, { op: 'advance', ms: 65000 }, { op: 'exit', pid: 4100, code }, { op: 'exit', pid: 4100, code }, { op: 'running' }], { alive: { 4100: -1 } }, { ...fx, ...OPTIONS });
      }
    }
    for (const minimize of [true, false]) {
      add([BASE_SET, { op: 'set', o: { postExitHook: '  echo bye  ' } }, { op: 'track', pid: 4100 }, { op: 'pid' }, { op: 'close' }, { op: 'close' }, { op: 'running' }], { alive: { 4100: -1 }, minimize });
    }
    // Noticed by the 2 s watch: alive for a while, then gone.
    for (const n of [0, 1, 3]) add([BASE_SET, { op: 'track', pid: 4100 }, { op: 'tick' }, { op: 'tick' }, { op: 'tick' }, { op: 'tick' }, { op: 'tick' }], { alive: { 4100: n } }, CRASH);
    // The FPS Boost priority: on the "loaded" line, or the 90 s fallback; once.
    for (const boost of [null, 'High']) {
      for (const pin of [null, [6, 7]]) {
        add([BASE_SET, { op: 'track', pid: 4100 }, { op: 'log', text: 'Loading\n[Render thread/INFO]: Sound engine started' }, { op: 'log', text: 'Sound engine started' }, { op: 'fireBoost' }], { alive: { 4100: -1 }, boost, pin });
        add([BASE_SET, { op: 'track', pid: 4100 }, { op: 'fireBoost' }, { op: 'log', text: 'Sound engine started' }], { alive: { 4100: -1 }, boost, pin });
      }
    }
    add([{ op: 'track', pid: 4100 }, { op: 'exit', pid: 4100, code: 0 }]);
    // The post-exit hook runs once: a later game without one doesn't run it again.
    add([BASE_SET, { op: 'set', o: { postExitHook: 'echo bye' } }, { op: 'track', pid: 4100 }, { op: 'exit', pid: 4100, code: 0 }, { op: 'track', pid: 4200 }, { op: 'exit', pid: 4200, code: 0 }], { alive: { 4100: -1, 4200: -1 } });
    // The official launcher until its Java shows up.
    for (const java of [[], [null, 5100], [5100], [7200]]) {
      for (const launcherAlive of [-1, 0, 2]) {
        add([BASE_SET, { op: 'addSecond', pid: 7200, g: { name: 'Alex', uuid: B } }, { op: 'official', launcherPid: 5000 }, { op: 'tick' }, { op: 'tick' }, { op: 'pid' }, { op: 'running' }, { op: 'close' }], { alive: { 5000: launcherAlive, 5100: -1, 7200: -1 }, findJava: java });
      }
    }
    add([BASE_SET, { op: 'official' }, { op: 'running' }, { op: 'close' }], {});
    add([BASE_SET, { op: 'official', launcherPid: 5000 }, { op: 'close' }], { alive: { 5000: -1 } });
    // Cancelling and closing with nothing running; finalize without a session.
    add([{ op: 'cancel' }, { op: 'close' }, { op: 'finalize' }, { op: 'running' }]);
    add([BASE_SET, { op: 'track', pid: 4100 }, { op: 'cancel' }, { op: 'running' }], { alive: { 4100: -1 } });
    add([BASE_SET, { op: 'gameExit', code: 2, useDir: true }]);
    // Leftover games in the folder.
    for (const pids of [[[]], [[4100]], [[9], [9]], [[4100, 9]], [[4100], [4100], [4100], [4100], [4100], [4100]], [[7200]]]) {
      add([BASE_SET, { op: 'addSecond', pid: 7200, g: { name: 'Alex', uuid: B } }, { op: 'track', pid: 4100 }, { op: 'close' }, { op: 'leftover' }], { alive: { 4100: -1, 7200: -1 }, findPids: pids });
    }
    // Other accounts' games: routing, listing, closing, ending, the running-games file.
    const SEC = { op: 'addSecond', pid: 7200, g: { name: 'Alex', uuid: B } };
    for (const mainAlive of [-1, 0]) {
      for (const secAlive of [-1, 0, 1]) {
        add(
          [
            BASE_SET,
            { op: 'track', pid: 4100 },
            SEC,
            { op: 'games' },
            { op: 'route', uuid: A },
            { op: 'route', uuid: B.toUpperCase() },
            { op: 'route', uuid: 'cccc' },
            { op: 'busy' },
            { op: 'tick' },
            { op: 'seconds' },
            { op: 'closeAccount', uuid: B },
            { op: 'closeAccount', uuid: 'zzz' },
            { op: 'secondEnd', pid: 7200, code: 3, tag: '[X Client · Alex]' },
            { op: 'secondEnd', pid: 7200, code: 0, tag: '[X Client · Alex]' },
            { op: 'closeAccount' },
            { op: 'games' },
          ],
          { alive: { 4100: mainAlive, 7200: secAlive } },
        );
      }
    }
    add([BASE_SET, { op: 'addSecond', pid: 7200, g: { name: 'Alex', uuid: B, usesMainMods: true } }, { op: 'busy' }, { op: 'route', uuid: 'cccc' }, { op: 'secondEnd', pid: 7200, tag: 't' }, { op: 'busy' }], { alive: { 7200: -1 } });
    // Adopting games from before a restart.
    const RUN = 'appdata/.xclient/running-games.json';
    const saved = JSON.stringify({ setup: { gameDir: 'x', mcVersion: '1.21.4' }, games: [{ pid: 4100, uuid: A, name: 'Steve', main: true, usesMainMods: true }, { pid: 7200, uuid: 'FFFF-ffff', name: '', usesMainMods: false }, { pid: 9999, name: 'Gone' }, { pid: '7300' }] });
    for (const fx of [{ [RUN]: saved }, { [RUN]: 'broken' }, { [RUN]: '{"games":[]}' }, {}]) {
      for (const alivePids of [[4100, 7200, 7300], [], [7200]]) {
        add([{ op: 'set', o: { app: true } }, { op: 'adopt' }, { op: 'games' }, { op: 'busy' }, { op: 'route', uuid: A }], { findPids: [alivePids], alive: { 4100: -1, 7200: -1 } }, fx);
      }
    }
    // A second account's own mods folder.
    const jar = (id) => ({ zip: { 'fabric.mod.json': JSON.stringify({ id, version: '1.0', depends: { minecraft: '1.21.4' } }) } });
    const MODS = {
      [`${G}/mods/sodium-0.6.jar`]: jar('sodium'),
      [`${G}/mods/lithium-0.16.jar`]: jar('lithium'),
      [`${G}/mods/fabric-api-0.1.jar`]: jar('fabric-api'),
      [`${G}/mods/old-1.jar.disabled`]: jar('oldmod'),
      [`${G}/mods/iris-1.9.jar`]: jar('iris'),
      [`${G}/mods/notes.txt`]: 'x',
      'lib/new-2.jar': jar('newmod'),
      'lib/dup-sodium.jar': jar('sodium'),
      [`${G}/account-mods/${B}/stale.jar`]: 'stale',
      [`${G}/removed-mods.json`]: JSON.stringify({ files: ['lithium-0.16.jar'] }),
    };
    const LIB = [
      { kind: 'mod', fileName: 'sodium-0.6.jar', enabled: false },
      { kind: 'mod', fileName: 'old-1.jar' },
      { kind: 'mod', fileName: 'new-2.jar', filePath: '$DIR\\lib\\new-2.jar' },
      { kind: 'mod', fileName: 'dup.jar', filePath: '$DIR\\lib\\dup-sodium.jar' },
      { kind: 'resourcepack', fileName: 'x.zip' },
    ];
    for (const payload of [{ library: LIB }, { library: LIB, profileId: 'p2' }, { library: [...LIB, { kind: 'modpack' }], profileId: 'p2' }, {}, { library: [], profileId: 'p1' }]) {
      add([{ op: 'prepare', setup: { profileId: 'p1' }, uuid: B, payload }], {}, MODS);
    }
    for (const [setup, free] of [[{ maxMem: '6G' }, 16 * 1024 ** 3], [{ maxMem: '6G' }, 3 * 1024 ** 3], [{ maxMem: '3072M' }, 64 * 1024 ** 3], [{ maxMem: 'x' }, 8 * 1024 ** 3], [{}, 5.5 * 1024 ** 3], [{ maxMem: '1.5g' }, 9 * 1024 ** 3]]) {
      add([{ op: 'heap', setup }], { freemem: free });
    }

    // Random sequences.
    for (let i = 0; i < Math.max(20, Math.floor(count / 25)); i++) {
      const ops = [BASE_SET];
      for (let k = 0; k < 3 + r.int(6); k++) {
        const op = r.pick(['track', 'exit', 'tick', 'tick', 'close', 'running', 'official', 'log', 'fireBoost', 'cancel', 'addSecond', 'route', 'games', 'busy']);
        if (op === 'track' || op === 'exit') ops.push({ op, pid: 4100, code: r.pick([0, 1, null]) });
        else if (op === 'official') ops.push({ op, launcherPid: 5000 });
        else if (op === 'log') ops.push({ op, text: r.pick(['x', 'Sound engine started']) });
        else if (op === 'addSecond') ops.push(SEC);
        else if (op === 'route') ops.push({ op, uuid: r.pick([A, B, 'c']) });
        else ops.push({ op });
      }
      add(ops, { alive: { 4100: r.pick([-1, 0, 2]), 5000: r.pick([-1, 0, 1]), 7200: r.pick([-1, 0, 1]) }, findJava: [r.pick([null, 5100])], boost: r.pick([null, 'High']), minimize: r.chance(0.5) }, r.chance(0.3) ? CRASH : {});
    }
    return out;
  },
};
