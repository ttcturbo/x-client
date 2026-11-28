/**
 * Desktop and Start menu shortcuts for the portable X-Client.exe.
 *
 * Updates replace X-Client.exe in place, so a shortcut keeps opening the newest version.
 * Every time X Client starts it also checks the shortcuts it made: if the exe was moved,
 * renamed or a different copy is running, they are pointed at this exe again.
 */
const fs = require('fs');
const path = require('path');
const { shell } = require('electron');

const NAME = 'X Client.lnk';
const DESCRIPTION = 'X Client launcher';

function exePath(app) {
  if (process.platform !== 'win32' || !app.isPackaged) return '';
  return process.env.PORTABLE_EXECUTABLE_FILE || process.execPath;
}

function locations(app) {
  return {
    desktop: path.join(app.getPath('desktop'), NAME),
    startMenu: path.join(app.getPath('appData'), 'Microsoft', 'Windows', 'Start Menu', 'Programs', NAME),
  };
}

function readLink(file) {
  try {
    if (!fs.existsSync(file)) return null;
    return shell.readShortcutLink(file);
  } catch {
    return null;
  }
}

/** A shortcut X Client made (or any "X Client.lnk" that opens an X Client exe). */
function isOurs(link) {
  if (!link) return false;
  return link.description === DESCRIPTION || /x[-\s]?client[^\\/]*\.exe$/i.test(String(link.target || ''));
}

function log(app, line) {
  try {
    const file = path.join(app.getPath('appData'), '.xclient', 'logs', 'shortcuts.log');
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.appendFileSync(file, `[${new Date().toISOString()}] ${line}\n`);
  } catch {
    /* logging only */
  }
}

function samePath(a, b) {
  return path.resolve(String(a || '')).toLowerCase() === path.resolve(String(b || '')).toLowerCase();
}

function writeLink(file, exe) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  // 'replace' only works on a shortcut that already exists.
  return shell.writeShortcutLink(file, fs.existsSync(file) ? 'replace' : 'create', {
    target: exe,
    cwd: path.dirname(exe),
    description: DESCRIPTION,
    icon: exe,
    iconIndex: 0,
  });
}

function getState(app) {
  const exe = exePath(app);
  const where = locations(app);
  const out = { supported: Boolean(exe), exe };
  for (const [key, file] of Object.entries(where)) {
    const link = readLink(file);
    out[key] = Boolean(link && isOurs(link));
  }
  return out;
}

function setShortcut(app, which, on) {
  const exe = exePath(app);
  const file = locations(app)[which];
  if (!exe || !file) return getState(app);
  if (on) {
    if (!writeLink(file, exe)) throw new Error('Windows would not create the shortcut');
  } else {
    const link = readLink(file);
    if (link && isOurs(link)) fs.rmSync(file, { force: true });
  }
  return getState(app);
}

/** Point existing X Client shortcuts at the exe that is running now. */
function refreshShortcuts(app) {
  const exe = exePath(app);
  if (!exe) return [];
  const fixed = [];
  for (const [key, file] of Object.entries(locations(app))) {
    const link = readLink(file);
    if (!link || !isOurs(link)) continue;
    const ok = samePath(link.target, exe) && samePath(link.icon || exe, exe) && link.description === DESCRIPTION;
    if (ok) continue;
    try {
      const done = writeLink(file, exe);
      if (done) fixed.push(key);
      log(app, `${key} shortcut ${link.target} → ${exe} · ${done ? 'updated' : 'Windows refused'}`);
    } catch (err) {
      log(app, `${key} shortcut update failed · ${err instanceof Error ? err.message : err}`);
    }
  }
  return fixed;
}

function register(app, ipcMain) {
  ipcMain.handle('shortcuts-get', async () => getState(app));
  ipcMain.handle('shortcuts-set', async (_e, payload = {}) => {
    const which = payload?.which === 'startMenu' ? 'startMenu' : 'desktop';
    return setShortcut(app, which, Boolean(payload?.on));
  });
}

module.exports = { register, refreshShortcuts, getState, setShortcut };
