/**
 * Install X Client HUD Fabric mods into the game mods folder.
 * Primary in-game HUD is xclient-hud; armor-hud / fps-hud remain as optional JSON bridges.
 */
const fs = require('fs');
const path = require('path');

const BRIDGE_MODS = [
  {
    id: 'xclient-hud',
    pattern: /^xclient-hud-.*\.jar$/i,
    projectRel: path.join('custom minecraft pack', 'xclient-hud', 'build', 'libs'),
  },
  {
    id: 'xclient-title',
    pattern: /^xclient-title-.*\.jar$/i,
    projectRel: path.join('electron', 'assets', 'mods'),
  },
  // View Model is part of xclient-hud now (a Right Shift menu module). The old standalone xclient-viewmodel jar
  // has the same mod id, so launch deletes it (see removeOldViewModel).
  {
    id: 'armor-hud',
    pattern: /^armor-hud-.*\.jar$/i,
    projectRel: path.join('custom minecraft pack', 'armor-hud', 'build', 'libs'),
  },
  {
    id: 'fps-hud',
    pattern: /^fps-hud-.*\.jar$/i,
    projectRel: path.join('custom minecraft pack', 'fps-hud', 'build', 'libs'),
  },
];

function bundledModsDir() {
  return path.join(__dirname, 'assets', 'mods');
}

function pickNewestJar(dir, pattern) {
  if (!dir || !fs.existsSync(dir)) return null;
  const jars = fs
    .readdirSync(dir)
    .filter((n) => pattern.test(n) && !/sources|dev|javadoc/i.test(n))
    .map((n) => {
      const full = path.join(dir, n);
      try {
        return { name: n, full, mtime: fs.statSync(full).mtimeMs };
      } catch {
        return null;
      }
    })
    .filter(Boolean)
    .sort((a, b) => b.mtime - a.mtime);
  return jars[0] || null;
}

/** Minecraft versions with their own builds in assets/mods/<version>/ (26.2 builds sit in assets/mods). */
const VERSIONED_BUILDS = ['26.3'];

function mcMinor(mcVersion) {
  const m = String(mcVersion || '').trim().match(/^(\d+)\.(\d+)/);
  return m ? `${m[1]}.${m[2]}` : '';
}

/** The folder of builds for this Minecraft version, or null for the base (26.2) builds. */
function versionedModsDir(mcVersion) {
  const minor = mcMinor(mcVersion);
  return VERSIONED_BUILDS.includes(minor) ? path.join(bundledModsDir(), minor) : null;
}

function resolveBridgeJar(entry, mcVersion) {
  const versioned = versionedModsDir(mcVersion);
  // A version with its own builds only ever uses those: a 26.2 jar would crash 26.3 at startup.
  if (versioned) return pickNewestJar(versioned, entry.pattern);
  const bundled = pickNewestJar(bundledModsDir(), entry.pattern);
  if (bundled) return bundled;

  const repoRoot = path.resolve(__dirname, '..', '..');
  const altRoot = path.resolve(__dirname, '..');
  for (const root of [repoRoot, altRoot]) {
    const libs = path.join(root, entry.projectRel);
    const found = pickNewestJar(libs, entry.pattern);
    if (found) return found;
  }

  const codingSibling = path.resolve(__dirname, '..', '..', 'custom minecraft pack', entry.id, 'build', 'libs');
  return pickNewestJar(codingSibling, entry.pattern);
}

function parseModVersion(fileName) {
  const m = String(fileName || '').match(/-(\d+(?:\.\d+)*)\.jar$/i);
  if (!m) return null;
  return m[1].split('.').map((p) => Number(p) || 0);
}

function versionCmp(a, b) {
  const na = parseModVersion(a);
  const nb = parseModVersion(b);
  if (!na || !nb) return 0;
  const len = Math.max(na.length, nb.length);
  for (let i = 0; i < len; i += 1) {
    const d = (na[i] || 0) - (nb[i] || 0);
    if (d) return d;
  }
  return 0;
}

/**
 * Size first, then bytes. No timestamp shortcut: a 26.2 and a 26.3 build share a file name and could share a size,
 * and installing the wrong one crashes the game. These jars are small, so the byte check is cheap.
 */
function sameFile(a, b) {
  try {
    const sa = fs.statSync(a);
    const sb = fs.statSync(b);
    if (sa.size !== sb.size) return false;
    return fs.readFileSync(a).equals(fs.readFileSync(b));
  } catch {
    return false;
  }
}

/**
 * @param {{ exact?: boolean }} [opts] exact: always install this build. Switching Minecraft versions swaps
 *   between same-named 26.2 and 26.3 jars, so "keep the newer one" must not apply there.
 */
