const path = require('path');
const fs = require('fs');
const { spawn, execFile } = require('child_process');
const { Client } = require('minecraft-launcher-core');
const { getLaunchAuth } = require('./auth.cjs');
const { installModpack } = require('./modpacks.cjs');
const playtime = require('./playtime.cjs');
const discordPresence = require('./discordPresence.cjs');

const MAX_LOG_LINES = 8000;
let logLines = [];
let logFileStream = null;

function classifyLogLine(text) {
  const t = text.toLowerCase();
  if (/\b(error|exception|fatal|severe)\b/.test(t)) return 'error';
  if (/\b(warn|warning)\b/.test(t)) return 'warn';
  if (/\b(debug)\b/.test(t)) return 'debug';
  return 'info';
}

function getMainWindows() {
  try {
    const { BrowserWindow } = require('electron');
    return BrowserWindow.getAllWindows();
  } catch {
    return [];
  }
}

function broadcastLog(entry) {
  for (const win of getMainWindows()) {
    try {
      win.webContents.send('game-log', entry);
    } catch {
      /* ignore */
    }
  }
}

function broadcastLaunchProgress(percent, message) {
  const payload = {
    percent: Math.max(0, Math.min(100, Math.round(Number(percent) || 0))),
    message: message ? String(message) : undefined,
  };
  for (const win of getMainWindows()) {
    try {
      win.webContents.send('launch-progress', payload);
    } catch {
      /* ignore */
    }
  }
}

/** Session tokens in MCLC's launch line would let anyone with a shared log sign in as the player. */
function redactSecrets(text) {
  return text.replace(/(--(?:accessToken|xuid|clientId)\s+)\S+/g, '$1[hidden]');
}

// Minecraft's priority is raised only after it finishes loading. Raising it at launch let the
// loading game (every core busy) starve the launcher window into "Not Responding".
let pendingBoost = null;
const GAME_LOADED_RE = /Sound engine started/;

function applyGameBoost() {
  if (!pendingBoost) return;
  const { pid, timer } = pendingBoost;
  pendingBoost = null;
  clearTimeout(timer);
  try {
    const perf = require('./performance.cjs');
    const level = perf.boostGamePriority(pid);
    if (level) appendLog(`[X Client] FPS Boost · Minecraft priority ${level}`, 'info');
    if (lastApp) {
      void perf.pinLauncherToQuietCores(lastApp).then((cores) => {
        if (cores) appendLog(`[X Client] FPS Boost · launcher moved to core ${cores.join(', ')} at lowest priority`, 'info');
      });
    }
  } catch (err) {
    appendLog(`[X Client] FPS Boost failed: ${err?.message || err}`, 'warn');
  }
}

function boostGameWhenLoaded(pid) {
  if (!pid) return;
  if (pendingBoost) clearTimeout(pendingBoost.timer);
  // Fallback when the "loaded" line never shows up (log format change, no stdout).
  const timer = setTimeout(applyGameBoost, 90000);
  timer.unref?.();
  pendingBoost = { pid, timer };
}

function appendLog(text, levelHint) {
  if (text == null) return;
  const raw = redactSecrets(String(text)).replace(/\r\n/g, '\n').replace(/\r/g, '\n');
  if (pendingBoost && GAME_LOADED_RE.test(raw)) setImmediate(applyGameBoost);
  const chunks = raw.split('\n');
  for (let i = 0; i < chunks.length; i += 1) {
    const line = chunks[i];
    // Keep empty lines only when they came from a multi-line chunk mid-stream
    if (line === '' && i === chunks.length - 1) continue;
    const entry = {
      id: `${Date.now()}-${logLines.length}-${Math.random().toString(36).slice(2, 7)}`,
      time: new Date().toISOString(),
      level: levelHint || classifyLogLine(line),
      text: line,
    };
    logLines.push(entry);
    if (logLines.length > MAX_LOG_LINES) {
      logLines = logLines.slice(-MAX_LOG_LINES);
    }
    try {
      logFileStream?.write(`${entry.text}\n`);
    } catch {
      /* ignore */
    }
    broadcastLog(entry);
  }
}

function clearLogs() {
  logLines = [];
  try {
    logFileStream?.end();
  } catch {
    /* ignore */
  }
  logFileStream = null;
  for (const win of getMainWindows()) {
    try {
      win.webContents.send('game-log-clear');
    } catch {
      /* ignore */
    }
  }
}

function getLogs() {
  return logLines.slice();
}

function isKillLogLine(text) {
  const t = String(text || '');
  return (
    /\b(was slain by|was shot by|was killed by|was blown up by|was fireballed by|was pummeled by|was burnt to a crisp whilst fighting|was killed trying to hurt|hit the ground too hard|fell from a high place|fell out of the world|drowned|burned to death|blew up|was squashed|starved to death|suffocated in a wall|experienced kinetic energy|didn't want to live|was poked to death|was impaled|was stung to death|withered away|was frozen to death)\b/i.test(
      t,
    ) ||
    /\b(killed|death|died|slain|eliminated)\b/i.test(t) ||
    /\[(?:CHAT|System)\]\s*.*\b(killed|slain|died)\b/i.test(t)
  );
}

function resolveGameDir() {
  if (lastGameDir) return lastGameDir;
  try {
    const { app } = require('electron');
    if (app) return xClientDir(app);
  } catch {
    /* ignore */
  }
  return path.join(process.env.APPDATA || process.cwd(), '.xclient');
}

function readLatestLogFile() {
  const file = path.join(resolveGameDir(), 'logs', 'latest.log');
  try {
    if (!fs.existsSync(file)) return '';
    return fs.readFileSync(file, 'utf8').replace(/\r\n/g, '\n').replace(/\r/g, '\n');
  } catch {
    return '';
  }
}

function copyLogs(opts = {}) {
  const killOnly = Boolean(opts.killOnly);
  const latest = readLatestLogFile();
  const memoryLines = logLines.map((entry) => String(entry.text || ''));
  let text = '';

  if (killOnly) {
    const fromFile = latest ? latest.split('\n').filter(isKillLogLine) : [];
    const seen = new Set(fromFile);
    const extra = memoryLines.filter((line) => line && isKillLogLine(line) && !seen.has(line));
    text = fromFile.concat(extra).join('\n');
  } else {
    const extras = memoryLines.filter((line) => {
      if (!line) return false;
      if (/^\[X Client\]/.test(line)) return true;
      return /BEGIN CRASH REPORT|Minecraft crashed/i.test(line);
    });
    if (latest) {
      text = extras.length ? `${extras.join('\n')}\n${latest}` : latest;
    } else {
      text = memoryLines.join('\n');
    }
    const crash = readNewestCrashReport(resolveGameDir());
    if (crash?.text && !text.includes('----- BEGIN CRASH REPORT -----')) {
      text += `\n----- BEGIN CRASH REPORT -----\n${crash.text}\n----- END CRASH REPORT -----\n`;
    }
  }

  const { clipboard } = require('electron');
  clipboard.writeText(text || '');
  return {
    ok: true,
    killOnly,
    lines: text ? text.split('\n').length : 0,
  };
}

function openLogFile(gameDir) {
  try {
    const logsDir = path.join(gameDir, 'logs');
    fs.mkdirSync(logsDir, { recursive: true });
    const stamp = new Date().toISOString().replace(/[:.]/g, '-');
    const file = path.join(logsDir, `xclient-${stamp}.log`);
    logFileStream = fs.createWriteStream(file, { flags: 'a' });
    appendLog(`[X Client] Writing log to ${file}`, 'info');
  } catch {
    logFileStream = null;
  }
}

function parseArgString(raw) {
  const s = String(raw || '').trim();
  if (!s) return [];
  const out = [];
  let cur = '';
  let quote = null;
  for (let i = 0; i < s.length; i += 1) {
    const ch = s[i];
    if (quote) {
      if (ch === quote) quote = null;
      else cur += ch;
      continue;
    }
    if (ch === '"' || ch === "'") {
      quote = ch;
      continue;
    }
    if (/\s/.test(ch)) {
      if (cur) out.push(cur);
      cur = '';
      continue;
    }
    cur += ch;
  }
  if (cur) out.push(cur);
  return out;
}

function parseEnvString(raw) {
  const s = String(raw || '').trim();
  if (!s) return {};
  const env = {};
  const chunks = s.split(/[\r\n;]+/);
  for (const chunk of chunks) {
    const line = chunk.trim();
    if (!line || line.startsWith('#')) continue;
    const eq = line.indexOf('=');
    if (eq <= 0) continue;
    const key = line.slice(0, eq).trim();
    const value = line.slice(eq + 1).trim();
    if (key) env[key] = value;
  }
  return env;
}

function runHookCommand(command, label) {
  const cmd = String(command || '').trim();
  if (!cmd) return;
  try {
    appendLog(`[X Client] ${label}: ${cmd}`, 'info');
    const child = spawn(cmd, {
      shell: true,
      detached: true,
      stdio: 'ignore',
      windowsHide: true,
    });
    child.unref?.();
  } catch (err) {
    appendLog(
      `[X Client] ${label} failed: ${err instanceof Error ? err.message : err}`,
      'warn',
    );
  }
}

// Detach Minecraft but keep stdout/stderr pipes for the log viewer
if (!Client.prototype.__xclientDetachPatched) {
  Client.prototype.startMinecraft = function startMinecraftDetached(launchArguments) {
    const javaBin =
      this.options.javaPath ||
      (process.platform === 'win32' ? 'javaw' : 'java');
    const wrapper = String(this.options.wrapperCommand || '').trim();
    const extraEnv = this.options.customEnv && typeof this.options.customEnv === 'object'
      ? this.options.customEnv
      : {};
    const env = { ...process.env, ...extraEnv };

    let bin = javaBin;
    let args = launchArguments;
    if (wrapper) {
      const wrapParts = parseArgString(wrapper);
      if (wrapParts.length) {
        bin = wrapParts[0];
        args = [...wrapParts.slice(1), javaBin, ...launchArguments];
      }
    }

    const minecraft = spawn(bin, args, {
      cwd: this.options.overrides.cwd || this.options.root,
      detached: true,
      stdio: ['ignore', 'pipe', 'pipe'],
      windowsHide: false,
      env,
    });

    const forward = (buf) => {
      const text = buf.toString('utf8');
      this.emit('data', text);
      appendLog(text);
    };
    minecraft.stdout?.on('data', forward);
    minecraft.stderr?.on('data', forward);
    minecraft.on('close', (code) => {
      // trackProcess / handleGameExit owns crash reporting when we launched via X Client
      this.emit('close', code);
    });
    try {
      minecraft.unref();
    } catch {
      /* ignore */
    }
    return minecraft;
  };
  Client.prototype.__xclientDetachPatched = true;
}

function minecraftDir(app) {
  return path.join(app.getPath('appData'), '.minecraft');
}

function xClientDir(app) {
  return path.join(app.getPath('appData'), '.xclient');
}

function ensureGameDirs(root) {
  for (const sub of ['mods', 'resourcepacks', 'shaderpacks', 'saves', 'config', 'versions', 'libraries', 'assets']) {
    fs.mkdirSync(path.join(root, sub), { recursive: true });
  }
  return root;
}

function managedManifestPath(root) {
  return path.join(root, 'xclient-managed.json');
}

function loadManagedManifest(root) {
  const file = managedManifestPath(root);
  if (!fs.existsSync(file)) return { mods: [], resourcepacks: [] };
  try {
    const raw = JSON.parse(fs.readFileSync(file, 'utf8'));
    return {
      mods: Array.isArray(raw.mods) ? raw.mods.map(String) : [],
      resourcepacks: Array.isArray(raw.resourcepacks) ? raw.resourcepacks.map(String) : [],
    };
  } catch {
    return { mods: [], resourcepacks: [] };
  }
}

function saveManagedManifest(root, manifest) {
  fs.writeFileSync(
    managedManifestPath(root),
    JSON.stringify(
      {
        mods: [...new Set(manifest.mods || [])].sort(),
        resourcepacks: [...new Set(manifest.resourcepacks || [])].sort(),
      },
      null,
      2,
    ),
    'utf8',
  );
}

function isProtectedGameMod(fileName) {
  const n = String(fileName || '');
  // Injected by launch: never prune these away mid-session
  if (
    /^fabric-api.*\.jar$/i.test(n) ||
    /^cape-provider.*\.jar$/i.test(n) ||
    /^xclient-hud-.*\.jar$/i.test(n) ||
    /^xclient-title-.*\.jar$/i.test(n) ||
    /^xclient-viewmodel-.*\.jar$/i.test(n) ||
    /^xclient-video-.*\.jar$/i.test(n) ||
    /^armor-hud-.*\.jar$/i.test(n) ||
    /^fps-hud-.*\.jar$/i.test(n) ||
    /^crosshair-hud-.*\.jar$/i.test(n) ||
    /^keystrokes-hud-.*\.jar$/i.test(n)
  ) {
    return true;
  }
  try {
    const perf = require('./performance.cjs');
    if (perf.isPerformanceModJar(n) && perf.isEnabled()) return true;
  } catch {
    /* ignore */
  }
  return false;
}

function removeGameFile(filePath) {
  try {
    if (fs.existsSync(filePath)) fs.unlinkSync(filePath);
    return true;
  } catch {
    return false;
  }
}

function pathsEqual(a, b) {
  if (!a || !b) return false;
  return path.resolve(a).toLowerCase() === path.resolve(b).toLowerCase();
}

/** Skip overwrite when dest is the same file or already matches src. */
function shouldSkipCopy(src, dest) {
  if (!src || !fs.existsSync(src)) return true;
  if (pathsEqual(src, dest)) return true;
  if (!fs.existsSync(dest)) return false;
  try {
    const s = fs.statSync(src);
    const d = fs.statSync(dest);
    return s.isFile() && d.isFile() && s.size === d.size && Math.abs(s.mtimeMs - d.mtimeMs) < 2;
  } catch {
    return false;
  }
}

function findDiskJarsForItem(modsDir, raw) {
  const { collectFileNames } = require('./modOps.cjs');
  const { readFabricMod } = require('./modSanitize.cjs');
  const names = new Set(collectFileNames(raw).map((n) => n.toLowerCase()));
  const squash = (s) => String(s || '').toLowerCase().replace(/[^a-z0-9]/g, '');
  const title = String(raw?.title || '').trim().toLowerCase();
  const slug = String(raw?.id || raw?.projectId || '')
    .replace(/^mr(rp)?-/, '')
    .replace(/^cf-/, '')
    .replace(/^disk-mod-/, '')
    .toLowerCase();
  // The mod's real id, read from the library's own copy of the jar. Launches swap in builds for the profile's
  // Minecraft version under new file names (and a Modrinth project id is never the mod id), so without this a
  // removed mod's renamed jar was never found and stayed loaded (PVPOptimizer got the player kicked from a server).
  const ownIds = new Set();
  for (const p of [raw?.filePath, ...collectFileNames(raw).map((n) => path.join(modsDir, n))]) {
    if (!p || !/\.jar$/i.test(p) || !fs.existsSync(p)) continue;
    try {
      const info = readFabricMod(p);
      for (const id of [info.id, ...(info.provides || [])]) if (id) ownIds.add(String(id).toLowerCase());
    } catch {
      /* unreadable */
    }
  }
  if (!fs.existsSync(modsDir)) return [...names];
  for (const name of fs.readdirSync(modsDir)) {
    const base = name.replace(/\.disabled$/i, '');
    if (!/\.jar$/i.test(base)) continue;
    const lower = base.toLowerCase();
    if (names.has(lower)) continue;
    try {
      const info = readFabricMod(path.join(modsDir, name));
      const id = String(info.id || '').toLowerCase();
      const fname = String(info.name || '').toLowerCase();
      const sameMod = id && ownIds.has(id);
      const byTitle = title && (id === title || fname === title || (squash(title) && (squash(id) === squash(title) || squash(fname) === squash(title))));
      if (id && (sameMod || id === slug || byTitle)) {
        names.add(lower);
      }
    } catch {
      /* ignore */
    }
  }
  return [...names];
}

