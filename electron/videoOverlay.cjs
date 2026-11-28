/**
 * Video HUD: a small player over Minecraft (YouTube or a direct video URL).
 *
 * Two ways to show it:
 *  - Mod mode (X Client Video mod connected, Minecraft 1.21.11): the same player page renders
 *    off-screen and its frames stream to the mod, which draws them inside the game and sends
 *    the mouse/keyboard back. No window juggling, so it moves and plays smoothly.
 *  - Window mode (everything else): an always-on-top window that clicks straight through until
 *    the cursor is free (chat / inventory open) and hovers it.
 */
const fs = require('fs');
const path = require('path');
const { BrowserWindow, screen, session } = require('electron');
const bridge = require('./videoModBridge.cjs');

const PARTITION = 'persist:xclient-video';
const MIN_WIDTH = 240;
const DEFAULT_WIDTH = 480;
const MARGIN = 16;
const SLIDE_MS = 300;

let appRef = null;
let win = null;
let pendingUrl = null;
let sessionReady = false;
let sliding = false;
/** True while `win` is the off-screen player feeding the mod. */
let modMode = false;
/** Game framebuffer size (px) and its DPI scale, as reported by the mod. */
let game = null;
/** Player layout in mod mode: CSS px relative to the game window's top-left. */
let modBounds = null;

function prefsPath() {
  return path.join(appRef.getPath('appData'), '.xclient', 'video-overlay.json');
}

function loadSavedBounds() {
  try {
    const b = JSON.parse(fs.readFileSync(prefsPath(), 'utf8'));
    if ([b.x, b.y, b.width, b.height].every((n) => Number.isFinite(n))) return b;
  } catch {
    /* none saved yet */
  }
  return null;
}

function saveBounds(b) {
  try {
    fs.writeFileSync(prefsPath(), JSON.stringify(b));
  } catch {
    /* ignore */
  }
}

function accentColor() {
  try {
    return require('./appearance.cjs').loadAppearance(appRef).accentColor;
  } catch {
    return null;
  }
}

function modMenu() {
  return require('./modMenu.cjs');
}

/** YouTube refuses to embed into pages with no referrer (file://), so give it one. */
function prepareSession() {
  if (sessionReady) return;
  sessionReady = true;
  const ses = session.fromPartition(PARTITION);
  ses.webRequest.onBeforeSendHeaders(
    { urls: ['*://*.youtube.com/*', '*://*.youtube-nocookie.com/*', '*://*.googlevideo.com/*', '*://*.ytimg.com/*'] },
    (details, callback) => {
      const headers = { ...details.requestHeaders };
      if (!headers.Referer && !headers.referer) headers.Referer = 'https://xclient.app/';
      callback({ requestHeaders: headers });
    },
  );
}

function clampToDisplay(b) {
  const display = screen.getDisplayMatching({
    x: Math.round(b.x),
    y: Math.round(b.y),
    width: Math.max(1, Math.round(b.width)),
    height: Math.max(1, Math.round(b.height)),
  }).bounds;
  const width = Math.round(Math.max(MIN_WIDTH, Math.min(b.width, display.width * 0.9)));
  const height = Math.round((width * 9) / 16);
  const x = Math.round(Math.min(Math.max(b.x, display.x), display.x + display.width - width));
  const y = Math.round(Math.min(Math.max(b.y, display.y), display.y + display.height - height));
  return { x, y, width, height };
}

async function initialBounds() {
  const saved = loadSavedBounds();
  if (saved) return clampToDisplay(saved);
  let display;
  try {
    display = await modMenu().resolveGameDisplayBounds();
  } catch {
    display = screen.getPrimaryDisplay().bounds;
  }
  const width = DEFAULT_WIDTH;
  const height = Math.round((width * 9) / 16);
  // Top-right of the game's screen.
  return { x: display.x + display.width - width - MARGIN, y: display.y + MARGIN, width, height };
}

