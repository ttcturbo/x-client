/**
 * videoOverlay.cjs (the video HUD) vs xclient_core::video_overlay: every window call, page
 * message, screen query and mod-socket message, in order, for scripted sessions: playing links
 * of every shape, the window player (saved / game-screen / primary-display placement, dragging,
 * hovering with the real-cursor check, typing, sliding out through the nearest edge), the mod
 * player (game size and scale, frames, mouse / wheel / keys / paste input, its slide, the mod
 * disconnecting) and the Media Player's play / stop from inside the game.
 *
 * Electron, the mod socket, modMenu, appearance, launchGame and winInput are recorded stubs on
 * both sides answering from `world`. Time is virtual: the 16 ms slide, the 150 ms cursor check
 * and the 300 ms mod slide fire in time order on `wait`. The saved layouts are real files.
 * Args are [dir, steps, world]; each step answers [result, events].
 */
const path = require('path');
const { EventEmitter } = require('events');

const ROOT = path.resolve(__dirname, '..', '..', '..');
const NOW = 1_760_000_000_000;
const E = (f) => path.join(ROOT, 'electron', f);

function pickDisplay(displays, r) {
  const cx = r.x + r.width / 2;
  const cy = r.y + r.height / 2;
  return displays.find((d) => cx >= d.x && cx < d.x + d.width && cy >= d.y && cy < d.y + d.height) || displays[0];
}