function disableUnlistedModJars(modsDir, wantedNames, { gameDir, onLog } = {}) {
  const { tryRename, enqueuePending, isBlocked } = require('./modOps.cjs');
  const { readFabricMod, versionScore } = require('./modSanitize.cjs');
  const wanted = new Set(
    [...(wantedNames || [])].map((n) => String(n).toLowerCase().replace(/\.disabled$/i, '')),
  );
  if (!modsDir || !fs.existsSync(modsDir)) return { disabled: 0 };

  // Keep jars that enabled mods hard-depend on, even when the profile never
  // listed them. Otherwise Fabric stops on "missing" YACL / Balm / Collective.
  const rows = [];
  for (const name of fs.readdirSync(modsDir)) {
    if (!/\.jar(\.disabled)?$/i.test(name)) continue;
    const disabled = /\.disabled$/i.test(name);
    const base = disabled ? name.slice(0, -'.disabled'.length) : name;
    const info = readFabricMod(path.join(modsDir, name));
    rows.push({
      name,
      base,
      disabled,
      id: info.id,
      ids: info.provides?.length ? info.provides : info.id ? [info.id] : [],
      version: info.version,
      depends: info.depends || [],
    });
  }

  const keep = new Set();
  for (const row of rows) {
    if (row.disabled) continue;
    if (isProtectedGameMod(row.base) || wanted.has(row.base.toLowerCase())) {
      keep.add(row.base.toLowerCase());
    }
  }

  let grew = true;
  while (grew) {
    grew = false;
    const needed = new Set();
    for (const row of rows) {
      if (row.disabled) continue;
      if (!keep.has(row.base.toLowerCase())) continue;
      for (const dep of row.depends) needed.add(dep);
    }
    for (const depId of needed) {
      const providers = rows
        .filter((row) => row.ids.includes(depId))
        .sort((a, b) => versionScore(b.version) - versionScore(a.version) || a.base.localeCompare(b.base));
      if (!providers.length) continue;
      const best = providers[0];
      const key = best.base.toLowerCase();
      // Never resurrect jars that are already .disabled (user disable / uninstall).
      // Fabric will report a missing dep; the Install missing mods button can fix it.
      if (best.disabled) continue;
      if (!keep.has(key)) {
        keep.add(key);
        grew = true;
        onLog?.(`[X Client] Kept required dependency · ${best.base}`);
      }
    }
  }

  let disabled = 0;
  for (const name of fs.readdirSync(modsDir)) {
    if (!name.toLowerCase().endsWith('.jar')) continue;
    if (isProtectedGameMod(name)) continue;
    const blocked = gameDir ? isBlocked(gameDir, { fileName: name }) : false;
    if (!blocked && (wanted.has(name.toLowerCase()) || keep.has(name.toLowerCase()))) continue;
    const src = path.join(modsDir, name);
    if (tryRename(src, `${src}.disabled`)) {
      disabled += 1;
      onLog?.(`[X Client] Left out of this profile · disabled ${name}`);
    } else if (gameDir) {
      enqueuePending(gameDir, { op: 'disable', fileName: name, kind: 'mod' });
      onLog?.(`[X Client] ${name} is in use, will disable it on the next launch`);
    }
  }
  return { disabled };
}

function syncSingleFile(destDir, baseName, filePath, enabled) {
  fs.mkdirSync(destDir, { recursive: true });
  // X Client's own mods (HUD, title, viewmodel…) are installed at launch with the build for this Minecraft version.
  // A copy of one in a profile's mod list is some older/other-version build: syncing it over the right one put the
  // 26.2 viewmodel on 26.3 and crashed the game. Leave them to the launcher.
  if (!/resourcepacks$/i.test(destDir) && require('./hudBridgeInject.cjs').isHudBridgeMod(baseName)) {
    return fs.existsSync(path.join(destDir, baseName)) ? 1 : 0;
  }
  const dest = path.join(destDir, baseName);
  const disabledDest = `${dest}.disabled`;
  const gameRoot = path.dirname(destDir);
  try {
    const { isBlocked, isPendingDelete, forgetRemoved } = require('./modOps.cjs');
    // Profile/library wants this jar on, clear any prior uninstall block for this file
    // before the blocklist check, otherwise re-added mods stay .disabled forever.
    if (enabled) {
      forgetRemoved(gameRoot, { fileName: baseName });
    }
    if (
      isBlocked(gameRoot, { fileName: baseName }) ||
      isPendingDelete(gameRoot, baseName)
    ) {
      enabled = false;
    }
  } catch {
    /* ignore */
  }

  if (!enabled) {
    // Prefer rename over delete so disables / profile switches never wipe mods.
    try {
      if (fs.existsSync(dest) && !fs.existsSync(disabledDest)) {
        fs.renameSync(dest, disabledDest);
      } else if (fs.existsSync(dest) && fs.existsSync(disabledDest)) {
        // Keep the disabled copy; drop the active duplicate only in that case.
        removeGameFile(dest);
      }
    } catch {
      appendLog?.(
        `[X Client] Could not disable ${baseName} (file in use). Will retry on the next launch`,
        'warn',
      );
      try {
        const { enqueuePending } = require('./modOps.cjs');
        enqueuePending(gameRoot, {
          op: 'disable',
          fileName: baseName,
          kind: /resourcepacks$/i.test(destDir) ? 'resourcepack' : 'mod',
        });
      } catch {
        /* ignore */
      }
    }
    return 0;
  }

  try {
    const { forgetRemoved } = require('./modOps.cjs');
    // Re-enabling after an uninstall must clear the blocklist or the jar stays off.
    forgetRemoved(gameRoot, {
      fileName: baseName,
      kind: /resourcepacks$/i.test(destDir) ? 'resourcepack' : 'mod',
    });
  } catch {
    /* ignore */
  }

  if (fs.existsSync(disabledDest) && !fs.existsSync(dest)) {
    try {
      fs.renameSync(disabledDest, dest);
    } catch {
      /* ignore */
    }
  }

  if (!filePath || !fs.existsSync(filePath)) {
    // Already on disk (or restored from .disabled) counts as present
    return fs.existsSync(dest) ? 1 : 0;
  }

  // Update-in-place only: never clear the folder around this file.
  // Never copy a jar onto itself (locks it on Windows while Fabric scans).
  try {
    const srcStat = fs.statSync(filePath);
    if (!srcStat.isFile()) return fs.existsSync(dest) ? 1 : 0;
    if (!shouldSkipCopy(filePath, dest)) {
      fs.copyFileSync(filePath, dest);
    }
    if (fs.existsSync(disabledDest)) {
      removeGameFile(disabledDest);
    }
    return 1;
  } catch {
    return fs.existsSync(dest) ? 1 : 0;
  }
}

function looksLikeResourcePack(item, baseName) {
  if (item?.kind === 'resourcepack') return true;
  const name = String(baseName || item?.fileName || item?.filePath || '');
  if (/\.mrpack$/i.test(name)) return false;
  // Resource packs are almost always .zip; never treat those as mods
  if (/\.zip$/i.test(name)) return true;
  return false;
}

/** "Sodium-Extra-0.6.1+mc1.21.jar" -> "sodium-extra": the name without version or loader. */
function fileStem(name) {
  return String(name || '')
    .replace(/\.(jar|zip|mrpack)$/i, '')
    .replace(/[-_+]?v?(\d+\.)+\d+.*$/i, '')
    .replace(/[-_+](fabric|forge|neoforge|quilt)\b.*$/i, '')
    .trim()
    .toLowerCase();
}

/** True when the file name has this exact MC version, so "1.21" doesn't match "1.21.1". */
function nameHasMcVersion(name, mc) {
  if (!mc) return false;
  const v = String(mc).replace(/\./g, '\\.');
  return new RegExp(`(^|[^\\d.])${v}(?!\\.?\\d)`).test(String(name));
}

/** Prefer an on-disk library-files jar/zip when the saved path is missing. */
function findCachedLibraryFile(app, item, baseName) {
  try {
    const cacheDir = path.join(app.getPath('appData'), '.xclient', 'library-files');
    if (!fs.existsSync(cacheDir)) return null;
    const want = String(baseName || item?.fileName || '').toLowerCase();
    if (want) {
      const exact = path.join(cacheDir, path.basename(baseName || item.fileName));
      if (fs.existsSync(exact)) return exact;
    }
    const files = fs.readdirSync(cacheDir).filter((n) => /\.(jar|zip|mrpack)$/i.test(n));
    if (want) {
      const hit = files.find((n) => n.toLowerCase() === want);
      if (hit) return path.join(cacheDir, hit);
    }
    // Same mod family, prefer filenames that mention the target MC version.
    // The stems must be equal: a prefix match let "sodium" pick up "sodium-extra".
    const stem = fileStem(want || item?.title || '');
    if (stem.length >= 3) {
      const mc = String(item?.version || item?.mcVersion || '').trim();
      const family = files
        .filter((n) => fileStem(n) === stem)
        .sort((a, b) => {
          const aMc = nameHasMcVersion(a, mc) ? 0 : 1;
          const bMc = nameHasMcVersion(b, mc) ? 0 : 1;
          return aMc - bMc || b.length - a.length;
        });
      if (family[0]) return path.join(cacheDir, family[0]);
    }
  } catch {
    /* ignore */
  }
  return null;
}

/** Copy one resource pack zip into `<gameDir>/resourcepacks` and track it. */
function installResourcePackToGame(root, filePath, fileName, { enabled = true } = {}) {
  const packsDir = path.join(ensureGameDirs(root), 'resourcepacks');
  const base = fileName || (filePath ? path.basename(filePath) : null);
  if (!base || !filePath || !fs.existsSync(filePath)) {
    return { ok: false, message: 'Resource pack file not found' };
  }
  try {
    const { forgetRemoved } = require('./modOps.cjs');
    forgetRemoved(root, { fileName: base, kind: 'resourcepack' });
  } catch {
    /* ignore */
  }
  syncSingleFile(packsDir, base, filePath, enabled !== false);
  const dest = path.join(packsDir, base);
  try {
    // Only fix metadata: the pack lands in Minecraft's "Available" list, not "Selected".
    const { ensurePackMetaCompatible } = require('./resourcePacks.cjs');
    ensurePackMetaCompatible(dest);
  } catch {
    /* ignore */
  }
  const managed = loadManagedManifest(root);
  const mods = managed.mods || [];
  let packs = managed.resourcepacks || [];
  if (enabled !== false) {
    if (!packs.includes(base)) packs = [...packs, base];
  } else {
    packs = packs.filter((p) => p !== base);
  }
  saveManagedManifest(root, { mods, resourcepacks: packs });
  return {
    ok: true,
    filePath: dest,
    fileName: base,
    gameDir: root,
    message: `Resource pack ready · ${base}`,
  };
}

async function resolveLibraryItemFile(app, item, { mcVersion, loader, onLog, kind, seen } = {}) {
  const { downloadModrinthWithDeps, projectIdFromLibraryId } = require('./modDownload.cjs');
  const { jarWrongForMcVersion } = require('./modSanitize.cjs');
  const projectId =
    item?.projectId ||
    projectIdFromLibraryId(item?.id) ||
    (item?.source === 'modrinth' ? String(item.id || '').replace(/^mr(rp)?-/, '') : '');

  const resolvedKind =
    kind === 'resourcepack' || item?.kind === 'resourcepack' ? 'resourcepack' : 'mod';
  const hasFile = Boolean(item?.filePath && fs.existsSync(item.filePath));
  const itemVersion = String(item?.version || item?.mcVersion || '').trim();
  const targetVersion = String(mcVersion || '').trim();
  const jarMismatch =
    resolvedKind !== 'resourcepack' &&
    hasFile &&
    Boolean(targetVersion) &&
    jarWrongForMcVersion(
      item.filePath,
      targetVersion,
      item.fileName || path.basename(item.filePath),
    );
  const versionMismatch =
    resolvedKind !== 'resourcepack' &&
    Boolean(projectId) &&
    Boolean(targetVersion) &&
    (jarMismatch ||
      (Boolean(itemVersion) && itemVersion !== targetVersion));

  // Reuse cached file when present (resource packs always; mods when version matches)
  if (hasFile && !versionMismatch) {
    return {
      ...item,
      kind: resolvedKind === 'resourcepack' ? 'resourcepack' : item.kind || 'mod',
      fileName: item.fileName || path.basename(item.filePath),
    };
  }

  if (jarMismatch && hasFile) {
    onLog?.(
      `[X Client] ${item.title || item.id || path.basename(item.filePath)} targets the wrong Minecraft version for ${targetVersion}, fetching a matching build…`,
    );
  }

  // Fall back to library-files cache before hitting the network
  if ((!hasFile || versionMismatch) && app) {
    const cached = findCachedLibraryFile(app, item, item.fileName || (item.filePath ? path.basename(item.filePath) : ''));
    if (cached && fs.existsSync(cached)) {
      const cachedName = path.basename(cached);
      const cachedOk =
        !jarWrongForMcVersion(cached, targetVersion, cachedName) &&
        (!versionMismatch || !hasFile || nameHasMcVersion(cachedName, targetVersion));
      if (cachedOk) {
        onLog?.(`[X Client] Using cached ${cachedName}`);
        return {
          ...item,
          kind: resolvedKind === 'resourcepack' ? 'resourcepack' : item.kind || 'mod',
          filePath: cached,
          fileName: cachedName,
          version: targetVersion || item.version,
        };
      }
    }
  }

  if (!projectId) return item;

  if (versionMismatch) {
    onLog?.(
      `[X Client] Updating ${item.title || item.id} for MC ${targetVersion} (was ${itemVersion})…`,
    );
  } else {
    onLog?.(
      `[X Client] Downloading ${item.title || item.id} for MC ${targetVersion}…`,
    );
  }

  const dl = await downloadModrinthWithDeps(app, {
    projectId,
    mcVersion: targetVersion,
    loader: item.loader || loader || 'fabric',
    kind: resolvedKind,
    onLog,
    seen,
  });
  if (!dl.ok) {
    if (!dl.offline) {
      onLog?.(
        `[X Client] Could not download ${item.title || item.id}: ${dl.message}`,
      );
    }
    return item;
  }
  onLog?.(`[X Client] Ready · ${dl.fileName}`);
  return {
    ...item,
    kind: resolvedKind === 'resourcepack' ? 'resourcepack' : item.kind || 'mod',
    filePath: dl.filePath,
    fileName: dl.fileName,
    version: targetVersion || item.version,
    _depFiles:
      resolvedKind === 'resourcepack'
        ? []
        : (dl.files || []).filter((f) => f.isDependency),
  };
}

function libraryItemBaseName(item) {
  return item.fileName || (item.filePath ? path.basename(item.filePath) : '');
}

/**
 * Aggregate enable state per on-disk file (OR across duplicate library rows).
 * @returns {Map<string, { enabled: boolean, baseName: string, filePath?: string, isPack: boolean }>}
 */
function buildFileEnableMap(library) {
  const map = new Map();
  for (const item of library) {
    const baseName = libraryItemBaseName(item);
    if (!baseName) continue;
    const isPack = looksLikeResourcePack(item, baseName);
    const key = `${isPack ? 'pack' : 'mod'}:${baseName.toLowerCase()}`;
    const prev = map.get(key);
    const itemOn = item.enabled !== false;
    if (itemOn) {
      map.set(key, {
        enabled: true,
        baseName,
        filePath: item.filePath || prev?.filePath,
        isPack,
      });
    } else if (!prev) {
      map.set(key, {
        enabled: false,
        baseName,
        filePath: item.filePath,
        isPack,
      });
    }
  }
  return map;
}

/**
 * Resource packs selected in-game (options.txt "resourcePacks", entries like "file/Name.zip"). The player picks
 * packs in Minecraft's own screen, so that choice wins over the launcher's library on/off state: renaming a selected
 * pack to .disabled made Minecraft drop it, and after a restart it sat in "Available" again.
 */
function selectedResourcePacks(root) {
  const out = new Set();
  try {
    const text = fs.readFileSync(path.join(root, 'options.txt'), 'utf8');
    const m = text.match(/^resourcePacks:(.*)$/m);
    if (m) {
      for (const entry of JSON.parse(m[1])) {
        const s = String(entry);
        if (s.startsWith('file/')) out.add(s.slice(5).toLowerCase());
      }
    }
  } catch {
    /* no options yet */
  }
  return out;
}

/** One sync pass per unique file so duplicate library rows cannot fight each other. */
function applyLibraryFilePlan(fileEnableMap, { modsDir, packsDir, onLog, wantedMods, wantedPacks, syncLogged, selectedPacks }) {
  let copied = 0;
  let resourcePacks = 0;
  for (const entry of fileEnableMap.values()) {
    const { baseName, enabled, filePath, isPack } = entry;
    const logKey = `${isPack ? 'pack' : 'mod'}:${baseName.toLowerCase()}`;
    const destDir = isPack ? packsDir : modsDir;
    if (!isPack && /\.(mrpack|zip)$/i.test(baseName)) continue;

    // Profile enable/disable wins. wantedMods must not re-enable a disabled row
    // (pack claims / deps previously forced jars back on).
    // A resource pack selected in-game stays on, whatever the library row says.
    const keepEnabled = Boolean(enabled) || (isPack && Boolean(selectedPacks?.has(baseName.toLowerCase())));
    // ...except Iris/Sodium while shader packs exist: the shader step owns those.
    if (!keepEnabled && !isPack && require('./shaders.cjs').keepsShaderLoader(path.dirname(modsDir), baseName)) {
      if (fs.existsSync(path.join(modsDir, baseName))) wantedMods.add(baseName);
      continue;
    }
    const n = syncSingleFile(destDir, baseName, filePath, keepEnabled);
    copied += n;
    if (keepEnabled) {
      if (isPack) {
        wantedPacks.add(baseName);
        if (n && !syncLogged.has(logKey)) {
          syncLogged.add(logKey);
          resourcePacks += 1;
          onLog?.(`[X Client] Resource pack synced · ${baseName}`);
        }
      } else {
        wantedMods.add(baseName);
      }
    } else {
      // Drop from wanted so later enforce does not keep this jar loaded
      const lower = baseName.toLowerCase();
      for (const name of [...wantedMods]) {
        if (String(name).toLowerCase() === lower) wantedMods.delete(name);
      }
      if (!syncLogged.has(logKey)) {
        syncLogged.add(logKey);
        onLog?.(
          `[X Client] ${isPack ? 'Resource pack' : 'Mod'} disabled · renamed to .disabled · ${baseName}`,
        );
      }
    }
  }
  return { copied, resourcePacks };
}

