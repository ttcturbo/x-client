/**
 * Self-update for the portable X-Client.exe.
 *
 * On start (packaged portable builds only) we read the release feed at
 * exorcism.site/xclient/latest.json. When it lists a newer version, the new exe is
 * downloaded next to the running one in the background and checked against its SHA-256.
 * When X Client closes, a tiny hidden PowerShell script waits for it to exit, swaps the
 * file in place and (if asked) starts the new version.
 */
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const { spawn } = require('child_process');

const FEED_URL = process.env.XCLIENT_UPDATE_FEED || 'https://exorcism.site/xclient/latest.json';
const CHECK_EVERY_MS = 6 * 60 * 60 * 1000;

let state = { status: 'idle', current: null, latest: null, message: '' };
let staged = null; // { file, version }
let applyQueued = false;
let notify = () => {};
let timer = null;

function exePath() {
  return process.env.PORTABLE_EXECUTABLE_FILE || '';
}

function parseVersion(v) {
  return String(v || '0')
    .replace(/^v/, '')
    .split(/[.+-]/)
    .slice(0, 3)
    .map((n) => parseInt(n, 10) || 0);
}

function isNewer(latest, current) {
  const a = parseVersion(latest);
  const b = parseVersion(current);
  for (let i = 0; i < 3; i++) {
    if ((a[i] || 0) !== (b[i] || 0)) return (a[i] || 0) > (b[i] || 0);
  }
  return false;
}

function setState(patch) {
  state = { ...state, ...patch };
  try {
    notify(state);
  } catch {
    /* window may be gone */
  }
}

function log(app, line) {
  try {
    const file = path.join(app.getPath('appData'), '.xclient', 'logs', 'update.log');
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.appendFileSync(file, `[${new Date().toISOString()}] ${line}\n`);
  } catch {
    /* logging only */
  }
}

async function sha256File(file) {
  return new Promise((resolve, reject) => {
    const hash = crypto.createHash('sha256');
    fs.createReadStream(file)
      .on('data', (d) => hash.update(d))
      .on('error', reject)
      .on('end', () => resolve(hash.digest('hex')));
  });
}

async function download(url, dest, onProgress) {
  const res = await fetch(url, { headers: { 'User-Agent': 'X-Client-Updater' } });
  if (!res.ok || !res.body) throw new Error(`Download failed (HTTP ${res.status})`);
  const total = Number(res.headers.get('content-length')) || 0;
  const tmp = `${dest}.part`;
  const out = fs.createWriteStream(tmp);
  let got = 0;
  const reader = res.body.getReader();
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      got += value.length;
      if (!out.write(Buffer.from(value))) await new Promise((r) => out.once('drain', r));
      if (total) onProgress?.(got / total);
    }
  } finally {
    await new Promise((r) => out.end(r));
  }
  fs.renameSync(tmp, dest);
}

