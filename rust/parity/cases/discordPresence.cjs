/**
 * discordPresence.cjs vs xclient_core::discord_presence: the Rich Presence controller. Its
 * setting file, Local-only privacy (the real privacy module on both sides), connecting and
 * logging in (or failing, hanging, being disconnected), the 5 s retry, the 15 s heartbeat,
 * the activity sent for the launcher / a game, enabling and disabling, status.
 *
 * `discord-rpc` is a recorded stub answering from `world` (the real pipe is checked with you
 * running Discord). Time is virtual. Args are [dir, steps, world]; each step answers
 * [result, events].
 */
const path = require('path');
const fs = require('fs');
const { EventEmitter } = require('events');

const ROOT = path.resolve(__dirname, '..', '..', '..');
const NOW = 1_760_000_000_000;
const E = (f) => path.join(ROOT, 'electron', f);

async function run(_m, [dir, steps, world0]) {
  const world = JSON.parse(JSON.stringify(world0));
  const events = [];
  const ev = (...e) => events.push(JSON.parse(JSON.stringify(e, (_k, v) => (v === undefined ? null : v))));
  const app = { getPath: () => path.join(dir, 'appdata') };
  const logins = [...(world.logins || [])];
  const clients = [];
  class Client extends EventEmitter {
    constructor(o) {
      super();
      clients.push(this);
      this.n = clients.length;
      ev('client', o.transport);
    }
    async login({ clientId }) {
      ev('login', this.n, clientId);
      const mode = logins.length ? logins.shift() : world.login ?? 'ok';
      if (mode === 'ok') {
        this.emit('ready');
        return this;
      }
      if (mode === 'hang') return new Promise(() => {});
      throw new Error(mode);
    }
    setActivity(p) {
      ev('setActivity', this.n, p);
      return world.activityFails ? Promise.reject(new Error(world.activityFails)) : Promise.resolve();
    }
    clearActivity() {
      ev('clearActivity', this.n);
      return Promise.resolve();
    }
    destroy() {
      ev('destroy', this.n);
    }
  }
  const rpcPath = require.resolve('discord-rpc', { paths: [E('')] });
  // Electron's own app (privacy.cjs falls back to it, discordPresence to %APPDATA%) is the test app.
  const elPath = require.resolve('electron', { paths: [E('')] });
  const saved = { [rpcPath]: require.cache[rpcPath], [elPath]: require.cache[elPath] };
  require.cache[elPath] = { id: elPath, filename: elPath, loaded: true, exports: { app } };
  const realAppData = process.env.APPDATA;
  process.env.APPDATA = path.join(dir, 'appdata');
  require.cache[rpcPath] = {
    id: rpcPath,
    filename: rpcPath,
    loaded: true,
    exports: {
      Client,
      register: (id) => {
        ev('register', id);
      },
    },
  };
  const real = { Date: global.Date, setInterval: global.setInterval, clearInterval: global.clearInterval, setTimeout: global.setTimeout, clearTimeout: global.clearTimeout };
  let now = NOW;
  let seq = 0;
  const timers = [];
  const later = (ms, fn, every = 0) => {
    const t = { at: now + ms, fn, every, seq: seq++ };
    timers.push(t);
    return t;
  };
  const cancel = (h) => {
    const i = timers.indexOf(h);
    if (i >= 0) timers.splice(i, 1);
  };
  global.Date = class extends real.Date {
    constructor(...a) {
      super(...(a.length ? a : [now]));
    }
    static now() {
      return now;
    }
  };
  global.setInterval = (fn, ms) => later(ms, fn, ms);
  global.setTimeout = (fn, ms) => later(ms, fn);
  global.clearInterval = cancel;
  global.clearTimeout = cancel;
  const flush = async () => {
    for (let i = 0; i < 20; i++) await new Promise((res) => setImmediate(res));
  };
  const wait = async (ms) => {
    const end = now + ms;
    for (;;) {
      timers.sort((a, b) => a.at - b.at || a.seq - b.seq);
      const t = timers[0];
      if (!t || t.at > end) break;
      timers.shift();
      now = t.at;
      if (t.every) {
        t.at += t.every;
        timers.push(t);
      }
      t.fn();
      await flush();
    }
    now = end;
  };
  const fresh = [E('discordPresence.cjs'), E('privacy.cjs')];
  for (const f of fresh) delete require.cache[f];
  const out = [];
  try {
    const m = require(fresh[0]);
    for (const st of steps) {
      let r = null;
      switch (st.op) {
        case 'start':
          m.start(app);
          break;
        case 'update':
          m.updateActivity(st.partial);
          break;
        case 'enable':
          r = m.setEnabled(app, st.on);
          break;
        case 'status':
          r = m.getStatus(app);
          break;
        case 'load':
          r = m.loadSettings(app);
          break;
        case 'save':
          r = m.saveSettings(app, st.patch);
          break;
        case 'stop':
          m.stop();
          break;
        case 'disconnect': {
          const c = clients[(st.n ?? clients.length) - 1];
          if (c) c.emit('disconnected');
          break;
        }
        case 'wait':
          await wait(st.ms);
          break;
        case 'set':
          Object.assign(world, st.w);
          if (st.w.logins) logins.splice(0, logins.length, ...st.w.logins);
          break;
        case 'privacy':
          fs.mkdirSync(path.join(dir, 'appdata', '.xclient'), { recursive: true });
          fs.writeFileSync(path.join(dir, 'appdata', '.xclient', 'privacy.json'), JSON.stringify({ localOnly: st.localOnly }));
          break;
        default:
          throw new Error(`unknown op ${st.op}`);
      }
      await flush();
      out.push([r ?? null, events.splice(0)]);
    }
    m.stop();
  } finally {
    Object.assign(global, real);
    process.env.APPDATA = realAppData;
    for (const f of fresh) delete require.cache[f];
    for (const [k, v] of Object.entries(saved)) {
      if (v) require.cache[k] = v;
      else delete require.cache[k];
    }
  }
  return out;
}

