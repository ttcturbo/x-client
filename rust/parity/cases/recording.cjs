/**
 * recording.cjs (its file side) vs xclient_core::recording: the state file the game reads,
 * commands from the mod (recording-command.json) adopted at start and polled after, the save
 * path, writing a recording only inside the recordings folder, the overlay's command button,
 * and the order capture sources are offered in.
 *
 * Electron is a stub: IPC handlers are called directly, windows record what is sent to them,
 * and the 400 ms timer is captured so the case polls by hand. The command file's mtime is set
 * explicitly (`cmdFile`) so both sides see the same one.
 *
 * Args are [dir, steps].
 */
const fs = require('fs');
const path = require('path');

const ROOT = path.resolve(__dirname, '..', '..', '..');
const NOW = 1_760_000_000_000;

async function run(_m, [dir, steps]) {
  const file = path.join(ROOT, 'electron', 'recording.cjs');
  const electronPath = require.resolve('electron', { paths: [path.join(ROOT, 'electron')] });
  const events = [];
  const handlers = {};
  let sources = [];
  const electron = {
    app: { getPath: () => path.join(dir, 'appdata') },
    ipcMain: { handle: (name, fn) => (handlers[name] = fn) },
    shell: { openPath: async (p) => events.push(['open', p]) },
    BrowserWindow: { getAllWindows: () => [{ webContents: { send: (ch, payload) => events.push(['send', ch, payload]) } }] },
    desktopCapturer: {
      getSources: async () =>
        sources.map((s) => ({ id: s.id, name: s.name, display_id: s.displayId, thumbnail: { isEmpty: () => !s.thumb, toDataURL: () => s.thumb } })),
    },
  };
  require.cache[electronPath] = { id: electronPath, filename: electronPath, loaded: true, exports: electron };
  delete require.cache[file];
  const m = require(file);
  const xdir = path.join(dir, 'appdata', '.xclient');

  const real = { Date: global.Date, setInterval: global.setInterval };
  let now = NOW;
  global.Date = class extends real.Date {
    constructor(...a) {
      super(...(a.length ? a : [now]));
    }
    static now() {
      return now;
    }
  };
  let poll = null;
  global.setInterval = (fn) => {
    poll = fn;
    return { unref() {} };
  };
  const call = (name, ...a) => (handlers[name] ? handlers[name]({}, ...a) : 'no handler');
  const out = [];
  try {
    for (const s of steps) {
      let r;
      try {
        switch (s.op) {
          case 'register':
            r = m.registerRecordingIpc() ?? null;
            break;
          case 'watch':
            r = m.startCommandWatcher() ?? null;
            break;
          case 'dir':
            r = await call('recording-dir');
            break;
          case 'open':
            r = await call('recording-open-folder');
            break;
          case 'sources':
            sources = s.list;
            r = await call('recording-sources');
            break;
          case 'savePath':
            r = await call('recording-save-path', s.payload);
            break;
          case 'write':
            r = await call('recording-write-file', s.payload);
            break;
          case 'setState':
            r = await call('recording-set-state', s.payload);
            break;
          case 'state':
            r = m.writeRecordingState(s.partial);
            break;
          case 'command':
            r = await call('recording-write-command', s.payload);
            break;
          case 'getState':
            r = await call('recording-get-state');
            break;
          case 'poll':
            r = poll ? (poll(), 'polled') : 'no watcher';
            break;
          case 'cmdFile': {
            const f = path.join(xdir, 'recording-command.json');
            fs.mkdirSync(xdir, { recursive: true });
            fs.writeFileSync(f, s.text);
            fs.utimesSync(f, s.mtime / 1000, s.mtime / 1000);
            r = null;
            break;
          }
          case 'dispose':
            r = m.disposeRecording() ?? null;
            poll = null;
            break;
          case 'advance':
            now += s.ms;
            r = null;
            break;
          default:
            throw new Error(`unknown op ${s.op}`);
        }
      } catch (err) {
        r = { threw: err instanceof Error ? err.message : String(err) };
      }
      out.push([r === undefined ? null : r, events.splice(0)]);
    }
  } finally {
    global.Date = real.Date;
    global.setInterval = real.setInterval;
    delete require.cache[file];
    delete require.cache[electronPath];
  }
  return out;
}

