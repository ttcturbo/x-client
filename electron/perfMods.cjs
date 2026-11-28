/**
 * Install a small Fabric/Forge performance pack (Sodium/Lithium/etc) from Modrinth.
 * When FPS Boost "Performance mods" is off, these jars are parked (.disabled) and
 * blocklisted so library sync cannot silently turn them back on.
 */
const fs = require('fs');
const path = require('path');
const { requestJson, downloadFile } = require('./httpGet.cjs');

const UA = 'X-Client/1.0 (fps-boost injector)';
const CACHE_DIR_NAME = 'perf-mods-cache';
const MANAGED_FILE = 'perf-mods-managed.json';

const FABRIC_PACK = [
  { slug: 'fabric-api', family: /^fabric-api[-_].*\.jar$/i, skipIfPresent: true, keepAlways: true },
  { slug: 'sodium', family: /^(sodium|embeddium)[-_].*\.jar$/i, core: true },
  { slug: 'lithium', family: /^lithium[-_].*\.jar$/i },
  { slug: 'ferrite-core', family: /^ferritecore[-_].*\.jar$/i },
  { slug: 'entityculling', family: /^entityculling[-_].*\.jar$/i },
  { slug: 'immediatelyfast', family: /^immediatelyfast[-_].*\.jar$/i },
  { slug: 'badoptimizations', family: /^badoptimizations[-_].*\.jar$/i },
  { slug: 'dynamic-fps', family: /^dynamic-fps[-_].*\.jar$/i },
];

const FORGE_PACK = [
  { slug: 'embeddium', family: /^(embeddium|sodium)[-_].*\.jar$/i, core: true },
  { slug: 'ferrite-core', family: /^ferritecore[-_].*\.jar$/i },
  { slug: 'entityculling', family: /^entityculling[-_].*\.jar$/i },
  { slug: 'immediatelyfast', family: /^immediatelyfast[-_].*\.jar$/i },
  { slug: 'dynamic-fps', family: /^dynamic-fps[-_].*\.jar$/i },
];

const ALL_PARKABLE = [...FABRIC_PACK, ...FORGE_PACK].filter((e) => !e.keepAlways);

function versionCandidates(mcVersion) {
  const v = String(mcVersion || '').trim();
  const out = [v];
  const parts = v.split('.');
  if (parts.length >= 3) out.push(parts.slice(0, 2).join('.'));
  return [...new Set(out.filter(Boolean))];
}

function xclientRoot(app) {
  return typeof app?.getPath === 'function'
    ? path.join(app.getPath('appData'), '.xclient')
    : path.join(process.env.APPDATA || process.cwd(), '.xclient');
}

function managedPath(appOrDir) {
  const root = typeof appOrDir === 'string' ? appOrDir : xclientRoot(appOrDir);
  return path.join(root, MANAGED_FILE);
}

function loadManaged(appOrDir) {
  try {
    const file = managedPath(appOrDir);
    if (!fs.existsSync(file)) return { files: [] };
    const raw = JSON.parse(fs.readFileSync(file, 'utf8'));
    return { files: Array.isArray(raw?.files) ? raw.files.map(String) : [] };
  } catch {
    return { files: [] };
  }
}

function saveManaged(appOrDir, files) {
  const root = typeof appOrDir === 'string' ? appOrDir : xclientRoot(appOrDir);
  fs.mkdirSync(root, { recursive: true });
  const list = [...new Set((files || []).map((n) => path.basename(String(n))))].filter(Boolean);
  const dest = managedPath(root);
  if (!list.length) {
    try {
      if (fs.existsSync(dest)) fs.unlinkSync(dest);
    } catch {
      /* ignore */
    }
    return;
  }
  fs.writeFileSync(dest, JSON.stringify({ files: list, updatedAt: Date.now() }, null, 2), 'utf8');
}

function listModJars(modsDir) {
  if (!modsDir || !fs.existsSync(modsDir)) return [];
  return fs.readdirSync(modsDir).filter((n) => /\.jar(?:\.disabled)?$/i.test(n));
}