const OPEN = { 'appdata/.xclient/privacy.json': '{"localOnly":false}', 'appdata/.xclient/discord.json': '{"enabled":true}' };

module.exports = {
  name: 'discordPresence',
  module: 'discordPresence.cjs',
  node: { run },
  cases(r, count) {
    const out = [];
    const add = (steps, world = {}, fixture = OPEN) => out.push({ fn: 'run', args: ['$DIR', steps, world], fixture });
    const ST = { op: 'status' };

    // Local-only (the default) keeps Discord off.
    add([{ op: 'start' }, ST, { op: 'enable', on: true }, { op: 'update', partial: { inGame: true } }, { op: 'load' }], {}, { 'appdata/.xclient/keep.txt': 'x' });
    add([{ op: 'start' }, ST], {}, { 'appdata/.xclient/discord.json': '{"enabled":true}' });
    // Connected: activity, heartbeat, game, stop.
    add([
      { op: 'start' },
      ST,
      { op: 'wait', ms: 15000 },
      { op: 'update', partial: { inGame: true, profileName: '  Survival  ', mcVersion: '1.21.4', loader: 'fabric' } },
      { op: 'update', partial: { profileName: '   ', loader: '' } },
      { op: 'update', partial: { mcVersion: '', profileName: 5, inGame: 'yes' } },
      { op: 'wait', ms: 31000 },
      { op: 'stop' },
      ST,
      { op: 'wait', ms: 20000 },
    ]);
    add([{ op: 'update', partial: { profileName: '' } }, { op: 'start' }], { activityFails: 'Discord busy' });
    add([{ op: 'start' }, { op: 'wait', ms: 15000 }, ST], { activityFails: 'Discord busy' });
    // Login failing, retrying every 5 s, then working; hanging.
    add([{ op: 'start' }, ST, { op: 'wait', ms: 5000 }, { op: 'wait', ms: 5000 }, ST, { op: 'wait', ms: 16000 }], { logins: ['Could not connect', 'RPC_CONNECTION_TIMEOUT', 'ok'] });
    add([{ op: 'start' }, ST, { op: 'start' }, { op: 'update', partial: { inGame: true } }, { op: 'wait', ms: 30000 }, ST], { login: 'hang' });
    add([{ op: 'start' }, { op: 'enable', on: false }, { op: 'wait', ms: 6000 }, ST], { login: 'nope' });
    // Discord going away and coming back.
    add([{ op: 'start' }, { op: 'disconnect' }, ST, { op: 'wait', ms: 5000 }, ST, { op: 'disconnect', n: 1 }, { op: 'wait', ms: 6000 }, ST]);
    add([{ op: 'start' }, { op: 'enable', on: false }, { op: 'disconnect', n: 1 }, { op: 'wait', ms: 6000 }]);
    // Turning it on and off, the file, privacy changing.
    add([{ op: 'enable', on: true }, { op: 'enable', on: true }, { op: 'enable', on: 0 }, { op: 'enable', on: 'x' }, { op: 'save', patch: { enabled: 'yes' } }, { op: 'save', patch: { enabled: false } }, { op: 'load' }], {}, { 'appdata/.xclient/privacy.json': '{"localOnly":false}' });
    add([{ op: 'start' }, { op: 'privacy', localOnly: true }, ST, { op: 'enable', on: true }, { op: 'wait', ms: 6000 }, { op: 'privacy', localOnly: false }, { op: 'update', partial: {} }, { op: 'wait', ms: 1000 }, ST]);
    // An error clears once Discord takes the activity again; a truthy non-boolean inGame is ignored;
    // stopping cancels a pending retry.
    add([{ op: 'start' }, ST, { op: 'set', w: { activityFails: false } }, { op: 'wait', ms: 15000 }, ST], { activityFails: 'Discord busy' });
    add([{ op: 'start' }, { op: 'update', partial: { inGame: 1 } }, ST, { op: 'update', partial: { inGame: true } }, { op: 'update', partial: { inGame: 0 } }, ST]);
    add([{ op: 'start' }, ST, { op: 'stop' }, { op: 'wait', ms: 6000 }, ST], { login: 'Could not connect' });
    for (const text of ['{"enabled":"true"}', 'null', '[]', '{bad', '{"enabled":true,"extra":1}']) {
      add([{ op: 'load' }, { op: 'save', patch: {} }, ST], {}, { 'appdata/.xclient/privacy.json': '{"localOnly":false}', 'appdata/.xclient/discord.json': text });
    }

    // Random sessions.
    const ops = () =>
      r.pick([
        { op: 'start' },
        { op: 'stop' },
        ST,
        { op: 'enable', on: r.chance(0.6) },
        { op: 'update', partial: { inGame: r.chance(0.5), mcVersion: r.pick(['', '1.21.4']) } },
        { op: 'disconnect' },
        { op: 'wait', ms: r.pick([1000, 5000, 15000]) },
        { op: 'set', w: { login: r.pick(['ok', 'Could not connect']) } },
        { op: 'privacy', localOnly: r.chance(0.3) },
      ]);
    for (let i = 0; i < Math.max(25, Math.floor(count / 15)); i++) {
      add(Array.from({ length: r.int(3, 10) }, ops), { login: r.pick(['ok', 'ok', 'Could not connect']) });
    }
    return out;
  },
};
