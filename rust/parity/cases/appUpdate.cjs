/**
 * appUpdate.cjs vs xclient_core::app_update: the portable exe's self-update. The release feed
 * and the new exe come from the mock server (XCLIENT_UPDATE_FEED points there); PowerShell is
 * a recorded stub, the clock is frozen. Args are [dir, steps, world]; each step answers
 * [result, events]. Events are the window's `app-update` messages, spawns, quits and timers.
 *
 * Download progress depends on how the body arrives in chunks, which differs between undici
 * and reqwest: a progress value other than 1 is recorded as 'part' and repeats collapse.
 */
const path = require('path');
const fs = require('fs');
const crypto = require('crypto');
const cp = require('child_process');

const ROOT = path.resolve(__dirname, '..', '..', '..');
const NOW = 1_760_000_000_000;
const hosts = {};
const raw = {};

/** The same normalising on both sides (Rust's World does it too). */
function progressOf(p) {
  return p === 1 ? 1 : 'part';
}

async function run(_m, [dir, steps, world]) {
  const events = [];
  const ev = (e) => {
    const last = JSON.stringify(events[events.length - 1]);
    if (JSON.stringify(e) !== last || e[0] !== 'notify') events.push(e);
  };
  const notify = (s) => {
    const c = JSON.parse(JSON.stringify(s));
    if ('progress' in c) c.progress = progressOf(c.progress);
    ev(['notify', c]);
  };
  const handlers = {};
  const quitters = [];
  const app = {
    isPackaged: world.packaged !== false,
    getVersion: () => world.version ?? '1.0.0',
    getPath: (n) => path.join(dir, n === 'temp' ? 'temp' : 'appdata'),
    quit: () => ev(['quit']),
    on: (e, fn) => {
      if (e === 'before-quit') quitters.push(fn);
    },
  };
  const ipcMain = { handle: (ch, fn) => (handlers[ch] = fn) };
  const real = { Date: global.Date, setTimeout: global.setTimeout, setInterval: global.setInterval, spawn: cp.spawn };
  const env = { exe: process.env.PORTABLE_EXECUTABLE_FILE, feed: process.env.XCLIENT_UPDATE_FEED };
  global.Date = class extends real.Date {
    constructor(...a) {
      super(...(a.length ? a : [NOW]));
    }
    static now() {
      return NOW;
    }
  };
  global.setTimeout = (fn, ms) => (ms === 8000 ? (ev(['timer', ms, false]), { unref() {} }) : real.setTimeout(fn, ms));
  global.setInterval = (_fn, ms) => (ev(['timer', ms, true]), { unref() {} });
  cp.spawn = (cmd, args, opts) => {
    if (world.spawnThrows) throw new Error('spawn EPERM');
    ev(['spawn', cmd, args.map((a) => a.replace(/\$pidWait = \d+/, '$pidWait = PID')), opts.detached, opts.windowsHide]);
    return { unref() {} };
  };
  if (world.exe) process.env.PORTABLE_EXECUTABLE_FILE = world.exe;
  else delete process.env.PORTABLE_EXECUTABLE_FILE;
  process.env.XCLIENT_UPDATE_FEED = world.feed;
  const file = path.join(ROOT, 'electron', 'appUpdate.cjs');
  delete require.cache[file];
  const out = [];
  try {
    const m = require(file);
    for (const st of steps) {
      let r = null;
      switch (st.op) {
        case 'register':
          m.register(app, ipcMain, { send: notify });
          break;
        case 'check':
          r = await m.checkForUpdate(app);
          break;
        case 'ipc':
          r = handlers[st.ch] ? await handlers[st.ch]() : 'no handler';
          break;
        case 'quit':
          for (const q of quitters) q();
          break;
        case 'rm':
          fs.rmSync(path.join(dir, st.path), { force: true });
          break;
        case 'isNewer':
          r = m.isNewer(st.a, st.b);
          break;
        default:
          throw new Error(`unknown op ${st.op}`);
      }
      await new Promise((res) => setImmediate(res));
      r = r && typeof r === 'object' ? JSON.parse(JSON.stringify(r)) : r;
      if (r && typeof r === 'object' && 'progress' in r) r.progress = progressOf(r.progress);
      out.push([r, events.splice(0)]);
    }
  } finally {
    Object.assign(global, { Date: real.Date, setTimeout: real.setTimeout, setInterval: real.setInterval });
    cp.spawn = real.spawn;
    if (env.exe === undefined) delete process.env.PORTABLE_EXECUTABLE_FILE;
    else process.env.PORTABLE_EXECUTABLE_FILE = env.exe;
    if (env.feed === undefined) delete process.env.XCLIENT_UPDATE_FEED;
    else process.env.XCLIENT_UPDATE_FEED = env.feed;
    delete require.cache[file];
  }
  return out;
}