function findFamilyJar(modsDir, family) {
  return listModJars(modsDir).find((n) => family.test(n.replace(/\.disabled$/i, '')));
}

function findCachedJar(cacheDir, projectSlug) {
  if (!cacheDir || !fs.existsSync(cacheDir)) return null;
  const match = fs
    .readdirSync(cacheDir)
    .filter((n) => n.toLowerCase().startsWith(String(projectSlug).toLowerCase()) && /\.jar$/i.test(n))
    .map((n) => ({ name: n, mtime: fs.statSync(path.join(cacheDir, n)).mtimeMs }))
    .sort((a, b) => b.mtime - a.mtime)[0];
  if (!match || fs.statSync(path.join(cacheDir, match.name)).size < 1000) return null;
  return path.join(cacheDir, match.name);
}

function enableJar(modsDir, name) {
  if (!name.toLowerCase().endsWith('.disabled')) return path.join(modsDir, name);
  const live = name.replace(/\.disabled$/i, '');
  const src = path.join(modsDir, name);
  const dest = path.join(modsDir, live);
  try {
    if (fs.existsSync(dest)) fs.unlinkSync(src);
    else fs.renameSync(src, dest);
    return dest;
  } catch {
    return dest;
  }
}

function disableJar(modsDir, name) {
  if (name.toLowerCase().endsWith('.disabled')) return false;
  const src = path.join(modsDir, name);
  if (!fs.existsSync(src)) return false;
  const dest = `${src}.disabled`;
  try {
    if (fs.existsSync(dest)) fs.unlinkSync(src);
    else fs.renameSync(src, dest);
    return true;
  } catch {
    return false;
  }
}

function isPerfFamilyJar(fileName) {
  const n = String(fileName || '').replace(/\.disabled$/i, '');
  return ALL_PARKABLE.some((e) => e.family.test(n));
}

function packForLoader(loader) {
  const l = String(loader || 'fabric').toLowerCase();
  if (l === 'forge' || l === 'neoforge') return { pack: FORGE_PACK, loaders: ['forge', 'neoforge'] };
  return { pack: FABRIC_PACK, loaders: ['fabric'] };
}

/**
 * Park only jars X Client installed for FPS Boost (perf-mods-managed.json).
 * Never parks modpack / user Sodium etc., those are not in the managed list.
 */
function parkPerformanceMods(app, gameDir, { onLog } = {}) {
  const log = typeof onLog === 'function' ? onLog : () => {};
  const root = gameDir || xclientRoot(app);
  const modsDir = path.join(root, 'mods');
  fs.mkdirSync(modsDir, { recursive: true });
  const parked = [];
  const { rememberRemoved } = require('./modOps.cjs');
  const managedFiles = loadManaged(root).files;

  for (const prev of managedFiles) {
    const base = path.basename(String(prev)).replace(/\.disabled$/i, '');
    if (!base || !isPerfFamilyJar(base)) continue;
    const live = path.join(modsDir, base);
    const disabled = path.join(modsDir, `${base}.disabled`);
    if (fs.existsSync(live)) {
      if (disableJar(modsDir, base) && !parked.includes(base)) parked.push(base);
    } else if (fs.existsSync(disabled) && !parked.includes(base)) {
      parked.push(base);
    }
    const slug =
      ALL_PARKABLE.find((e) => e.family.test(base))?.slug ||
      base.replace(/[-_].*$/, '');
    rememberRemoved(root, { fileName: base, title: slug, id: `fpsboost-${slug}` });
  }

  saveManaged(root, []);
  if (parked.length) {
    log(`[X Client] FPS Boost · removed ${parked.length} performance mod(s) from load`);
  }
  return { ok: true, parked };
}

function clearPerfModBlocklist(app, gameDir, files = []) {
  const root = gameDir || xclientRoot(app);
  try {
    const { forgetRemoved } = require('./modOps.cjs');
    for (const name of files) {
      forgetRemoved(root, { fileName: name });
    }
    for (const entry of ALL_PARKABLE) {
      forgetRemoved(root, { id: `fpsboost-${entry.slug}`, title: entry.slug });
    }
  } catch {
    /* ignore */
  }
}