async function ensureWindow() {
  if (win && !win.isDestroyed()) return win;
  prepareSession();
  const bounds = await initialBounds();
  win = new BrowserWindow({
    ...bounds,
    frame: false,
    thickFrame: false,
    transparent: true,
    resizable: false,
    movable: false,
    maximizable: false,
    minimizable: false,
    fullscreenable: false,
    skipTaskbar: true,
    hasShadow: false,
    // Never steal focus from Minecraft (except briefly while typing a new URL).
    focusable: false,
    show: false,
    backgroundColor: '#00000000',
    webPreferences: {
      preload: path.join(__dirname, 'videoOverlayPreload.cjs'),
      partition: PARTITION,
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      backgroundThrottling: false,
      autoplayPolicy: 'no-user-gesture-required',
    },
  });
  win.setIgnoreMouseEvents(true, { forward: true });
  try {
    modMenu().assertOverlayTopmost(win);
  } catch {
    win.setAlwaysOnTop(true, 'screen-saver');
  }
  win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  win.webContents.on('will-navigate', (e) => e.preventDefault());
  win.on('closed', () => {
    stopWatchingCursor();
    typing = false;
    win = null;
    sliding = false;
  });
  win.webContents.on('did-finish-load', () => {
    if (pendingUrl && win && !win.isDestroyed()) {
      win.webContents.send('video-ov-load', { url: pendingUrl, accent: accentColor() });
      pendingUrl = null;
    }
    win?.showInactive();
  });
  await win.loadFile(path.join(__dirname, 'overlay', 'video.html'));
  return win;
}

async function play(url) {
  let clean = String(url || '').trim();
  // Accept links pasted without a scheme, e.g. "youtube.com/watch?v=…" or "youtu.be/…".
  if (clean && !/^[a-z][a-z\d+.-]*:/i.test(clean) && /^[\w-]+(\.[\w-]+)+/.test(clean)) {
    clean = `https://${clean.replace(/^\/+/, '')}`;
  }
  if (!/^https?:\/\/[^\s]+$/i.test(clean)) {
    return { ok: false, message: 'Paste a full video link (https://…).' };
  }
  // Mid slide-out: drop that window now, or the new video would load into it and vanish.
  if (sliding && win && !win.isDestroyed()) {
    win.destroy();
    win = null;
    sliding = false;
  }
  const existing = win && !win.isDestroyed();
  if (!existing && bridge.isConnected() && game) {
    await openModPlayer(clean);
    return { ok: true, message: 'Playing in Minecraft (top right). Open chat and hover it for controls.' };
  }
  if (existing) {
    win.webContents.send('video-ov-load', { url: clean, accent: accentColor() });
    if (modMode) bridge.send({ t: 'show', ...toModLayout(modBounds) });
    else win.showInactive();
  } else {
    pendingUrl = clean;
    await ensureWindow();
  }
  return { ok: true, message: 'Playing in the video HUD (top right). Open chat and hover it for controls.' };
}

function stop() {
  if (win && !win.isDestroyed()) win.destroy();
  if (modMode) bridge.send({ t: 'hide' });
  win = null;
  return { ok: true, message: 'Video HUD closed.' };
}

/** Slide out through whichever screen edge the player is closest to, then close. */
function dismiss() {
  if (!win || win.isDestroyed() || sliding) return;
  if (modMode) {
    dismissMod();
    return;
  }
  if (typing) setTyping(win, false);
  sliding = true;
  win.webContents.send('video-ov-sliding');
  win.setIgnoreMouseEvents(true, { forward: false });
  const start = win.getBounds();
  const d = screen.getDisplayMatching(start).bounds;
  const gaps = [
    { dx: -(start.x + start.width - d.x), dy: 0, gap: start.x - d.x },
    { dx: d.x + d.width - start.x, dy: 0, gap: d.x + d.width - (start.x + start.width) },
    { dx: 0, dy: -(start.y + start.height - d.y), gap: start.y - d.y },
    { dx: 0, dy: d.y + d.height - start.y, gap: d.y + d.height - (start.y + start.height) },
  ];
  const edge = gaps.reduce((a, b) => (b.gap < a.gap ? b : a));
  const t0 = Date.now();
  const target = win;
  const tick = setInterval(() => {
    if (!target || target.isDestroyed()) {
      clearInterval(tick);
      return;
    }
    const p = Math.min(1, (Date.now() - t0) / SLIDE_MS);
    const e = p * p; // ease in: starts gently, leaves quickly
    target.setBounds({
      x: Math.round(start.x + edge.dx * e),
      y: Math.round(start.y + edge.dy * e),
      width: start.width,
      height: start.height,
    });
    if (p >= 1) {
      clearInterval(tick);
      target.destroy();
    }
  }, 16);
}