module.exports = {
  name: 'recording',
  module: 'recording.cjs',
  node: { run },
  cases(r, count) {
    const out = [];
    const add = (steps, fixture = {}) => out.push({ fn: 'run', args: ['$DIR', steps], fixture });
    const X = 'appdata/.xclient';
    // Whole seconds: utimes takes seconds as a float, and both sides must read back the same mtime.
    const cmdFile = (o, mtimeAgo = 0) => ({ op: 'cmdFile', text: typeof o === 'string' ? o : JSON.stringify(o), mtime: NOW - Math.round(mtimeAgo / 1000) * 1000 });

    // Commands from the game: actions, timestamps, ages, repeats, files that aren't commands.
    const bodies = [
      { action: 'start', ts: NOW - 100 },
      { action: 'STOP', ts: NOW - 100 },
      { action: 'toggle', ts: NOW - 8000 },
      { action: 'toggle', ts: NOW - 8001 },
      { action: 'toggle' },
      { action: 'pause', ts: NOW },
      { action: '', ts: NOW },
      { action: ['Start'], ts: NOW },
      { action: 'start', ts: String(NOW - 5) },
      { action: 'start', ts: 0 },
      { action: 'start', ts: -1 },
      { action: 'start', ts: true },
      { ts: NOW },
      'null',
      '[]',
      'broken',
      '',
    ];
    for (const b of bodies) for (const ago of [0, 7000, 9000]) add([{ op: 'register' }, cmdFile(b, ago), { op: 'poll' }, { op: 'poll' }]);
    // Adopting what was there before the launcher started: never replayed.
    for (const b of bodies) add([cmdFile(b, 100), { op: 'register' }, { op: 'poll' }, cmdFile({ action: 'start', ts: NOW - 50 }, 10), { op: 'poll' }]);
    add([{ op: 'register' }, { op: 'register' }, { op: 'watch' }, { op: 'poll' }]);
    // The adopted command's own ts (older than its mtime) is what later commands must beat.
    for (const ts of [NOW - 9000, NOW - 3000, NOW - 500]) {
      add([cmdFile({ action: 'stop', ts }, 1000), { op: 'register' }, cmdFile({ action: 'start', ts: NOW - 5000 }, 2000), { op: 'poll' }]);
    }
    add([{ op: 'register' }, cmdFile({ action: 'start', ts: NOW - 10 }, 5), { op: 'poll' }, cmdFile({ action: 'start', ts: NOW - 20 }, 4), { op: 'poll' }, cmdFile({ action: 'stop', ts: NOW + 10 }, 4), { op: 'poll' }]);
    add([{ op: 'register' }, { op: 'dispose' }, { op: 'watch' }, cmdFile({ action: 'start', ts: NOW - 10 }, 3), { op: 'poll' }]);
    add([{ op: 'register' }, { op: 'poll' }], { [`${X}/recording-command.json`]: { dir: true } });
    // The overlay's button.
    for (const payload of [undefined, {}, { action: 'Start' }, { action: 'stop', source: 'hud' }, { action: 0, source: 0 }, { action: 'nope' }]) {
      add([{ op: 'register' }, { op: 'command', payload }, { op: 'poll' }, { op: 'advance', ms: 1 }, { op: 'command', payload }]);
    }
    add([{ op: 'register' }, { op: 'command', payload: { action: 'start' } }], { [`${X}/recording-command.json`]: { dir: true } });
    // State file.
    const states = ['{"recording":true,"source":"game"}', 'null', '5', '[1]', 'broken', '{"recording":"yes"}', '{"source":0}'];
    for (const st of states) {
      for (const partial of [undefined, {}, { recording: true }, { recording: null }, { recording: 0, source: '' }, { source: 'overlay' }]) {
        add([{ op: 'state', partial }, { op: 'getState' }], { [`${X}/recording-state.json`]: st });
      }
      add([{ op: 'register' }, { op: 'getState' }, { op: 'setState', payload: { recording: true } }, { op: 'getState' }], { [`${X}/recording-state.json`]: st });
    }
    add([{ op: 'state', partial: { recording: true } }, { op: 'getState' }], { [`${X}/recording-state.json`]: { dir: true } });
    add([{ op: 'state', partial: {} }, { op: 'getState' }], { [X]: 'a file' });
    add([{ op: 'register' }, { op: 'setState', payload: null }]);
    // Saving recordings.
    add([{ op: 'register' }, { op: 'dir' }, { op: 'open' }, { op: 'savePath' }, { op: 'savePath', payload: { ext: 'mp4' } }, { op: 'savePath', payload: { ext: 'MP4' } }, { op: 'advance', ms: 1234567 }, { op: 'savePath', payload: {} }]);
    const rec = '$DIR\\appdata\\.xclient\\recordings';
    const paths = [`${rec}\\a.webm`, `${rec}\\sub\\b.mp4`, `${rec}\\..\\escape.webm`, `${rec}x\\c.webm`, rec, `${rec}\\.\\d.webm`, 'relative.webm', '', `${rec.replace(/\\/g, '/')}/e.webm`, 'C:x.webm', 5];
    for (const p of paths) for (const data of [[1, 2, 3, 256, -1, 1.7, 'x', null], [], null, 0]) add([{ op: 'register' }, { op: 'write', payload: { path: p, data } }]);
    add([{ op: 'register' }, { op: 'write', payload: { path: `${rec}\\a.webm`, data: [1] } }], { [`${X}/recordings/a.webm`]: { dir: true } });
    add([{ op: 'dir' }, { op: 'write', payload: { path: `${rec}\\a.webm`, data: [1] } }], { [`${X}/recordings`]: 'a file' });
    add([{ op: 'register' }, { op: 'write', payload: { path: `${rec}\\sub\\a.webm`, data: [1] } }], { [`${X}/recordings/sub`]: 'a file' });
    // Capture sources.
    const NAMES = ['Minecraft 1.21.4', 'X Client', 'Screen 1', 'minecraft* - Singleplayer', 'Discord', 'x client overlay', 'Éditeur', 'alpha', 'Zeta', 'zeta', '_under', '10 apps', '2 apps', 'Zz Minecraft server', 'A x client tab'];
    // Ranking before name: a Minecraft window that sorts last by name still comes first.
    add([{ op: 'register' }, { op: 'sources', list: ['A x client tab', 'Zz Minecraft server', 'Alpha', 'X Client'].map((name, k) => ({ id: `w:${k}`, name, displayId: '', thumb: null })) }]);
    for (let i = 0; i < 8; i++) {
      const list = Array.from({ length: 1 + r.int(8) }, (_, k) => ({ id: `w:${k}`, name: r.pick(NAMES), displayId: r.pick(['', '1']), thumb: r.chance(0.5) ? 'data:image/png;base64,AA' : null }));
      add([{ op: 'register' }, { op: 'sources', list }]);
    }

    // Random scripts over the command file.
    const n = Math.max(20, Math.floor(count / 15));
    for (let i = 0; i < n; i++) {
      const steps = [];
      if (r.chance(0.5)) steps.push(cmdFile(r.pick(bodies), r.int(10000)));
      steps.push({ op: 'register' });
      for (let k = 0; k < 2 + r.int(5); k++) {
        const op = r.pick(['cmdFile', 'cmdFile', 'poll', 'poll', 'command', 'advance', 'dispose', 'watch']);
        if (op === 'cmdFile') steps.push(cmdFile(r.pick(bodies), r.int(12000)));
        else if (op === 'command') steps.push({ op, payload: { action: r.pick(['start', 'stop', 'toggle']) } });
        else if (op === 'advance') steps.push({ op, ms: r.pick([10, 3000, 9000]) });
        else steps.push({ op });
      }
      add(steps);
    }
    return out;
  },
};
