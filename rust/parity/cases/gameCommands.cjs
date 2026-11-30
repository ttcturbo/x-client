/**
 * gameCommands.cjs vs xclient_core::game_commands: restart commands from the in-game mod
 * (game-command.json), the acknowledgement file, waiting for the game to close (or closing it),
 * relaunching with or without a server to rejoin, a second account's game, and a command while a
 * restart is already running.
 *
 * launchGame and main.cjs's hooks are a scripted fake that records every call; time is virtual
 * on both sides (each 400 ms poll and the 1.5 s pause move the clock instead of waiting).
 *
 * Args are [dir, steps, game]: game = { runningFor, closeStops, aliveFor, second, last,
 * relaunch, relaunch2 } (relaunch answers can be { $reject } or { $rejectRaw }).
 */
const fs = require('fs');
const path = require('path');

const ROOT = path.resolve(__dirname, '..', '..', '..');
const NOW = 1_760_000_000_000;

async function run(_m, [dir, steps, game]) {
  const file = path.join(ROOT, 'electron', 'gameCommands.cjs');
  const lgFile = path.join(ROOT, 'electron', 'launchGame.cjs');
  const events = [];
  let running = 0;
  let closed = false;
  let alive = 0;
  const lg = {
    isGameRunning() {
      running += 1;
      const r = !(game.closeStops && closed) && running <= (game.runningFor || 0);
      events.push(['running', r]);
      return r;
    },
    closeGame() {
      closed = true;
      events.push(['close']);
    },
    isProcessAlive(pid) {
      alive += 1;
      const r = alive <= (game.aliveFor || 0);
      events.push(['alive', pid ?? null, r]);
      return r;
    },
    getSecondGame(pid) {
      events.push(['second', pid ?? null]);
      return game.second === undefined ? null : JSON.parse(JSON.stringify(game.second));
    },
    listSecondGames() {
      events.push(['list']);
    },
  };
  const answer = async (a) => {
    if (a && typeof a === 'object' && '$reject' in a) throw new Error(a.$reject);
    if (a && typeof a === 'object' && '$rejectRaw' in a) throw a.$rejectRaw;
    return a === undefined ? undefined : JSON.parse(JSON.stringify(a));
  };
  const hooks = {
    getLastLaunch() {
      events.push(['last']);
      return game.last === undefined ? undefined : JSON.parse(JSON.stringify(game.last));
    },
    relaunch(payload) {
      events.push(['relaunch', payload]);
      return answer(game.relaunch);
    },
    relaunchSecond(payload) {
      events.push(['relaunch2', payload]);
      return answer(game.relaunch2);
    },
    log(line, level) {
      events.push(['log', line, level ?? null]);
    },
  };
  require.cache[lgFile] = { id: lgFile, filename: lgFile, loaded: true, exports: lg };
  delete require.cache[file];
  const m = require(file);
  const app = { getPath: () => path.join(dir, 'appdata') };
  const cmdFile = path.join(dir, 'appdata', '.xclient', 'game-command.json');

  const real = { now: Date.now, setTimeout: global.setTimeout };
  let now = NOW;
  Date.now = () => now;
  global.setTimeout = (fn, ms) => {
    now += ms || 0;
    return setImmediate(fn);
  };
  // Let a restart started in the background run to its end.
  const settle = async () => {
    for (let i = 0, quiet = 0, seen = -1; i < 20000 && quiet < 50; i++) {
      await new Promise((r) => setImmediate(r));
      quiet = events.length === seen ? quiet + 1 : 0;
      seen = events.length;
    }
  };
  const out = [];
  try {
    for (const s of steps) {
      if (s.op === 'cmd') {
        fs.mkdirSync(path.dirname(cmdFile), { recursive: true });
        fs.writeFileSync(cmdFile, typeof s.value === 'string' ? s.value : JSON.stringify(s.value));
      } else if (s.op === 'handle') {
        m.__test.handle(app, cmdFile, hooks);
        events.push(['returned']);
        await settle();
      } else if (s.op === 'handle2') {
        m.__test.handle(app, cmdFile, hooks);
        events.push(['returned']);
        // A newer command arriving while the first restart is still under way.
        if (s.next) fs.writeFileSync(cmdFile, JSON.stringify(s.next));
        m.__test.handle(app, cmdFile, hooks);
        events.push(['returned']);
        await settle();
      } else if (s.op === 'register') {
        try {
          m.register(app, hooks);
          events.push(['registered']);
        } catch (err) {
          events.push(['threw', err.message]);
        }
        fs.unwatchFile(cmdFile);
      } else if (s.op === 'advance') {
        now += s.ms;
      }
      out.push(events.splice(0));
    }
  } finally {
    Date.now = real.now;
    global.setTimeout = real.setTimeout;
    delete require.cache[file];
    delete require.cache[lgFile];
  }
  return { steps: out, now };
}