/** Take keyboard focus while a link is being typed, then hand it straight back to Minecraft. */
let typing = false;
function setTyping(w, on) {
  if (on === typing) return;
  typing = on;
  if (modMode) {
    // The mod opens a screen that sends its keys here; the game keeps window focus.
    bridge.send({ t: 'typing', on });
    if (on && !w.isDestroyed()) w.webContents.focus();
    return;
  }
  if (on) {
    w.setFocusable(true);
    w.focus();
    w.webContents.focus();
    return;
  }
  if (!w.isDestroyed()) {
    w.setFocusable(false);
    w.blur();
  }
  try {
    const pid = require('./launchGame.cjs').getGamePid?.();
    if (pid) require('./winInput.cjs').focusProcess(pid).catch(() => {});
  } catch {
    /* game not running */
  }
}

/**
 * Chromium misses mouseleave when Minecraft re-grabs the cursor (closing chat) or the
 * cursor jumps off quickly, which left the controls stuck on. Check the real cursor.
 */
let cursorTimer = null;
function watchCursor(w) {
  stopWatchingCursor();
  cursorTimer = setInterval(() => {
    if (!w || w.isDestroyed()) {
      stopWatchingCursor();
      return;
    }
    const p = screen.getCursorScreenPoint();
    const b = w.getBounds();
    const inside = p.x >= b.x && p.x < b.x + b.width && p.y >= b.y && p.y < b.y + b.height;
    if (!inside) {
      stopWatchingCursor();
      w.webContents.send('video-ov-leave');
    }
  }, 150);
}
function stopWatchingCursor() {
  if (cursorTimer) clearInterval(cursorTimer);
  cursorTimer = null;
}

// ---------------------------------------------------------------- mod mode

function modPrefsPath() {
  return path.join(appRef.getPath('appData'), '.xclient', 'video-mod.json');
}

/** The game window in CSS px (the player page's own units). */
function gameArea() {
  const scale = game?.scale > 0 ? game.scale : 1;
  return { width: (game?.w || 1920) / scale, height: (game?.h || 1080) / scale, scale };
}

function clampMod(b) {
  const area = gameArea();
  const maxWidth = Math.max(MIN_WIDTH, area.width * 0.9);
  const width = Math.round(Math.max(MIN_WIDTH, Math.min(b.width, maxWidth)));
  const height = Math.round((width * 9) / 16);
  const x = Math.round(Math.min(Math.max(b.x, 0), Math.max(0, area.width - width)));
  const y = Math.round(Math.min(Math.max(b.y, 0), Math.max(0, area.height - height)));
  return { x, y, width, height };
}

function initialModBounds() {
  try {
    const b = JSON.parse(fs.readFileSync(modPrefsPath(), 'utf8'));
    if ([b.x, b.y, b.width].every((n) => Number.isFinite(n))) return clampMod(b);
  } catch {
    /* none saved yet */
  }
  const area = gameArea();
  // Top-right of the game, like the window player.
  return clampMod({ x: area.width - DEFAULT_WIDTH - MARGIN, y: MARGIN, width: DEFAULT_WIDTH });
}

/** Layout for the mod in CSS px, plus the CSS px -> game pixel scale (26.3 can't read it from GLFW any more). */
function toModLayout(b) {
  return { x: b.x, y: b.y, w: b.width, h: b.height, s: gameArea().scale };
}

/** Where the page sits "on screen": drag math in video.html uses it like window.screenX/Y. */
function sendOrigin() {
  if (win && !win.isDestroyed()) win.webContents.send('video-ov-origin', { x: modBounds.x, y: modBounds.y });
}

function setModBounds(b, save = true) {
  const next = clampMod({ x: b.x, y: b.y, width: b.width });
  const resized = !modBounds || next.width !== modBounds.width || next.height !== modBounds.height;
  modBounds = next;
  if (win && !win.isDestroyed() && resized) win.setSize(next.width, next.height);
  bridge.send({ t: 'bounds', ...toModLayout(next) });
  sendOrigin();
  if (save) {
    try {
      fs.writeFileSync(modPrefsPath(), JSON.stringify(next));
    } catch {
      /* ignore */
    }
  }
}

