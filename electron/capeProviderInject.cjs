const fs = require('fs');
const path = require('path');
const { requestJson: httpRequestJson, downloadFile: httpDownloadFile } = require('./httpGet.cjs');
const { capeProviderUriTemplate } = require('./capeSync.cjs');

const MODRINTH_UA = 'X-Client/1.0 (cape-provider injector)';
const CACHE_DIR_NAME = 'cape-provider-cache';

function requestJson(url) {
  return httpRequestJson(url, { headers: { 'User-Agent': MODRINTH_UA } });
}

function downloadFile(url, dest) {
  return httpDownloadFile(url, dest, { headers: { 'User-Agent': MODRINTH_UA } });
}

function versionCandidates(mcVersion) {
  const v = String(mcVersion || '').trim();
  const out = [v];
  // 26.1.2 → also try 26.1
  const parts = v.split('.');
  if (parts.length >= 3) out.push(parts.slice(0, 2).join('.'));
  if (v.startsWith('1.21.') && v !== '1.21.1' && v !== '1.21') {
    out.push('1.21.1', '1.21');
  }
  return [...new Set(out)];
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

async function resolveModrinthJar(projectSlug, mcVersion, cacheDir) {
  fs.mkdirSync(cacheDir, { recursive: true });
  for (const game of versionCandidates(mcVersion)) {
    const params = new URLSearchParams({
      loaders: JSON.stringify(['fabric']),
      game_versions: JSON.stringify([game]),
      limit: '5',
    });
    let versions;
    try {
      versions = await requestJson(
        `https://api.modrinth.com/v2/project/${encodeURIComponent(projectSlug)}/version?${params}`,
      );
    } catch (err) {
      if (err?.code === 'LAUNCH_CANCELLED') throw err;
      continue;
    }
    if (!Array.isArray(versions) || versions.length === 0) continue;
    const ver = versions[0];
    const file = (ver.files || []).find((f) => f.primary) || (ver.files || [])[0];
    if (!file?.url) continue;
    const dest = path.join(cacheDir, file.filename || `${projectSlug}-${ver.version_number}.jar`);
    if (!fs.existsSync(dest) || fs.statSync(dest).size < 1000) {
      try {
        await downloadFile(file.url, dest);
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
            fromCache: true,
          };
        }
        continue;
      }
    }
    return {
      ok: true,
      jarPath: dest,
      version: ver.version_number,
      gameVersion: game,
      projectSlug,
    };
  }
  const cached = findCachedJar(cacheDir, projectSlug);
  if (cached) {
    return {
      ok: true,
      jarPath: cached,
      version: path.basename(cached),
      gameVersion: mcVersion,
      projectSlug,
      fromCache: true,
    };
  }
  return {
    ok: false,
    projectSlug,
    message: `No ${projectSlug} build found for Minecraft ${mcVersion}.`,
  };
}

async function resolveCapeProviderJar(mcVersion, cacheDir) {
  return resolveModrinthJar('cape-provider', mcVersion, cacheDir);
}

function installJarToMods(modsDir, jarPath, namePattern) {
  fs.mkdirSync(modsDir, { recursive: true });
  const base = path.basename(jarPath);

  for (const name of fs.readdirSync(modsDir)) {
    if (namePattern.test(name) && name !== base) {
      try {
        fs.unlinkSync(path.join(modsDir, name));
      } catch {
        /* ignore */
      }
    }
  }

  const destJar = path.join(modsDir, base);
  fs.copyFileSync(jarPath, destJar);
  return destJar;
}

