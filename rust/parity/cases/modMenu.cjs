/**
 * modMenu.cjs (the Right Shift menu and HUD overlay) vs xclient_core::mod_menu: every window
 * call, message to a window, helper call (focus checks, Escape to pause, FPS probe, bridges,
 * fonts, shaders, shortcuts, the keyboard hook) and mod-menu.json as written, for scripted
 * sessions: loading old and odd settings files, the game starting and closing, focus coming
 * and going, the menu hotkey (debounce, launcher focused, the Fabric HUD owning it), every IPC
 * channel (live toggles, rebinding, fonts, shaders, HUD profiles, Adjust, positions, scale,
 * opacity, crosshair), keystrokes and CPS, the FPS bridge and probe, Fabric's writes while the
 * game runs, and the launcher's renderer answering or timing out.
 *
 * Electron and the helper modules are recorded stubs on both sides answering from `world`
 * (changed by `set` steps). Time is virtual: the 750 ms focus watch, 300 ms bridge poll,
 * 100 ms keystrokes push and every delay fire in time order. Args are [dir, steps, world];
 * each step answers [result, events].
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
  const wins = {};
  let nid = 0;
  let focusedId = world.focusWin ?? null;
  const replies = {};
  // Virtual timers.
  const real = { Date: global.Date, setInterval: global.setInterval, clearInterval: global.clearInterval, setTimeout: global.setTimeout, clearTimeout: global.clearTimeout, log: console.log, error: console.error };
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
  class BrowserWindow {
    static getAllWindows() {
      return Object.values(wins).filter((w) => !w.destroyed);
    }
    static getFocusedWindow() {
      return focusedId == null ? null : wins[focusedId] || null;
    }
    constructor(o, main = false) {
      this.id = ++nid;
      wins[this.id] = this;
      this.destroyed = false;
      this.visible = main;
      this.b = { x: o.x ?? 0, y: o.y ?? 0, width: o.width, height: o.height };
      this.listeners = {};
      const id = this.id;
      const url = main ? 'file:///C:/app/dist/index.html' : 'file:///C:/app/electron/overlay/x.html';
      if (!main) ev('new', id, { kind: o.width === 1000 ? 'menu' : 'hud', x: o.x, y: o.y, width: o.width, height: o.height });
      this.webContents = {
        send: (ch, p) => {
          if (p && typeof p === 'object' && typeof p.reply === 'string') {
            const { reply, ...rest } = p;
            ev('send', id, ch, rest);
            if (world.rendererReply !== 'timeout') queueMicrotask(() => replies[reply] && replies[reply](null, world.rendererReply));
            return;
          }
          ev('send', id, ch, p);
        },
        executeJavaScript: (js) => (ev('exec', id, js), Promise.resolve()),
        setWindowOpenHandler() {},
        on() {},
        getURL: () => url,
      };
    }
    on(e, fn) {
      (this.listeners[e] = this.listeners[e] || []).push(fn);
    }
    loadFile(p) {
      ev('load', this.id, path.basename(p));
      return Promise.resolve();
    }
    isDestroyed() {
      return this.destroyed;
    }
    isVisible() {
      return this.visible;
    }
    isFocused() {
      return focusedId === this.id;
    }
    setClosable() {
      ev('closable', this.id);
    }
    destroy() {
      this.destroyed = true;
      ev('destroy', this.id);
      for (const fn of this.listeners.closed || []) fn();
    }
    show() {
      this.visible = true;
      ev('show', this.id);
    }
    showInactive() {
      this.visible = true;
      ev('showInactive', this.id);
    }
    hide() {
      this.visible = false;
      ev('hide', this.id);
    }
    focus() {
      focusedId = this.id;
      ev('focus', this.id);
    }
    getBounds() {
      return { ...this.b };
    }
    setBounds(b) {
      ev('setBounds', this.id, b);
      this.b = { ...b };
    }
    setIgnoreMouseEvents(i, o) {
      ev('ignoreMouse', this.id, i, Boolean(o && o.forward));
    }
    setFocusable(on) {
      ev('focusable', this.id, on);
    }
    setMenuBarVisibility(v) {
      ev('menuBar', this.id, v);
    }
    removeMenu() {
      ev('removeMenu', this.id);
    }
    setAutoHideMenuBar(v) {
      ev('autoHide', this.id, v);
    }
    setAlwaysOnTop(_on, level, rel) {
      ev('onTop', this.id, level, rel);
    }
    setVisibleOnAllWorkspaces() {
      ev('allWorkspaces', this.id);
    }
  }
  for (let i = 0; i < (world.mains ?? 1); i++) new BrowserWindow({ width: 1280, height: 800 }, true);
  const handlers = {};
  const ipcMain = {
    handle: (ch, fn) => (handlers[ch] = fn),
    on: (ch, fn) => (handlers[ch] = fn),
    once: (ch, fn) => (replies[ch] = (...a) => (delete replies[ch], fn(...a))),
    removeAllListeners: (ch) => delete replies[ch],
  };
  const shortcuts = [];
  const globalShortcut = {
    register: (accel, cb) => (ev('shortcut', accel), shortcuts.push(cb), true),
    unregisterAll: () => (ev('unregisterAll'), shortcuts.splice(0)),
  };
  const displays = world.displays || [{ bounds: { x: 0, y: 0, width: 1920, height: 1080 }, workArea: { x: 0, y: 0, width: 1920, height: 1040 } }];
  const screen = {
    getPrimaryDisplay: () => {
      if (world.noPrimary) throw new Error('no display');
      return displays[0];
    },
    getDisplayNearestPoint: (p) => {
      ev('nearest', p);
      return displays.find((d) => p.x >= d.bounds.x && p.x < d.bounds.x + d.bounds.width && p.y >= d.bounds.y && p.y < d.bounds.y + d.bounds.height) || displays[0];
    },
  };
  const hook = new EventEmitter();
  let hookStarted = false;
  hook.start = () => {
    ev('hookStart');
    if (world.hookThrows) throw new Error('hook failed');
    hookStarted = true;
  };
  hook.stop = () => {
    ev('hookStop');
    hookStarted = false;
  };
  const hookPath = require.resolve('uiohook-napi', { paths: [E('')] });
  const realHook = require(hookPath);
  let probe = null;
  const stubs = {
    [require.resolve('electron', { paths: [E('')] })]: { BrowserWindow, globalShortcut, ipcMain, screen },
    [E('winFocus.cjs')]: {
      getForegroundPid: async () => {
        ev('foreground');
        if (world.fgThrows) throw new Error('no fg');
        return world.fg ?? 0;
      },
      queryGameFocus: async (pid) => {
        ev('queryFocus', pid);
        if (world.focusThrows) throw new Error('no focus');
        return { relatedPids: world.related ?? [], gameFocused: world.gameFocused ?? false };
      },
    },
    [E('psHost.cjs')]: { stop: () => ev('psStop') },
    [E('winInput.cjs')]: {
      focusAndSendEscape: async (pid) => {
        ev('escape', pid);
        if (world.escapeThrows) throw new Error('no escape');
        return world.escapeOk ?? true;
      },
      getMainWindowBounds: async (pid) => {
        ev('mainBounds', pid);
        return world.gameRect ?? null;
      },
      focusAndSendKey: async (pid, vk) => (ev('sendKey', pid, vk), true),
    },
    [E('fpsProbe.cjs')]: {
      startFpsProbe: (pid, o) => (ev('probeStart', pid), (probe = o.onFps)),
      stopFpsProbe: () => (ev('probeStop'), (probe = null)),
      getLastFps: () => null,
    },
    [E('hudBridgeInject.cjs')]: {
      syncOverlayLocks: (_a, o) => ev('locks', o.armor, o.fps),
      writeSessionBridge: (_a, start) => ev('sessionBridge', start),
      readArmorBridge: () => world.armor ?? null,
      readFpsBridge: () => world.fpsBridge ?? null,
      fabricHudSupported: (mc, loader) => (ev('fabricSupported', mc, loader), world.fabricSupported ?? false),
    },
    [E('appearance.cjs')]: {
      loadAppearance: () => {
        if (world.appearanceThrows) throw new Error('bad appearance');
        return { militaryTime: world.military ?? false, accent: 'violet' };
      },
      accentCssSnippet: (prefs) => `css:${prefs.accent}`,
    },
    [E('gameFont.cjs')]: {
      getFontState: () => {
        if (world.fontThrows) throw new Error('fonts gone');
        return { id: world.fontId ?? 'minecraft', fonts: ['minecraft', 'inter'] };
      },
      applyFont: (_a, id) => {
        ev('applyFont', id);
        if (world.applyFontThrows) throw new Error('font broke');
        return world.fontResult ?? { ok: true, id: String(id), message: `Font ${id}` };
      },
    },
    [E('shaders.cjs')]: {
      shaderMenuState: () => {
        if (world.shaderStateThrows) throw new Error('shaderpacks unreadable');
        return { packs: ['A.zip'], active: null, irisInstalled: world.iris ?? true, reloadKey: 'R' };
      },
      setActiveShader: (_a, name) => {
        ev('setShader', name);
        if (world.setShaderThrows) throw new Error('iris.properties locked');
        return world.shaderResult ?? { ok: true };
      },
      irisKey: (_a, which) => (ev('irisKey', which), { vk: world.irisVk === undefined ? 82 : world.irisVk }),
    },
    [E('servers.cjs')]: {
      normalizeAddress: (a) => {
        if (world.serversThrow) throw new Error('servers broke');
        return typeof a === 'string' ? a.trim().toLowerCase() : '';
      },
      saveLastServer: (_a, ip) => ev('saveServer', ip),
      loadLastServer: () => world.lastServer ?? null,
    },
    [E('launchGame.cjs')]: { getGamePid: () => world.gamePid ?? null },
  };
  const saved = {};
  for (const [k, v] of Object.entries(stubs)) {
    saved[k] = require.cache[k];
    require.cache[k] = { id: k, filename: k, loaded: true, exports: v };
  }
  saved[hookPath] = require.cache[hookPath];
  const hookEntry = { id: hookPath, filename: hookPath, loaded: true };
  if (world.noHook) {
    Object.defineProperty(hookEntry, 'exports', {
      get() {
        throw new Error('uiohook-napi missing');
      },
    });
  } else hookEntry.exports = { uIOhook: hook, UiohookKey: realHook.UiohookKey };
  require.cache[hookPath] = hookEntry;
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
  console.log = () => {};
  console.error = () => {};
  const flush = async () => {
    for (let i = 0; i < 20; i++) await new Promise((res) => setImmediate(res));
  };
  const fire = async () => {
    timers.sort((a, b) => a.at - b.at || a.seq - b.seq);
    const t = timers.shift();
    now = t.at;
    if (t.every) {
      t.at += t.every;
      timers.push(t);
    }
    t.fn();
    await flush();
  };
  const drive = async (p) => {
    let done = false;
    let value;
    Promise.resolve(p).then(
      (v) => ((done = true), (value = { v })),
      (e) => ((done = true), (value = { e })),
    );
    for (let guard = 0; guard < 400; guard++) {
      await flush();
      if (done || !timers.length) break;
      await fire();
    }
    await flush();
    if (!done) return { pending: true };
    return value.e ? { threw: value.e.message } : value.v ?? null;
  };
  const wait = async (ms) => {
    const end = now + ms;
    for (;;) {
      timers.sort((a, b) => a.at - b.at || a.seq - b.seq);
      if (!timers[0] || timers[0].at > end) break;
      await fire();
    }
    now = end;
  };
  const file = path.join(dir, 'appdata', '.xclient', 'mod-menu.json');
  const fresh = E('modMenu.cjs');
  delete require.cache[fresh];
  const out = [];
  try {
    const m = require(fresh);
    m.init(app);
    await flush();
    out.push([null, events.splice(0)]);
    for (const st of steps) {
      let r = null;
      switch (st.op) {
        case 'ipc':
          r = handlers[st.ch] ? await drive(handlers[st.ch](null, st.payload)) : { threw: `No handler registered for '${st.ch}'` };
          break;
        case 'started':
          m.onGameStarted();
          break;
        case 'closed':
          r = await drive(m.onGameClosed());
          break;
        case 'show':
          m.showMenu();
          break;
        case 'hide':
          r = await drive(m.hideMenu(st.opts));
          break;
        case 'toggle':
          m.toggleMenu();
          break;
        case 'appearance':
          m.refreshOverlayAppearance();
          break;
        case 'server':
          m.setConnectedServer(st.address);
          break;
        case 'context':
          m.setLaunchContext(st.opts);
          break;
        case 'crosshair':
          r = m.applyCrosshairPrefs(st.patch);
          break;
        case 'keyLabel':
          r = m.keyLabel(st.code);
          break;
        case 'resolve':
          r = await drive(m.resolveGameDisplayBounds());
          break;
        case 'dispose':
          m.dispose();
          break;
        case 'key':
          if (hookStarted) hook.emit('keydown', { keycode: st.code });
          break;
        case 'keyup':
          if (hookStarted) hook.emit('keyup', { keycode: st.code });
          break;
        case 'mouse':
          if (hookStarted) hook.emit('mousedown', { button: st.button });
          break;
        case 'shortcut':
          if (shortcuts[st.i ?? 0]) shortcuts[st.i ?? 0]();
          break;
        case 'fps':
          if (probe) probe(st.value);
          break;
        case 'wait':
          await wait(st.ms);
          break;
        case 'set':
          Object.assign(world, st.w);
          if ('focusWin' in st.w) focusedId = st.w.focusWin;
          break;
        case 'close':
          if (wins[st.w] && !wins[st.w].destroyed) wins[st.w].destroy();
          break;
        case 'file':
          fs.mkdirSync(path.dirname(file), { recursive: true });
          fs.writeFileSync(file, typeof st.text === 'string' ? st.text : JSON.stringify(st.text, null, 2));
          break;
        default:
          throw new Error(`unknown op ${st.op}`);
      }
      await flush();
      out.push([r ?? null, events.splice(0)]);
    }
    m.dispose();
  } finally {
    Object.assign(global, { Date: real.Date, setInterval: real.setInterval, clearInterval: real.clearInterval, setTimeout: real.setTimeout, clearTimeout: real.clearTimeout });
    console.log = real.log;
    console.error = real.error;
    delete require.cache[fresh];
    for (const [k, v] of Object.entries(saved)) {
      if (v) require.cache[k] = v;
      else delete require.cache[k];
    }
  }
  return out;
}

const RUN = { gamePid: 4100, related: [4100, 4101], gameFocused: true, fg: 4100, focusWin: null };
const ipc = (ch, payload = {}) => ({ op: 'ipc', ch, payload });
const set = (w) => ({ op: 'set', w });
const SETTINGS = 'appdata/.xclient/mod-menu.json';

module.exports = {
  name: 'modMenu',
  module: 'modMenu.cjs',
  node: { run },
  cases(r, count) {
    const out = [];
    const add = (steps, world = {}, fixture = { 'appdata/.xclient/keep.txt': 'x' }) => out.push({ fn: 'run', args: ['$DIR', steps, world], fixture });
    const playing = (steps, world = {}, fixture) => add([{ op: 'started' }, { op: 'wait', ms: 10 }, ...steps], { ...RUN, ...world }, fixture);

    // Settings files of every age and shape.
    for (const text of [
      '{}',
      JSON.stringify({ chat_keys: true, crystal: true, fps: true, armor: 'yes', menuKeycode: 3613 }),
      JSON.stringify({
        vanillaDefaults: 1, chat_keys: true, crystal: true, fps: true, keystrokes: true, menuKeycode: 0, armorX: 12.6, fpsY: '3', hudScale: 9, hudBgOpacity: -2,
        fpsScale: 0.1, armorOpacity: 7, compassOpacity: null, tipPos: { coords: { x: 1.4, y: 2.6 }, ping: { x: 1 }, crosshair: { x: 5, y: 5 }, reach: { x: 9, y: 9 }, potions: { x: 3.7, y: 4.2 } },
        coordsX: 100.5, coordsY: 50, crosshairPrefs: { style: 'DOT', color: ' #ABC ', size: '30', gap: '', thickness: 99, outline: 0, dot: 'true', showInF5: false },
        hudProfiles: [{ id: 'a', name: 'A very long profile name that is over thirty two chars', toggles: { fps: true } }, { id: 2, name: 'x' }, null, { id: 'b', name: 'B', toggles: 'x' }],
        activeHudProfileId: 'b', gameFontId: 'inter', motionBlur: true, motionBlurStrength: 40, slowSwingSpeed: -3, fullbrightStrength: 7.5,
        crystalColor: '#F0A', crystalSound: ' VANILLA ', crystalSoundFile: 'pop.ogg', extraModSetting: { keep: true },
      }),
      JSON.stringify({ vanillaDefaults: 1, crosshair: { style: 'box', color: '#12345g' }, hudProfiles: [{ id: 3 }], crystalSound: 'loud', crystalColor: 5 }),
      JSON.stringify({ vanillaDefaults: 2, hudProfiles: [] }),
      '[1,2]',
      '7',
      'null',
      '{"fps": true,',
    ]) {
      add([{ op: 'ipc', ch: 'mod-menu-request-state' }, ipc('mod-menu-toggle-live', { id: 'compass', enabled: true }), ipc('mod-menu-get-crosshair')], {}, { [SETTINGS]: text, 'appdata/.xclient/keep.txt': 'x' });
    }
    // init's delayed push and the launcher strip.
    add([{ op: 'wait', ms: 400 }, ipc('mod-menu-request-hud')], { mains: 2, fontId: 'inter', lastServer: 'mc.x' });
    add([{ op: 'wait', ms: 400 }], { mains: 0, fontThrows: true });

    // The game starts, focus comes and goes, the game closes.
    playing([{ op: 'wait', ms: 800 }, set({ gameFocused: false, fg: 999 }), { op: 'wait', ms: 1600 }, set({ gameFocused: true, fg: 4101 }), { op: 'wait', ms: 11000 }, { op: 'closed' }, { op: 'wait', ms: 2000 }]);
    playing([ipc('mod-menu-toggle-live', { id: 'fps', enabled: true }), ipc('mod-menu-toggle-live', { id: 'keystrokes', enabled: true }), { op: 'wait', ms: 900 }, { op: 'closed' }], { gameRect: { x: 1930, y: 10, width: 1600, height: 900 }, displays: [{ bounds: { x: 0, y: 0, width: 1920, height: 1080 }, workArea: { x: 0, y: 0, width: 1920, height: 1040 } }, { bounds: { x: 1920, y: 0, width: 2560, height: 1440 }, workArea: { x: 1920, y: 0, width: 2560, height: 1400 } }] });
    playing([{ op: 'wait', ms: 800 }], { gamePid: null });
    playing([{ op: 'wait', ms: 800 }], { focusThrows: true });
    playing([{ op: 'wait', ms: 800 }, set({ fgThrows: true }), { op: 'wait', ms: 800 }], { related: [] });
    playing([{ op: 'wait', ms: 800 }], { noPrimary: true, gameRect: { x: 0, y: 0, width: 20, height: 20 } });
    // The menu: hotkey, launcher focused, debounce, Fabric HUD, fallback shortcuts.
    playing([{ op: 'key', code: 54 }, { op: 'keyup', code: 54 }, { op: 'wait', ms: 300 }, { op: 'key', code: 54 }, { op: 'keyup', code: 54 }, { op: 'wait', ms: 500 }]);
    playing([{ op: 'key', code: 54 }, { op: 'key', code: 54 }, { op: 'keyup', code: 54 }, { op: 'key', code: 54 }, { op: 'wait', ms: 200 }]);
    playing([set({ focusWin: 1 }), { op: 'key', code: 54 }, { op: 'wait', ms: 100 }, set({ focusWin: null, fg: 999 }), { op: 'keyup', code: 54 }, { op: 'wait', ms: 30 }, { op: 'key', code: 54 }, { op: 'wait', ms: 100 }]);
    playing([set({ fg: 77 }), { op: 'wait', ms: 30 }, { op: 'key', code: 54 }, { op: 'wait', ms: 100 }], { gameFocused: true });
    playing([{ op: 'context', opts: { mcVersion: '26.2', loader: 'fabric', fabricHud: true } }, { op: 'key', code: 54 }, { op: 'shortcut', i: 0 }, { op: 'wait', ms: 100 }, { op: 'shortcut', i: 1 }, { op: 'wait', ms: 100 }]);
    playing([{ op: 'shortcut', i: 1 }, { op: 'wait', ms: 300 }, { op: 'toggle' }, { op: 'wait', ms: 300 }, { op: 'show' }, { op: 'hide', opts: { lostFocus: true } }]);
    playing([{ op: 'show' }, { op: 'wait', ms: 50 }, set({ gameFocused: false, fg: 1 }), { op: 'wait', ms: 1500 }], { escapeOk: false });
    playing([{ op: 'show' }, set({ gamePid: null }), { op: 'hide' }], { escapeThrows: true });
    add([{ op: 'show' }, { op: 'toggle' }, { op: 'key', code: 54 }, { op: 'context', opts: { mcVersion: '1.21.4', loader: 'fabric' } }, { op: 'context', opts: {} }], { fabricSupported: true });
    playing([{ op: 'context', opts: { mcVersion: '1.21.4', loader: 'quilt' } }, { op: 'context', opts: { fabricHud: false } }], { fabricSupported: true });
    playing([{ op: 'key', code: 54 }], { noHook: true });
    playing([{ op: 'key', code: 54 }, { op: 'closed' }, { op: 'started' }, { op: 'key', code: 54 }], { hookThrows: true });
    // A second game launch: the hook's listeners must not double up.
    playing([ipc('mod-menu-toggle-live', { id: 'keystrokes', enabled: true }), { op: 'closed' }, { op: 'started' }, { op: 'wait', ms: 10 }, { op: 'mouse', button: 1 }, { op: 'mouse', button: 1 }, ipc('mod-menu-request-hud'), { op: 'wait', ms: 120 }]);
    // Rebinding.
    playing([
      { op: 'show' },
      ipc('mod-menu-apply-rebind', { keycode: 30 }),
      ipc('mod-menu-begin-rebind'),
      { op: 'key', code: 1 },
      ipc('mod-menu-begin-rebind'),
      { op: 'key', code: 3613 },
      ipc('mod-menu-begin-rebind'),
      ipc('mod-menu-apply-rebind', { keycode: 0, code: 'KeyQ' }),
      ipc('mod-menu-begin-rebind'),
      ipc('mod-menu-apply-rebind', { code: 'Digit0' }),
      ipc('mod-menu-begin-rebind'),
      ipc('mod-menu-apply-rebind', { code: 'F11' }),
      ipc('mod-menu-begin-rebind'),
      ipc('mod-menu-apply-rebind', { code: 'Numpad1' }),
      ipc('mod-menu-apply-rebind', { keycode: -4 }),
      ipc('mod-menu-apply-rebind', { keycode: 1 }),
      ipc('mod-menu-begin-rebind'),
      ipc('mod-menu-apply-rebind', { keycode: '3.5' }),
      ipc('mod-menu-cancel-rebind'),
      ipc('mod-menu-begin-rebind'),
      { op: 'hide' },
      { op: 'file', text: { menuKeycode: 29, adjusting: false } },
      { op: 'wait', ms: 400 },
    ]);
    add([ipc('mod-menu-begin-rebind'), ipc('mod-menu-apply-rebind', { code: 'ArrowUp' }), ipc('mod-menu-begin-rebind'), ipc('mod-menu-apply-rebind', { keycode: 1 })], { noHook: true });
    for (const code of [54, 42, 3613, 3640, 57416, 11, 2, 30, 82, 61007, 3675, 59, 999, 0]) out.push({ fn: 'run', args: ['$DIR', [{ op: 'keyLabel', code }], {}], fixture: { 'appdata/.xclient/keep.txt': 'x' } });
    add([{ op: 'keyLabel', code: 54 }, { op: 'keyLabel', code: 30 }], { noHook: true });
    // Live toggles, add-ons, crosshair.
    const toggles = [];
    for (const id of ['fps', 'armor', 'keystrokes', 'ping', 'always_day', 'always_night', 'crosshair', 'media_player', 'nope', '']) {
      toggles.push(ipc('mod-menu-toggle-live', { id, enabled: true }), ipc('mod-menu-toggle-live', { id, enabled: id === 'always_day' ? 1 : false }));
    }
    add([{ op: 'show' }, ...toggles]);
    playing([{ op: 'show' }, ...toggles], { armor: { data: { helmet: 'iron', boots: null, updatedAt: 5 } }, fpsBridge: { data: { fps: 143.6 } } });
    playing([ipc('mod-menu-add-addon', { id: 'live:fps' }), ipc('mod-menu-add-addon', { id: 'live:armor' }), ipc('mod-menu-add-addon', { id: 'live:keystrokes' }), ipc('mod-menu-add-addon', { id: 'live:ping' }), ipc('mod-menu-add-addon', { id: 'live:clock' }), ipc('mod-menu-add-addon', { id: 'sodium' }), { op: 'wait', ms: 400 }]);
    add([
      ipc('mod-menu-set-crosshair', { enabled: true }),
      ipc('mod-menu-set-crosshair', { prefs: { style: 'circle', size: 70, color: 'ACCENT' } }),
      ipc('mod-menu-set-crosshair', { enabled: false, prefs: { gap: -2 } }),
      ipc('mod-menu-set-crosshair', { color: '#00ff00', dot: true }),
      ipc('mod-menu-set-crosshair', { enabled: 'yes' }),
      ipc('mod-menu-set-crosshair', { prefs: [1] }),
      { op: 'crosshair', patch: { thickness: 5.5 } },
      { op: 'crosshair', patch: null },
      { op: 'crosshair', patch: 'xy' },
      ipc('mod-menu-get-crosshair'),
    ]);
    // Positions, scale, opacity, HUD profiles.
    playing([
      ipc('mod-menu-set-armor-pos', { x: 10.6, y: 'a' }),
      ipc('mod-menu-set-keystrokes-pos', { x: -3, y: 4 }),
      ipc('mod-menu-set-fps-pos', {}),
      ipc('mod-menu-set-tip-pos', { id: 'clock', x: 1.5, y: 2.5 }),
      ipc('mod-menu-set-tip-pos', { id: 'crosshair', x: 1, y: 2 }),
      ipc('mod-menu-set-tip-pos', { id: 'ping', x: '1', y: 2 }),
      ipc('mod-menu-get-hud-scale'),
      ipc('mod-menu-set-global-hud-scale', { scale: 1.75 }),
      ipc('mod-menu-set-hud-scale', { target: 'hud', scale: 0 }),
      ipc('mod-menu-set-hud-scale', { target: 'fps', scale: '1.3' }),
      ipc('mod-menu-set-hud-scale', { target: 'crosshair', scale: 2 }),
      ipc('mod-menu-set-hud-scale', { target: 'bogus', scale: 3 }),
      ipc('mod-menu-set-hud-scale', { scale: 0.2 }),
      ipc('mod-menu-set-hud-opacity', { target: 'compass', opacity: 'x' }),
      ipc('mod-menu-set-hud-opacity', { target: 'memory', opacity: 0.3 }),
      ipc('mod-menu-set-hud-opacity', { target: 'waypoints', opacity: 0.3 }),
      ipc('mod-menu-save-hud-profile'),
      { op: 'wait', ms: 5000 },
      ipc('mod-menu-toggle-live', { id: 'fps', enabled: true }),
      ipc('mod-menu-save-hud-profile'),
      ipc('mod-menu-load-hud-profile', { id: 'main' }),
      ipc('mod-menu-load-hud-profile', {}),
    ], {});
    // Adjust.
    playing([{ op: 'show' }, ipc('mod-menu-hud-adjust', { target: 'compass' }), ipc('mod-menu-hud-select', { target: 'fps' }), ipc('mod-menu-hud-select', { target: 'keystrokes' }), { op: 'key', code: 1 }, { op: 'file', text: { adjusting: true, compassX: 500, tipPos: { session: { x: 3, y: 4 } } } }, { op: 'wait', ms: 400 }, { op: 'file', text: { adjusting: false, compassX: 600 } }, { op: 'wait', ms: 400 }]);
    playing([ipc('mod-menu-armor-adjust'), ipc('mod-menu-armor-adjust-done'), ipc('mod-menu-armor-adjust-done'), ipc('mod-menu-hud-select', { target: 'fps' }), ipc('mod-menu-hud-adjust', { target: 'crosshair' }), { op: 'hide' }]);
    add([ipc('mod-menu-hud-adjust', { target: 'waypoints' }), ipc('mod-menu-hud-adjust', {})], { fabricSupported: true });
    playing([{ op: 'context', opts: { fabricHud: true } }, ipc('mod-menu-hud-adjust', { target: 'crosshair' }), ipc('mod-menu-hud-adjust', { target: 'clock' }), { op: 'closed' }]);
    // Fonts and shaders.
    playing([{ op: 'show' }, ipc('mod-menu-set-font', { id: 'inter' }), ipc('mod-menu-shaders'), ipc('mod-menu-set-shader', { name: 'A.zip' }), { op: 'hide' }, { op: 'wait', ms: 400 }, ipc('mod-menu-set-shader', {}), ipc('mod-menu-shader-options'), { op: 'wait', ms: 400 }, ipc('mod-menu-set-shader', { name: 'A.zip' }), { op: 'closed' }]);
    add([ipc('mod-menu-set-font', { id: 'x' }), ipc('mod-menu-shaders'), ipc('mod-menu-set-shader', { name: 'B' }), ipc('mod-menu-set-shader', {})], { fontResult: { ok: false }, shaderStateThrows: true, iris: false });
    add([ipc('mod-menu-set-font', { id: 'x' }), ipc('mod-menu-set-shader', { name: 'B' })], { applyFontThrows: true, setShaderThrows: true });
    add([ipc('mod-menu-set-shader', { name: 'B' })], { shaderResult: { ok: false, message: 'Iris missing' } });
    add([ipc('mod-menu-set-shader', { name: 'B' })], { iris: false });
    playing([ipc('mod-menu-set-shader', { name: 'A' }), set({ gameFocused: false, fg: 3 }), { op: 'wait', ms: 1600 }, { op: 'show' }, { op: 'hide' }, { op: 'wait', ms: 400 }], { irisVk: 0 });
    // Mods via the renderer.
    for (const world of [{}, { rendererReply: { ok: false, message: 'Locked' } }, { rendererReply: null }, { rendererReply: 'timeout' }, { mains: 0 }]) {
      add([ipc('mod-menu-toggle-mod', { id: 'sodium', enabled: true }), ipc('mod-menu-toggle-mod', { id: 3 })], world);
      playing([ipc('mod-menu-toggle-mod', { id: 'sodium', enabled: true })], world);
    }
    // Push state from the launcher.
    add([ipc('mod-menu-push-state', { mods: [{ id: 'a' }], gameRunning: true }), { op: 'wait', ms: 800 }, ipc('mod-menu-push-state', { mods: 'x', gameRunning: 'yes' }), ipc('mod-menu-push-state', { gameRunning: false }), { op: 'wait', ms: 800 }, ipc('mod-menu-push-state', { gameRunning: false })], RUN);
    // Keystrokes, CPS, FPS.
    playing([
      ipc('mod-menu-toggle-live', { id: 'keystrokes', enabled: true }),
      { op: 'key', code: 17 },
      { op: 'key', code: 17 },
      { op: 'key', code: 30 },
      { op: 'mouse', button: 1 },
      { op: 'wait', ms: 400 },
      { op: 'mouse', button: 2 },
      { op: 'mouse', button: '1' },
      { op: 'mouse', button: 3 },
      { op: 'wait', ms: 700 },
      { op: 'keyup', code: 17 },
      { op: 'keyup', code: 32 },
      set({ gameFocused: false, fg: 9 }),
      { op: 'wait', ms: 11000 },
    ]);
    playing([ipc('mod-menu-toggle-live', { id: 'fps', enabled: true }), { op: 'fps', value: 88 }, set({ fpsBridge: { data: { fps: 61.5 } } }), { op: 'fps', value: 90 }, { op: 'wait', ms: 400 }, set({ fpsBridge: { stale: true, data: { fps: 1 } } }), { op: 'wait', ms: 800 }, { op: 'fps', value: 70 }, set({ gameFocused: false, fg: 1 }), { op: 'wait', ms: 11000 }]);
    playing([ipc('mod-menu-toggle-live', { id: 'armor', enabled: true }), set({ armor: { stale: true, age: 9000 } }), { op: 'wait', ms: 400 }, set({ armor: { data: { chestplate: 'diamond' } } }), { op: 'wait', ms: 400 }, set({ armor: { stale: true, age: 9000 } }), { op: 'wait', ms: 400 }, set({ armor: { stale: true, age: 100 } }), { op: 'wait', ms: 400 }]);
    // Fabric writing the shared file while the game runs.
    playing([
      { op: 'show' },
      { op: 'file', text: { fps: true, motionBlurStrength: 3.6, slowSwingSpeed: 30, fullbrightStrength: 0, crosshairPrefs: { style: 'dot' }, menuKeycode: 3640, crystalColor: '#abc', crystalSound: 'custom', crystalSoundFile: 'a.ogg', hudScale: 1.5, armorX: 77, tipPos: { potions: { x: 5, y: 6 } } } },
      { op: 'wait', ms: 400 },
      ipc('mod-menu-toggle-live', { id: 'clock', enabled: true }),
      ipc('mod-menu-set-fps-pos', { x: 1, y: 1 }),
      { op: 'file', text: { fps: false, hudScale: 0.75 } },
      ipc('mod-menu-load-hud-profile', { id: 'main' }),
      { op: 'file', text: '[]' },
      { op: 'wait', ms: 400 },
      { op: 'file', text: 'garbage' },
      { op: 'wait', ms: 400 },
      { op: 'closed' },
    ]);
    // Windows closed from outside, appearance, servers, resolve, dispose.
    playing([{ op: 'show' }, { op: 'close', w: 3 }, ipc('mod-menu-toggle-live', { id: 'fps', enabled: true }), { op: 'close', w: 4 }, { op: 'wait', ms: 800 }, { op: 'appearance' }, { op: 'show' }, { op: 'appearance' }], { military: true });
    add([{ op: 'appearance' }, { op: 'server', address: ' Mc.X ' }, { op: 'server', address: null }, { op: 'resolve' }, { op: 'dispose' }, { op: 'dispose' }], { appearanceThrows: true });
    playing([ipc('mod-menu-toggle-live', { id: 'ping', enabled: true }), { op: 'server', address: 'a.b' }, { op: 'resolve' }, set({ gameRect: { x: 2000, y: 100, width: 800, height: 600 } }), { op: 'resolve' }, { op: 'resolve' }, { op: 'dispose' }], { serversThrow: true, displays: [{ bounds: { x: 0, y: 0, width: 1920, height: 1080 } }, { bounds: { x: 1920, y: 0, width: 1920, height: 1080 }, workArea: { x: 1920, y: 0, width: 1920, height: 1000 } }] });
    add([ipc('mod-menu-hide'), ipc('mod-menu-nope')]);
    // Edges the planted bugs found uncovered.
    add([
      ipc('mod-menu-set-hud-opacity', { target: 'compass', opacity: 'x' }),
      ipc('mod-menu-set-hud-opacity', { target: 'hud', opacity: 'x' }),
      ipc('mod-menu-set-hud-scale', { target: 'compass', scale: 'x' }),
      ipc('mod-menu-set-tip-pos', { id: 'potions', x: 3.7, y: 4.2 }),
      ipc('mod-menu-set-crosshair', { prefs: { size: '  ' } }),
      ipc('mod-menu-get-crosshair'),
      ipc('mod-menu-get-hud-scale'),
      ipc('mod-menu-request-state'),
    ]);
    add([ipc('mod-menu-toggle-live', { id: 'always_night', enabled: true }), ipc('mod-menu-toggle-live', { id: 'always_day', enabled: true }), ipc('mod-menu-request-state')]);
    // Keys held when the menu takes focus stay out of the HUD.
    playing([ipc('mod-menu-toggle-live', { id: 'keystrokes', enabled: true }), { op: 'key', code: 17 }, { op: 'mouse', button: 1 }, { op: 'show' }, set({ gameFocused: false, fg: 999 }), { op: 'wait', ms: 800 }, ipc('mod-menu-request-hud'), { op: 'wait', ms: 120 }]);
    // The Fabric HUD owns the widgets.
    playing([ipc('mod-menu-toggle-live', { id: 'fps', enabled: true }), { op: 'wait', ms: 400 }, { op: 'context', opts: { fabricHud: true } }, ipc('mod-menu-toggle-live', { id: 'clock', enabled: true }), ipc('mod-menu-request-hud'), { op: 'wait', ms: 400 }]);
    // A failed pause must not be undone later.
    playing([{ op: 'show' }, { op: 'wait', ms: 50 }, { op: 'hide' }, { op: 'wait', ms: 400 }], { escapeOk: false });
    playing([{ op: 'show' }, { op: 'wait', ms: 50 }, { op: 'hide' }, { op: 'wait', ms: 400 }], { escapeThrows: true });
    // Key repeat on the held hotkey.
    playing([{ op: 'key', code: 54 }, { op: 'wait', ms: 400 }, { op: 'key', code: 54 }, { op: 'wait', ms: 400 }, { op: 'keyup', code: 54 }, { op: 'key', code: 54 }, { op: 'wait', ms: 400 }]);

    // Random sessions.
    const ops = () =>
      r.pick([
        { op: 'started' },
        { op: 'closed' },
        { op: 'show' },
        { op: 'hide' },
        { op: 'toggle' },
        { op: 'wait', ms: r.pick([50, 300, 750, 1600]) },
        { op: 'key', code: r.pick([54, 17, 1, 30]) },
        { op: 'keyup', code: r.pick([54, 17]) },
        { op: 'mouse', button: r.pick([1, 2]) },
        set(r.pick([{ gameFocused: false, fg: 5 }, { gameFocused: true, fg: 4100 }, { focusWin: 1 }, { focusWin: null }])),
        ipc('mod-menu-toggle-live', { id: r.pick(['fps', 'armor', 'keystrokes', 'clock', 'crosshair']), enabled: r.chance(0.6) }),
        ipc(r.pick(['mod-menu-hud-adjust', 'mod-menu-armor-adjust-done', 'mod-menu-begin-rebind', 'mod-menu-save-hud-profile', 'mod-menu-request-state']), { target: 'fps' }),
        ipc('mod-menu-set-hud-scale', { target: r.pick(['fps', 'hud']), scale: r.pick([0.5, 1.2, 3]) }),
        { op: 'file', text: { fps: r.chance(0.5), adjusting: r.chance(0.5), hudScale: r.pick([1, 1.5]) } },
      ]);
    for (let i = 0; i < Math.max(25, Math.floor(count / 15)); i++) {
      add(Array.from({ length: r.int(4, 12) }, ops), { ...RUN, fabricSupported: r.chance(0.3) });
    }
    return out;
  },
};
