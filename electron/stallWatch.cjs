/**
 * Notes when the launcher's main process is blocked. While it is, the window can't repaint and Windows shows
 * "Not responding". Each stall over 1.5 s is written to .xclient/logs/launcher-stalls.log with the IPC call
 * that was running, so a freeze can be traced to its cause afterwards.
 */
const fs = require('fs');
const path = require('path');

const TICK_MS = 250;
const REPORT_MS = 1500;
const running = new Map(); // id -> { channel, at }
const recent = []; // finished calls { channel, at, end }, newest last
let seq = 0;

function logFile() {
  const root = process.env.APPDATA || require('os').homedir();
  return path.join(root, '.xclient', 'logs', 'launcher-stalls.log');
}

function write(line) {
  const file = logFile();
  fs.promises
    .mkdir(path.dirname(file), { recursive: true })
    .then(() => fs.promises.appendFile(file, `[${new Date().toISOString()}] ${line}\n`))
    .catch(() => {});
}

/** Wrap ipcMain.handle so each call's channel is known while it runs. Call before any handler is registered. */
function install(ipcMain) {
  const handle = ipcMain.handle.bind(ipcMain);
  ipcMain.handle = (channel, listener) =>
    handle(channel, async (...args) => {
      const id = ++seq;
      running.set(id, { channel, at: Date.now() });
      try {
        return await listener(...args);
      } finally {
        const call = running.get(id);
        running.delete(id);
        if (call) {
          recent.push({ ...call, end: Date.now() });
          if (recent.length > 40) recent.shift();
        }
      }
    });

  let last = Date.now();
  const timer = setInterval(() => {
    const now = Date.now();
    const stalled = now - last - TICK_MS;
    last = now;
    if (stalled < REPORT_MS) return;
    // Likely cause: calls that started inside the stalled window (sync work finishes before this tick runs).
    // Calls already running before it (a launch takes minutes) are only listed as "also running".
    const from = now - stalled - TICK_MS;
    const during = [
      ...[...running.values()].filter((r) => r.at >= from).map((r) => r.channel),
      ...recent.filter((r) => r.at >= from || (r.end >= from && r.end - r.at < stalled + TICK_MS * 2)).map((r) => r.channel),
    ];
    const longer = [...running.values()].filter((r) => r.at < from).map((r) => r.channel);
    const parts = [`main thread blocked ${(stalled / 1000).toFixed(1)}s`];
    if (during.length) parts.push(`during ${[...new Set(during)].join(', ')}`);
    if (longer.length) parts.push(`also running ${[...new Set(longer)].join(', ')}`);
    const line = parts.join(' · ');
    profiler.capture(from, now).then((stack) => write(stack ? `${line}\n${stack}` : line));
  }, TICK_MS);
  timer.unref?.();
  profiler.start();
}

/**
 * A light V8 sampling profiler (one sample every 10 ms) that is restarted every 20 s and thrown away unless a
 * stall happened. When one does, the samples taken inside it say which code held the main thread. If only
 * "(program)" shows up, the time was spent in Chromium/native code rather than JavaScript.
 */
const profiler = (() => {
  const RESTART_MS = 20000;
  let session = null;
  let startedAt = 0;
  let busy = false;

  const post = (method, params) =>
    new Promise((resolve, reject) => session.post(method, params || {}, (err, res) => (err ? reject(err) : resolve(res))));

  async function begin() {
    await post('Profiler.start');
    startedAt = Date.now();
  }

  function start() {
    try {
      const inspector = require('inspector');
      session = new inspector.Session();
      session.connect();
      post('Profiler.enable')
        .then(() => post('Profiler.setSamplingInterval', { interval: 10000 }))
        .then(begin)
        .catch(() => (session = null));
      const t = setInterval(() => {
        if (!session || busy || Date.now() - startedAt < RESTART_MS) return;
        busy = true;
        post('Profiler.stop').then(begin).catch(() => {}).finally(() => (busy = false));
      }, 5000);
      t.unref?.();
    } catch {
      session = null;
    }
  }

  /** Stop the current profile and summarise the samples between `from` and `to` (wall-clock ms). */
  async function capture(from, to) {
    if (!session || busy) return '';
    busy = true;
    try {
      const { profile } = await post('Profiler.stop');
      const wallStart = startedAt;
      await begin();
      const nodes = new Map(profile.nodes.map((n) => [n.id, n]));
      const parent = new Map();
      for (const n of profile.nodes) for (const c of n.children || []) parent.set(c, n.id);
      const frame = (n) => {
        const f = n.callFrame;
        return `${f.functionName || '(anonymous)'} ${f.url ? path.basename(f.url) + ':' + (f.lineNumber + 1) : ''}`.trim();
      };
      const counts = new Map();
      const leaf = new Map();
      let total = 0;
      let t = profile.startTime;
      for (let i = 0; i < profile.samples.length; i++) {
        t += profile.timeDeltas[i];
        const wall = wallStart + (t - profile.startTime) / 1000;
        if (wall < from || wall > to) continue;
        total++;
        const id = profile.samples[i];
        const top = frame(nodes.get(id));
        leaf.set(top, (leaf.get(top) || 0) + 1);
        const seen = new Set();
        for (let x = id; x; x = parent.get(x)) {
          const name = frame(nodes.get(x));
          if (name === '(root)' || seen.has(name)) continue;
          seen.add(name);
          counts.set(name, (counts.get(name) || 0) + 1);
        }
      }
      if (!total) return '';
      const pct = (v) => `${Math.round((v / total) * 100)}%`.padStart(5);
      const top = (m, n) => [...m.entries()].sort((a, b) => b[1] - a[1]).slice(0, n);
      return [
        `    ${total} samples · where the time went:`,
        ...top(leaf, 5).map(([k, v]) => `    ${pct(v)}  ${k}`),
        `    call stacks involved:`,
        ...top(counts, 15).map(([k, v]) => `    ${pct(v)}  ${k}`),
      ].join('\n');
    } catch {
      return '';
    } finally {
      busy = false;
    }
  }

  return { start, capture };
})();

module.exports = { install };