/**
 * Copy mods + resource packs into the game dir, and install enabled mod packs.
 * Resource packs land in `<gameDir>/resourcepacks` so Minecraft can see them.
 */
/**
 * Mods the player turned off (or that are on this profile but disabled). Dependency installs must not put them
 * back: other mods often list Cloth Config, YACL… as "required" on Modrinth, which used to re-add a fresh copy
 * every launch. Matched by Modrinth project, Fabric mod id and file name, so a newer version of it counts too.
 */
function userDisabledMods(library) {
  const projects = new Set();
  const modIds = new Set();
  const files = new Set();
  let readFabricMod = null;
  try {
    ({ readFabricMod } = require('./modSanitize.cjs'));
  } catch {
    /* ignore */
  }
  for (const item of Array.isArray(library) ? library : []) {
    if (!item || item.kind !== 'mod' || !item.owned || item.enabled !== false) continue;
    const pid = String(item.projectId || '').trim() || (/^mr-/.test(String(item.id || '')) ? String(item.id).slice(3) : '');
    if (pid) projects.add(pid.toLowerCase());
    if (item.fileName) files.add(String(item.fileName).toLowerCase());
    if (readFabricMod && item.filePath && fs.existsSync(item.filePath)) {
      const info = readFabricMod(item.filePath);
      if (info?.id) modIds.add(info.id);
    }
  }
  return {
    has(file) {
      if (!file) return false;
      if (file.projectId && projects.has(String(file.projectId).toLowerCase())) return true;
      if (file.fileName && files.has(String(file.fileName).toLowerCase())) return true;
      if (modIds.size && readFabricMod && file.filePath && fs.existsSync(file.filePath)) {
        const info = readFabricMod(file.filePath);
        if (info?.id && modIds.has(info.id)) return true;
      }
      return false;
    },
  };
}

async function syncLibraryFiles(app, root, library = [], { mcVersion, loader, onLog, isCancelled } = {}) {
  const modsDir = path.join(root, 'mods');
  const packsDir = path.join(root, 'resourcepacks');
  fs.mkdirSync(modsDir, { recursive: true });
  fs.mkdirSync(packsDir, { recursive: true });

  let copied = 0;
  let packsInstalled = 0;
  let resourcePacks = 0;
  let downloaded = 0;
  let depsInstalled = 0;
  let packMinecraft = null;
  let packLoader = null;
  // Prefer pack-declared MC/loader for Modrinth resolves once a pack is installed.
  let resolveMcVersion = String(mcVersion || '').trim();
  let resolveLoader = String(loader || 'fabric').trim() || 'fabric';
  const removed = 0; // sync never mass-deletes; uninstall uses removeGameLibraryFiles
  const { resetNetState, takeOfflineNotice, isModrinthOffline } = require('./httpGet.cjs');
  const { persistModpackArchive } = require('./modpacks.cjs');
  resetNetState();

  /** Projects whose dep trees were walked while downloading/updating this sync. */
  const depSeen = new Set();
  /** Only mods that needed a network resolve this launch, not already-present jars. */
  const modrinthProjectIds = [];
  const pendingDepFiles = [];
  const wantedMods = new Set();
  const wantedPacks = new Set();
  const fileEnableMap = buildFileEnableMap(library);
  const userOff = userDisabledMods(library);
  const syncLogged = new Set();
  // Only honor an explicit cancel callback (launch passes isLaunchCancelled).
  // Background syncGameLibrary must NOT inherit a stale launch-cancel flag:
  // otherwise uninstall/disable sync silently fails after Cancel Launch.
  const cancelled = () => typeof isCancelled === 'function' && isCancelled();

  try {
    const { applyPendingModOps } = require('./modOps.cjs');
    applyPendingModOps(root, { onLog });
  } catch {
    /* ignore */
  }

  // Pass 1: install mod packs first so later Modrinth downloads use pack MC/loader.
  const libraryItems = Array.isArray(library) ? library : [];
  const packItems = libraryItems.filter((i) => i?.kind === 'modpack');
  const otherItems = libraryItems.filter((i) => i?.kind !== 'modpack');

  for (const raw of packItems) {
    if (cancelled()) {
      const err = new Error('Launch cancelled');
      err.code = 'LAUNCH_CANCELLED';
      throw err;
    }
    let item = raw;
    if (item.enabled === false) continue;
    try {
      let packPath = item.filePath;
      if (!packPath || !fs.existsSync(packPath)) {
        const cached = findCachedLibraryFile(app, item, item.fileName || item.title);
        if (cached) {
          packPath = cached;
          item = { ...item, filePath: cached };
          onLog?.(`[X Client] Mod pack recovered from library cache · ${path.basename(cached)}`);
        }
      }
      if (!packPath || !fs.existsSync(packPath)) {
        onLog?.(
          `[X Client] Mod pack skipped (missing file path): ${item.fileName || item.id}`,
        );
        continue;
      }
      try {
        const persisted = persistModpackArchive(app, packPath, item.fileName || path.basename(packPath));
        if (persisted?.ok && persisted.filePath) packPath = persisted.filePath;
      } catch {
        /* ignore */
      }
      const beforeMods = new Set(
        fs.existsSync(modsDir)
          ? fs.readdirSync(modsDir).filter((f) => f.toLowerCase().endsWith('.jar'))
          : [],
      );
      const beforePacks = new Set(
        fs.existsSync(packsDir)
          ? fs.readdirSync(packsDir).filter((f) => /\.zip$/i.test(f) && !/\.disabled$/i.test(f))
          : [],
      );
      const result = await installModpack(packPath, root, onLog);
      packsInstalled += 1;
      copied += (result.downloaded || 0) + (result.overrides || 0);
      if (result.minecraft) {
        packMinecraft = result.minecraft;
        resolveMcVersion = String(result.minecraft).trim();
        onLog?.(
          `[X Client] Pack uses Minecraft ${resolveMcVersion}, using it for the remaining mod downloads`,
        );
      }
      if (result.loader) {
        packLoader = result.loader;
        resolveLoader = String(result.loader).trim() || resolveLoader;
      }
      if (fs.existsSync(modsDir)) {
        for (const f of fs.readdirSync(modsDir)) {
          if (!f.toLowerCase().endsWith('.jar')) continue;
          if (!beforeMods.has(f)) wantedMods.add(f);
        }
      }
      if (fs.existsSync(packsDir)) {
        for (const f of fs.readdirSync(packsDir)) {
          if (!/\.zip$/i.test(f) || /\.disabled$/i.test(f)) continue;
          if (!beforePacks.has(f)) {
            wantedPacks.add(f);
            resourcePacks += 1;
          }
        }
      }
      onLog?.(
        `[X Client] Mod pack ready · ${result.name} · ${result.downloaded || 0} download(s), ${result.overrides || 0} override(s)`,
      );
    } catch (err) {
      if (err?.code === 'LAUNCH_CANCELLED') throw err;
      onLog?.(
        `[X Client] Failed to sync mod pack ${raw.fileName || raw.id}: ${err instanceof Error ? err.message : err}`,
      );
    }
  }

  for (const raw of otherItems) {
    if (cancelled()) {
      const err = new Error('Launch cancelled');
      err.code = 'LAUNCH_CANCELLED';
      throw err;
    }
    let item = raw;
    const enabled = item.enabled !== false;

    try {
      const { projectIdFromLibraryId } = require('./modDownload.cjs');
      const projectId =
        item.projectId ||
        projectIdFromLibraryId(item.id) ||
        (item.source === 'modrinth' ? String(item.id || '').replace(/^mr(rp)?-/, '') : '');

      const isResourcePack = looksLikeResourcePack(item);

      const itemVersion = String(item.version || item.mcVersion || '').trim();
      const { jarWrongForMcVersion } = require('./modSanitize.cjs');
      const onDiskJar = item.filePath && fs.existsSync(item.filePath) ? item.filePath : null;
      const jarMismatch =
        enabled &&
        !isResourcePack &&
        onDiskJar &&
        Boolean(resolveMcVersion) &&
        jarWrongForMcVersion(
          onDiskJar,
          resolveMcVersion,
          item.fileName || path.basename(onDiskJar),
        );
      // Resource packs: only download when the file is missing, don't re-resolve
      // just because the pack's listed game version differs from the profile.
      const needsResolve =
        enabled &&
        projectId &&
        (!item.filePath || !fs.existsSync(item.filePath)
          ? true
          : !isResourcePack &&
            (jarMismatch ||
              (Boolean(itemVersion) &&
                Boolean(resolveMcVersion) &&
                itemVersion !== String(resolveMcVersion).trim())));

      // Always check required deps for enabled Modrinth mods (jar may exist while a dep is gone).
      if (enabled && projectId && !isResourcePack) {
        modrinthProjectIds.push(projectId);
      }

      if (needsResolve) {
        const before = item.filePath;
        item = await resolveLibraryItemFile(app, item, {
          mcVersion: resolveMcVersion,
          loader: resolveLoader,
          onLog,
          kind: isResourcePack ? 'resourcepack' : item.kind,
          seen: depSeen,
        });
        if (item.filePath && item.filePath !== before) downloaded += 1;
        if (!isResourcePack && Array.isArray(item._depFiles)) {
          pendingDepFiles.push(...item._depFiles);
        }
      } else if (
        enabled &&
        (!item.filePath || !fs.existsSync(item.filePath))
      ) {
        // Local / disk entries: recover from library-files without Modrinth.
        const cached = findCachedLibraryFile(
          app,
          item,
          item.fileName || (item.filePath ? path.basename(item.filePath) : ''),
        );
        if (cached) {
          item = {
            ...item,
            filePath: cached,
            fileName: path.basename(cached),
          };
          onLog?.(`[X Client] Restored from cache · ${path.basename(cached)}`);
        }
      }

      const baseName =
        item.fileName ||
        (item.filePath ? path.basename(item.filePath) : null);

      if (!baseName) {
        if (enabled) {
          // Last chance: recovery from library-files by title/id stem
          const cached = findCachedLibraryFile(app, item, '');
          if (cached) {
            item = {
              ...item,
              filePath: cached,
              fileName: path.basename(cached),
            };
          } else {
            onLog?.(
              `[X Client] Skipped ${item.title || item.id} (no file on disk, re-import or reinstall it)`,
            );
            continue;
          }
        } else {
          continue;
        }
      }

      const resolvedBase =
        item.fileName ||
        (item.filePath ? path.basename(item.filePath) : null);
      if (!resolvedBase) continue;

      if (enabled) {
        try {
          const { forgetRemoved } = require('./modOps.cjs');
          forgetRemoved(root, {
            id: item.id,
            title: item.title,
            fileName: resolvedBase,
            projectId,
          });
        } catch {
          /* ignore */
        }
      }

      // Track file paths while resolving downloads; disk state is applied once below.
      const isPack = looksLikeResourcePack(item, resolvedBase);
      const key = `${isPack ? 'pack' : 'mod'}:${resolvedBase.toLowerCase()}`;
      const originalBase = libraryItemBaseName(raw);
      if (
        originalBase &&
        originalBase.toLowerCase() !== resolvedBase.toLowerCase()
      ) {
        fileEnableMap.delete(
          `${isPack ? 'pack' : 'mod'}:${originalBase.toLowerCase()}`,
        );
      }
      const prev = fileEnableMap.get(key);
      fileEnableMap.set(key, {
        enabled: Boolean(enabled) || Boolean(prev?.enabled),
        baseName: resolvedBase,
        filePath: item.filePath || prev?.filePath,
        isPack,
      });
    } catch (err) {
      if (err?.code === 'LAUNCH_CANCELLED') throw err;
      if (err?.code === 'MODRINTH_OFFLINE' || isModrinthOffline()) {
        if (takeOfflineNotice()) {
          onLog?.(
            '[X Client] Modrinth is not responding, launching with the mods already installed',
          );
        }
        break;
      }
      onLog?.(
        `[X Client] Failed to sync ${item.fileName || item.id}: ${err instanceof Error ? err.message : err}`,
      );
    }
  }

  // Place dependency jars discovered while downloading missing library mods
  for (const dep of pendingDepFiles) {
    if (!dep?.filePath || !fs.existsSync(dep.filePath) || !dep.fileName) continue;
    if (userOff.has(dep)) {
      onLog?.(`[X Client] Left dependency off (you turned it off) · ${dep.fileName}`);
      continue;
    }
    const dest = path.join(modsDir, dep.fileName);
    const disabledDest = `${dest}.disabled`;
    if (fs.existsSync(disabledDest) && !fs.existsSync(dest)) {
      onLog?.(`[X Client] Left dependency disabled · ${dep.fileName}`);
      continue;
    }
    try {
      const { isBlocked } = require('./modOps.cjs');
      if (isBlocked(root, { fileName: dep.fileName, projectId: dep.projectId, title: dep.title })) {
        onLog?.(`[X Client] Skipped blocked dependency · ${dep.fileName}`);
        continue;
      }
    } catch {
      /* ignore */
    }
    const existed = fs.existsSync(dest) && fs.statSync(dest).size > 64;
    if (!shouldSkipCopy(dep.filePath, dest)) {
      fs.copyFileSync(dep.filePath, dest);
    }
    wantedMods.add(dep.fileName);
    if (!existed) {
      depsInstalled += 1;
      onLog?.(`[X Client] Installed dependency · ${dep.fileName}`);
    }
  }

  // Deduped list: required deps for every enabled Modrinth mod (covers missing jars).
  const remainingDepProjects = [...new Set(modrinthProjectIds)].filter((id) => !depSeen.has(id));
  if (remainingDepProjects.length > 0 && !isModrinthOffline()) {
    try {
      const { ensureRequiredDependencies } = require('./modDownload.cjs');
      onLog?.(
        `[X Client] Checking required dependencies for ${remainingDepProjects.length} mod(s)…`,
      );
      const deps = await ensureRequiredDependencies(app, {
        projectIds: remainingDepProjects,
        mcVersion: resolveMcVersion,
        loader: resolveLoader,
        modsDir,
        onLog,
        seen: depSeen,
        skip: (file) => userOff.has(file),
      });
      depsInstalled += deps.downloaded || 0;
      for (const file of deps.installed || []) {
        if (!file?.fileName) continue;
        try {
          const { isBlocked } = require('./modOps.cjs');
          if (isBlocked(root, { fileName: file.fileName, projectId: file.projectId, title: file.title })) {
            onLog?.(`[X Client] Skipped blocked dependency · ${file.fileName}`);
            continue;
          }
        } catch {
          /* ignore */
        }
        wantedMods.add(file.fileName);
      }
      if (isModrinthOffline() && takeOfflineNotice()) {
        onLog?.(
          '[X Client] Modrinth is not responding, launching with the mods already installed',
        );
      }
    } catch (err) {
      if (err?.code === 'LAUNCH_CANCELLED') throw err;
      if (err?.code === 'MODRINTH_OFFLINE' || isModrinthOffline()) {
        if (takeOfflineNotice()) {
          onLog?.(
            '[X Client] Modrinth is not responding, launching with the mods already installed',
          );
        }
      } else {
        onLog?.(
          `[X Client] Dependency install skipped: ${err instanceof Error ? err.message : err}`,
        );
      }
    }
  } else if (isModrinthOffline() && takeOfflineNotice()) {
    onLog?.('[X Client] Modrinth is not responding, launching with the mods already installed');
  }

  const planResult = applyLibraryFilePlan(fileEnableMap, {
    modsDir,
    packsDir,
    onLog,
    wantedMods,
    wantedPacks,
    syncLogged,
    selectedPacks: selectedResourcePacks(root),
  });
  copied += planResult.copied;
  resourcePacks += planResult.resourcePacks;

  // Keep cape-provider if present (launch may reinstall it)
  if (fs.existsSync(modsDir)) {
    for (const f of fs.readdirSync(modsDir)) {
      if (isProtectedGameMod(f)) wantedMods.add(f);
    }
  }

  // Manifest = currently enabled (loaded) set. Disabled files stay on disk as *.disabled.
  // Never prune orphans / unknown jars, user-installed files must remain.
  saveManagedManifest(root, {
    mods: [...wantedMods],
    resourcepacks: [...wantedPacks],
  });

  try {
    const { ensureResourcePacksReady } = require('./resourcePacks.cjs');
    ensureResourcePacksReady(root, [...wantedPacks], { onLog });
  } catch (err) {
    onLog?.(
      `[X Client] Resource pack enable skipped: ${err instanceof Error ? err.message : err}`,
    );
  }

  return {
    copied,
    packsInstalled,
    resourcePacks,
    downloaded,
    depsInstalled,
    removed,
    packMinecraft,
    packLoader,
    wantedMods: [...wantedMods],
    wantedPacks: [...wantedPacks],
  };
}