function installJar(modsDir, jarPath, pattern, { exact = false } = {}) {
  fs.mkdirSync(modsDir, { recursive: true });
  const base = path.basename(jarPath);
  const matches = fs.readdirSync(modsDir).filter((name) => pattern.test(name));
  // An older portable must not replace a newer HUD already in mods: keep only the newest one (two copies of a mod
  // stop Fabric from starting).
  const newer = exact ? null : matches.filter((n) => versionCmp(n, base) > 0).sort((a, b) => versionCmp(b, a))[0];
  if (newer) {
    for (const name of matches) {
      if (name !== newer) fs.rmSync(path.join(modsDir, name), { force: true });
    }
    return path.join(modsDir, newer);
  }
  for (const name of matches) {
    if (name === base) continue;
    try {
      fs.unlinkSync(path.join(modsDir, name));
    } catch {
      /* ignore */
    }
  }
  const dest = path.join(modsDir, base);
  if (!sameFile(jarPath, dest)) fs.copyFileSync(jarPath, dest);
  return dest;
}

/**
 * In-game Fabric HUD is built for Minecraft 26.2 (assets/mods) and 26.3 (assets/mods/26.3).
 * Other versions crash or refuse to launch if those jars stay in mods.
 */
function fabricHudSupported(mcVersion, loader) {
  const load = String(loader || '').toLowerCase();
  if (load !== 'fabric' && load !== 'quilt') return false;
  return /^26\.[23]($|[-._])/.test(String(mcVersion || '').trim());
}

/**
 * In-game video player (mods/xclient-video). Built for Minecraft 1.21.11 only; on any other
 * version it must not sit in mods (Fabric refuses to start), and the window player is used.
 */
const VIDEO_MOD = {
  id: 'xclient-video',
  pattern: /^xclient-video-.*\.jar$/i,
  projectRel: path.join('electron', 'assets', 'mods'),
};

function videoModSupported(mcVersion, loader) {
  const load = String(loader || '').toLowerCase();
  if (load !== 'fabric' && load !== 'quilt') return false;
  return /^1\.21\.11($|[-._])/.test(String(mcVersion || '').trim());
}

function syncVideoMod(app, modsDir, opts, log) {
  if (!videoModSupported(opts.mcVersion, opts.loader)) {
    removeMatchingJars(modsDir, VIDEO_MOD.pattern, log);
    try {
      removeMatchingJars(path.join(app.getPath('appData'), '.xclient', 'mods'), VIDEO_MOD.pattern, () => {});
    } catch {
      /* ignore */
    }
    return;
  }
  const jar = resolveBridgeJar(VIDEO_MOD);
  if (!jar) {
    log('[X Client] Video mod: no jar found (run node mods/xclient-video/build.cjs).');
    return;
  }
  const dest = installJar(modsDir, jar.full, VIDEO_MOD.pattern);
  log(`[X Client] Video mod ready · ${path.basename(dest)}`);
}

function removeMatchingJars(modsDir, pattern, log) {
  if (!modsDir || !fs.existsSync(modsDir)) return [];
  const removed = [];
  for (const name of fs.readdirSync(modsDir)) {
    if (!pattern.test(name)) continue;
    try {
      fs.unlinkSync(path.join(modsDir, name));
      removed.push(name);
      log(`[X Client] HUD mod not used on this version · removed ${name}`);
    } catch (err) {
      log(`[X Client] Could not remove ${name}: ${err instanceof Error ? err.message : err}`);
    }
  }
  return removed;
}

/** The standalone View Model mod is built into the HUD mod now; both loaded together would stop the game. */
function removeOldViewModel(modsDir, log) {
  if (!modsDir || !fs.existsSync(modsDir)) return;
  for (const name of fs.readdirSync(modsDir)) {
    if (!/^xclient-viewmodel-.*.jar(.disabled)?$/i.test(name)) continue;
    try {
      fs.unlinkSync(path.join(modsDir, name));
      log(`[X Client] View Model is in the Right Shift menu now · removed ${name}`);
    } catch (err) {
      log(`[X Client] Could not remove ${name}: ${err instanceof Error ? err.message : err}`);
    }
  }
}

/**
 * @param {import('electron').App} app
 * @param {string} gameDir
 * @param {{ onLog?: (msg: string) => void, mcVersion?: string, loader?: string }} [opts]
 */