/**
 * Performance mods are published per Minecraft version, and a build can claim a range it doesn't really support
 * (BadOptimizations 2.4.1 for 26.2 says "26.2 or newer" and crashes 26.3's lightmap). So for these managed jars,
 * a file name that names only another 26.x version (no 26.a-26.b range) counts as the wrong build.
 */
function namedForOtherVersion(fileName, mcVersion) {
  const target = String(mcVersion || '').match(/^26\.(\d+)/);
  if (!target) return false;
  const n = String(fileName || '').toLowerCase();
  if (/26\.\d+(?:\.\d+)?-(?:mc)?26\.\d+/.test(n)) return false; // a range like 26.1-26.3
  const minors = [...n.matchAll(/(?:^|[^\d.])26\.(\d+)/g)].map((m) => Number(m[1]));
  return minors.length > 0 && !minors.includes(Number(target[1]));
}

async function resolveModrinthJar(projectSlug, mcVersion, loaders, cacheDir) {
  fs.mkdirSync(cacheDir, { recursive: true });
  for (const game of versionCandidates(mcVersion)) {
    const params = new URLSearchParams({
      loaders: JSON.stringify(loaders),
      game_versions: JSON.stringify([game]),
      limit: '20',
    });
    let versions;
    try {
      versions = await requestJson(
        `https://api.modrinth.com/v2/project/${encodeURIComponent(projectSlug)}/version?${params}`,
        { headers: { 'User-Agent': UA } },
      );
    } catch (err) {
      if (err?.code === 'LAUNCH_CANCELLED') throw err;
      continue;
    }
    if (!Array.isArray(versions) || versions.length === 0) continue;
    // Newest stable release first; a beta only when there is no release for this version.
    const ver = versions.find((v) => v.version_type === 'release') || versions[0];
    const file = (ver.files || []).find((f) => f.primary) || (ver.files || [])[0];
    if (!file?.url) continue;
    const dest = path.join(cacheDir, file.filename || `${projectSlug}-${ver.version_number}.jar`);
    if (!fs.existsSync(dest) || fs.statSync(dest).size < 1000) {
      try {
        await downloadFile(file.url, dest, { headers: { 'User-Agent': UA } });
      } catch (err) {
        if (err?.code === 'LAUNCH_CANCELLED') throw err;
        const cached = findCachedJar(cacheDir, projectSlug);
        if (cached) {
          return {
            ok: true,
            jarPath: cached,
            version: path.basename(cached),
            gameVersion: game,
            projectSlug,
          };
        }
        continue;
      }
    }
    return {
      ok: true,
      jarPath: dest,
      version: ver.version_number || path.basename(dest),
      gameVersion: game,
      projectSlug,
    };
  }
  return { ok: false, message: `No ${projectSlug} build found` };
}

function installJarToMods(modsDir, jarPath, family) {
  fs.mkdirSync(modsDir, { recursive: true });
  for (const name of fs.readdirSync(modsDir)) {
    const base = name.replace(/\.disabled$/i, '');
    if (family.test(base)) {
      try {
        fs.unlinkSync(path.join(modsDir, name));
      } catch {
        /* ignore */
      }
    }
  }
  const base = path.basename(jarPath);
  const destJar = path.join(modsDir, base);
  fs.copyFileSync(jarPath, destJar);
  return destJar;
}

/**
 * Enable/install FPS mods when boost is on. Park them when boost/perf-mods is off
 * (always: library rows must not keep Sodium loaded after the user turns Boost off).
 */
