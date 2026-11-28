const { app, desktopCapturer, ipcMain, shell, BrowserWindow } = require('electron');
const fs = require('fs');
const path = require('path');

let registered = false;
let commandWatcher = null;
let lastCommandTs = 0;
let lastCommandMtime = 0;
/** Drop leftover start/toggle files from a previous session (or OneDrive mtime bumps). */
const MAX_COMMAND_AGE_MS = 8000;

function xclientDir() {
  return path.join(app.getPath('appData'), '.xclient');
}

function recordingsDir() {
  const dir = path.join(xclientDir(), 'recordings');
  fs.mkdirSync(dir, { recursive: true });
  return dir;
}

function commandPath() {
  return path.join(xclientDir(), 'recording-command.json');
}

function statePath() {
  return path.join(xclientDir(), 'recording-state.json');
}

function writeRecordingState(partial = {}) {
  try {
    const dir = xclientDir();
    fs.mkdirSync(dir, { recursive: true });
    let prev = {};
    try {
      if (fs.existsSync(statePath())) {
        prev = JSON.parse(fs.readFileSync(statePath(), 'utf8')) || {};
      }
    } catch {
      prev = {};
    }
    const next = {
      recording: Boolean(partial.recording ?? prev.recording),
      updatedAt: Date.now(),
      source: partial.source || prev.source || 'launcher',
    };
    fs.writeFileSync(statePath(), JSON.stringify(next, null, 2), 'utf8');
    return next;
  } catch {
    return { recording: false, updatedAt: Date.now() };
  }
}

function broadcastRecordingCommand(action, ts) {
  const payload = { action, ts: ts || Date.now() };
  for (const win of BrowserWindow.getAllWindows()) {
    try {
      win.webContents.send('recording-command', payload);
    } catch {
      /* ignore */
    }
  }
}

function adoptExistingCommandFile() {
  try {
    const file = commandPath();
    if (!fs.existsSync(file)) return;
    const st = fs.statSync(file);
    lastCommandMtime = st.mtimeMs;
    let ts = st.mtimeMs;
    try {
      const raw = JSON.parse(fs.readFileSync(file, 'utf8'));
      const parsed = Number(raw?.ts);
      if (Number.isFinite(parsed) && parsed > 0) ts = parsed;
    } catch {
      /* use mtime */
    }
    lastCommandTs = ts;
  } catch {
    lastCommandTs = Date.now();
  }
}

function pollRecordingCommand() {
  try {
    const file = commandPath();
    if (!fs.existsSync(file)) return;
    const st = fs.statSync(file);
    if (st.mtimeMs === lastCommandMtime) return;
    lastCommandMtime = st.mtimeMs;
    const raw = JSON.parse(fs.readFileSync(file, 'utf8'));
    const action = String(raw?.action || '').toLowerCase();
    const ts = Number(raw?.ts) || st.mtimeMs;
    if (!action || ts <= lastCommandTs) return;
    lastCommandTs = ts;
    if (Date.now() - ts > MAX_COMMAND_AGE_MS) return;
    if (action === 'start' || action === 'stop' || action === 'toggle') {
      broadcastRecordingCommand(action, ts);
    }
  } catch {
    /* ignore malformed command files */
  }
}

function startCommandWatcher() {
  if (commandWatcher) return;
  try {
    fs.mkdirSync(xclientDir(), { recursive: true });
  } catch {
    /* ignore */
  }
  // Mark leftover commands as consumed so launch does not auto-record.
  adoptExistingCommandFile();
  // Poll: more reliable than fs.watch across OneDrive / packed apps
  commandWatcher = setInterval(pollRecordingCommand, 400);
  if (typeof commandWatcher.unref === 'function') commandWatcher.unref();
}