function ensureHudBridgeMods(app, gameDir, opts = {}) {
  const log = typeof opts.onLog === 'function' ? opts.onLog : () => {};
  const modsDir = path.join(gameDir, 'mods');
  fs.mkdirSync(modsDir, { recursive: true });

  try {
    syncVideoMod(app, modsDir, opts, log);
  } catch (err) {
    log(`[X Client] Video mod skipped: ${err instanceof Error ? err.message : err}`);
  }

  if (!fabricHudSupported(opts.mcVersion, opts.loader)) {
    const removed = [];
    for (const entry of BRIDGE_MODS) {
      removed.push(...removeMatchingJars(modsDir, entry.pattern, log));
    }
    try {
      const xMods = path.join(app.getPath('appData'), '.xclient', 'mods');
      for (const entry of BRIDGE_MODS) {
        removeMatchingJars(xMods, entry.pattern, () => {});
      }
    } catch {
      /* ignore */
    }
    log(
      `[X Client] In-game Fabric HUD is for Minecraft 26.2 and 26.3 (Fabric/Quilt). Overlay menu on ${opts.mcVersion || '?'} · ${opts.loader || '?'}.`,
    );
    return { ok: true, installed: [], fabricHud: false, removed };
  }

  removeOldViewModel(modsDir, log);
  const installed = [];
  // The jars in mods were built for one Minecraft version (recorded in a marker; older launchers only ever put
  // 26.2 builds there). Switching versions must swap them even when the other build has a higher version number;
  // on the same version the usual "never replace a newer HUD with an older portable" rule applies.
  const builtFor = readBuildMarker(modsDir) || '26.2';
  const exact = builtFor !== mcMinor(opts.mcVersion);
  for (const entry of BRIDGE_MODS) {
    const jar = resolveBridgeJar(entry, opts.mcVersion);
    if (!jar) {
      // No build for this version: don't leave another version's copy behind.
      removeMatchingJars(modsDir, entry.pattern, log);
      log(`[X Client] HUD mod ${entry.id}: no build for Minecraft ${opts.mcVersion || '?'}.`);
      continue;
    }
    const dest = installJar(modsDir, jar.full, entry.pattern, { exact });
    installed.push(path.basename(dest));
    log(`[X Client] HUD mod ready · ${path.basename(dest)}`);
  }

  try {
    const xMods = path.join(app.getPath('appData'), '.xclient', 'mods');
    fs.mkdirSync(xMods, { recursive: true });
    if (path.resolve(xMods) !== path.resolve(modsDir)) {
      removeOldViewModel(xMods, () => {});
      for (const entry of BRIDGE_MODS) {
        const jar = resolveBridgeJar(entry, opts.mcVersion);
        if (!jar) {
          removeMatchingJars(xMods, entry.pattern, () => {});
          continue;
        }
        installJar(xMods, jar.full, entry.pattern, { exact });
      }
    }
  } catch {
    /* ignore */
  }

  writeBuildMarker(modsDir, mcMinor(opts.mcVersion));
  return { ok: installed.length > 0, installed, fabricHud: installed.length > 0 };
}

const BUILD_MARKER = '.xclient-mods-built-for';

function readBuildMarker(modsDir) {
  try {
    return fs.readFileSync(path.join(modsDir, BUILD_MARKER), 'utf8').trim() || null;
  } catch {
    return null;
  }
}

function writeBuildMarker(modsDir, minor) {
  if (!minor) return;
  try {
    fs.writeFileSync(path.join(modsDir, BUILD_MARKER), minor);
  } catch {
    /* ignore */
  }
}

function xclientRoot(app) {
  return path.join(app.getPath('appData'), '.xclient');
}

function setOverlayLock(app, name, enabled) {
  const file = path.join(xclientRoot(app), name);
  try {
    // Always clear locks: Fabric xclient-hud owns drawing; Electron overlay is off.
    if (fs.existsSync(file)) {
      fs.unlinkSync(file);
    }
  } catch {
    /* ignore */
  }
  void enabled;
  void name;
  void app;
}

function syncOverlayLocks(app, { armor, fps } = {}) {
  // Clear legacy locks so old Fabric builds never yield to a missing Electron overlay.
  setOverlayLock(app, 'hud-armor-overlay.lock', false);
  setOverlayLock(app, 'hud-fps-overlay.lock', false);
  void armor;
  void fps;
}

function writeSessionBridge(app, sessionStart) {
  try {
    const file = path.join(xclientRoot(app), 'hud-session.json');
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(
      file,
      JSON.stringify({ sessionStart: Number(sessionStart) || Date.now(), updatedAt: Date.now() }),
      'utf8',
    );
  } catch {
    /* ignore */
  }
}

function readJsonFile(file, maxAgeMs = 3000) {
  try {
    if (!fs.existsSync(file)) return null;
    const st = fs.statSync(file);
    const age = Date.now() - st.mtimeMs;
    if (maxAgeMs > 0 && age > maxAgeMs) return { stale: true, age, data: null };
    const raw = JSON.parse(fs.readFileSync(file, 'utf8'));
    return { stale: false, age, data: raw };
  } catch {
    return null;
  }
}

function readArmorBridge(app) {
  return readJsonFile(path.join(xclientRoot(app), 'hud-armor.json'), 4000);
}

function readFpsBridge(app) {
  return readJsonFile(path.join(xclientRoot(app), 'hud-fps.json'), 2500);
}

function isHudBridgeMod(fileName) {
  const n = String(fileName || '');
  return (
    /^xclient-hud-.*\.jar$/i.test(n) ||
    /^xclient-title-.*\.jar$/i.test(n) ||
    /^xclient-viewmodel-.*\.jar$/i.test(n) ||
    /^xclient-video-.*\.jar$/i.test(n) ||
    /^armor-hud-.*\.jar$/i.test(n) ||
    /^fps-hud-.*\.jar$/i.test(n) ||
    /^crosshair-hud-.*\.jar$/i.test(n) ||
    /^keystrokes-hud-.*\.jar$/i.test(n)
  );
}

module.exports = {
  ensureHudBridgeMods,
  fabricHudSupported,
  syncOverlayLocks,
  writeSessionBridge,
  readArmorBridge,
  readFpsBridge,
  isHudBridgeMod,
  bundledModsDir,
};