async function syncPerformanceMods(app, gameDir, { mcVersion, loader, enabled, onLog } = {}) {
  const log = (msg) => {
    if (typeof onLog === 'function') onLog(msg);
  };
  const modsDir = path.join(gameDir, 'mods');
  fs.mkdirSync(modsDir, { recursive: true });
  const spec = packForLoader(loader);

  if (!enabled) {
    const parked = parkPerformanceMods(app, gameDir, { onLog: log });
    return {
      ok: true,
      installed: [],
      disabled: parked.parked?.length || 0,
      parked: parked.parked || [],
      managed: [],
    };
  }

  if (!spec) {
    log('[X Client] FPS Boost · performance mods skipped (vanilla cannot load them)');
    return { ok: true, installed: [], skipped: true };
  }

  const cacheDir = path.join(xclientRoot(app), CACHE_DIR_NAME);
  const installed = [];
  let sodiumOk = false;
  const previousManaged = new Set(
    loadManaged(gameDir).files.map((n) => path.basename(String(n)).replace(/\.disabled$/i, '')),
  );
  const managed = [];

  clearPerfModBlocklist(app, gameDir, [...previousManaged]);

  const { jarWrongForMcVersion } = require('./modSanitize.cjs');

  for (const entry of spec.pack) {
    let needsReplace = false;
    let existing = findFamilyJar(modsDir, entry.family);
    if (existing) {
      const liveName = existing.replace(/\.disabled$/i, '');
      const livePath = path.join(modsDir, existing);
      if (
        mcVersion &&
        fs.existsSync(livePath) &&
        (jarWrongForMcVersion(livePath, mcVersion, liveName) || namedForOtherVersion(liveName, mcVersion))
      ) {
        log(
          `[X Client] FPS Boost · ${liveName} is for the wrong MC version, updating ${entry.slug} for ${mcVersion}`,
        );
        for (const name of listModJars(modsDir)) {
          const base = name.replace(/\.disabled$/i, '');
          if (!entry.family.test(base)) continue;
          try {
            fs.unlinkSync(path.join(modsDir, name));
          } catch {
            /* ignore */
          }
        }
        needsReplace = true;
        existing = null;
      }
    }
    if (existing) {
      const liveName = existing.replace(/\.disabled$/i, '');
      const wasDisabled = /\.disabled$/i.test(existing);
      // Do not resurrect jars the user disabled / removed unless we injected them.
      if (wasDisabled && !previousManaged.has(liveName) && !entry.keepAlways) {
        log(`[X Client] FPS Boost · leaving disabled ${liveName}`);
        continue;
      }
      try {
        const { isBlocked } = require('./modOps.cjs');
        if (isBlocked(gameDir, { fileName: liveName }) && !previousManaged.has(liveName)) {
          log(`[X Client] FPS Boost · skipped blocked ${liveName}`);
          continue;
        }
      } catch {
        /* ignore */
      }
      const dest = enableJar(modsDir, existing);
      const live = path.basename(dest);
      installed.push(live);
      // Keep ownership only if we previously injected this jar, never claim modpack Sodium.
      if (!entry.keepAlways && previousManaged.has(live)) managed.push(live);
      if (entry.core) sodiumOk = true;
      clearPerfModBlocklist(app, gameDir, [live]);
      log(
        entry.skipIfPresent
          ? `[X Client] FPS Boost · ${live} already present`
          : `[X Client] FPS Boost · using existing ${live}`,
      );
      continue;
    }
    if (entry.keepAlways && !needsReplace) continue;

    let resolved = null;
    try {
      resolved = await resolveModrinthJar(entry.slug, mcVersion, spec.loaders, cacheDir);
    } catch (err) {
      if (err?.code === 'LAUNCH_CANCELLED') throw err;
      log(
        `[X Client] FPS Boost · ${entry.slug} lookup failed (${err instanceof Error ? err.message : err})`,
      );
    }

    if (resolved?.ok) {
      try {
        const dest = installJarToMods(modsDir, resolved.jarPath, entry.family);
        const live = path.basename(dest);
        installed.push(live);
        managed.push(live);
        if (entry.core) sodiumOk = true;
        clearPerfModBlocklist(app, gameDir, [live]);
        log(`[X Client] FPS Boost · installed ${entry.slug} ${resolved.version}`);
      } catch (err) {
        log(
          `[X Client] FPS Boost · could not copy ${entry.slug}: ${err instanceof Error ? err.message : err}`,
        );
      }
      continue;
    }

    log(`[X Client] FPS Boost · ${resolved?.message || `No ${entry.slug} for ${mcVersion}`}`);
  }

  saveManaged(gameDir, managed);
  return { ok: true, installed, sodiumOk, managed };
}