function countMods(root) {
  const modsDir = path.join(root, 'mods');
  if (!fs.existsSync(modsDir)) return 0;
  return fs.readdirSync(modsDir).filter((f) => f.toLowerCase().endsWith('.jar')).length;
}

/** True when the launch library includes enabled client mods (not packs-only). */
function libraryHasEnabledMods(library = []) {
  return library.some((item) => {
    if (item.enabled === false) return false;
    if (item.kind === 'resourcepack') return false;
    // Mod packs install jars: never launch them on vanilla
    if (item.kind === 'modpack') return true;
    if (item.kind === 'mod') return true;
    const name = String(item.fileName || item.title || item.id || '').toLowerCase();
    if (/\.(zip|mrpack)$/i.test(name)) return true;
    return Boolean(item.filePath || item.fileName);
  });
}

/** Vanilla cannot load Fabric/Forge jars, only upgrade vanilla when mods are present. */
function resolveLaunchLoader(loader, library, modsOnDisk = 0) {
  const requested = String(loader || 'fabric').toLowerCase();
  const hasMods = libraryHasEnabledMods(library) || modsOnDisk > 0;
  if (hasMods && (requested === 'vanilla' || !requested)) {
    return 'fabric';
  }
  if (['fabric', 'forge', 'neoforge', 'quilt', 'vanilla'].includes(requested)) {
    return requested;
  }
  return 'fabric';
}

/**
 * Scan %APPDATA%\.xclient\mods + resourcepacks and return library-shaped entries.
 * Includes *.disabled (enabled:false). Skips bundled bridge jars (hud/cape).
 * Additive only: never deletes files.
 */
function scanGameLibraryFiles(app) {
  const root = ensureGameDirs(xClientDir(app));
  const modsDir = path.join(root, 'mods');
  const packsDir = path.join(root, 'resourcepacks');
  const items = [];

  const pushDir = (dir, kind, exts) => {
    if (!fs.existsSync(dir)) return;
    for (const name of fs.readdirSync(dir)) {
      const lower = name.toLowerCase();
      let fileName = name;
      let enabled = true;
      if (lower.endsWith('.disabled')) {
        fileName = name.slice(0, -'.disabled'.length);
        enabled = false;
      }
      const baseLower = fileName.toLowerCase();
      if (!exts.some((ext) => baseLower.endsWith(ext))) continue;
      if (kind === 'mod' && isProtectedGameMod(fileName)) continue;
      try {
        const { isPendingDelete, isBlocked } = require('./modOps.cjs');
        if (isPendingDelete(root, fileName) || isBlocked(root, { fileName })) continue;
      } catch {
        /* ignore */
      }
      // Skip Fabric API / loader jars that are not user library content
      if (kind === 'mod' && /^fabric-api[-_].*\.jar$/i.test(fileName)) continue;
      const full = path.join(dir, name);
      let size = 0;
      try {
        size = fs.statSync(full).size;
      } catch {
        continue;
      }
      if (size < 32) continue;
      items.push({
        fileName,
        filePath: path.join(dir, fileName), // logical active path (may be .disabled on disk)
        diskPath: full,
        kind,
        enabled,
        size,
      });
    }
  };

  pushDir(modsDir, 'mod', ['.jar']);
  pushDir(packsDir, 'resourcepack', ['.zip']);

  return {
    ok: true,
    gameDir: root,
    modsDir,
    packsDir,
    items,
    message: `Scanned ${items.length} file(s) on disk`,
  };
}

/** Infer major from install path before spawning `java -version` (avoids Settings UI freezes). */
function guessJavaMajorFromPath(javaExe) {
  const s = String(javaExe || '').replace(/\\/g, '/');
  if (/java-runtime-epsilon/i.test(s)) return 25;
  if (/java-runtime-delta/i.test(s)) return 21;
  if (/java-runtime-gamma/i.test(s)) return 17;
  if (/java-runtime-beta/i.test(s)) return 17;
  if (/java-runtime-alpha/i.test(s)) return 16;
  if (/jre-legacy/i.test(s)) return 8;
  const named = s.match(
    /(?:jdk|jre|temurin|zulu|corretto|semeru|microsoft|openjdk)[-_ ]?(\d{1,2})(?:\D|$)/i,
  );
  if (named) return Number(named[1]);
  const folder = s.match(/\/(?:jdk-|jre-|java-)(\d{1,2})(?:\D|$)/i);
  if (folder) return Number(folder[1]);
  return 0;
}