const cmd = (over = {}) => ({ op: 'cmd', value: { action: 'restart', ts: NOW - 1000, pid: 4242, ...over } });

module.exports = {
  name: 'gameCommands',
  module: 'gameCommands.cjs',
  node: { run },
  cases(r, count) {
    const out = [];
    const add = (steps, game = {}, fixture = {}) => out.push({ fn: 'run', args: ['$DIR', steps, game], fixture });
    const LAST = { profileId: 'p1', serverAddress: 'old.example', serverName: 'Old', memory: 4 };

    // The main game: closes by itself (now, later, never), relaunch answers of every shape.
    for (const runningFor of [0, 1, 5, 113, 114, 200]) {
      for (const closeStops of [true, false]) add([cmd(), { op: 'handle' }], { runningFor, closeStops, last: LAST, relaunch: { ok: true } });
    }
    for (const relaunch of [{ ok: true, message: 'Launched' }, { ok: false, message: 'No Java' }, { ok: 1 }, {}, null, undefined, { $reject: 'boom' }, { $rejectRaw: 'raw boom' }, { ok: true, message: 0 }, { ok: true, message: ['a', 'b'] }]) {
      add([cmd({ rejoin: 'play.example.net' }), { op: 'handle' }], { last: LAST, relaunch });
    }
    for (const rejoin of [undefined, '', 'mc.x:25566', 0, 5, true, ['a', 'b'], { a: 1 }, null]) add([cmd({ rejoin }), { op: 'handle' }], { last: LAST, relaunch: { ok: true } });
    for (const last of [undefined, null, 0, '', 'str', [1, 2], { a: 1 }, { serverAddress: 'x', serverName: 'y' }, true]) add([cmd(), { op: 'handle' }], { last, relaunch: { ok: true } });
    // Commands that are ignored: wrong shapes, old, not newer, other actions.
    const odd = ['', 'nope', 'null', '5', '"x"', '[1]', '{}', JSON.stringify({ action: 'restart', ts: '1' }), JSON.stringify({ action: 'restart' }), JSON.stringify({ action: 'quit', ts: NOW })];
    for (const v of odd) add([{ op: 'cmd', value: v }, { op: 'handle' }], { last: LAST, relaunch: { ok: true } });
    for (const age of [0, 14999, 15000, 15001, 60000, -5000]) add([cmd({ ts: NOW - age }), { op: 'handle' }], { last: LAST, relaunch: { ok: true } });
    add([cmd(), { op: 'handle' }, { op: 'handle' }, cmd({ ts: NOW - 999 }), { op: 'handle' }, cmd({ ts: NOW - 5000 }), { op: 'handle' }], { last: LAST, relaunch: { ok: true } });
    add([cmd(), { op: 'advance', ms: 20000 }, { op: 'handle' }], { last: LAST, relaunch: { ok: true } });
    // A second command while a restart runs: answered "busy".
    for (const runningFor of [0, 3]) add([cmd(), { op: 'handle2' }, cmd({ ts: NOW - 500 }), { op: 'handle' }], { runningFor, last: LAST, relaunch: { ok: true } });
    add([cmd(), { op: 'handle2' }], { last: undefined });
    for (const runningFor of [0, 3, 200]) {
      for (const next of [cmd({ ts: NOW - 500 }).value, cmd({ ts: NOW - 500, pid: 77 }).value, cmd({ ts: NOW - 999, action: 'other' }).value]) {
        add([cmd(), { op: 'handle2', next }], { runningFor, closeStops: true, last: LAST, relaunch: { ok: true }, second: next.pid === 77 ? { name: 'B', payload: { p: 1 } } : undefined });
      }
    }
    // Another account's game.
    const SECOND = { name: 'Alex', payload: { profileId: 'p2', serverAddress: 'old', accountId: 'a2' } };
    for (const aliveFor of [0, 1, 50, 112, 113, 200]) add([cmd({ pid: 77 }), { op: 'handle' }], { aliveFor, second: SECOND, relaunch2: { ok: true, message: 'ok' } });
    for (const second of [{ name: 'NoPayload' }, { name: 'Null', payload: null }, { payload: { a: 1 } }, { name: 5, payload: 'str' }, null, 0, { name: 'X', payload: [1] }]) {
      add([cmd({ pid: 77, rejoin: 'srv' }), { op: 'handle' }], { second, relaunch2: { ok: false } });
    }
    for (const relaunch2 of [{ ok: true }, { ok: false, message: 'busy' }, null, { $reject: 'second boom' }]) add([cmd({ pid: 'abc' }), { op: 'handle2' }], { second: SECOND, relaunch2 });
    add([cmd({ pid: undefined }), { op: 'handle' }], { second: SECOND, relaunch2: { ok: true } });
    // Registering: an earlier command is skipped, a newer one handled.
    for (const prior of [undefined, JSON.stringify({ ts: NOW - 100 }), JSON.stringify({ ts: NOW + 100 }), '{"ts":"5"}', 'broken', '[{"ts":1}]']) {
      const steps = [];
      if (prior !== undefined) steps.push({ op: 'cmd', value: prior });
      steps.push({ op: 'register' }, cmd({ ts: NOW }), { op: 'handle' });
      add(steps, { last: LAST, relaunch: { ok: true } });
    }
    add([{ op: 'register' }], {}, { 'appdata/.xclient': 'a file' });
    add([{ op: 'register' }], {}, { appdata: 'a file' });
    add([cmd(), { op: 'handle' }], { last: LAST, relaunch: { ok: true } }, { 'appdata/.xclient/game-command-ack.json': { dir: true } });

    // Random scripts.
    const n = Math.max(30, Math.floor(count / 10));
    for (let i = 0; i < n; i++) {
      const steps = [];
      let ts = NOW - r.int(20000);
      for (let k = 0; k < 1 + r.int(4); k++) {
        const op = r.pick(['cmd', 'cmd', 'handle', 'handle', 'handle2', 'advance']);
        if (op === 'cmd') {
          ts += r.int(3) - 1;
          steps.push(cmd({ ts, pid: r.pick([4242, 77]), rejoin: r.pick([undefined, 'srv', '']) }));
        } else if (op === 'advance') steps.push({ op, ms: r.pick([400, 5000, 16000]) });
        else steps.push({ op });
      }
      add(steps, {
        runningFor: r.pick([0, 2, 120]),
        closeStops: r.chance(0.5),
        aliveFor: r.pick([0, 3, 120]),
        second: r.chance(0.4) ? { name: 'Alex', payload: { p: 2 } } : undefined,
        last: r.chance(0.8) ? LAST : undefined,
        relaunch: r.pick([{ ok: true }, { ok: false, message: 'x' }, { $reject: 'b' }]),
        relaunch2: r.pick([{ ok: true }, null]),
      });
    }
    return out;
  },
};