async function openModPlayer(url) {
  prepareSession();
  modBounds = initialModBounds();
  modMode = true;
  const area = gameArea();
  win = new BrowserWindow({
    width: modBounds.width,
    height: modBounds.height,
    show: false,
    frame: false,
    transparent: true,
    skipTaskbar: true,
    backgroundColor: '#00000000',
    webPreferences: {
      preload: path.join(__dirname, 'videoOverlayPreload.cjs'),
      partition: PARTITION,
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      backgroundThrottling: false,
      autoplayPolicy: 'no-user-gesture-required',
      // Render at the game's DPI so text and video stay sharp in-game.
      offscreen: { useSharedTexture: false, deviceScaleFactor: Math.min(2, area.scale) },
    },
  });
  const target = win;
  target.webContents.setFrameRate(60);
  target.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  target.webContents.on('will-navigate', (e) => e.preventDefault());
  target.webContents.on('paint', (_e, dirty, image) => {
    if (target !== win || !bridge.isConnected()) return;
    const size = image.getSize();
    const bitmap = image.toBitmap();
    if (!size.width || !size.height || !bitmap.length) return;
    // `size` and `dirty` are in DIPs; the bitmap is in device pixels.
    const sf = Math.sqrt(bitmap.length / 4 / (size.width * size.height)) || 1;
    const fullW = Math.round(size.width * sf);
    const fullH = Math.round(bitmap.length / 4 / fullW);
    const x0 = Math.floor(dirty.x * sf);
    const y0 = Math.floor(dirty.y * sf);
    bridge.sendFrame(bitmap, fullW, fullH, {
      x: x0,
      y: y0,
      width: Math.ceil((dirty.x + dirty.width) * sf) - x0,
      height: Math.ceil((dirty.y + dirty.height) * sf) - y0,
    });
  });
  target.on('closed', () => {
    if (win === target) {
      win = null;
      modMode = false;
      sliding = false;
      typing = false;
      bridge.send({ t: 'hide' });
    }
  });
  target.webContents.on('did-finish-load', () => {
    if (target.isDestroyed()) return;
    sendOrigin();
    target.webContents.send('video-ov-load', { url, accent: accentColor() });
    bridge.needsFullFrame();
    target.webContents.invalidate();
    bridge.send({ t: 'show', ...toModLayout(modBounds) });
  });
  await target.loadFile(path.join(__dirname, 'overlay', 'video.html'));
}

/** Slide out through the nearest edge of the game window (the mod animates it), then close. */
function dismissMod() {
  if (typing) setTyping(win, false);
  sliding = true;
  win.webContents.send('video-ov-sliding');
  const area = gameArea();
  const b = modBounds;
  const gaps = [
    { dx: -(b.x + b.width), dy: 0, gap: b.x },
    { dx: area.width - b.x, dy: 0, gap: area.width - (b.x + b.width) },
    { dx: 0, dy: -(b.y + b.height), gap: b.y },
    { dx: 0, dy: area.height - b.y, gap: area.height - (b.y + b.height) },
  ];
  const edge = gaps.reduce((a, c) => (c.gap < a.gap ? c : a));
  bridge.send({ t: 'slide', dx: edge.dx, dy: edge.dy, ms: SLIDE_MS });
  const target = win;
  setTimeout(() => {
    if (!target.isDestroyed()) target.destroy();
  }, SLIDE_MS);
}

const MODIFIER_NAMES = new Set(['shift', 'control', 'alt', 'meta']);