function javaMajorVersion(javaExe) {
  const guessed = guessJavaMajorFromPath(javaExe);
  if (guessed > 0) return guessed;
  try {
    const { spawnSync } = require('child_process');
    const r = spawnSync(javaExe, ['-version'], {
      encoding: 'utf8',
      timeout: 8000,
      windowsHide: true,
    });
    const text = `${r.stderr || ''}${r.stdout || ''}`;
    // Modern: version "21.0.1"  Legacy: version "1.8.0_392"
    const legacy = text.match(/version\s+"1\.(\d+)/i);
    if (legacy) return Number(legacy[1]);
    const modern = text.match(/version\s+"(\d+)/i);
    if (modern) return Number(modern[1]);
  } catch {
    /* ignore */
  }
  return 0;
}

function collectJavaCandidates() {
  const found = [];
  const seen = new Set();
  const add = (p) => {
    if (!p) return;
    const full = path.resolve(p);
    if (seen.has(full.toLowerCase())) return;
    if (!fs.existsSync(full)) return;
    seen.add(full.toLowerCase());
    found.push(full);
  };

  const appData = process.env.APPDATA || '';
  const localApp = process.env.LOCALAPPDATA || '';
  const programFiles = process.env.PROGRAMFILES || 'C:\\Program Files';
  const programFilesX86 = process.env['PROGRAMFILES(X86)'] || 'C:\\Program Files (x86)';

  // JAVA_HOME
  if (process.env.JAVA_HOME) {
    add(path.join(process.env.JAVA_HOME, 'bin', 'javaw.exe'));
    add(path.join(process.env.JAVA_HOME, 'bin', 'java.exe'));
  }

  // Common install roots to scan for */bin/javaw.exe
  const roots = [
    path.join(appData, '.minecraft', 'runtime'),
    path.join(appData, '.xclient', 'runtime'),
    path.join(localApp, 'Packages', 'Microsoft.4297127D64EC6_8wekyb3d8bbwe', 'LocalCache', 'Local', 'runtime'),
    path.join(programFiles, 'Eclipse Adoptium'),
    path.join(programFiles, 'Microsoft'),
    path.join(programFiles, 'Java'),
    path.join(programFiles, 'Zulu'),
    path.join(programFiles, 'Amazon Corretto'),
    path.join(programFiles, 'BellSoft'),
    path.join(programFiles, 'Semeru'),
    path.join(programFilesX86, 'Eclipse Adoptium'),
    path.join(programFilesX86, 'Java'),
    path.join(localApp, 'Programs', 'Eclipse Adoptium'),
    path.join(localApp, 'Programs', 'Microsoft'),
  ];

  for (const root of roots) {
    if (!fs.existsSync(root)) continue;
    const stack = [{ dir: root, depth: 0 }];
    while (stack.length) {
      const { dir, depth } = stack.pop();
      if (depth > 8) continue;
      let entries = [];
      try {
        entries = fs.readdirSync(dir, { withFileTypes: true });
      } catch {
        continue;
      }
      for (const ent of entries) {
        const full = path.join(dir, ent.name);
        if (ent.isDirectory()) {
          if (ent.name === 'bin') {
            add(path.join(full, 'javaw.exe'));
            add(path.join(full, 'java.exe'));
          } else {
            stack.push({ dir: full, depth: depth + 1 });
          }
        }
      }
    }
  }

  // PATH lookup only when folder scans found nothing (avoids blocking `where` on every check)
  if (found.length === 0) {
    try {
      const { execSync } = require('child_process');
      const whereOut = execSync('where javaw', { encoding: 'utf8', windowsHide: true, timeout: 5000 });
      for (const line of whereOut.split(/\r?\n/)) {
        if (line.trim()) add(line.trim());
      }
    } catch {
      /* ignore */
    }
    try {
      const { execSync } = require('child_process');
      const whereOut = execSync('where java', { encoding: 'utf8', windowsHide: true, timeout: 5000 });
      for (const line of whereOut.split(/\r?\n/)) {
        if (line.trim()) add(line.trim());
      }
    } catch {
      /* ignore */
    }
  }

  return found;
}

/**
 * Pick a usable Java binary that meets preferredMajor (or newer).
 * Returns null when nothing suitable is installed, caller may offer a download.
 */
function findJava(preferredMajor = 21) {
  const candidates = collectJavaCandidates();
  if (candidates.length === 0) return null;

  const scored = candidates
    .map((exe) => {
      const major = javaMajorVersion(exe);
      let score = major;
      // Prefer javaw on Windows for game process (no console window)
      if (/javaw\.exe$/i.test(exe)) score += 0.5;
      if (major >= preferredMajor) score += 100;
      // Prefer X Client / Mojang managed runtimes and known vendors
      if (/[\\/]\.xclient[\\/]runtime[\\/]|java-runtime-|jre-legacy/i.test(exe)) score += 20;
      if (/Eclipse Adoptium|Microsoft|jdk-2[15]|java-2[15]|temurin/i.test(exe)) score += 5;
      return { exe, major, score };
    })
    .filter((s) => s.major >= preferredMajor);

  scored.sort((a, b) => b.score - a.score);
  return scored[0]?.exe || null;
}

// Parity harness only: XCLIENT_HOST_PROXY sends fixed hosts to its fake server.
const via = (url) => (process.env.XCLIENT_HOST_PROXY ? url.replace(/^https:\/\//, `${process.env.XCLIENT_HOST_PROXY}/`) : url);

async function fetchJson(url, { timeoutMs = 10000 } = {}) {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), timeoutMs);
  try {
    const res = await fetch(via(url), {
      headers: { 'User-Agent': 'X-Client/1.0' },
      signal: ctrl.signal,
    });
    if (!res.ok) throw new Error(`Request failed ${res.status} for ${url}`);
    return res.json();
  } finally {
    clearTimeout(timer);
  }
}

/** Prefer newest local fabric-loader-*-{mcVersion} profile when meta.fabricmc.net is unreachable. */
function findLocalFabricProfile(gameDir, mcVersion) {
  const versionsDir = path.join(gameDir, 'versions');
  if (!fs.existsSync(versionsDir)) return null;
  const prefix = `fabric-loader-`;
  const suffix = `-${mcVersion}`;
  const candidates = fs
    .readdirSync(versionsDir)
    .filter((name) => name.startsWith(prefix) && name.endsWith(suffix))
    .map((name) => {
      const jsonPath = path.join(versionsDir, name, `${name}.json`);
      if (!fs.existsSync(jsonPath)) return null;
      const mid = name.slice(prefix.length, name.length - suffix.length);
      return { id: name, loaderVersion: mid, mtime: fs.statSync(jsonPath).mtimeMs };
    })
    .filter(Boolean)
    .sort((a, b) => b.mtime - a.mtime);
  return candidates[0] || null;
}

/** Install Fabric loader profile for this MC version so the mods folder is loaded. */
async function ensureFabricProfile(gameDir, mcVersion) {
  const local = findLocalFabricProfile(gameDir, mcVersion);
  try {
    const loaders = await fetchJson(
      `https://meta.fabricmc.net/v2/versions/loader/${encodeURIComponent(mcVersion)}`,
    );
    if (!Array.isArray(loaders) || loaders.length === 0) {
      if (local) return { id: local.id, loaderVersion: local.loaderVersion, fromCache: true };
      throw new Error(`No Fabric loader found for Minecraft ${mcVersion}`);
    }

    const stable = loaders.find((l) => l.loader?.stable) || loaders[0];
    const loaderVersion = stable.loader.version;
    const id = `fabric-loader-${loaderVersion}-${mcVersion}`;
    const versionDir = path.join(gameDir, 'versions', id);
    const jsonPath = path.join(versionDir, `${id}.json`);

    if (!fs.existsSync(jsonPath)) {
      const profile = await fetchJson(
        `https://meta.fabricmc.net/v2/versions/loader/${encodeURIComponent(mcVersion)}/${encodeURIComponent(loaderVersion)}/profile/json`,
      );
      fs.mkdirSync(versionDir, { recursive: true });
      fs.writeFileSync(jsonPath, JSON.stringify(profile, null, 2), 'utf8');
    }

    return { id, loaderVersion };
  } catch (err) {
    if (local) {
      return { id: local.id, loaderVersion: local.loaderVersion, fromCache: true };
    }
    throw err;
  }
}

function findOfficialMinecraftLauncher() {
  const local = process.env.LOCALAPPDATA || '';
  const prog = process.env.PROGRAMFILES || '';
  const prog86 = process.env['PROGRAMFILES(X86)'] || '';
  const candidates = [
    path.join(prog86, 'Minecraft Launcher', 'MinecraftLauncher.exe'),
    path.join(prog, 'Minecraft Launcher', 'MinecraftLauncher.exe'),
    path.join(local, 'Programs', 'Minecraft Launcher', 'MinecraftLauncher.exe'),
  ];
  for (const c of candidates) {
    if (fs.existsSync(c)) return c;
  }
  return null;
}

let activeGame = { pid: null, proc: null, pendingLauncher: false, launcherPid: null };
/** @type {string} */
let pendingPostExitHook = '';
/** @type {ReturnType<typeof setInterval> | null} */
let gameWatchTimer = null;
let javaResolveInFlight = false;

function clearActiveGame() {
  activeGame = { pid: null, proc: null, pendingLauncher: false, launcherPid: null };
}

function stopGameWatch() {
  if (gameWatchTimer) {
    clearInterval(gameWatchTimer);
    gameWatchTimer = null;
  }
  javaResolveInFlight = false;
}

/**
 * Find a java/javaw Minecraft process for overlay tracking after official-launcher fallback.
 * Prefers descendants of the launcher PID; also matches command lines containing gameDir.
 * @returns {Promise<number|null>}
 */
function findMinecraftJavaPid(gameDir, launcherPid) {
  return new Promise((resolve) => {
    if (process.platform !== 'win32') {
      resolve(null);
      return;
    }
    const root = Number(launcherPid) || 0;
    const needle = String(gameDir || '')
      .replace(/\\/g, '\\\\')
      .replace(/'/g, "''")
      .toLowerCase();
    const script = `
$ErrorActionPreference = 'SilentlyContinue'
$launcher = ${root}
$needle = '${needle}'
$procs = @(Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,Name,CommandLine)
$tree = New-Object 'System.Collections.Generic.HashSet[int]'
if ($launcher -gt 0) {
  [void]$tree.Add($launcher)
  $changed = $true
  while ($changed) {
    $changed = $false
    foreach ($p in $procs) {
      $ppid = [int]$p.ParentProcessId
      $procId = [int]$p.ProcessId
      if ($tree.Contains($ppid) -and -not $tree.Contains($procId)) {
        [void]$tree.Add($procId)
        $changed = $true
      }
    }
  }
}
$best = 0
$bestScore = -1
foreach ($p in $procs) {
  $name = [string]$p.Name
  if ($name -notmatch '^(javaw|java)\\.exe$') { continue }
  $procId = [int]$p.ProcessId
  $cmd = ([string]$p.CommandLine).ToLowerInvariant()
  $score = 0
  if ($tree.Contains($procId)) { $score += 100 }
  if ($needle -and $cmd.Contains($needle)) { $score += 50 }
  if ($cmd -match 'net\\.minecraft|fabricmc|quiltmc|minecraftforge|legacyjavafixer') { $score += 20 }
  if ($name -ieq 'javaw.exe') { $score += 1 }
  # Require a real signal (tree / gameDir / MC cmdline), not bare javaw.exe on the machine
  if ($score -lt 20) { continue }
  if ($score -gt $bestScore) {
    $bestScore = $score
    $best = $procId
  }
}
if ($best -gt 0) { Write-Output $best }
`;
    execFile(
      'powershell.exe',
      ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-Command', script],
      { windowsHide: true, timeout: 8000, encoding: 'utf8', maxBuffer: 2 * 1024 * 1024 },
      (err, stdout) => {
        if (err) {
          resolve(null);
          return;
        }
        const pid = parseInt(String(stdout || '').trim().split(/\r?\n/).pop() || '', 10);
        resolve(Number.isFinite(pid) && pid > 0 ? pid : null);
      },
    );
  });
}

/** Minecraft processes using this game folder, whoever started them. */
function findGamePids(gameDir) {
  return new Promise((resolve) => {
    if (process.platform !== 'win32') return resolve([]);
    const needle = String(gameDir || '').replace(/'/g, "''").toLowerCase();
    const script = `$n = '${needle}'
Get-CimInstance Win32_Process -Filter "Name='javaw.exe' or Name='java.exe'" -Property ProcessId,CommandLine |
  Where-Object { $c = ([string]$_.CommandLine).ToLowerInvariant(); $c.Contains("--gamedir") -and $c.Contains($n) } |
  ForEach-Object { $_.ProcessId }`;
    execFile(
      'powershell.exe',
      ['-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-Command', script],
      { windowsHide: true, timeout: 8000, encoding: 'utf8' },
      (err, stdout) =>
        resolve(err ? [] : String(stdout || '').split(/\s+/).map(Number).filter((n) => n > 0)),
    );
  });
}

/**
 * A game we were asked to close may need a moment to go away. Any other game stays open: it is
 * never closed to make room for a launch.
 */
async function waitForLeftoverMinecraft(gameDir) {
  for (let i = 0; i < 6; i += 1) {
    const own = (await findGamePids(gameDir)).filter((pid) => !isSecondGamePid(pid));
    if (!own.length) return null;
    if (!own.includes(lastClosedPid)) return own[0];
    await new Promise((resolve) => setTimeout(resolve, 900));
  }
  return lastClosedPid;
}

function pollPendingJavaPid() {
  if (!activeGame.pendingLauncher || activeGame.pid || javaResolveInFlight) return;
  javaResolveInFlight = true;
  findMinecraftJavaPid(lastGameDir, activeGame.launcherPid)
    .then((pid) => {
      javaResolveInFlight = false;
      if (!activeGame.pendingLauncher || activeGame.pid) return;
      if (!pid || isSecondGamePid(pid)) return;
      activeGame.pid = pid;
      activeGame.pendingLauncher = false;
      // Keep launcherPid for close/kill; overlays use pid (java) only.
      appendLog(`[X Client] Attached to Minecraft Java process (pid ${pid})`, 'info');
      boostGameWhenLoaded(pid);
      try {
        require('./capeSync.cjs').startPresenceHeartbeat(lastApp, lastPresenceUuid, (line, level) =>
          appendLog(line, level || 'info'),
        );
      } catch {
        /* ignore */
      }
      broadcastGameState(true);
    })
    .catch(() => {
      javaResolveInFlight = false;
    });
}

function startGameWatch() {
  stopGameWatch();
  // Detached Minecraft often skips ChildProcess exit events, poll PID liveness.
  gameWatchTimer = setInterval(() => {
    if (activeGame.pendingLauncher && !activeGame.pid) {
      pollPendingJavaPid();
    }
    isGameRunning();
  }, 2000);
  if (activeGame.pendingLauncher && !activeGame.pid) {
    pollPendingJavaPid();
  }
}
let intentionalClose = false;
/** The main game we last told to close. */
let lastClosedPid = 0;
let launchStartedAt = 0;
let lastGameDir = null;
let launchCancelRequested = false;
let activeLaunchClient = null;
/** @type {import('electron').App | null} */
let lastApp = null;
let lastPresenceUuid = '';
let launchProfileId = 'default';

function isLaunchCancelled() {
  return launchCancelRequested;
}

function throwIfLaunchCancelled() {
  if (!launchCancelRequested) return;
  const err = new Error('Launch cancelled');
  err.code = 'LAUNCH_CANCELLED';
  throw err;
}

function cancelledLaunchResult(gameDir, message = 'Launch cancelled') {
  return {
    ok: false,
    cancelled: true,
    running: false,
    gameDir: gameDir || lastGameDir,
    message,
  };
}

function cancelLaunch() {
  launchCancelRequested = true;
  try {
    require('./httpGet.cjs').abortInflight();
  } catch {
    /* ignore */
  }
  appendLog('[X Client] Cancelling launch…', 'warn');

  try {
    if (activeLaunchClient && typeof activeLaunchClient.emit === 'function') {
      try {
        activeLaunchClient.removeAllListeners?.('close');
      } catch {
        /* ignore */
      }
    }
  } catch {
    /* ignore */
  }
  activeLaunchClient = null;

  // Cancelling a launch for another account leaves the games that are already open alone.
  if (launchingSecond.size) {
    return { ok: true, cancelled: true, message: 'Launch cancelled' };
  }

  if (activeGame.pid) {
    const closed = closeGame();
    return {
      ok: true,
      cancelled: true,
      message: closed.ok ? 'Launch cancelled and Minecraft closed' : 'Launch cancelled',
    };
  }

  return { ok: true, cancelled: true, message: 'Launch cancelled' };
}

function broadcastGameState(running, extra = {}) {
  broadcastGames();
  try {
    discordPresence.updateActivity({ inGame: Boolean(running) });
  } catch {
    /* ignore */
  }
  for (const win of getMainWindows()) {
    try {
      win.webContents.send('game-state', {
        running: Boolean(running),
        pid: activeGame.pid,
        ...extra,
      });
    } catch {
      /* ignore */
    }
  }
}

function readNewestCrashReport(gameDir, sinceMs) {
  const crashDir = path.join(gameDir, 'crash-reports');
  if (!fs.existsSync(crashDir)) return null;
  let newest = null;
  try {
    for (const name of fs.readdirSync(crashDir)) {
      if (!/\.(txt|log)$/i.test(name)) continue;
      const full = path.join(crashDir, name);
      let st;
      try {
        st = fs.statSync(full);
      } catch {
        continue;
      }
      if (sinceMs && st.mtimeMs + 2000 < sinceMs) continue;
      if (!newest || st.mtimeMs > newest.mtimeMs) {
        newest = { path: full, mtimeMs: st.mtimeMs, name };
      }
    }
  } catch {
    return null;
  }
  if (!newest) return null;
  try {
    const text = fs.readFileSync(newest.path, 'utf8');
    return { ...newest, text };
  } catch {
    return { ...newest, text: '' };
  }
}

function readLatestLogTail(gameDir, maxLines = 120) {
  const candidates = [
    path.join(gameDir, 'logs', 'latest.log'),
    path.join(gameDir, 'logs', 'debug.log'),
  ];
  for (const file of candidates) {
    if (!fs.existsSync(file)) continue;
    try {
      const text = fs.readFileSync(file, 'utf8');
      const lines = text.split(/\r?\n/);
      return {
        path: file,
        text: lines.slice(-maxLines).join('\n'),
      };
    } catch {
      /* try next */
    }
  }
  return null;
}

function handleGameExit(code, gameDir) {
  // Avoid double-finalize when exit event + process poll both fire
  if (!activeGame.pid && !activeGame.pendingLauncher && !playtime.hasActiveSession()) return;

  const dir = gameDir || lastGameDir;
  const closedOnPurpose = intentionalClose;
  intentionalClose = false;
  if (dir) require('./optionsVault.cjs').captureOptions(dir);

  const crashed = !closedOnPurpose && code !== 0 && code != null;
  const crashReport = dir ? readNewestCrashReport(dir, launchStartedAt) : null;
  const looksLikeCrash = crashed || Boolean(crashReport && !closedOnPurpose);

  const incompatible = collectIncompatible(dir);

  if (looksLikeCrash) {
    appendLog('══════════════════════════════════════', 'error');
    appendLog(
      `[X Client] Minecraft crashed (exit code ${code ?? '?'}). Crash details below.`,
      'error',
    );

    if (crashReport?.text) {
      appendLog(`[X Client] Crash report: ${crashReport.path}`, 'error');
      appendLog('----- BEGIN CRASH REPORT -----', 'error');
      appendLog(crashReport.text, 'error');
      appendLog('----- END CRASH REPORT -----', 'error');
    } else {
      appendLog(
        '[X Client] No crash report found yet, showing the end of latest.log instead.',
        'warn',
      );
    }

    const tail = dir ? readLatestLogTail(dir) : null;
    if (tail?.text) {
      appendLog(`[X Client] Tail of ${tail.path}:`, 'warn');
      appendLog(tail.text, 'warn');
    }

    appendLog('══════════════════════════════════════', 'error');
  } else {
    appendLog(
      `[X Client] Minecraft process exited (code ${code ?? '?'})`,
      code ? 'warn' : 'info',
    );
  }

  clearActiveGame();
  stopGameWatch();
  if (pendingBoost) {
    clearTimeout(pendingBoost.timer);
    pendingBoost = null;
  }
  try {
    const perf = require('./performance.cjs');
    perf.restoreLauncherPriority();
    perf.restoreLauncherWindows();
    // Only when no other account's game is still open; that one still wants the cores.
    if (lastApp && !secondGames.size) void perf.unpinLauncher(lastApp);
  } catch {
    /* ignore */
  }
  try {
    require('./capeSync.cjs').stopPresenceHeartbeat(lastApp, lastPresenceUuid);
  } catch {
    /* ignore */
  }
  finalizePlaytime();
  if (pendingPostExitHook) {
    const hook = pendingPostExitHook;
    pendingPostExitHook = '';
    runHookCommand(hook, 'Post-exit hook');
  }
  try {
    const { onGameClosed } = require('./modMenu.cjs');
    onGameClosed?.();
  } catch {
    /* ignore */
  }
  broadcastGameState(false, {
    crashed: looksLikeCrash,
    exitCode: code ?? null,
    crashReportPath: crashReport?.path || null,
    incompatible,
  });
}

function collectIncompatible(dir) {
  try {
    const { parseIncompatibleMods } = require('./incompatibleMods.cjs');
    const crash = dir ? readNewestCrashReport(dir, launchStartedAt) : null;
    const tail = dir ? readLatestLogTail(dir, 280) : null;
    return parseIncompatibleMods(crash?.text, tail?.text);
  } catch {
    return null;
  }
}

function finalizePlaytime() {
  if (!playtime.hasActiveSession()) return 0;
  const added = playtime.endSession(lastApp);
  if (added > 0) {
    appendLog(`[X Client] Saved playtime +${formatPlaytimeShort(added)}`, 'info');
  }
  return added;
}

function formatPlaytimeShort(ms) {
  const sec = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(sec / 3600);
  const m = Math.floor((sec % 3600) / 60);
  const s = sec % 60;
  if (h > 0) return `${h}h ${m}m`;
  if (m > 0) return `${m}m ${s}s`;
  return `${s}s`;
}

function keepLauncherOpen() {
  for (const win of getMainWindows()) {
    try {
      if (win.isDestroyed()) continue;
      if (win.isMinimized()) win.restore();
      win.show();
      win.focus();
    } catch {
      /* ignore */
    }
  }
}

function beginTrackedSession(gameDir) {
  intentionalClose = false;
  launchStartedAt = Date.now();
  lastGameDir = gameDir || lastGameDir;
  if (lastApp) {
    playtime.startSession(lastApp, launchProfileId);
  }
  appendLog(`[X Client] Playtime tracking started (${launchProfileId})`, 'info');
  startGameWatch();
  broadcastGameState(true);
  try {
    const perf = require('./performance.cjs');
    perf.idleLauncherPriority();
    if (perf.shouldMinimizeLauncher(lastApp)) {
      perf.minimizeLauncherWindows();
      appendLog('[X Client] FPS Boost · launcher minimized so Minecraft gets the GPU', 'info');
    } else {
      keepLauncherOpen();
    }
  } catch {
    keepLauncherOpen();
  }
  try {
    require('./modMenu.cjs').onGameStarted?.();
  } catch {
    /* ignore */
  }
}

function trackProcess(proc, gameDir) {
  if (!proc || !proc.pid) return null;
  const trackedPid = proc.pid;
  activeGame = {
    pid: trackedPid,
    proc,
    pendingLauncher: false,
    launcherPid: null,
  };
  let handled = false;
  const onEnd = (code) => {
    if (handled) return;
    handled = true;
    // Always finalize: even if closeGame already cleared activeGame.pid
    if (activeGame.pid === trackedPid || activeGame.pid == null) {
      handleGameExit(code, gameDir || lastGameDir);
    } else {
      finalizePlaytime();
    }
  };
  proc.once('exit', onEnd);
  proc.once('close', onEnd);
  try {
    proc.unref?.();
  } catch {
    /* ignore */
  }
  beginTrackedSession(gameDir);
  boostGameWhenLoaded(trackedPid);
  try {
    require('./capeSync.cjs').startPresenceHeartbeat(lastApp, lastPresenceUuid, (line, level) =>
      appendLog(line, level || 'info'),
    );
  } catch {
    /* ignore */
  }
  return proc.pid;
}

/**
 * Official launcher fallback: do NOT treat the launcher PID as the game PID.
 * Overlays wait until a real java/javaw Minecraft process is found.
 */
function trackOfficialLauncherFallback(launcherProc, gameDir) {
  const launcherPid = launcherProc?.pid || null;
  activeGame = {
    pid: null,
    proc: null,
    pendingLauncher: true,
    launcherPid,
  };
  beginTrackedSession(gameDir);
  appendLog(
    `[X Client] Official launcher opened (pid ${launcherPid || '?'}) , waiting for the Minecraft Java process for overlays`,
    'info',
  );
  pollPendingJavaPid();
  return null;
}

function getGamePid() {
  // Never expose official Minecraft Launcher PID to overlay/FPS/focus features.
  return activeGame.pid || null;
}

function isProcessAlive(pid) {
  if (!pid) return false;
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

function isGameRunning() {
  // Official-launcher fallback: session is "running" while launcher is up or java attached.
  if (activeGame.pendingLauncher && !activeGame.pid) {
    if (isProcessAlive(activeGame.launcherPid)) {
      pollPendingJavaPid();
      return true;
    }
    // Launcher closed before java appeared, end session.
    if (playtime.hasActiveSession() || activeGame.pendingLauncher) {
      handleGameExit(null, lastGameDir);
    } else {
      clearActiveGame();
      stopGameWatch();
    }
    return false;
  }

  if (!activeGame.pid) return false;
  if (isProcessAlive(activeGame.pid)) return true;

  // Detached Minecraft exits often skip ChildProcess 'exit', still save playtime
  if (playtime.hasActiveSession() || activeGame.pid || activeGame.pendingLauncher) {
    handleGameExit(null, lastGameDir);
  } else {
    clearActiveGame();
    stopGameWatch();
  }
  return false;
}

function closeGame() {
  const pid = activeGame.pid || activeGame.launcherPid;
  if (!pid) {
    if (activeGame.pendingLauncher) {
      intentionalClose = true;
      handleGameExit(0, lastGameDir);
      return { ok: true, message: 'Closed Minecraft launch session' };
    }
    finalizePlaytime();
    try {
      require('./modMenu.cjs').onGameClosed?.();
    } catch {
      /* ignore */
    }
    broadcastGameState(false);
    return { ok: false, message: 'Minecraft is not running' };
  }

  intentionalClose = true;
  lastClosedPid = pid;

  try {
    if (process.platform === 'win32') {
      // Kill java tree; also kill launcher if we still have it (separate root).
      const targets = new Set([pid]);
      if (activeGame.launcherPid) targets.add(activeGame.launcherPid);
      for (const killPid of targets) {
        spawn('taskkill', ['/PID', String(killPid), '/T', '/F'], {
          detached: true,
          stdio: 'ignore',
          windowsHide: true,
        }).unref();
      }
    } else {
      try {
        process.kill(-pid, 'SIGTERM');
      } catch {
        process.kill(pid, 'SIGTERM');
      }
    }
  } catch (err) {
    intentionalClose = false;
    return {
      ok: false,
      message: err instanceof Error ? err.message : 'Failed to close Minecraft',
    };
  }

  // Shared cleanup (hooks + mod menu), exit event may never fire for taskkill
  handleGameExit(0, lastGameDir);
  return { ok: true, message: 'Closed Minecraft' };
}

function normalizeMemory(value, fallback) {
  if (value == null || value === '') return fallback;
  const raw = String(value).trim().toUpperCase();
  if (/^\d+(\.\d+)?[GM]$/.test(raw)) return raw;
  if (/^\d+$/.test(raw)) return `${raw}G`;
  return fallback;
}

// Parity harness only: stand-ins for the launch's own steps (empty in the app).
const testLaunchSteps = {};
function launchSteps() {
  return { syncLibraryFiles, findJava, javaMajorVersion, ensureFabricProfile, findOfficialMinecraftLauncher, ...testLaunchSteps };
}

async function launchXClientGame(app, payload = {}) {
  const { syncLibraryFiles, findJava, javaMajorVersion, ensureFabricProfile, findOfficialMinecraftLauncher } = launchSteps();
  const {
    mcVersion: profileMcVersion = '1.21.1',
    loader = 'fabric',
    library = [],
    memoryMax,
    memoryMin,
    profileId,
    serverAddress,
    serverName,
    javaArgs,
    envVars,
    preLaunchHook,
    wrapperCommand,
    postExitHook,
  } = payload;

  let mcVersion = String(profileMcVersion || '1.21.1');

  if (mainModsBusy()) {
    return { ok: false, running: false, message: 'Minecraft is already running.' };
  }

  launchCancelRequested = false;
  activeLaunchClient = null;
  clearLogs();

  lastApp = app;
  launchProfileId = profileId || 'default';
  playtime.setLaunchProfile(app, launchProfileId);
  playtime.ensureStore(app);

  const gameDir = ensureGameDirs(xClientDir(app));
  lastGameDir = gameDir;
  launchStartedAt = Date.now();
  openLogFile(gameDir);
  // Keybinds/settings dropped by the last version (or a profile without that mod) come back.
  require('./optionsVault.cjs').restoreOptions(gameDir, (line) => appendLog(line, 'info'));
  const perf = require('./performance.cjs');
  perf.loadSettings(app);
  const fpsBoostOn = perf.isEnabled(app);
  const chosenMaxMem = normalizeMemory(memoryMax, '4G');
  const maxMem = fpsBoostOn
    ? normalizeMemory(perf.boostedMaxMemory(chosenMaxMem), chosenMaxMem)
    : chosenMaxMem;
  let minMem = normalizeMemory(memoryMin, '1G');
  if (fpsBoostOn) {
    minMem = normalizeMemory(perf.boostedMinMemory(maxMem, minMem), minMem);
  }
  if (maxMem !== chosenMaxMem) {
    appendLog(`[X Client] FPS Boost · RAM limited to ${maxMem} (profile asks for ${chosenMaxMem}) so Windows doesn't page`, 'info');
  }
  const modsOnDisk = countMods(gameDir);
  let effectiveLoader = resolveLaunchLoader(loader, library, modsOnDisk);
  if (effectiveLoader !== loader) {
    appendLog(
      `[X Client] Loader adjusted · ${loader} → ${effectiveLoader} (mods require a mod loader)`,
      'warn',
    );
  }
  appendLog(
    `[X Client] Preparing launch · MC ${mcVersion} · ${effectiveLoader} · RAM ${minMem}-${maxMem}${fpsBoostOn ? ' · FPS Boost on' : ''}`,
    'info',
  );
  broadcastLaunchProgress(4, 'Preparing launch…');

  try {
    throwIfLaunchCancelled();
    const leftover = await waitForLeftoverMinecraft(gameDir);
    if (leftover) {
      return {
        ok: false,
        running: false,
        gameDir,
        message: `Another Minecraft (PID ${leftover}) is already using X Client's folder. Close it, then press Play again.`,
      };
    }
    throwIfLaunchCancelled();
    try {
      const { applyPendingModOps } = require('./modOps.cjs');
      applyPendingModOps(gameDir, { onLog: (line) => appendLog(line, 'info') });
    } catch {
      /* ignore */
    }

    broadcastLaunchProgress(12, 'Syncing mods & packs…');
    const sync = await syncLibraryFiles(app, gameDir, library, {
      mcVersion,
      loader: effectiveLoader,
      onLog: (line) => appendLog(line, 'info'),
      isCancelled: isLaunchCancelled,
    });
    throwIfLaunchCancelled();
    broadcastLaunchProgress(32, 'Library ready');

    // Mod packs declare their own MC / loader, prefer those so Curse/Modrinth packs boot correctly
    if (sync.packMinecraft && String(sync.packMinecraft) !== mcVersion) {
      appendLog(
        `[X Client] Mod pack targets Minecraft ${sync.packMinecraft} · switching from ${mcVersion}`,
        'info',
      );
      mcVersion = String(sync.packMinecraft);
    }
    if (sync.packLoader) {
      const nextLoader = resolveLaunchLoader(sync.packLoader, library, countMods(gameDir));
      if (nextLoader !== effectiveLoader) {
        appendLog(
          `[X Client] Mod pack loader · ${effectiveLoader} → ${nextLoader}`,
          'info',
        );
        effectiveLoader = nextLoader;
      }
    }

    const mcRoot = minecraftDir(app);

    appendLog(`[X Client] Game directory: ${gameDir}`, 'info');
    appendLog(
      `[X Client] Library sync · resource packs: ${sync.resourcePacks} · mod packs: ${sync.packsInstalled} · files: ${sync.copied}${sync.downloaded ? ` · downloaded: ${sync.downloaded}` : ''}${sync.depsInstalled ? ` · deps: ${sync.depsInstalled}` : ''}`,
      'info',
    );
    const copied = sync.copied;

    broadcastLaunchProgress(40, 'Checking Microsoft account…');
    const msAuth = await getLaunchAuth(app, { accountId: payload.accountId });
    throwIfLaunchCancelled();
    if (!msAuth.ok || !msAuth.auth) {
      broadcastLaunchProgress(0, msAuth.transient ? 'Microsoft is busy' : 'Sign-in required');
      return {
        ok: false,
        running: false,
        gameDir,
        // A rate limit or outage is not a sign-out, don't clear the account or reopen login.
        needsLogin: !msAuth.transient,
        message: msAuth.message || 'Sign in with Microsoft before playing.',
      };
    }

    const auth = msAuth.auth;
    broadcastLaunchProgress(48, 'Account ready');
    lastPresenceUuid = auth.uuid || auth.selectedProfile?.id || msAuth.profile?.uuid || '';
    mainAccount = { uuid: plainUuid(lastPresenceUuid), name: auth.name || msAuth.profile?.name || '' };

    // Shared custom capes: inject Cape Provider (Fabric) + refresh published cape PNG
    if (effectiveLoader === 'fabric' || effectiveLoader === 'quilt') {
      try {
        throwIfLaunchCancelled();
        broadcastLaunchProgress(55, 'Setting up local capes…');
        const { ensureCapeProvider } = require('./capeProviderInject.cjs');
        const { republishActiveCape } = require('./capeSync.cjs');
        await ensureCapeProvider(app, gameDir, mcVersion, {
          onLog: (line) => appendLog(line, 'info'),
        });
        throwIfLaunchCancelled();
        const uuid = lastPresenceUuid;
        const playerName = auth.name || auth.selectedProfile?.name || msAuth.profile?.name;
        if (uuid) {
          lastPresenceUuid = uuid;
          const pub = await republishActiveCape(app, uuid, gameDir, playerName);
          if (pub?.ok && !pub.skipped) {
            appendLog(`[X Client] Equipped saved cape for in-game · ${pub.title || 'cape'}`, 'info');
          }
        }
      } catch (err) {
        if (err?.code === 'LAUNCH_CANCELLED') throw err;
        appendLog(
          `[X Client] Cape setup skipped: ${err instanceof Error ? err.message : err}`,
          'warn',
        );
      }

      try {
        const { ensureTotemPack } = require('./totem.cjs');
        const totem = ensureTotemPack(app, gameDir);
        if (totem?.enabled) {
          appendLog('[X Client] Custom totem pack enabled', 'info');
        }
      } catch (err) {
        appendLog(
          `[X Client] Totem pack skipped: ${err instanceof Error ? err.message : err}`,
          'warn',
        );
      }

      try {
        const { ensureDiscPack } = require('./discs.cjs');
        const discs = await ensureDiscPack(app, gameDir);
        if (discs?.enabled) {
          appendLog(
            `[X Client] Custom disc pack enabled · ${discs.count || 0} track${discs.count === 1 ? '' : 's'}`,
            'info',
          );
        }
      } catch (err) {
        appendLog(
          `[X Client] Disc pack skipped: ${err instanceof Error ? err.message : err}`,
          'warn',
        );
      }
    }

    const syncHudForThisLaunch = () => {
      const { ensureHudBridgeMods } = require('./hudBridgeInject.cjs');
      const hud = ensureHudBridgeMods(app, gameDir, {
        mcVersion,
        loader: effectiveLoader,
        onLog: (line) => appendLog(line, 'info'),
      });
      try {
        require('./modMenu.cjs').setLaunchContext?.({
          mcVersion,
          loader: effectiveLoader,
          fabricHud: Boolean(hud?.fabricHud),
        });
      } catch {
        /* ignore */
      }
    };

    try {
      throwIfLaunchCancelled();
      syncHudForThisLaunch();
    } catch (err) {
      if (err?.code === 'LAUNCH_CANCELLED') throw err;
      appendLog(
        `[X Client] HUD bridge install skipped: ${err instanceof Error ? err.message : err}`,
        'warn',
      );
    }

    try {
      const { sanitizeModsForVersion } = require('./modSanitize.cjs');
      const cleaned = sanitizeModsForVersion(path.join(gameDir, 'mods'), mcVersion, {
        onLog: (line) => appendLog(line, 'info'),
      });
      if (cleaned.disabled || cleaned.enabled) {
        appendLog(
          `[X Client] Mods cleaned for ${mcVersion} · disabled ${cleaned.disabled}, restored ${cleaned.enabled}`,
          'info',
        );
      }
    } catch (err) {
      appendLog(
        `[X Client] Mod cleanup skipped: ${err instanceof Error ? err.message : err}`,
        'warn',
      );
    }

    try {
      throwIfLaunchCancelled();
      if (fpsBoostOn && perf.shouldInstallMods(app)) {
        broadcastLaunchProgress(60, 'Installing FPS boost mods…');
      }
      const { syncPerformanceMods } = require('./perfMods.cjs');
      const perfMods = await syncPerformanceMods(app, gameDir, {
        mcVersion,
        loader: effectiveLoader,
        wantedMods: sync.wantedMods,
        enabled: fpsBoostOn && perf.shouldInstallMods(app),
        onLog: (line) => appendLog(line, 'info'),
      });
      if (perfMods?.installed?.length) {
        appendLog(
          `[X Client] FPS Boost · ${perfMods.installed.length} performance mod(s) ready`,
          'info',
        );
      }
      // Only drop jars we parked (FPS Boost managed), never strip modpack Sodium/etc.
      if (!(fpsBoostOn && perf.shouldInstallMods(app)) && Array.isArray(sync.wantedMods)) {
        const parkedSet = new Set((perfMods?.parked || []).map(String));
        sync.wantedMods = sync.wantedMods.filter((n) => !parkedSet.has(n));
      } else if (Array.isArray(perfMods?.managed) && Array.isArray(sync.wantedMods)) {
        for (const n of perfMods.managed) {
          if (n && !sync.wantedMods.includes(n)) sync.wantedMods.push(n);
        }
      }
    } catch (err) {
      if (err?.code === 'LAUNCH_CANCELLED') throw err;
      appendLog(
        `[X Client] FPS Boost mods skipped: ${err instanceof Error ? err.message : err}`,
        'warn',
      );
    }

    try {
      throwIfLaunchCancelled();
      const { ensureShaderLoader } = require('./shaders.cjs');
      const shaders = await ensureShaderLoader(app, gameDir, {
        mcVersion,
        loader: effectiveLoader,
        onLog: (line) => appendLog(line, 'info'),
      });
      if (shaders.message) appendLog(`[X Client] ${shaders.message}`, 'warn');
      if (Array.isArray(sync.wantedMods)) {
        for (const n of shaders.installed || []) {
          if (!sync.wantedMods.includes(n)) sync.wantedMods.push(n);
        }
      }
    } catch (err) {
      if (err?.code === 'LAUNCH_CANCELLED') throw err;
      appendLog(
        `[X Client] Shader loader skipped: ${err instanceof Error ? err.message : err}`,
        'warn',
      );
    }

    try {
      throwIfLaunchCancelled();
      const { ensureFabricApiForVersion } = require('./perfMods.cjs');
      const api = await ensureFabricApiForVersion(app, gameDir, {
        mcVersion,
        loader: effectiveLoader,
        onLog: (line) => appendLog(line, 'info'),
      });
      if (api?.installed && Array.isArray(sync.wantedMods)) {
        sync.wantedMods.push(api.installed);
      } else if (api?.kept && Array.isArray(sync.wantedMods) && !sync.wantedMods.includes(api.kept)) {
        sync.wantedMods.push(api.kept);
      }
    } catch (err) {
      if (err?.code === 'LAUNCH_CANCELLED') throw err;
      appendLog(
        `[X Client] Fabric API check skipped: ${err instanceof Error ? err.message : err}`,
        'warn',
      );
    }

    throwIfLaunchCancelled();
    broadcastLaunchProgress(62, 'Checking Java…');

    const modsCount = countMods(gameDir);
    appendLog(`[X Client] Mods ready: ${modsCount} jar(s) in mods folder`, 'info');
    if (effectiveLoader === 'vanilla' && modsCount > 0) {
      effectiveLoader = 'fabric';
      appendLog(
        `[X Client] Loader adjusted · vanilla → fabric (${modsCount} mod jar(s) on disk)`,
        'warn',
      );
    }
    try {
      syncHudForThisLaunch();
    } catch (err) {
      appendLog(
        `[X Client] HUD bridge install skipped: ${err instanceof Error ? err.message : err}`,
        'warn',
      );
    }

    try {
      const wanted = new Set(sync.wantedMods || []);
      const modsDirNow = path.join(gameDir, 'mods');
      if (fs.existsSync(modsDirNow)) {
        for (const f of fs.readdirSync(modsDirNow)) {
          if ((isProtectedGameMod(f) || require('./shaders.cjs').keepsShaderLoader(gameDir, f)) && f.toLowerCase().endsWith('.jar')) wanted.add(f);
        }
      }
      const enforced = disableUnlistedModJars(modsDirNow, wanted, {
        gameDir,
        onLog: (line) => appendLog(line, 'info'),
      });
      if (enforced.disabled) {
        appendLog(
          `[X Client] ${enforced.disabled} jar(s) disabled, only enabled library mods will load`,
          'info',
        );
      }
    } catch (err) {
      appendLog(
        `[X Client] Could not enforce enabled mods: ${err instanceof Error ? err.message : err}`,
        'warn',
      );
    }

    const {
      requiredJavaMajor,
      getJavaRequirement,
      ensureTemurin25,
    } = require('./javaRuntime.cjs');
    const preferJava = requiredJavaMajor(mcVersion);
    if (preferJava >= 25) {
      // Mojang's Java 25.0.1 crashes 26.x on resource-loading threads; this installs/updates Temurin 25 first.
      broadcastLaunchProgress(66, 'Checking Java');
      await ensureTemurin25(app, { onLog: (line) => appendLog(line, 'info') });
      throwIfLaunchCancelled();
    }
    const javaReq = getJavaRequirement(app, mcVersion, findJava);
    const javaPath = javaReq.javaPath || findJava(preferJava);
    if (!javaPath) {
      broadcastLaunchProgress(0, 'Java required');
      return {
        ok: false,
        running: false,
        gameDir,
        needsJavaDownload: true,
        javaMajor: javaReq.major,
        javaLabel: javaReq.label,
        javaComponent: javaReq.component,
        message:
          javaReq.message ||
          `${javaReq.label} is required. Download it into X Client, then try Play again.`,
      };
    }
    appendLog(`[X Client] Using Java: ${javaPath}`, 'info');
    broadcastLaunchProgress(70, 'Java ready');
    throwIfLaunchCancelled();

    let versionNumber = mcVersion;
    let versionType = /^\d{2}\.\d/.test(mcVersion) || /snapshot|pre|rc|w\d/i.test(mcVersion)
      ? 'snapshot'
      : 'release';
    let customVersion;

    // Mods need a mod loader, install Fabric when selected (default)
    if (effectiveLoader === 'fabric' || effectiveLoader === 'quilt') {
      try {
        broadcastLaunchProgress(78, 'Installing Fabric…');
        const fabric = await ensureFabricProfile(gameDir, mcVersion);
        customVersion = fabric.id;
        appendLog(
          `[X Client] Fabric profile · ${fabric.id} (loader ${fabric.loaderVersion})${fabric.fromCache ? ' · local cache' : ''}`,
          'info',
        );
      } catch (err) {
        if (err?.code === 'LAUNCH_CANCELLED') throw err;
        // Fall back to vanilla version folder name; mods may not load without Fabric
        customVersion = undefined;
        if (modsCount > 0) {
          return {
            ok: false,
            gameDir,
            message: `Could not install Fabric for ${mcVersion}: ${err.message}. Pick a Fabric-supported version, then Play again.`,
          };
        }
      }
    }

    throwIfLaunchCancelled();
    broadcastLaunchProgress(88, 'Starting Minecraft…');

    if (modsCount > 0 && !customVersion) {
      broadcastLaunchProgress(0, 'Fabric required');
      return {
        ok: false,
        running: false,
        gameDir,
        message:
          `You have ${modsCount} mod(s) in the mods folder but Fabric did not install. Check your connection and try Play again.`,
      };
    }

    const {
      quickPlayForVersion,
      ensureServerListed,
      normalizeAddress,
      saveLastServer,
    } = require('./servers.cjs');
    const joinAddress = normalizeAddress(serverAddress);
    let quickPlay;
    if (joinAddress) {
      try {
        await ensureServerListed(app, joinAddress, serverName || joinAddress);
      } catch (err) {
        appendLog(
          `[X Client] Could not update servers.dat: ${err instanceof Error ? err.message : err}`,
          'warn',
        );
      }
      try {
        saveLastServer(app, joinAddress);
      } catch {
        /* ignore */
      }
      try {
        require('./modMenu.cjs').setConnectedServer?.(joinAddress);
      } catch {
        /* ignore */
      }
      quickPlay = quickPlayForVersion(mcVersion, joinAddress);
      appendLog(`[X Client] Auto-join server · ${joinAddress}`, 'info');
    } else {
      try {
        require('./modMenu.cjs').setConnectedServer?.(null);
      } catch {
        /* ignore */
      }
    }

    const customArgs = [...perf.mergeJvmArgs(parseArgString(javaArgs), {
      enabled: fpsBoostOn,
      // Java that actually runs the game: the matched runtime, or a fallback we have to probe.
      javaMajor: javaReq?.javaPath ? javaReq.major : javaMajorVersion(javaPath),
    })];
    if (
      (effectiveLoader === 'fabric' || effectiveLoader === 'quilt') &&
      !customArgs.some((arg) => String(arg).includes('fabric.noGui'))
    ) {
      // Fabric's own Swing dialog is the "Incompatible mods found!" window.
      // Skip it so X Client can show its screen when the game exits.
      customArgs.push('-Dfabric.noGui=true');
    }
    const customEnv = perf.boostEnv(parseEnvString(envVars), { enabled: fpsBoostOn });
    pendingPostExitHook = String(postExitHook || '').trim();
    if (preLaunchHook) {
      runHookCommand(preLaunchHook, 'Pre-launch hook');
    }
    // Video settings are only changed when the player opted into "Competitive video settings";
    // otherwise options.txt and Sodium's config stay exactly as they left them.
    const changeVideo = fpsBoostOn && perf.getStatus().applyVideoSettings === true;
    if (changeVideo) {
      try {
        perf.applyVideoOptions(gameDir, { enabled: true, applyVideo: true });
        appendLog('[X Client] FPS Boost · competitive video settings applied (your FPS cap kept)', 'info');
      } catch (err) {
        appendLog(
          `[X Client] FPS Boost video settings skipped: ${err instanceof Error ? err.message : err}`,
          'warn',
        );
      }
    }
    if (changeVideo) try {
      const stutter = perf.applyCameraStutterFixes(gameDir);
      if (stutter?.optionsChanged || stutter?.sodium?.changed) {
        appendLog(
          '[X Client] Smooth look · NVIDIA threaded GL off · VSync off · Sodium culling restored',
          'info',
        );
      }
    } catch (err) {
      appendLog(
        `[X Client] Camera stutter fixes skipped: ${err instanceof Error ? err.message : err}`,
        'warn',
      );
    }
    if (customArgs.length) {
      appendLog(`[X Client] Extra Java args · ${customArgs.join(' ')}`, 'info');
    }
    if (Object.keys(customEnv).length) {
      appendLog(
        `[X Client] Custom env · ${Object.keys(customEnv).join(', ')}`,
        'info',
      );
    }
    if (wrapperCommand) {
      appendLog(`[X Client] Wrapper · ${wrapperCommand}`, 'info');
    }

    // A second account launched while this game runs reuses exactly this setup.
    lastLaunchSetup = {
      profileId: launchProfileId,
      requestedMc: String(profileMcVersion || ''),
      loader: effectiveLoader,
      gameDir,
      mcRoot,
      mcVersion,
      versionNumber,
      versionType,
      customVersion,
      javaPath,
      maxMem,
      minMem,
      customArgs,
      customEnv,
      wrapperCommand: String(wrapperCommand || '').trim(),
    };

    const launcher = new Client();
    activeLaunchClient = launcher;

    const opts = {
      authorization: auth,
      root: gameDir,
      version: {
        number: versionNumber,
        type: versionType,
        ...(customVersion ? { custom: customVersion } : {}),
      },
      memory: {
        max: maxMem,
        min: minMem,
      },
      javaPath,
      ...(quickPlay ? { quickPlay } : {}),
      ...(customArgs.length ? { customArgs } : {}),
      customEnv,
      wrapperCommand: String(wrapperCommand || '').trim(),
      overrides: {
        detached: true,
        ...(fs.existsSync(path.join(mcRoot, 'assets'))
          ? { assetRoot: path.join(mcRoot, 'assets') }
          : {}),
        ...(fs.existsSync(path.join(mcRoot, 'libraries'))
          ? { libraryRoot: path.join(mcRoot, 'libraries') }
          : {}),
      },
    };

    return await new Promise((resolve) => {
      let settled = false;
      const done = (result) => {
        if (settled) return;
        settled = true;
        activeLaunchClient = null;
        if (result?.cancelled) {
          broadcastLaunchProgress(0, 'Launch cancelled');
        } else if (result?.ok) {
          broadcastLaunchProgress(100, 'Minecraft started');
        }
        resolve(result);
      };

      let cancelWatch = null;
      const timer = setTimeout(() => {
        if (cancelWatch) clearInterval(cancelWatch);
        if (isLaunchCancelled()) {
          done(cancelledLaunchResult(gameDir));
          return;
        }
        // Still booting: mark running if we already have a pid
        done({
          ok: true,
          gameDir,
          running: isGameRunning(),
          pid: activeGame.pid,
          message: `Starting Minecraft ${mcVersion} with ${modsCount} mod(s)…`,
        });
      }, 8000);

      cancelWatch = setInterval(() => {
        if (!isLaunchCancelled()) return;
        clearInterval(cancelWatch);
        clearTimeout(timer);
        if (activeGame.pid) {
          closeGame();
        }
        done(cancelledLaunchResult(gameDir));
      }, 200);

      launcher.on('debug', (e) => {
        if (typeof e === 'string' && e.trim()) {
          appendLog(e, /error|fail|unable/i.test(e) ? 'error' : 'debug');
        }
      });

      launcher.on('close', (code) => {
        // Prefer process tracker; this is a fallback if MCLC emits close without our handlers
        if (activeGame.pid) {
          handleGameExit(code, gameDir);
        }
        if (!settled && code && code !== 0) {
          clearTimeout(timer);
          clearInterval(cancelWatch);
          if (isLaunchCancelled()) {
            done(cancelledLaunchResult(gameDir));
            return;
          }
          const incompatible = collectIncompatible(gameDir);
          done({
            ok: false,
            gameDir,
            running: false,
            crashed: true,
            incompatible,
            message: incompatible
              ? 'Incompatible mods. Minecraft could not start.'
              : `Minecraft exited early (code ${code}). Check the Logs tab for the crash report.`,
          });
        }
      });

      launcher
        .launch(opts)
        .then((proc) => {
          clearTimeout(timer);
          clearInterval(cancelWatch);
          if (isLaunchCancelled()) {
            if (proc?.pid) {
              activeGame = {
                pid: proc.pid,
                proc,
                pendingLauncher: false,
                launcherPid: null,
              };
              closeGame();
            }
            done(cancelledLaunchResult(gameDir));
            return;
          }
          if (!proc) {
            done({
              ok: false,
              gameDir,
              running: false,
              message: 'Failed to start Minecraft process.',
            });
            return;
          }
          const pid = trackProcess(proc, gameDir);
          broadcastGames();
          appendLog(`[X Client] Minecraft started (pid ${pid})`, 'info');
          done({
            ok: true,
            gameDir,
            running: true,
            pid,
            message: `Minecraft started with X Client (${mcVersion}, ${loader}) · ${modsCount} mod(s)${copied ? ` · ${copied} file(s) synced` : ''}`,
          });
        })
        .catch(async (err) => {
          clearTimeout(timer);
          clearInterval(cancelWatch);
          if (isLaunchCancelled()) {
            done(cancelledLaunchResult(gameDir));
            return;
          }
          // Last resort: official Minecraft launcher with X Client workDir
          const official = findOfficialMinecraftLauncher();
          if (official) {
            const child = spawn(official, ['--workDir', gameDir], {
              detached: true,
              stdio: 'ignore',
              cwd: path.dirname(official),
            });
            child.unref();
            // Do not track launcher PID as the game PID, overlays attach once java appears.
            trackOfficialLauncherFallback(child, gameDir);
            done({
              ok: true,
              gameDir,
              running: true,
              pid: null,
              message: `Opened Minecraft Launcher in X Client folder. Click Play. (${err.message})`,
            });
            return;
          }
          done({
            ok: false,
            gameDir,
            running: false,
            message: `Could not launch Minecraft: ${err.message}. Install Minecraft: Java Edition, add mods in X Client, then try again.`,
          });
        });
    });
  } catch (err) {
    if (err?.code === 'LAUNCH_CANCELLED' || isLaunchCancelled()) {
      appendLog('[X Client] Launch cancelled', 'warn');
      broadcastLaunchProgress(0, 'Launch cancelled');
      return cancelledLaunchResult(gameDir);
    }
    throw err;
  } finally {
    if (!isGameRunning()) {
      activeLaunchClient = null;
    }
  }
}

/**
 * Extra games started with another saved account while the main one is running. They share the
 * main game's folder (worlds, settings) but load mods from their own copy, so turning mods on or
 * off or removing them works for the next game while others keep playing.
 * Overlays, playtime and the Logs tab stay with the main game.
 * usesMainMods: a game found again after X Client was restarted, still loading from the main mods folder.
 * @type {Map<number, { name: string, uuid: string, payload?: any, usesMainMods?: boolean }>}
 */
const secondGames = new Map();
/** Accounts whose second game is being started right now. */
const launchingSecond = new Set();
let secondWatch = null;
/** @type {null | Record<string, any>} */
let lastLaunchSetup = null;
let mainAccount = { uuid: '', name: '' };

function plainUuid(id) {
  return String(id || '').replace(/-/g, '').toLowerCase();
}

function isSecondGamePid(pid) {
  return Boolean(pid) && secondGames.has(Number(pid));
}

function pruneSecondGames() {
  for (const [pid, g] of [...secondGames.entries()]) {
    if (isProcessAlive(pid)) continue;
    secondGames.delete(pid);
    appendLog(`[X Client · ${g.name}] Closed`, 'info');
    broadcastGames();
  }
  if (!secondGames.size && secondWatch) {
    clearInterval(secondWatch);
    secondWatch = null;
  }
}

function listSecondGames() {
  pruneSecondGames();
  return [...secondGames.entries()].map(([pid, g]) => ({ pid, name: g.name }));
}

function getSecondGame(pid) {
  return secondGames.get(Number(pid)) || null;
}

/** True while some game has the main mods folder open. */
function mainModsBusy() {
  if (isGameRunning()) return true;
  pruneSecondGames();
  return [...secondGames.values()].some((g) => g.usesMainMods);
}

/** Every Minecraft open from X Client, by account. */
function listGames() {
  const games = [...secondGames.entries()].map(([pid, g]) => ({ pid, uuid: g.uuid, name: g.name, main: false }));
  if (activeGame.pid || activeGame.pendingLauncher) {
    games.unshift({ pid: activeGame.pid || 0, uuid: mainAccount.uuid, name: mainAccount.name, main: true });
  }
  return games;
}

function runningGamesFile(gameDir) {
  return path.join(gameDir, 'running-games.json');
}

let gamesSnapshot = '';
function broadcastGames() {
  const games = listGames();
  const snap = JSON.stringify(games);
  if (snap === gamesSnapshot) return;
  gamesSnapshot = snap;
  for (const win of getMainWindows()) {
    try {
      win.webContents.send('games-changed', games);
    } catch {
      /* ignore */
    }
  }
  const gameDir = lastGameDir || lastLaunchSetup?.gameDir;
  if (!gameDir) return;
  try {
    // So a restarted X Client still knows these games. Holds no login tokens.
    fs.writeFileSync(
      runningGamesFile(gameDir),
      JSON.stringify({
        setup: lastLaunchSetup,
        games: games.map((g) => ({ ...g, usesMainMods: g.main || Boolean(secondGames.get(g.pid)?.usesMainMods) })),
      }),
      'utf8',
    );
  } catch {
    /* ignore */
  }
}

function watchSecondGames() {
  if (!secondWatch) {
    secondWatch = setInterval(pruneSecondGames, 2000);
    secondWatch.unref?.();
  }
}

/** Games still open from before X Client was restarted. */
async function adoptRunningGames(app) {
  const gameDir = xClientDir(app);
  let saved;
  try {
    saved = JSON.parse(fs.readFileSync(runningGamesFile(gameDir), 'utf8'));
  } catch {
    return;
  }
  if (!saved?.games?.length) return;
  const alive = await findGamePids(gameDir);
  for (const g of saved.games) {
    if (!alive.includes(g.pid) || g.pid === activeGame.pid || secondGames.has(g.pid)) continue;
    secondGames.set(g.pid, { name: g.name || 'Minecraft', uuid: plainUuid(g.uuid), usesMainMods: Boolean(g.usesMainMods) });
    appendLog(`[X Client · ${g.name || 'Minecraft'}] Still running (pid ${g.pid})`, 'info');
  }
  if (secondGames.size) {
    if (!lastLaunchSetup) lastLaunchSetup = saved.setup || null;
    watchSecondGames();
  }
  broadcastGames();
}

/**
 * Where a Play press for this account goes: 'second' alongside an open game, 'running' when the
 * account is already playing, otherwise 'main'.
 */
function routeLaunch(uuid) {
  const id = plainUuid(uuid);
  const main = isGameRunning();
  pruneSecondGames();
  const mine = (main && (!mainAccount.uuid || mainAccount.uuid === id)) || [...secondGames.values()].some((g) => g.uuid === id);
  if (mine) return 'running';
  return mainModsBusy() ? 'second' : 'main';
}

/** Close one account's game; without an account, the main game. */
function closeAccountGame(uuid) {
  const id = plainUuid(uuid);
  if (id) {
    for (const [pid, g] of secondGames.entries()) {
      if (g.uuid !== id) continue;
      try {
        if (process.platform === 'win32') {
          spawn('taskkill', ['/PID', String(pid), '/T', '/F'], { detached: true, stdio: 'ignore', windowsHide: true }).unref();
        } else {
          process.kill(pid, 'SIGTERM');
        }
      } catch (err) {
        return { ok: false, message: err instanceof Error ? err.message : 'Failed to close Minecraft' };
      }
      watchSecondGames();
      return { ok: true, message: `Closing Minecraft (${g.name})` };
    }
    if (mainAccount.uuid && mainAccount.uuid !== id) {
      return { ok: false, message: 'That account is not playing.' };
    }
  }
  return closeGame();
}

/**
 * This account's own mods folder: what the main game has, minus mods now turned off or removed,
 * plus mods turned on or added since. The running game's jars are only read.
 */
function prepareAccountMods(setup, uuid, payload, log) {
  const src = path.join(setup.gameDir, 'mods');
  const dest = path.join(setup.gameDir, 'account-mods', uuid);
  const { isBlocked, isPendingDelete } = require('./modOps.cjs');
  const { readFabricMod } = require('./modSanitize.cjs');
  fs.mkdirSync(dest, { recursive: true });
  const library = (payload.library || []).filter((i) => i?.kind === 'mod');
  const modpack = (payload.library || []).some((i) => i?.kind === 'modpack' && i.enabled !== false);
  const on = fs.existsSync(src) ? fs.readdirSync(src) : [];

  const off = new Set();
  const wanted = new Set();
  const extra = [];
  for (const item of library) {
    const names = findDiskJarsForItem(src, item);
    if (item.enabled === false) {
      for (const n of names) off.add(n);
      continue;
    }
    for (const n of names) wanted.add(n);
    if (names.some((n) => on.some((f) => f.toLowerCase() === n))) continue;
    // Off in the main game: its .disabled jar is already the build for this version.
    const spare = on
      .filter((f) => names.includes(f.toLowerCase().replace(/\.disabled$/, '')) && /\.jar\.disabled$/i.test(f))
      .map((f) => ({ f, t: fs.statSync(path.join(src, f)).mtimeMs }))
      .sort((a, b) => b.t - a.t)[0];
    if (spare) extra.push({ from: path.join(src, spare.f), name: spare.f.replace(/\.disabled$/i, '') });
    else if (item.filePath && /\.jar$/i.test(item.filePath) && fs.existsSync(item.filePath)) {
      extra.push({ from: item.filePath, name: path.basename(item.filePath) });
    }
  }

  const copies = new Map();
  for (const f of on) {
    if (!/\.jar$/i.test(f)) continue;
    if (!isProtectedGameMod(f)) {
      const key = f.toLowerCase();
      if (off.has(key) && !wanted.has(key)) continue;
      if (isPendingDelete(setup.gameDir, f) || isBlocked(setup.gameDir, { fileName: f })) continue;
    }
    copies.set(f.toLowerCase(), { from: path.join(src, f), name: f });
  }
  const ids = new Set([...copies.values()].map((c) => readFabricMod(c.from).id).filter(Boolean));
  for (const e of extra) {
    const id = readFabricMod(e.from).id;
    if (id && ids.has(id)) continue;
    if (id) ids.add(id);
    copies.set(e.name.toLowerCase(), e);
    wanted.add(e.name.toLowerCase());
  }

  for (const f of fs.readdirSync(dest)) {
    if (!copies.has(f.toLowerCase())) fs.rmSync(path.join(dest, f), { recursive: true, force: true });
  }
  for (const c of copies.values()) {
    const to = path.join(dest, c.name);
    if (shouldSkipCopy(c.from, to)) continue;
    fs.copyFileSync(c.from, to);
    const st = fs.statSync(c.from);
    fs.utimesSync(to, st.atime, st.mtime);
  }
  // Another profile's mod list: leave out the main profile's mods it doesn't have (needed libraries stay).
  if (payload.profileId && setup.profileId && payload.profileId !== setup.profileId && !modpack) {
    for (const f of copies.values()) {
      if (require('./shaders.cjs').keepsShaderLoader(setup.gameDir, f.name)) wanted.add(f.name.toLowerCase());
    }
    disableUnlistedModJars(dest, wanted, { onLog: log });
  }
  return { dir: dest, count: fs.readdirSync(dest).filter((f) => /\.jar$/i.test(f)).length };
}

/** Heap for a second game that still fits next to the first one. */
function secondHeap(setup) {
  const gb = (v) => {
    const m = /^(\d+(?:\.\d+)?)([GM])$/i.exec(String(v || ''));
    return m ? Number(m[1]) / (m[2].toUpperCase() === 'M' ? 1024 : 1) : 4;
  };
  const free = require('os').freemem() / 1024 ** 3;
  const max = Math.round(Math.min(gb(setup.maxMem), Math.max(2, free - 1.5)) * 1024);
  return { max: `${max}M`, min: `${Math.min(1024, max)}M` };
}

async function launchSecondInstance(app, payload = {}) {
  const fail = (message, extra = {}) => ({ ok: false, running: false, secondInstance: true, message, ...extra });
  const setup = lastLaunchSetup;
  if (!setup) return fail('Close the other Minecraft once and start it from X Client, then both accounts can play.');
  if (payload.mcVersion && setup.requestedMc && String(payload.mcVersion) !== setup.requestedMc) {
    return fail(`Both games need the same Minecraft version. The open one is ${setup.requestedMc}, so pick a ${setup.requestedMc} profile.`);
  }
  const account = plainUuid(payload.accountId);
  if (launchingSecond.has(account)) return fail('That account is already starting.');
  launchingSecond.add(account);
  launchCancelRequested = false;
  const cancelled = () => fail('Launch cancelled', { cancelled: true });
  let tag = '[X Client]';
  try {
    broadcastLaunchProgress(10, 'Checking Microsoft account…');
    const msAuth = await getLaunchAuth(app, { accountId: payload.accountId });
    if (!msAuth.ok || !msAuth.auth) return fail(msAuth.message || 'Sign in with that account again.');
    if (launchCancelRequested) return cancelled();
    const auth = msAuth.auth;
    const name = auth.name || msAuth.profile?.name || 'account';
    const uuid = plainUuid(auth.uuid);
    if (routeLaunch(uuid) === 'running') return fail(`${name} is already playing.`);

    const { normalizeAddress, quickPlayForVersion } = require('./servers.cjs');
    const joinAddress = normalizeAddress(payload.serverAddress);
    tag = `[X Client · ${name}]`;
    appendLog(`${tag} Starting another Minecraft with this account`, 'info');

    const customArgs = (setup.customArgs || []).filter((a) => !/^-D(fabric\.modsFolder|loader\.modsDir)=/.test(a));
    if (setup.loader === 'fabric' || setup.loader === 'quilt') {
      broadcastLaunchProgress(35, 'Preparing mods…');
      const mods = prepareAccountMods(setup, uuid, payload, (line) => appendLog(line, 'info'));
      customArgs.push(setup.loader === 'quilt' ? `-Dloader.modsDir=${mods.dir}` : `-Dfabric.modsFolder=${mods.dir}`);
      appendLog(`${tag} ${mods.count} mods in its own mods folder`, 'info');
    }
    if (launchCancelRequested) return cancelled();
    broadcastLaunchProgress(70, `Starting Minecraft as ${name}…`);
    const memory = secondHeap(setup);
    appendLog(`${tag} RAM ${memory.min}-${memory.max}`, 'info');
    // Two games: don't reserve the whole heap up front.
    const args = customArgs.filter((a) => a !== '-XX:+AlwaysPreTouch' && !/^-Xm[sx]/.test(a));

    const launcher = new Client();
    launcher.on('debug', (e) => {
      if (typeof e === 'string' && /error|fail|unable/i.test(e)) appendLog(`${tag} ${e}`, 'error');
    });
    const proc = await launcher.launch({
      authorization: auth,
      root: setup.gameDir,
      version: {
        number: setup.versionNumber,
        type: setup.versionType,
        ...(setup.customVersion ? { custom: setup.customVersion } : {}),
      },
      memory,
      javaPath: setup.javaPath,
      ...(joinAddress ? { quickPlay: quickPlayForVersion(setup.mcVersion, joinAddress) } : {}),
      ...(args.length ? { customArgs: args } : {}),
      customEnv: setup.customEnv,
      wrapperCommand: setup.wrapperCommand,
      overrides: {
        detached: true,
        ...(fs.existsSync(path.join(setup.mcRoot, 'assets')) ? { assetRoot: path.join(setup.mcRoot, 'assets') } : {}),
        ...(fs.existsSync(path.join(setup.mcRoot, 'libraries'))
          ? { libraryRoot: path.join(setup.mcRoot, 'libraries') }
          : {}),
      },
    });
    if (!proc?.pid) return fail('Failed to start the second Minecraft.');
    if (launchCancelRequested) {
      try {
        process.kill(proc.pid);
      } catch {
        /* already gone */
      }
      return cancelled();
    }
    secondGames.set(proc.pid, { name, uuid, payload: { ...payload, accountId: payload.accountId } });
    const onEnd = (code) => {
      if (!secondGames.has(proc.pid)) return;
      secondGames.delete(proc.pid);
      appendLog(`${tag} Closed${code ? ` (code ${code})` : ''}`, code ? 'warn' : 'info');
      broadcastGames();
    };
    proc.once('exit', onEnd);
    proc.once('close', onEnd);
    try {
      proc.unref?.();
    } catch {
      /* ignore */
    }
    watchSecondGames();
    broadcastGames();
    broadcastLaunchProgress(100, 'Minecraft started');
    appendLog(`${tag} Minecraft started (pid ${proc.pid})`, 'info');
    return { ok: true, running: true, secondInstance: true, pid: proc.pid, message: `Started Minecraft as ${name}` };
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    appendLog(`${tag} Could not start: ${msg}`, 'error');
    return fail(`Could not start a second Minecraft: ${msg}`);
  } finally {
    launchingSecond.delete(account);
  }
}

async function syncGameLibrary(app, payload = {}) {
  if (mainModsBusy()) {
    appendLog('[X Client] Library sync skipped because Minecraft is running', 'info');
    return {
      ok: true,
      skipped: true,
      gameDir: ensureGameDirs(xClientDir(app)),
      message: 'Minecraft is running, so library sync was skipped',
    };
  }
  const gameDir = ensureGameDirs(xClientDir(app));
  const result = await syncLibraryFiles(app, gameDir, payload.library || [], {
    mcVersion: payload.mcVersion,
    loader: payload.loader || 'fabric',
    onLog: (line) => appendLog(line, 'info'),
    // Never tie library sync to launch cancellation
    isCancelled: () => false,
  });
  try {
    const wanted = new Set(result.wantedMods || []);
    const modsDirNow = path.join(gameDir, 'mods');
    if (fs.existsSync(modsDirNow)) {
      for (const f of fs.readdirSync(modsDirNow)) {
        if ((isProtectedGameMod(f) || require('./shaders.cjs').keepsShaderLoader(gameDir, f)) && f.toLowerCase().endsWith('.jar')) wanted.add(f);
      }
    }
    const enforced = disableUnlistedModJars(modsDirNow, wanted, {
      gameDir,
      onLog: (line) => appendLog(line, 'info'),
    });
    if (enforced.disabled) {
      appendLog(
        `[X Client] ${enforced.disabled} jar(s) disabled, only enabled library mods will load`,
        'info',
      );
    }
  } catch (err) {
    appendLog(
      `[X Client] Could not enforce enabled mods: ${err instanceof Error ? err.message : err}`,
      'warn',
    );
  }
  return {
    ok: true,
    gameDir,
    ...result,
    message:
      result.resourcePacks > 0
        ? `Synced library · ${result.resourcePacks} resource pack(s) in resourcepacks`
        : 'Synced library to game folder',
  };
}

/**
 * Explicit uninstall only: delete library files from mods/resourcepacks.
 * Must never be used for disable / profile sync, those rename to *.disabled.
 */
function removeGameLibraryFiles(app, payload = {}) {
  const gameDir = ensureGameDirs(xClientDir(app));
  const modsDir = path.join(gameDir, 'mods');
  const packsDir = path.join(gameDir, 'resourcepacks');
  const managed = loadManagedManifest(gameDir);
  const files = Array.isArray(payload.files) ? payload.files : [];
  const { enqueuePending, tryUnlink, rememberRemoved } = require('./modOps.cjs');
  let removed = 0;
  let pending = 0;
  const dropMods = new Set();
  const dropPacks = new Set();

  for (const raw of files) {
    rememberRemoved(gameDir, raw);
    const asPackHint = looksLikeResourcePack(raw, raw?.fileName || raw?.filePath);
    const names = asPackHint
      ? require('./modOps.cjs').collectFileNames(raw)
      : findDiskJarsForItem(modsDir, raw);
    if (!names.length) continue;

    for (const base of names) {
      if (isProtectedGameMod(base)) continue;
      const asPack = looksLikeResourcePack(raw, base);
      const dirs = asPack ? [packsDir, modsDir] : [modsDir, packsDir];
      let did = false;
      let stillThere = false;
      for (const destDir of dirs) {
        const dest = path.join(destDir, base);
        const disabled = `${dest}.disabled`;
        if (fs.existsSync(dest) || fs.existsSync(disabled)) {
          const gone = tryUnlink(dest) && tryUnlink(disabled);
          if (gone) did = true;
          else if (fs.existsSync(dest) || fs.existsSync(disabled)) stillThere = true;
        }
      }
      if (did) {
        removed += 1;
        appendLog(
          `[X Client] Uninstalled ${asPack ? 'resourcepack' : 'mod'} from game · ${base}`,
          'info',
        );
      }
      if (stillThere) {
        enqueuePending(gameDir, {
          op: 'delete',
          fileName: base,
          kind: asPack ? 'resourcepack' : 'mod',
        });
        pending += 1;
        appendLog(
          `[X Client] ${base} is in use, will remove it the next time Minecraft launches`,
          'warn',
        );
      }
      dropPacks.add(base.toLowerCase());
      dropMods.add(base.toLowerCase());
    }
  }

  saveManagedManifest(gameDir, {
    mods: (managed.mods || []).filter((n) => !dropMods.has(String(n).toLowerCase())),
    resourcepacks: (managed.resourcepacks || []).filter(
      (n) => !dropPacks.has(String(n).toLowerCase()),
    ),
  });

  const message = pending
    ? `Queued ${pending} file(s) to remove on next launch${removed ? ` · ${removed} already deleted` : ''}`
    : removed > 0
      ? `Removed ${removed} file(s) from the game folder`
      : 'Nothing to remove from the game folder';

  return {
    ok: true,
    gameDir,
    removed,
    pending,
    message,
  };
}

function forgetRemovedMods(app, hints = {}) {
  const gameDir = ensureGameDirs(xClientDir(app));
  require('./modOps.cjs').forgetRemoved(gameDir, hints);
  return { ok: true };
}

function getPlaytime(app, profileId) {
  lastApp = app || lastApp;
  return playtime.getPlaytime(app || lastApp, profileId || launchProfileId);
}

function flushPlaytime(app) {
  lastApp = app || lastApp;
  if (playtime.hasActiveSession()) {
    return playtime.flush(lastApp);
  }
  if (lastApp) playtime.ensureStore(lastApp);
  return true;
}

/** Adjust this launch only: never rewrite the saved profile loader. */
function normalizeLaunchPayload(app, payload = {}) {
  const gameDir = ensureGameDirs(xClientDir(app));
  const library = Array.isArray(payload.library) ? payload.library : [];
  const modsOnDisk = countMods(gameDir);
  const effectiveLoader = resolveLaunchLoader(payload.loader || 'fabric', library, modsOnDisk);
  return { ...payload, loader: effectiveLoader };
}

module.exports = {
  launchXClientGame,
  launchSecondInstance,
  listSecondGames,
  getSecondGame,
  listGames,
  routeLaunch,
  closeAccountGame,
  adoptRunningGames,
  isProcessAlive,
  prepareAccountMods,
  normalizeLaunchPayload,
  cancelLaunch,
  syncGameLibrary,
  removeGameLibraryFiles,
  forgetRemovedMods,
  installResourcePackToGame,
  scanGameLibraryFiles,
  xClientDir,
  ensureGameDirs,
  syncLibraryFiles,
  isGameRunning,
  getGamePid,
  closeGame,
  getLogs,
  clearLogs,
  copyLogs,
  appendLog,
  findJava,
  getPlaytime,
  flushPlaytime,
  finalizePlaytime,
};
// Parity harness only: the log helpers launchGame keeps to itself.
module.exports.__test = {
  classifyLogLine, redactSecrets, isKillLogLine, parseArgString, parseEnvString, readNewestCrashReport, readLatestLogTail, broadcastLaunchProgress,
  disableUnlistedModJars, findCachedLibraryFile, fileStem, nameHasMcVersion, looksLikeResourcePack, resolveLaunchLoader, libraryHasEnabledMods,
  findDiskJarsForItem, selectedResourcePacks, loadManagedManifest, isProtectedGameMod,
  guessJavaMajorFromPath, javaMajorVersion, collectJavaCandidates, findLocalFabricProfile, ensureFabricProfile, findOfficialMinecraftLauncher,
};
// Parity harness only: the game-session state machine and a way to set the launch's state.
module.exports.__test.launchSteps = testLaunchSteps;
module.exports.__test.session = {
  trackProcess, trackOfficialLauncherFallback, handleGameExit, formatPlaytimeShort, normalizeMemory, waitForLeftoverMinecraft,
  mainModsBusy, broadcastGames, applyGameBoost, boostGameWhenLoaded, secondHeap, runHookCommand,
  set(o) {
    if ('app' in o) lastApp = o.app;
    if ('profileId' in o) launchProfileId = o.profileId;
    if ('presenceUuid' in o) lastPresenceUuid = o.presenceUuid;
    if ('mainAccount' in o) mainAccount = o.mainAccount;
    if ('gameDir' in o) lastGameDir = o.gameDir;
    if ('setup' in o) lastLaunchSetup = o.setup;
    if ('postExitHook' in o) pendingPostExitHook = o.postExitHook;
    if ('startedAt' in o) launchStartedAt = o.startedAt;
  },
  // What launchSecondInstance does once a second game is running, and when it ends.
  addSecond(pid, g) {
    secondGames.set(pid, g);
    watchSecondGames();
    broadcastGames();
  },
  secondEnd(pid, code, tag) {
    if (!secondGames.has(pid)) return;
    secondGames.delete(pid);
    appendLog(`${tag} Closed${code ? ` (code ${code})` : ''}`, code ? 'warn' : 'info');
    broadcastGames();
  },
};
