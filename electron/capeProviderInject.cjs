const fs = require('fs');
const path = require('path');
const { capeProviderUriTemplate } = require('./capeSync.cjs');
const { resolveModrinthJar } = require('./modrinthJar.cjs');

const CACHE_DIR_NAME = 'cape-provider-cache';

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

async function resolveCapeProviderJar(mcVersion, cacheDir) {
  return resolveModrinthJar('cape-provider', versionCandidates(mcVersion), ['fabric'], cacheDir);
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
    const fabricApi = await resolveModrinthJar('fabric-api', versionCandidates(mcVersion), ['fabric'], cacheDir);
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