async function run(_m, [dir, steps, world]) {
  const events = [];
  const ev = (...e) => events.push(JSON.parse(JSON.stringify(e, (_k, v) => (v === undefined ? null : v))));
  const displays = world.displays || [{ x: 0, y: 0, width: 1920, height: 1080 }];
  let cursor = world.cursor || { x: 0, y: 0 };
  let connected = Boolean(world.connected);
  const wins = {};
  let nid = 0;
  class BrowserWindow {
    static fromWebContents(wc) {
      return wins[wc] || null;
    }
    constructor(o) {
      this.id = ++nid;
      wins[this.id] = this;
      this.b = { x: o.x ?? 0, y: o.y ?? 0, width: o.width, height: o.height };
      this.destroyed = false;
      this.listeners = {};
      this.wcl = {};
      const off = o.webPreferences && o.webPreferences.offscreen;
      ev('new', this.id, { x: o.x, y: o.y, width: o.width, height: o.height, focusable: o.focusable ?? true, offscreen: off ? off.deviceScaleFactor : null });
      const id = this.id;
      const self = this;
      this.webContents = {
        send: (ch, p) => ev('send', id, ch, p),
        setWindowOpenHandler() {},
        on: (e, fn) => (self.wcl[e] = self.wcl[e] || []).push(fn),
        setFrameRate: (n) => ev('frameRate', id, n),
        focus: () => ev('focusContents', id),
        sendInputEvent: (e) => ev('input', id, e),
        insertText: (t) => ev('insertText', id, t),
        selectAll: () => ev('selectAll', id),
        copy: () => ev('copy', id),
        cut: () => ev('cut', id),
        executeJavaScript: () => (ev('blurActive', id), Promise.resolve()),
        invalidate: () => ev('invalidate', id),
      };
    }
    on(e, fn) {
      (this.listeners[e] = this.listeners[e] || []).push(fn);
    }
    isDestroyed() {
      return this.destroyed;
    }
    destroy() {
      this.destroyed = true;
      ev('destroy', this.id);
      for (const fn of this.listeners.closed || []) fn();
    }
    loadFile() {
      ev('load', this.id);
      if (world.loadFail) return Promise.reject(new Error(world.loadFail));
      return Promise.resolve().then(() => {
        for (const fn of this.wcl['did-finish-load'] || []) fn();
      });
    }
    showInactive() {
      ev('showInactive', this.id);
    }
    setIgnoreMouseEvents(ignore, o) {
      ev('ignoreMouse', this.id, ignore, Boolean(o && o.forward));
    }
    setAlwaysOnTop() {
      ev('alwaysOnTop', this.id);
    }
    getBounds() {
      return { ...this.b };
    }
    setBounds(b) {
      ev('setBounds', this.id, b);
      this.b = { ...b };
    }
    setSize(w, h) {
      ev('setSize', this.id, w, h);
      this.b = { ...this.b, width: w, height: h };
    }
    setFocusable(on) {
      ev('focusable', this.id, on);
    }
    focus() {
      ev('focus', this.id);
    }
    blur() {
      ev('blur', this.id);
    }
  }
  const screen = {
    getDisplayMatching: (r) => (ev('displayMatching', r), { bounds: pickDisplay(displays, r) }),
    getPrimaryDisplay: () => ({ bounds: displays[0], scaleFactor: world.scale ?? 1 }),
    getCursorScreenPoint: () => cursor,
  };
  const session = { fromPartition: () => ({ webRequest: { onBeforeSendHeaders: () => ev('session') } }) };
  const bridgeEvents = new EventEmitter();
  const bridge = {
    start() {},
    events: bridgeEvents,
    send: (m) => ev('bridge', m),
    sendFrame: (b, w, h, r) => ev('frame', b.length, w, h, r),
    needsFullFrame: () => ev('fullFrame'),
    isConnected: () => connected,
  };
  const electronPath = require.resolve('electron', { paths: [E('')] });
  const stubs = {
    [electronPath]: { BrowserWindow, screen, session },
    [E('videoModBridge.cjs')]: bridge,
    [E('modMenu.cjs')]: {
      resolveGameDisplayBounds: async () => {
        ev('gameDisplay');
        if (!world.gameDisplay) throw new Error('no game window');
        return world.gameDisplay;
      },
      assertOverlayTopmost: (w) => {
        ev('topmost', w.id);
        if (world.topmostThrows) throw new Error('no topmost');
      },
    },
    [E('appearance.cjs')]: { loadAppearance: () => ({ accentColor: world.accent ?? null }) },
    [E('launchGame.cjs')]: { getGamePid: () => world.gamePid ?? null },
    [E('winInput.cjs')]: { focusProcess: (pid) => (ev('focusProcess', pid), Promise.resolve()) },
  };
  const saved = {};
  for (const [k, v] of Object.entries(stubs)) {
    saved[k] = require.cache[k];
    require.cache[k] = { id: k, filename: k, loaded: true, exports: v };
  }
  // Virtual timers.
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
  const fresh = E('videoOverlay.cjs');
  delete require.cache[fresh];
  const out = [];
  try {
    const m = require(fresh);
    const handlers = {};
    const ipcMain = { handle: (ch, fn) => (handlers[ch] = fn), on: (ch, fn) => (handlers[ch] = fn) };
    m.register({ getPath: () => path.join(dir, 'appdata') }, ipcMain);
    for (const st of steps) {
      let r = null;
      switch (st.op) {
        case 'play':
          r = await handlers['video-overlay-play'](null, { url: st.url }).catch((e) => ({ threw: e.message }));
          break;
        case 'stop':
          r = handlers['video-overlay-stop']();
          break;
        case 'mod':
          bridgeEvents.emit('message', st.msg);
          break;
        case 'drain':
          bridgeEvents.emit('drain');
          break;
        case 'disconnect':
          bridgeEvents.emit('disconnect');
          break;
        case 'interactive':
          handlers['video-ov-interactive']({ sender: st.w }, st.on);
          break;
        case 'bounds':
          handlers['video-ov-bounds']({ sender: st.w }, st.b);
          break;
        case 'typing':
          handlers['video-ov-typing']({ sender: st.w }, st.on);
          break;
        case 'dismiss':
          handlers['video-ov-dismiss']();
          break;
        case 'paint': {
          const w = wins[st.w];
          for (const fn of (w && w.wcl.paint) || []) fn({}, st.dirty, { getSize: () => st.size, toBitmap: () => Buffer.alloc(st.len) });
          break;
        }
        case 'close':
          if (wins[st.w] && !wins[st.w].destroyed) wins[st.w].destroy();
          break;
        case 'wait':
          await wait(st.ms);
          break;
        case 'cursor':
          cursor = { x: st.x, y: st.y };
          break;
        case 'connected':
          connected = st.on;
          break;
        default:
          throw new Error(`unknown op ${st.op}`);
      }
      await flush();
      out.push([r ?? null, events.splice(0)]);
    }
  } finally {
    Object.assign(global, real);
    delete require.cache[fresh];
    for (const [k, v] of Object.entries(saved)) {
      if (v) require.cache[k] = v;
      else delete require.cache[k];
    }
  }
  return out;
}

const YT = 'https://www.youtube.com/watch?v=dQw4w9WgXcQ';
const TWO = [
  { x: 0, y: 0, width: 1920, height: 1080 },
  { x: 1920, y: -200, width: 2560, height: 1440 },
];
const SIZE = { t: 'size', w: 2560, h: 1440, scale: 1.25 };
const MOD = { connected: true };