const bytes = (n, seed) => {
  const b = Buffer.alloc(n);
  for (let i = 0; i < n; i++) b[i] = (i * 13 + seed * 7) & 0xff;
  return b;
};
const sha = (b) => crypto.createHash('sha256').update(b).digest('hex');

module.exports = {
  name: 'appUpdate',
  module: 'appUpdate.cjs',
  mock: { __hosts: hosts, __raw: raw },
  node: { run },
  cases(r, count) {
    const out = [];
    let n = 0;
    const EXE = '$DIR\\app\\X-Client.exe';
    const FIX = { 'app/X-Client.exe': 'old exe', 'appdata/.keep': '' };
    /** A release site: its feed (an object, text, or [status, text]) and files. */
    const site = (feed, files = {}) => {
      const id = `s${n++}`;
      const feedRaw = Array.isArray(feed) ? { status: feed[0], body: feed[1] } : { status: 200, headers: { 'Content-Type': 'application/json' }, body: typeof feed === 'string' ? feed : JSON.stringify(feed) };
      raw[`${id}-feed`] = feedRaw;
      hosts[`updates.test/${id}/latest.json`] = `raw:${id}-feed`;
      for (const [name, f] of Object.entries(files)) {
        raw[`${id}-${name}`] = Buffer.isBuffer(f) ? { status: 200, headers: { 'Content-Type': 'application/octet-stream' }, body: f } : f;
        hosts[`updates.test/${id}/${name}`] = `raw:${id}-${name}`;
      }
      return { feed: `$HOST/updates.test/${id}/latest.json`, base: `$HOST/updates.test/${id}/` };
    };
    const add = (steps, world, fixture = FIX) => out.push({ fn: 'run', args: ['$DIR', steps, { exe: EXE, ...world }], fixture });
    const CHECK = { op: 'check' };
    const STATE = { op: 'ipc', ch: 'app-update-state' };

    // A good release, staged, then installed on quit or on Restart.
    const exe1 = bytes(3000, 1);
    const good = site({ version: '1.2.0', url: 'X.exe', sha256: sha(exe1) }, { 'X.exe': exe1 });
    add([{ op: 'register' }, STATE, CHECK, STATE, CHECK, { op: 'ipc', ch: 'app-update-check' }, { op: 'quit' }, { op: 'quit' }, { op: 'ipc', ch: 'app-update-restart' }], { feed: good.feed });
    add([{ op: 'register' }, { op: 'ipc', ch: 'app-update-restart' }, CHECK, { op: 'ipc', ch: 'app-update-restart' }, { op: 'ipc', ch: 'app-update-restart' }, { op: 'quit' }], { feed: good.feed, version: '1.1.9' });
    add([{ op: 'register' }, CHECK, { op: 'rm', path: 'app\\X-Client.update-1.2.0.exe' }, { op: 'quit' }, { op: 'ipc', ch: 'app-update-restart' }], { feed: good.feed });
    add([{ op: 'register' }, CHECK, { op: 'quit' }, { op: 'quit' }], { feed: good.feed, spawnThrows: true });
    // An absolute link, upper-case checksum, a big file (several chunks), quotes in the path.
    const exe2 = bytes(400_000, 2);
    const big = site({ version: 'v2.0.0-beta', url: '$HOST/updates.test/big/X.exe', sha256: sha(exe2).toUpperCase() });
    raw['big-X.exe'] = { status: 200, headers: {}, body: exe2 };
    hosts['updates.test/big/X.exe'] = 'raw:big-X.exe';
    add([CHECK, { op: 'quit' }], { feed: big.feed });
    add([{ op: 'register' }, CHECK, { op: 'ipc', ch: 'app-update-restart' }], { feed: good.feed, exe: "$DIR\\it's app\\X-Client.exe" }, { "it's app/X-Client.exe": 'old', 'appdata/.keep': '' });
    // The exe's folder is missing: staged in temp.
    add([CHECK, STATE], { feed: good.feed, exe: '$DIR\\gone\\X-Client.exe' }, { 'temp/.keep': '', 'appdata/.keep': '' });
    // Not newer, or nothing to install.
    for (const feed of [
      { version: '1.0.0', url: 'X.exe', sha256: sha(exe1) },
      { version: '0.9.9', url: 'X.exe' },
      { version: '1.2.0' },
      { url: 'X.exe' },
      { version: 2, url: 'X.exe', sha256: 5 },
      { version: '1.0.0-hotfix', url: 'X.exe' },
      { version: '', url: 'X.exe' },
      { version: 0, url: 'X.exe' },
      { version: false },
      null,
      [],
      7,
      '"1.2.0"',
    ]) {
      add([CHECK, STATE], { feed: site(feed).feed });
    }
    // Feeds that fail.
    for (const feed of [[404, 'missing'], [500, '{}'], [200, 'not json'], [200, ''], [200, '﻿{"version":"0.1"}'], [301, '']]) {
      add([CHECK, STATE, CHECK], { feed: site(feed).feed });
    }
    add([CHECK, STATE], { feed: 'http://127.0.0.1:1/latest.json' });
    // Broken JSON of many shapes (V8's exact message is what the launcher shows).
    const broken = ['<html><head><title>502 Bad Gateway</title></head></html>', '{"version":"1.2.0",', '{bad', '[1 2]', '{"a" 1}', '01', '-', '1e', '1.', '"abc', '{"a":"b\nc"}', '"\\q"', '"\\u12G4"', 'null x', '{"a":1,}', 'tru', 'nul}', '\n\n  x', 'é', '{"version":"1.2.0"}}', '<aaaaaaaaaaaaaaaaaaa', '<aaaaaaaaaaaaaaaaaaaa'];
    const alphabet = ['{', '}', '[', ']', '"', ':', ',', ' ', '\n', '1', '0', '-', '.', 'e', 't', 'n', 'x', '\\', 'é'];
    for (let i = 0; i < 25; i++) {
      const base = JSON.stringify({ version: '1.2.0', url: 'X.exe', list: [1, 2.5, true, null] });
      const cut = base.slice(0, r.int(0, base.length));
      broken.push(cut + Array.from({ length: r.int(0, 3) }, () => r.pick(alphabet)).join(''));
    }
    for (const text of broken) add([CHECK], { feed: site([200, text]).feed });
    // Bad releases: no / short / non-hex checksum, wrong checksum, missing file, server error.
    for (const [feed, files] of [
      [{ version: '1.3.0', url: 'X.exe' }, {}],
      [{ version: '1.3.0', url: 'X.exe', sha256: 'abc' }, {}],
      [{ version: '1.3.0', url: 'X.exe', sha256: 'a'.repeat(63) }, {}],
      [{ version: '1.3.0', url: 'X.exe', sha256: 'a'.repeat(65) }, {}],
      [{ version: '1.3.0', url: 'X.exe', sha256: 'g'.repeat(64) }, {}],
      [{ version: '1.3.0', url: 'X.exe', sha256: sha(Buffer.from('other')) }, { 'X.exe': exe1 }],
      [{ version: '1.3.0', url: 'nope.exe', sha256: sha(exe1) }, {}],
      [{ version: '1.3.0', url: 'X.exe', sha256: sha(exe1) }, { 'X.exe': { status: 503, body: 'busy' } }],
      [{ version: '1.3.0', url: 'sub/../X.exe', sha256: sha(exe1) }, { 'X.exe': exe1 }],
      [{ version: '1.3.0', url: 'http://[bad', sha256: sha(exe1) }, {}],
    ]) {
      add([{ op: 'register' }, CHECK, STATE, { op: 'quit' }], { feed: site(feed, files).feed });
    }
    // A download with no length (no progress until ready) and one cut off half way (its .part stays).
    const mockBytes = (n, seed = 7) => {
      const b = Buffer.alloc(n);
      for (let i = 0; i < n; i++) b[i] = (i * 31 + seed) & 0xff;
      return b;
    };
    add([{ op: 'register' }, CHECK, STATE], { feed: site({ version: '1.4.0', url: '$HOST/dl/chunked/3000', sha256: sha(mockBytes(3000)) }).feed });
    add([{ op: 'register' }, CHECK, STATE, { op: 'quit' }], { feed: site({ version: '1.4.0', url: '$HOST/dl/cut/50000', sha256: sha(mockBytes(50000)) }).feed });
    // Not the packaged portable build.
    add([{ op: 'register' }, CHECK, STATE, { op: 'quit' }], { feed: good.feed, packaged: false });
    add([{ op: 'register' }, CHECK, STATE, { op: 'ipc', ch: 'app-update-restart' }], { feed: good.feed, exe: '' });
    // Versions.
    const V = ['1.2.3', '1.2.10', 'v1.2.3', '1.2', '1.2.3.4', '1.2.3-beta', '1.2.3+5', '2', '', null, 0, 10, '1.x.3', '01.02.03', ' 1.2.3', '1.2.3a', '99999999999999999999', '-1'];
    const iv = [];
    for (const a of V) for (const b of V) iv.push({ op: 'isNewer', a, b });
    add(iv, { feed: good.feed });
    // Random sequences against a random site.
    const sites = [good, big, site({ version: '0.1.0', url: 'X.exe' }), site([500, ''])];
    for (let i = 0; i < Math.max(10, Math.floor(count / 50)); i++) {
      const steps = Array.from({ length: r.int(2, 6) }, () => r.pick([CHECK, STATE, { op: 'quit' }, { op: 'register' }, { op: 'ipc', ch: 'app-update-restart' }, { op: 'ipc', ch: 'app-update-check' }]));
      add(steps, { feed: r.pick(sites).feed, version: r.pick(['1.0.0', '1.2.0', '0.0.1']) });
    }
    return out;
  },
};