function onModMessage(msg) {
  if (msg.t === 'size') {
    // The HUD's Media Player sends scale 0 on 26.3 (no GLFW in the game): use the display's own scale.
    let scale = Number(msg.scale);
    if (!(scale > 0)) {
      try {
        scale = screen.getPrimaryDisplay().scaleFactor || 1;
      } catch {
        scale = 1;
      }
    }
    game = { w: Number(msg.w) || 0, h: Number(msg.h) || 0, scale };
    if (modMode && modBounds) setModBounds(modBounds, false);
    return;
  }
  // Media Player in the HUD menu: play / stop from inside the game, answered with a status line.
  if (msg.t === 'play') {
    void play(msg.url)
      .then((r) => bridge.send({ t: 'status', message: r?.message || '' }))
      .catch((err) => bridge.send({ t: 'status', message: err instanceof Error ? err.message : 'Could not play that link' }));
    return;
  }
  if (msg.t === 'stop') {
    if (win && !win.isDestroyed()) dismiss();
    else stop();
    bridge.send({ t: 'status', message: 'Stopped.' });
    return;
  }
  if (!modMode || !win || win.isDestroyed() || sliding) return;
  const wc = win.webContents;
  const scale = gameArea().scale;
  // Game framebuffer px → page CSS px (global = relative to the game, like screenX).
  const point = () => {
    const globalX = Number(msg.x) / scale;
    const globalY = Number(msg.y) / scale;
    return { x: Math.round(globalX - modBounds.x), y: Math.round(globalY - modBounds.y), globalX, globalY };
  };
  switch (msg.t) {
    case 'mouse': {
      const type = msg.kind === 'down' ? 'mouseDown' : msg.kind === 'up' ? 'mouseUp' : 'mouseMove';
      const button = ['left', 'right', 'middle'].includes(msg.button) ? msg.button : 'left';
      wc.sendInputEvent({ type, ...point(), button, clickCount: type === 'mouseMove' ? 0 : 1 });
      break;
    }
    case 'wheel': {
      const dy = Number(msg.dy) || 0;
      wc.sendInputEvent({ type: 'mouseWheel', ...point(), deltaX: 0, deltaY: dy * 120, wheelTicksY: dy, canScroll: true });
      break;
    }
    case 'leave':
      wc.sendInputEvent({ type: 'mouseLeave', x: -1, y: -1 });
      wc.send('video-ov-leave');
      break;
    case 'key': {
      const modifiers = (Array.isArray(msg.modifiers) ? msg.modifiers : []).filter((m) => MODIFIER_NAMES.has(m));
      wc.sendInputEvent({ type: 'keyDown', keyCode: String(msg.key), modifiers });
      wc.sendInputEvent({ type: 'keyUp', keyCode: String(msg.key), modifiers });
      break;
    }
    case 'char':
      if (typeof msg.c === 'string' && msg.c) wc.sendInputEvent({ type: 'char', keyCode: msg.c });
      break;
    case 'paste':
      if (typeof msg.text === 'string' && msg.text) wc.insertText(msg.text.replace(/[\r\n]+/g, ' ').trim());
      break;
    case 'selectAll':
      wc.selectAll();
      break;
    case 'copy':
      wc.copy();
      break;
    case 'cut':
      wc.cut();
      break;
    case 'blur':
      // Clicked away from the player while typing: drop focus so the page ends typing itself.
      wc.executeJavaScript('document.activeElement && document.activeElement.blur()').catch(() => {});
      break;
    default:
      break;
  }
}

function register(app, ipcMain) {
  appRef = app;
  bridge.start(app);
  bridge.events.on('message', onModMessage);
  bridge.events.on('drain', () => {
    if (modMode && win && !win.isDestroyed()) win.webContents.invalidate();
  });
  bridge.events.on('disconnect', () => {
    game = null;
    // The game closed (or relogged): the in-game player goes with it.
    if (modMode && win && !win.isDestroyed()) win.destroy();
  });
  ipcMain.handle('video-overlay-play', (_e, payload = {}) => play(payload.url));
  ipcMain.handle('video-overlay-stop', () => stop());

  ipcMain.on('video-ov-interactive', (event, on) => {
    const w = BrowserWindow.fromWebContents(event.sender);
    if (!w || w.isDestroyed() || sliding || (modMode && w === win)) return;
    if (on) {
      w.setIgnoreMouseEvents(false);
      watchCursor(w);
    } else {
      w.setIgnoreMouseEvents(true, { forward: true });
      stopWatchingCursor();
    }
  });

  ipcMain.on('video-ov-bounds', (event, b = {}) => {
    const w = BrowserWindow.fromWebContents(event.sender);
    if (!w || w.isDestroyed() || sliding) return;
    if (![b.x, b.y, b.width].every((n) => Number.isFinite(n))) return;
    if (modMode && w === win) {
      setModBounds(b);
      return;
    }
    const next = clampToDisplay({ x: b.x, y: b.y, width: b.width, height: (b.width * 9) / 16 });
    w.setBounds(next);
    saveBounds(next);
  });

  ipcMain.on('video-ov-typing', (event, on) => {
    const w = BrowserWindow.fromWebContents(event.sender);
    if (!w || w.isDestroyed()) return;
    setTyping(w, Boolean(on));
  });

  ipcMain.on('video-ov-dismiss', () => dismiss());
}

module.exports = { register, play, stop };
