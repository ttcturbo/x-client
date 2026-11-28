/**
 * Minecraft screenshots gallery: lists %APPDATA%\.xclient\screenshots and serves the
 * images to the renderer through the private xcshot:// scheme (file:// is blocked there).
 */
const { protocol, net, shell, BrowserWindow } = require('electron');
const fs = require('fs');
const path = require('path');
const { pathToFileURL } = require('url');

const SCHEME = 'xcshot';
const IMAGE_RE = /\.(png|jpe?g|webp)$/i;
// Minecraft names shots like 2026-10-19_14.32.10.png (optionally _2, _3 … on collisions)
const MC_NAME_RE = /^(\d{4})-(\d{2})-(\d{2})_(\d{2})\.(\d{2})\.(\d{2})/;

let watcher = null;
let notifyTimer = null;

/** Must run before app ready. */
function registerScreenshotScheme() {
  protocol.registerSchemesAsPrivileged([
    { scheme: SCHEME, privileges: { standard: true, secure: true, supportFetchAPI: true } },
  ]);
}

function screenshotsDir(app) {
  const { ensureGameDirs, xClientDir } = require('./launchGame.cjs');
  const dir = path.join(ensureGameDirs(xClientDir(app)), 'screenshots');
  fs.mkdirSync(dir, { recursive: true });
  return dir;
}

/** Resolve a bare file name inside the screenshots folder; null for anything else. */
function resolveShot(app, name) {
  const base = path.basename(String(name || ''));
  if (!base || base !== name || !IMAGE_RE.test(base)) return null;
  const full = path.join(screenshotsDir(app), base);
  return fs.existsSync(full) ? full : null;
}

function takenAtFromName(name, fallback) {
  const m = MC_NAME_RE.exec(name);
  if (!m) return fallback;
  const [, y, mo, d, h, mi, s] = m.map(Number);
  const t = new Date(y, mo - 1, d, h, mi, s).getTime();
  return Number.isFinite(t) ? t : fallback;
}

function listScreenshots(app) {
  const dir = screenshotsDir(app);
  const shots = [];
  for (const name of fs.readdirSync(dir)) {
    if (!IMAGE_RE.test(name)) continue;
    try {
      const st = fs.statSync(path.join(dir, name));
      if (!st.isFile()) continue;
      shots.push({
        name,
        size: st.size,
        takenAt: takenAtFromName(name, st.mtimeMs),
        // mtime busts the image cache if a file is replaced under the same name
        url: `${SCHEME}://shot/${encodeURIComponent(name)}?v=${Math.round(st.mtimeMs)}`,
      });
    } catch {
      /* file vanished mid-scan */
    }
  }
  shots.sort((a, b) => b.takenAt - a.takenAt);
  return { dir, shots };
}

function watchScreenshots(app) {
  if (watcher) return;
  try {
    watcher = fs.watch(screenshotsDir(app), () => {
      clearTimeout(notifyTimer);
      // Minecraft writes the PNG in chunks, wait for it to settle
      notifyTimer = setTimeout(() => {
        for (const win of BrowserWindow.getAllWindows()) {
          if (!win.isDestroyed()) win.webContents.send('screenshots-changed');
        }
      }, 400);
    });
  } catch {
    watcher = null;
  }
}

/** Call after app ready. */
function registerScreenshots(app, ipcMain) {
  protocol.handle(SCHEME, (request) => {
    const name = decodeURIComponent(new URL(request.url).pathname.replace(/^\/+/, ''));
    const full = resolveShot(app, name);
    if (!full) return new Response('Not found', { status: 404 });
    return net.fetch(pathToFileURL(full).toString());
  });

  ipcMain.handle('screenshots-list', async () => {
    try {
      watchScreenshots(app);
      return { ok: true, ...listScreenshots(app) };
    } catch (err) {
      return { ok: false, dir: '', shots: [], message: err instanceof Error ? err.message : String(err) };
    }
  });

  ipcMain.handle('screenshots-open-folder', async () => {
    const error = await shell.openPath(screenshotsDir(app));
    return { ok: !error, message: error || 'Opened screenshots folder' };
  });

  ipcMain.handle('screenshots-open', async (_event, name) => {
    const full = resolveShot(app, name);
    if (!full) return { ok: false, message: 'Screenshot not found' };
    const error = await shell.openPath(full);
    return { ok: !error, message: error || `Opened ${name}` };
  });

  ipcMain.handle('screenshots-reveal', async (_event, name) => {
    const full = resolveShot(app, name);
    if (!full) return { ok: false, message: 'Screenshot not found' };
    shell.showItemInFolder(full);
    return { ok: true, message: `Showing ${name}` };
  });
}

function disposeScreenshots() {
  clearTimeout(notifyTimer);
  try {
    watcher?.close();
  } catch {
    /* ignore */
  }
  watcher = null;
}

module.exports = { registerScreenshotScheme, registerScreenshots, disposeScreenshots };