function registerRecordingIpc() {
  if (registered) return;
  registered = true;
  writeRecordingState({ recording: false, source: 'launcher' });
  startCommandWatcher();

  ipcMain.handle('recording-dir', async () => {
    const dir = recordingsDir();
    return { ok: true, path: dir };
  });

  ipcMain.handle('recording-open-folder', async () => {
    const dir = recordingsDir();
    await shell.openPath(dir);
    return { ok: true, path: dir };
  });

  ipcMain.handle('recording-sources', async () => {
    try {
      const sources = await desktopCapturer.getSources({
        types: ['window', 'screen'],
        thumbnailSize: { width: 320, height: 180 },
        fetchWindowIcons: false,
      });
      const mapped = sources.map((s) => ({
        id: s.id,
        name: s.name,
        displayId: s.display_id,
        thumbnailDataUrl: s.thumbnail && !s.thumbnail.isEmpty() ? s.thumbnail.toDataURL() : null,
      }));
      // Prefer Minecraft / X Client game window when present.
      mapped.sort((a, b) => {
        const score = (n) => {
          const lower = String(n || '').toLowerCase();
          if (lower.includes('minecraft')) return 0;
          if (lower.includes('x client')) return 1;
          return 2;
        };
        return score(a.name) - score(b.name) || a.name.localeCompare(b.name);
      });
      return { ok: true, sources: mapped };
    } catch (err) {
      return {
        ok: false,
        sources: [],
        message: err && err.message ? err.message : String(err),
      };
    }
  });

  ipcMain.handle('recording-save-path', async (_e, payload = {}) => {
    const dir = recordingsDir();
    const stamp = new Date().toISOString().replace(/[:.]/g, '-').replace('T', '_').slice(0, 19);
    const ext = payload.ext === 'mp4' ? 'mp4' : 'webm';
    const filePath = path.join(dir, `xclient-${stamp}.${ext}`);
    return { ok: true, path: filePath, dir };
  });

  ipcMain.handle('recording-write-file', async (_e, payload = {}) => {
    try {
      const filePath = String(payload.path || '');
      if (!filePath || !path.isAbsolute(filePath)) {
        return { ok: false, message: 'Invalid path' };
      }
      const root = path.resolve(recordingsDir());
      const resolved = path.resolve(filePath);
      if (!resolved.startsWith(root + path.sep) && resolved !== root) {
        return { ok: false, message: 'Path outside recordings folder' };
      }
      const data = payload.data;
      if (!data) return { ok: false, message: 'No data' };
      const buf = Buffer.isBuffer(data)
        ? data
        : Buffer.from(data instanceof ArrayBuffer ? data : new Uint8Array(data));
      fs.mkdirSync(path.dirname(resolved), { recursive: true });
      fs.writeFileSync(resolved, buf);
      return { ok: true, path: resolved };
    } catch (err) {
      return { ok: false, message: err && err.message ? err.message : String(err) };
    }
  });

  ipcMain.handle('recording-set-state', async (_e, payload = {}) => {
    return { ok: true, ...writeRecordingState(payload || {}) };
  });

  ipcMain.handle('recording-write-command', async (_e, payload = {}) => {
    try {
      const action = String(payload.action || 'toggle').toLowerCase();
      const dir = xclientDir();
      fs.mkdirSync(dir, { recursive: true });
      const ts = Date.now();
      const file = commandPath();
      fs.writeFileSync(
        file,
        JSON.stringify({ action, ts, source: payload.source || 'overlay' }, null, 2),
        'utf8',
      );
      lastCommandMtime = 0; // force poller to pick up
      pollRecordingCommand();
      return { ok: true, action, ts };
    } catch (err) {
      return { ok: false, message: err && err.message ? err.message : String(err) };
    }
  });

  ipcMain.handle('recording-get-state', async () => {
    try {
      if (!fs.existsSync(statePath())) return { ok: true, recording: false };
      const raw = JSON.parse(fs.readFileSync(statePath(), 'utf8'));
      return { ok: true, recording: Boolean(raw.recording) };
    } catch {
      return { ok: true, recording: false };
    }
  });
}

function disposeRecording() {
  if (commandWatcher) {
    clearInterval(commandWatcher);
    commandWatcher = null;
  }
  lastCommandTs = 0;
  lastCommandMtime = 0;
}

module.exports = {
  registerRecordingIpc,
  recordingsDir,
  writeRecordingState,
  startCommandWatcher,
  disposeRecording,
};