async function checkForUpdate(app) {
  const target = exePath();
  if (!app.isPackaged || !target) return state;
  if (state.status === 'downloading' || state.status === 'ready') return state;
  const current = app.getVersion();
  setState({ status: 'checking', current });
  try {
    const res = await fetch(`${FEED_URL}?t=${Date.now()}`, {
      headers: { 'User-Agent': 'X-Client-Updater', 'Cache-Control': 'no-cache' },
    });
    if (!res.ok) throw new Error(`Feed HTTP ${res.status}`);
    const feed = await res.json();
    if (!feed?.version || !feed?.url || !isNewer(feed.version, current)) {
      setState({ status: 'current', latest: feed?.version || null, message: '' });
      return state;
    }
    // Never install a file we can't verify: no checksum or a plain-http link means skip it.
    if (!/^[0-9a-f]{64}$/i.test(String(feed.sha256 || ''))) {
      throw new Error('Release feed has no valid SHA-256; skipping this update');
    }
    const url = new URL(feed.url, FEED_URL).toString();
    if (!url.startsWith('https://') && !process.env.XCLIENT_UPDATE_FEED) {
      throw new Error('Release download is not HTTPS; skipping this update');
    }
    // Stage next to the exe so the final swap is a same-drive rename; fall back to temp.
    let dir = path.dirname(target);
    try {
      fs.accessSync(dir, fs.constants.W_OK);
    } catch {
      dir = app.getPath('temp');
    }
    const dest = path.join(dir, `X-Client.update-${feed.version}.exe`);
    setState({ status: 'downloading', latest: feed.version, message: `Downloading X Client ${feed.version}…` });
    log(app, `update ${current} → ${feed.version} · downloading ${url}`);
    let last = 0;
    await download(url, dest, (p) => {
      if (p - last >= 0.1) {
        last = p;
        setState({ progress: p });
      }
    });
    const got = await sha256File(dest);
    if (got.toLowerCase() !== String(feed.sha256).toLowerCase()) {
      fs.rmSync(dest, { force: true });
      throw new Error('Downloaded file did not match the release checksum');
    }
    staged = { file: dest, version: feed.version };
    log(app, `update ${feed.version} ready at ${dest}`);
    setState({
      status: 'ready',
      progress: 1,
      message: `X Client ${feed.version} is ready. It installs when you close X Client.`,
    });
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    log(app, `update check failed · ${msg}`);
    setState({ status: 'error', message: msg });
  }
  return state;
}

/** Swap the staged exe in after this process exits; optionally start it again. */
function applyOnExit(app, { relaunch = false } = {}) {
  if (!staged || applyQueued) return false;
  const target = exePath();
  if (!target || !fs.existsSync(staged.file)) return false;
  applyQueued = true;
  const q = (s) => `'${String(s).replace(/'/g, "''")}'`;
  const script = [
    "$ErrorActionPreference = 'SilentlyContinue'",
    `$pidWait = ${process.pid}`,
    `$src = ${q(staged.file)}`,
    `$dst = ${q(target)}`,
    'while (Get-Process -Id $pidWait) { Start-Sleep -Milliseconds 300 }',
    // The portable wrapper unlocks the exe a moment after the app exits.
    'for ($i = 0; $i -lt 120; $i++) {',
    '  try { Move-Item -LiteralPath $src -Destination $dst -Force -ErrorAction Stop; break }',
    '  catch { Start-Sleep -Milliseconds 500 }',
    '}',
    relaunch ? 'if (Test-Path -LiteralPath $dst) { Start-Process -FilePath $dst }' : '',
  ].join('\n');
  try {
    const child = spawn(
      'powershell.exe',
      ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-WindowStyle', 'Hidden', '-Command', script],
      { detached: true, stdio: 'ignore', windowsHide: true },
    );
    child.unref();
    log(app, `update ${staged.version} queued to install on exit${relaunch ? ' (restart)' : ''}`);
    return true;
  } catch (err) {
    applyQueued = false;
    log(app, `could not queue update · ${err instanceof Error ? err.message : err}`);
    return false;
  }
}

function register(app, ipcMain, { send } = {}) {
  if (typeof send === 'function') notify = send;
  ipcMain.handle('app-update-state', async () => ({ ...state, current: app.getVersion() }));
  ipcMain.handle('app-update-check', async () => checkForUpdate(app));
  ipcMain.handle('app-update-restart', async () => {
    if (!applyOnExit(app, { relaunch: true })) {
      return { ok: false, message: 'No update is ready yet.' };
    }
    setImmediate(() => app.quit());
    return { ok: true };
  });

  app.on('before-quit', () => {
    applyOnExit(app);
  });

  if (!app.isPackaged || !exePath()) return;
  setTimeout(() => void checkForUpdate(app), 8000);
  timer = setInterval(() => void checkForUpdate(app), CHECK_EVERY_MS);
  timer.unref?.();
}

module.exports = { register, checkForUpdate, isNewer };