function writeCapeProviderConfig(gameDir, _app) {
  const cfgDir = path.join(gameDir, 'config', 'cape-provider');
  fs.mkdirSync(cfgDir, { recursive: true });
  const cfgPath = path.join(cfgDir, 'config.json');

  let existing = {};
  if (fs.existsSync(cfgPath)) {
    try {
      existing = JSON.parse(fs.readFileSync(cfgPath, 'utf8'));
    } catch {
      existing = {};
    }
  }

  const providers = Array.isArray(existing.remoteCustomProviders)
    ? existing.remoteCustomProviders.filter((p) => p?.id !== 'xclient')
    : [];

  providers.unshift({
    id: 'xclient',
    name: 'X Client',
    uriTemplate: capeProviderUriTemplate(),
    // Animated X Client capes are 2:1 frames stacked top to bottom; a normal cape is one frame.
    textureResolverId: 'sprite',
  });

  // Local worn cape first, then X Client CDN so other players see custom capes.
  const rest = (existing.activeProviderIds || []).filter(
    (id) =>
      id &&
      id !== 'xclient' &&
      id !== 'xclient-worn' &&
      id !== 'local-simple-fs-default' &&
      id !== 'local-simple-fs-xclientworn' &&
      id !== 'minecraft-capes',
  );
  const activeProviderIds = Array.from(
    new Set([
      'local-simple-fs-default',
      'local-simple-fs-xclientworn',
      'xclient',
      ...rest,
      'minecraft-capes',
      'mod-cape-provider',
    ]),
  );

  const next = {
    ...existing,
    remoteCustomProviders: providers,
    activateExternalProvidersOnInitialLoad: true,
    onlyLoadForSelf: false,
    useDefaultProvider: true,
    loadSimpleLocalProvidersFromFilesystem: true,
    activeProviderIds,
    // Animated capes play (someone who picked FROZEN in Cape Provider keeps that).
    animatedCapesHandling: existing.animatedCapesHandling || 'ON',
  };

  fs.writeFileSync(cfgPath, JSON.stringify(next, null, 2), 'utf8');
  return cfgPath;
}

/**
 * Install Cape Provider into the game mods folder and point it at X Client cape CDN.
 * Fabric API is installed only when missing, never replaces a user/library Fabric API jar.
 */
async function ensureCapeProvider(app, gameDir, mcVersion, { onLog } = {}) {
  const log = (msg) => {
    if (typeof onLog === 'function') onLog(msg);
  };

  const cacheDir = path.join(app.getPath('appData'), '.xclient', CACHE_DIR_NAME);
  const modsDir = path.join(gameDir, 'mods');
  fs.mkdirSync(modsDir, { recursive: true });

  const existingFabricApi = fs
    .readdirSync(modsDir)
    .find((name) => /^fabric-api.*\.jar$/i.test(name));

  let fabricJar = existingFabricApi ? path.join(modsDir, existingFabricApi) : null;
  let fabricVersion = existingFabricApi || 'present';

  if (!fabricJar) {
    const fabricApi = await resolveModrinthJar('fabric-api', mcVersion, cacheDir);
    if (!fabricApi.ok) {
      log(`[X Client] ${fabricApi.message} Cape sharing needs Fabric API.`);
      return fabricApi;
    }
    // Copy without wiping other jars, only add if missing
    fabricJar = path.join(modsDir, path.basename(fabricApi.jarPath));
    fs.copyFileSync(fabricApi.jarPath, fabricJar);
    fabricVersion = fabricApi.version;
    log(`[X Client] Installed Fabric API ${fabricApi.version} (required by Cape Provider)`);
  } else {
    log(`[X Client] Using existing Fabric API · ${existingFabricApi}`);
  }

  const existingCape = fs
    .readdirSync(modsDir)
    .find((name) => /^cape-provider.*\.jar$/i.test(name) && !/\.disabled$/i.test(name));

  let capeJar;
  let capeMeta = { version: existingCape || 'present', gameVersion: mcVersion };
  if (existingCape) {
    capeJar = path.join(modsDir, existingCape);
    writeCapeProviderConfig(gameDir, app);
    log(`[X Client] Using existing Cape Provider · ${existingCape}`);
  } else {
    const cape = await resolveCapeProviderJar(mcVersion, cacheDir);
    if (!cape.ok) {
      log(`[X Client] ${cape.message}`);
      return cape;
    }
    capeJar = installJarToMods(modsDir, cape.jarPath, /^cape-provider.*\.jar$/i);
    capeMeta = cape;
  }

  const cfg = writeCapeProviderConfig(gameDir, app);

  log(
    `[X Client] Cape sharing ready · Fabric API ${fabricVersion} + Cape Provider ${capeMeta.version} (MC ${capeMeta.gameVersion})`,
  );
  log(`[X Client] Mods: ${path.basename(fabricJar)}, ${path.basename(capeJar)}`);
  log(`[X Client] Cape Provider config: ${cfg}`);
  return {
    ok: true,
    jarPath: capeJar,
    fabricApiJar: fabricJar,
    configPath: cfg,
    ...capeMeta,
  };
}

module.exports = {
  ensureCapeProvider,
  writeCapeProviderConfig,
  resolveCapeProviderJar,
  resolveModrinthJar,
};