module.exports = {
  name: 'videoOverlay',
  module: 'videoOverlay.cjs',
  node: { run },
  cases(r, count) {
    const out = [];
    const add = (steps, world = {}, fixture = { 'appdata/.xclient/keep.txt': 'x' }) => out.push({ fn: 'run', args: ['$DIR', steps, world], fixture });
    const play = (url = YT) => ({ op: 'play', url });

    // Links of every shape.
    for (const url of [YT, 'youtube.com/watch?v=x', 'youtu.be/abc', '//youtu.be/abc', '  https://x.y/v.mp4  ', 'ftp://x.y/v', 'mailto:a@b.c', 'notalink', '', null, 123, 'https://a b', 'HTTP://X.Y', 'www.x.y/a b', 'a.b', 'javascript:alert(1)', 'https://']) {
      add([play(url)]);
    }
    // Window player: placement.
    add([play(), play('https://x.y/2.mp4'), { op: 'stop' }, { op: 'stop' }]);
    add([play()], { gameDisplay: { x: 1920, y: -200, width: 2560, height: 1440 }, displays: TWO });
    add([play()], { topmostThrows: true, accent: '#ff00aa' });
    add([play()], { loadFail: 'ERR_FILE_NOT_FOUND' });
    for (const saved of [
      { x: 100, y: 50, width: 640, height: 360 },
      { x: -500, y: 2000, width: 5000, height: 10 },
      { x: 2000, y: 0, width: 100, height: 100 },
      { x: 10.5, y: 10.5, width: 300.5, height: 1 },
      { x: 1, y: 2, width: 3 },
      { x: '1', y: 2, width: 3, height: 4 },
      null,
    ]) {
      add([play()], { displays: TWO }, { 'appdata/.xclient/video-overlay.json': JSON.stringify(saved) });
    }
    add([play()], {}, { 'appdata/.xclient/video-overlay.json': '{broken' });
    // Dragging, hovering, typing.
    add([
      play(),
      { op: 'bounds', w: 1, b: { x: 300, y: 200, width: 800 } },
      { op: 'bounds', w: 1, b: { x: -50, y: 5000, width: 10 } },
      { op: 'bounds', w: 1, b: { x: 1, y: 2 } },
      { op: 'bounds', w: 1, b: { x: '1', y: 2, width: 500 } },
      { op: 'bounds', w: 1, b: { x: 3000, y: 100, width: 700.4 } },
      { op: 'bounds', w: 9, b: { x: 3, y: 3, width: 300 } },
    ], { displays: TWO });
    add([play(), { op: 'interactive', w: 1, on: true }, { op: 'cursor', x: 1500, y: 100 }, { op: 'wait', ms: 140 }, { op: 'wait', ms: 20 }, { op: 'cursor', x: 0, y: 0 }, { op: 'wait', ms: 400 }], { cursor: { x: 1500, y: 100 } });
    add([play(), { op: 'interactive', w: 1, on: 1 }, { op: 'interactive', w: 1, on: 0 }, { op: 'wait', ms: 1000 }], { cursor: { x: 1500, y: 100 } });
    add([play(), { op: 'interactive', w: 1, on: true }, { op: 'close', w: 1 }, { op: 'wait', ms: 500 }], { cursor: { x: 1500, y: 100 } });
    add([play(), { op: 'typing', w: 1, on: true }, { op: 'typing', w: 1, on: 'yes' }, { op: 'typing', w: 1, on: false }, { op: 'typing', w: 1, on: 0 }], { gamePid: 4100 });
    add([play(), { op: 'typing', w: 1, on: true }, { op: 'dismiss' }, { op: 'wait', ms: 1000 }]);
    // The cursor exactly on the right / bottom edge is outside.
    add([play(), { op: 'interactive', w: 1, on: true }, { op: 'cursor', x: 1904, y: 100 }, { op: 'wait', ms: 160 }]);
    add([play(), { op: 'interactive', w: 1, on: true }, { op: 'cursor', x: 1500, y: 286 }, { op: 'wait', ms: 160 }]);
    // Closing the window mid-typing ends typing, so the next player types again.
    add([play(), { op: 'typing', w: 1, on: true }, { op: 'close', w: 1 }, play(), { op: 'typing', w: 2, on: true }]);
    add([play(), { op: 'drain' }]);
    // A game window narrower than the smallest player.
    add([{ op: 'mod', msg: { t: 'size', w: 200, h: 100, scale: 1 } }, play(), { op: 'bounds', w: 1, b: { x: 50, y: 50, width: 100 } }], MOD);
    // A frame whose bitmap doesn't match its size.
    add([{ op: 'mod', msg: SIZE }, play(), { op: 'paint', w: 1, dirty: { x: 0, y: 0, width: 480, height: 270 }, size: { width: 480, height: 270 }, len: 500 * 300 * 4 }], MOD);
    // Sliding out through the nearest edge, on each side and display.
    for (const b of [
      { x: 10, y: 400, width: 480 },
      { x: 1400, y: 400, width: 480 },
      { x: 700, y: 5, width: 480 },
      { x: 700, y: 800, width: 480 },
      { x: 2500, y: 600, width: 1000 },
    ]) {
      add([play(), { op: 'bounds', w: 1, b }, { op: 'dismiss' }, { op: 'dismiss' }, { op: 'wait', ms: 100 }, { op: 'interactive', w: 1, on: true }, { op: 'bounds', w: 1, b }, { op: 'wait', ms: 250 }, { op: 'play', url: YT }], { displays: TWO });
    }
    add([play(), { op: 'dismiss' }, { op: 'wait', ms: 50 }, play('https://x.y/new.mp4'), { op: 'wait', ms: 400 }]);
    add([{ op: 'dismiss' }, { op: 'stop' }, { op: 'interactive', w: 1, on: true }, { op: 'typing', w: 1, on: true }]);
    // The mod player.
    add([{ op: 'mod', msg: SIZE }, play(), { op: 'stop' }], MOD);
    add([{ op: 'mod', msg: SIZE }, play(), play('youtu.be/2'), { op: 'drain' }, { op: 'disconnect' }, { op: 'drain' }, play()], MOD);
    add([play(), { op: 'mod', msg: SIZE }, { op: 'connected', on: true }, play()], {});
    add([{ op: 'connected', on: true }, play()]);
    for (const size of [
      { t: 'size', w: 1920, h: 1080, scale: 1 },
      { t: 'size', w: 3840, h: 2160, scale: 3 },
      { t: 'size', w: 0, h: 0, scale: 0 },
      { t: 'size', w: '800', h: null, scale: '2' },
      { t: 'size' },
    ]) {
      add([{ op: 'mod', msg: size }, play(), { op: 'mod', msg: { t: 'size', w: 1000, h: 600, scale: 1 } }], { ...MOD, scale: r.pick([0, 1.5, 2]) });
    }
    for (const saved of [{ x: 50, y: 60, width: 900 }, { x: -10, y: 99999, width: 50 }, { x: 1, y: 2 }]) {
      add([{ op: 'mod', msg: SIZE }, play()], MOD, { 'appdata/.xclient/video-mod.json': JSON.stringify(saved) });
    }
    // Frames.
    add([
      { op: 'mod', msg: SIZE },
      play(),
      { op: 'paint', w: 1, dirty: { x: 0, y: 0, width: 480, height: 270 }, size: { width: 480, height: 270 }, len: 480 * 270 * 4 * 1.25 * 1.25 },
      { op: 'paint', w: 1, dirty: { x: 10.3, y: 7.7, width: 20.2, height: 3.1 }, size: { width: 480, height: 270 }, len: 600 * 338 * 4 },
      { op: 'paint', w: 1, dirty: { x: 0, y: 0, width: 1, height: 1 }, size: { width: 0, height: 270 }, len: 100 },
      { op: 'paint', w: 1, dirty: { x: 0, y: 0, width: 1, height: 1 }, size: { width: 480, height: 270 }, len: 0 },
      { op: 'connected', on: false },
      { op: 'paint', w: 1, dirty: { x: 0, y: 0, width: 1, height: 1 }, size: { width: 480, height: 270 }, len: 4 },
    ], MOD);
    // Input from the game.
    const inputs = [
      { t: 'mouse', kind: 'down', button: 'right', x: 2000, y: 100 },
      { t: 'mouse', kind: 'up', button: 'side', x: 2001.4, y: 100.6 },
      { t: 'mouse', kind: 'move', x: '12', y: null },
      { t: 'mouse' },
      { t: 'wheel', dy: -2, x: 1900, y: 80 },
      { t: 'wheel', dy: 'x', x: 1900, y: 80 },
      { t: 'leave' },
      { t: 'key', key: 'Backspace', modifiers: ['control', 'hyper', 'shift', 3] },
      { t: 'key', key: 65, modifiers: 'shift' },
      { t: 'key' },
      { t: 'char', c: 'é' },
      { t: 'char', c: '' },
      { t: 'char', c: 5 },
      { t: 'paste', text: '  https://x.y/\r\n\nnext  ' },
      { t: 'paste', text: '' },
      { t: 'selectAll' },
      { t: 'copy' },
      { t: 'cut' },
      { t: 'blur' },
      { t: 'other' },
    ];
    add([{ op: 'mod', msg: SIZE }, play(), ...inputs.map((msg) => ({ op: 'mod', msg }))], MOD);
    add([play(), ...inputs.slice(0, 3).map((msg) => ({ op: 'mod', msg }))]);
    // Bounds, hovering and typing in mod mode.
    add([
      { op: 'mod', msg: SIZE },
      play(),
      { op: 'bounds', w: 1, b: { x: 100, y: 100, width: 600 } },
      { op: 'bounds', w: 1, b: { x: 100, y: 120, width: 600 } },
      { op: 'bounds', w: 1, b: { x: 99999, y: -5, width: 99999 } },
      { op: 'interactive', w: 1, on: true },
      { op: 'typing', w: 1, on: true },
      { op: 'typing', w: 1, on: false },
      { op: 'mod', msg: { t: 'size', w: 800, h: 600, scale: 1 } },
    ], { ...MOD, gamePid: 77 });
    // Sliding out in the game.
    for (const b of [{ x: 0, y: 500, width: 400 }, { x: 1500, y: 500, width: 400 }, { x: 800, y: 0, width: 400 }, { x: 800, y: 900, width: 400 }]) {
      add([{ op: 'mod', msg: SIZE }, play(), { op: 'bounds', w: 1, b }, { op: 'typing', w: 1, on: true }, { op: 'dismiss' }, { op: 'mod', msg: { t: 'mouse', x: 1, y: 1 } }, { op: 'bounds', w: 1, b }, { op: 'wait', ms: 299 }, { op: 'wait', ms: 1 }, { op: 'stop' }], MOD);
    }
    // The Media Player in the HUD menu.
    add([{ op: 'mod', msg: { t: 'play', url: 'nope' } }, { op: 'mod', msg: { t: 'play', url: YT } }, { op: 'mod', msg: { t: 'stop' } }, { op: 'wait', ms: 400 }, { op: 'mod', msg: { t: 'stop' } }]);
    add([{ op: 'mod', msg: SIZE }, { op: 'mod', msg: { t: 'play', url: 'youtu.be/q' } }, { op: 'mod', msg: { t: 'stop' } }, { op: 'wait', ms: 400 }], MOD);
    add([{ op: 'mod', msg: { t: 'play', url: YT } }], { loadFail: 'blocked' });
    add([{ op: 'mod', msg: SIZE }, play(), { op: 'close', w: 1 }, play(), { op: 'stop' }], MOD);
    add([{ op: 'mod', msg: SIZE }, play(), { op: 'dismiss' }, play('https://x.y/again.mp4'), { op: 'wait', ms: 400 }], MOD);

    // Random sessions.
    const ops = () =>
      r.pick([
        play(r.pick([YT, 'youtu.be/r', 'bad'])),
        { op: 'stop' },
        { op: 'dismiss' },
        { op: 'wait', ms: r.pick([16, 100, 150, 299, 300, 1000]) },
        { op: 'mod', msg: r.pick([SIZE, { t: 'stop' }, { t: 'play', url: YT }, { t: 'mouse', kind: 'down', x: 5, y: 5 }, { t: 'key', key: 'A' }]) },
        { op: 'bounds', w: r.int(1, 3), b: { x: r.int(-100, 3000), y: r.int(-100, 1500), width: r.int(100, 2000) } },
        { op: 'interactive', w: r.int(1, 3), on: r.chance(0.5) },
        { op: 'typing', w: r.int(1, 3), on: r.chance(0.5) },
        { op: 'cursor', x: r.int(0, 2000), y: r.int(0, 1100) },
        { op: 'connected', on: r.chance(0.5) },
        { op: 'disconnect' },
        { op: 'drain' },
        { op: 'close', w: r.int(1, 3) },
      ]);
    for (let i = 0; i < Math.max(30, Math.floor(count / 10)); i++) {
      const n = r.int(3, 12);
      add(Array.from({ length: n }, ops), { connected: r.chance(0.5), displays: r.chance(0.5) ? TWO : undefined, gamePid: r.pick([null, 4100]), scale: r.pick([0, 1, 1.5]) });
    }
    return out;
  },
};