/**
 * Always keep Fabric API on the profile Minecraft version (even when FPS Boost is off).
 * Wrong builds like fabric-api-+26.2 on MC 26.3 crash before the world loads.
 */
async function ensureFabricApiForVersion(app, gameDir, { mcVersion, loader, onLog } = {}) {
  const log = typeof onLog === 'function' ? onLog : () => {};
  const l = String(loader || 'fabric').toLowerCase();
  if (l !== 'fabric' && l !== 'quilt') {
    return { ok: true, skipped: true };
  }
  const modsDir = path.join(gameDir, 'mods');
  fs.mkdirSync(modsDir, { recursive: true });
  const family = /^fabric-api[-_].*\.jar$/i;
  const { jarWrongForMcVersion } = require('./modSanitize.cjs');
  const allFamily = listModJars(modsDir).filter((n) => family.test(n.replace(/\.disabled$/i, '')));
  // Prefer an active jar; fall back to any family match
  const existing =
    allFamily.find((n) => !/\.disabled$/i.test(n)) ||
    allFamily[0] ||
    null;
  if (existing) {
    const liveName = existing.replace(/\.disabled$/i, '');
    const livePath = path.join(modsDir, existing);
    if (/\.disabled$/i.test(existing)) {
      // Only a disabled copy exists, respect intentional disable
      return { ok: true, skipped: true, disabled: true };
    }
    const wrong =
      mcVersion &&
      fs.existsSync(livePath) &&
      jarWrongForMcVersion(livePath, mcVersion, liveName);
    if (!wrong) {
      // Drop sibling wrong-version fabric-api jars (active or disabled)
      for (const name of allFamily) {
        if (name === existing || name === `${liveName}.disabled`) continue;
        const base = name.replace(/\.disabled$/i, '');
        if (jarWrongForMcVersion(path.join(modsDir, name), mcVersion, base)) {
          try {
            fs.unlinkSync(path.join(modsDir, name));
          } catch {
            /* ignore */
          }
        }
      }
      return { ok: true, kept: liveName };
    }
    log(
      `[X Client] Fabric API · ${liveName} is for the wrong Minecraft version, updating for ${mcVersion}`,
    );
    for (const name of allFamily) {
      try {
        fs.unlinkSync(path.join(modsDir, name));
      } catch {
        /* ignore */
      }
    }
  } else {
    log(`[X Client] Fabric API · installing for Minecraft ${mcVersion}`);
  }

  const cacheDir = path.join(xclientRoot(app), CACHE_DIR_NAME);
  let resolved = null;
  try {
    resolved = await resolveModrinthJar('fabric-api', mcVersion, ['fabric', 'quilt'], cacheDir);
  } catch (err) {
    if (err?.code === 'LAUNCH_CANCELLED') throw err;
    log(
      `[X Client] Fabric API · lookup failed (${err instanceof Error ? err.message : err})`,
    );
    return { ok: false, message: err instanceof Error ? err.message : String(err) };
  }
  if (!resolved?.ok) {
    log(`[X Client] Fabric API · ${resolved?.message || `No build for ${mcVersion}`}`);
    return { ok: false, message: resolved?.message || `No Fabric API for ${mcVersion}` };
  }
  try {
    const dest = installJarToMods(modsDir, resolved.jarPath, family);
    const live = path.basename(dest);
    try {
      const { forgetRemoved } = require('./modOps.cjs');
      forgetRemoved(gameDir, { fileName: live, title: 'fabric-api', id: 'fpsboost-fabric-api' });
    } catch {
      /* ignore */
    }
    log(`[X Client] Fabric API · ready ${resolved.version} for ${mcVersion}`);
    return { ok: true, installed: live, version: resolved.version };
  } catch (err) {
    log(
      `[X Client] Fabric API · could not install: ${err instanceof Error ? err.message : err}`,
    );
    return { ok: false, message: err instanceof Error ? err.message : String(err) };
  }
}

module.exports = {
  syncPerformanceMods,
  ensureFabricApiForVersion,
  parkPerformanceMods,
  isPerfFamilyJar,
  loadManaged,
  clearPerfModBlocklist,
};
