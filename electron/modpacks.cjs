/**
 * Install modpack archives into the X Client game directory.
 * Supports:
 *  - Modrinth .mrpack (modrinth.index.json)
 *  - CurseForge / Curse Modpack zips (manifest.json)
 *  - MultiMC / Prism exports (mmc-pack.json + minecraft/ or .minecraft/)
 *  - Bundled zips that already contain mods/, resourcepacks/, config/, overrides/
 */
const path = require('path');
const fs = require('fs');
const https = require('https');
const http = require('http');
const AdmZip = require('adm-zip');

// The parity harness sends these fixed hosts to a local fake server (unset: the real ones).
const via = (url) => (process.env.XCLIENT_HOST_PROXY ? url.replace(/^https:\/\//, `${process.env.XCLIENT_HOST_PROXY}/`) : url);

function safeJoin(root, relative) {
  const normalized = String(relative || '')
    .replace(/\\/g, '/')
    .replace(/^\/+/, '');
  if (!normalized || normalized.includes('..')) return null;
  const full = path.join(root, ...normalized.split('/'));
  const rootResolved = path.resolve(root);
  if (!full.startsWith(rootResolved + path.sep) && full !== rootResolved) return null;
  return full;
}

function ensureParent(filePath) {
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
}

function copyDirContents(srcDir, destRoot) {
  if (!fs.existsSync(srcDir)) return 0;
  let count = 0;
  const walk = (dir, rel = '') => {
    for (const ent of fs.readdirSync(dir, { withFileTypes: true })) {
      const from = path.join(dir, ent.name);
      const nextRel = rel ? `${rel}/${ent.name}` : ent.name;
      if (ent.isDirectory()) {
        walk(from, nextRel);
        continue;
      }
      const dest = safeJoin(destRoot, nextRel);
      if (!dest) continue;
      ensureParent(dest);
      fs.copyFileSync(from, dest);
      count += 1;
    }
  };
  walk(srcDir);
  return count;
}

function extractZipEntries(zip, destRoot, prefix, stripPrefix) {
  let count = 0;
  for (const entry of zip.getEntries()) {
    if (entry.isDirectory) continue;
    const name = entry.entryName.replace(/\\/g, '/');
    if (!name.startsWith(prefix) || name.endsWith('/')) continue;
    // Callers pass either the prefix string or its length.
    let relative = name.slice(typeof stripPrefix === 'number' ? stripPrefix : String(stripPrefix).length);
    if (!relative || relative.endsWith('/')) continue;
    const dest = safeJoin(destRoot, relative);
    if (!dest) continue;
    ensureParent(dest);
    fs.writeFileSync(dest, entry.getData());
    count += 1;
  }
  return count;
}

/**
 * Download to `<dest>.part` and rename when complete. A connection dropped mid-file used to
 * leave the install waiting forever with half a jar at `dest`, which the next install then
 * skipped as already downloaded.
 */
function downloadFile(url, dest) {
  return new Promise((resolve, reject) => {
    const part = `${dest}.part`;
    let settled = false;
    let out = null;
    const fail = (err) => {
      if (settled) return;
      settled = true;
      const cleanup = () => fs.rm(part, { force: true }, () => reject(err));
      if (out && !out.closed) {
        out.once('close', cleanup);
        out.destroy();
      } else cleanup();
    };
    const dig = (current, redirects = 0) => {
      if (redirects > 8) {
        fail(new Error(`Too many redirects for ${url}`));
        return;
      }
      const lib = current.startsWith('https') ? https : http;
      const req = lib.get(
        current,
        {
          headers: {
            'User-Agent': 'X-Client/1.0 (modpack installer)',
            Accept: '*/*',
          },
        },
        (res) => {
          if (
            res.statusCode &&
            res.statusCode >= 300 &&
            res.statusCode < 400 &&
            res.headers.location
          ) {
            const next = new URL(res.headers.location, current).toString();
            res.resume();
            dig(next, redirects + 1);
            return;
          }
          if (!res.statusCode || res.statusCode >= 400) {
            res.resume();
            fail(new Error(`Download failed (${res.statusCode}) ${current}`));
            return;
          }
          ensureParent(dest);
          out = fs.createWriteStream(part);
          res.on('error', fail);
          res.on('aborted', () => fail(new Error('aborted')));
          res.pipe(out);
          out.on('finish', () =>
            out.close(() => {
              if (settled) return;
              if (!res.complete) {
                fail(new Error('aborted'));
                return;
              }
              try {
                fs.renameSync(part, dest);
              } catch (err) {
                fail(err);
                return;
              }
              settled = true;
              resolve(dest);
            }),
          );
          out.on('error', fail);
        },
      );
      req.on('error', fail);
      req.setTimeout(120000, () => {
        req.destroy(new Error(`Download timed out: ${current}`));
      });
    };
    dig(url);
  });
}

async function downloadWithMirrors(urls, dest) {
  let lastErr = null;
  for (const url of urls) {
    if (!url) continue;
    try {
      if (fs.existsSync(dest) && fs.statSync(dest).size > 0) return dest;
      await downloadFile(url, dest);
      if (fs.existsSync(dest) && fs.statSync(dest).size > 0) return dest;
    } catch (err) {
      lastErr = err;
      try {
        if (fs.existsSync(dest)) fs.unlinkSync(dest);
      } catch {
        /* ignore */
      }
    }
  }
  throw lastErr || new Error(`No download URL for ${dest}`);
}

/** Runs `worker` over `items` with a few downloads in flight at once (big packs have 200+ files). */
async function runPool(items, limit, worker) {
  let next = 0;
  const lanes = Array.from({ length: Math.min(limit, items.length) }, async () => {
    while (next < items.length) {
      const i = next++;
      await worker(items[i], i);
    }
  });
  await Promise.all(lanes);
}

/** Modrinth hosts many of the same files; find one by its SHA-1 when the pack's own link fails. */
async function modrinthUrlForSha1(sha1) {
  if (!/^[0-9a-f]{40}$/i.test(String(sha1 || ''))) return null;
  try {
    const v = await fetchJson(via(`https://api.modrinth.com/v2/version_file/${sha1}?algorithm=sha1`));
    const file = (v?.files || []).find((f) => f?.hashes?.sha1 === sha1.toLowerCase()) || v?.files?.[0];
    return file?.url || null;
  } catch {
    return null;
  }
}

const DOWNLOAD_LANES = 6;

function readZipText(zip, entryName) {
  const entry = zip.getEntry(entryName);
  if (!entry) return null;
  return entry.getData().toString('utf8');
}

/** Find a zip entry by exact name or nested path ending with /name. */
function findZipEntryName(names, basename) {
  const want = String(basename || '').replace(/^\/+/, '');
  if (!want) return null;
  if (names.includes(want)) return want;
  const nested = names.find(
    (n) => n === want || n.endsWith(`/${want}`) || n.toLowerCase().endsWith(`/${want.toLowerCase()}`),
  );
  return nested || null;
}

function clientWanted(env) {
  if (!env || typeof env !== 'object') return true;
  return env.client !== 'unsupported';
}

function listInstalledPackResourcePacks(gameDir) {
  const dir = path.join(gameDir, 'resourcepacks');
  if (!fs.existsSync(dir)) return [];
  return fs
    .readdirSync(dir)
    .filter((n) => /\.zip$/i.test(n) && !/\.disabled$/i.test(n));
}

async function installMrpack(zip, gameDir, onLog, indexEntryName) {
  const raw = readZipText(zip, indexEntryName || 'modrinth.index.json');
  if (!raw) throw new Error('Missing modrinth.index.json');
  const index = JSON.parse(raw);
  const files = Array.isArray(index.files) ? index.files : [];
  let downloaded = 0;
  let skipped = 0;
  const failed = [];

  await runPool(files, DOWNLOAD_LANES, async (file) => {
    if (!clientWanted(file.env)) {
      skipped += 1;
      return;
    }
    const dest = safeJoin(gameDir, file.path);
    if (!dest) return;
    if (fs.existsSync(dest) && fs.statSync(dest).size > 0) {
      skipped += 1;
      return;
    }
    const urls = Array.isArray(file.downloads) ? [...file.downloads] : [];
    onLog?.(`[X Client] Pack download · ${file.path}`);
    try {
      try {
        if (!urls.length) throw new Error('no download URL');
        await downloadWithMirrors(urls, dest);
      } catch (first) {
        const mirror = await modrinthUrlForSha1(file.hashes?.sha1);
        if (!mirror || urls.includes(mirror)) throw first;
        await downloadWithMirrors([mirror], dest);
      }
      downloaded += 1;
    } catch (err) {
      failed.push(file.path);
      onLog?.(
        `[X Client] Pack download failed · ${file.path}: ${err instanceof Error ? err.message : err}`,
      );
    }
  });

  // Prefer index-relative overrides when the index itself is nested
  const indexDir = (indexEntryName || '').includes('/')
    ? indexEntryName.slice(0, indexEntryName.lastIndexOf('/') + 1)
    : '';
  const overrides =
    extractZipEntries(zip, gameDir, `${indexDir}overrides/`, `${indexDir}overrides/`.length) +
    extractZipEntries(
      zip,
      gameDir,
      `${indexDir}client-overrides/`,
      `${indexDir}client-overrides/`.length,
    );

  const deps = index.dependencies || {};
  return {
    kind: 'mrpack',
    name: index.name || 'Modrinth pack',
    downloaded,
    skipped,
    failed: failed.length,
    overrides,
    minecraft: deps.minecraft,
    fabric: deps['fabric-loader'],
    quilt: deps['quilt-loader'],
    forge: deps.forge,
    neoforge: deps.neoforge,
    resourcePacks: listInstalledPackResourcePacks(gameDir),
  };
}

function fetchJson(url) {
  return new Promise((resolve, reject) => {
    const dig = (current, redirects = 0) => {
      if (redirects > 8) {
        reject(new Error(`Too many redirects for ${url}`));
        return;
      }
      const lib = current.startsWith('https') ? https : http;
      const req = lib.get(
        current,
        { headers: { 'User-Agent': 'X-Client/1.0', Accept: 'application/json' } },
        (res) => {
          if (
            res.statusCode &&
            res.statusCode >= 300 &&
            res.statusCode < 400 &&
            res.headers.location
          ) {
            const next = new URL(res.headers.location, current).toString();
            res.resume();
            dig(next, redirects + 1);
            return;
          }
          let body = '';
          res.setEncoding('utf8');
          res.on('data', (chunk) => {
            body += chunk;
          });
          res.on('end', () => {
            if (!res.statusCode || res.statusCode >= 400) {
              reject(new Error(`Request failed (${res.statusCode}) ${url}`));
              return;
            }
            try {
              resolve(JSON.parse(body));
            } catch (err) {
              reject(err);
            }
          });
        },
      );
      req.on('error', reject);
    };
    dig(url);
  });
}

async function resolveCurseFile(projectId, fileId) {
  const meta = await fetchJson(
    via(`https://api.curse.tools/v1/cf/mods/${projectId}/files/${fileId}`),
  );
  const data = meta?.data || meta;
  const fileName = data?.fileName || `cf-${projectId}-${fileId}.jar`;
  const sha1 = (data?.hashes || []).find((h) => h?.algo === 1)?.value || null;
  const urls = [];
  if (data?.downloadUrl) urls.push(data.downloadUrl);
  urls.push(via(`https://www.curseforge.com/api/v1/mods/${projectId}/files/${fileId}/download`));

  const idNum = Number(fileId);
  if (Number.isFinite(idNum) && data?.fileName) {
    const a = Math.floor(idNum / 1000);
    const b = idNum % 1000;
    const bPad = String(b).padStart(3, '0');
    const encoded = encodeURIComponent(data.fileName);
    urls.push(via(`https://edge.forgecdn.net/files/${a}/${b}/${encoded}`));
    urls.push(via(`https://edge.forgecdn.net/files/${a}/${bPad}/${encoded}`));
    urls.push(via(`https://mediafilez.forgecdn.net/files/${a}/${b}/${encoded}`));
    urls.push(via(`https://mediafilez.forgecdn.net/files/${a}/${bPad}/${encoded}`));
    urls.push(via(`https://media.forgecdn.net/files/${a}/${bPad}/${encoded}`));
  }

  return { fileName, urls, sha1 };
}

/** CurseForge packs list resource and shader packs next to mods; they don't belong in mods/. */
function curseFileFolder(fileName) {
  if (/\.jar$/i.test(fileName)) return 'mods';
  if (/shader/i.test(fileName)) return 'shaderpacks';
  return /\.zip$/i.test(fileName) ? 'resourcepacks' : 'mods';
}

async function installCurseManifest(zip, gameDir, onLog, manifestEntryName) {
  const raw = readZipText(zip, manifestEntryName || 'manifest.json');
  if (!raw) throw new Error('Missing manifest.json');
  const manifest = JSON.parse(raw);
  const files = Array.isArray(manifest.files) ? manifest.files : [];
  let downloaded = 0;
  let skipped = 0;
  let failed = 0;
  const modsDir = path.join(gameDir, 'mods');
  fs.mkdirSync(modsDir, { recursive: true });

  await runPool(files, DOWNLOAD_LANES, async (file) => {
    // Only skip what the pack itself marks optional.
    if (file.required === false) {
      skipped += 1;
      return;
    }
    const projectId = file.projectID ?? file.projectId;
    const fileId = file.fileID ?? file.fileId;
    if (!projectId || !fileId) return;

    try {
      const { fileName, urls, sha1 } = await resolveCurseFile(projectId, fileId);
      // The name comes from a third-party API: keep only its last part, so a name like
      // "..\..\x.bat" cannot write outside the game folder.
      const dest = path.join(gameDir, curseFileFolder(fileName), path.basename(String(fileName)));
      if (fs.existsSync(dest) && fs.statSync(dest).size > 0) {
        skipped += 1;
        return;
      }
      onLog?.(`[X Client] Pack download · ${fileName}`);
      try {
        await downloadWithMirrors(urls, dest);
      } catch (first) {
        const mirror = await modrinthUrlForSha1(sha1);
        if (!mirror) throw first;
        await downloadWithMirrors([mirror], dest);
      }
      downloaded += 1;
    } catch (err) {
      failed += 1;
      onLog?.(
        `[X Client] Could not download CurseForge file ${projectId}/${fileId}: ${err.message}`,
      );
    }
  });

  const tmp = path.join(gameDir, '.xclient-pack-tmp');
  try {
    fs.rmSync(tmp, { recursive: true, force: true });
  } catch {
    /* ignore */
  }
  fs.mkdirSync(tmp, { recursive: true });
  zip.extractAllTo(tmp, true);

  // Overrides may sit next to a nested manifest
  const manifestDir = (manifestEntryName || '').includes('/')
    ? path.join(tmp, ...manifestEntryName.split('/').slice(0, -1))
    : tmp;
  const overrideCandidates = [
    path.join(manifestDir, 'overrides'),
    path.join(tmp, 'overrides'),
    path.join(manifestDir, 'override'),
  ];
  let overrides = 0;
  for (const overrideSrc of overrideCandidates) {
    if (fs.existsSync(overrideSrc)) overrides += copyDirContents(overrideSrc, gameDir);
  }

  try {
    fs.rmSync(tmp, { recursive: true, force: true });
  } catch {
    /* ignore */
  }

  const mc = manifest.minecraft || {};
  const loaders = Array.isArray(mc.modLoaders) ? mc.modLoaders : [];
  const fabric = loaders.find((l) => /fabric/i.test(l.id || ''))?.id;
  const quilt = loaders.find((l) => /quilt/i.test(l.id || ''))?.id;
  const forge = loaders.find((l) => /^forge/i.test(String(l.id || '')))?.id;
  const neoforge = loaders.find((l) => /neoforge/i.test(l.id || ''))?.id;

  return {
    kind: 'curseforge',
    name: manifest.name || 'CurseForge pack',
    downloaded,
    skipped,
    failed,
    overrides,
    minecraft: mc.version,
    fabric,
    quilt,
    forge,
    neoforge,
    resourcePacks: listInstalledPackResourcePacks(gameDir),
  };
}

function installMmcExport(zip, gameDir, onLog, names) {
  // Prism/MultiMC: minecraft/ or .minecraft/ tree inside the zip
  const roots = ['minecraft/', '.minecraft/'];
  let prefix = roots.find((r) => names.some((n) => n.startsWith(r)));
  if (!prefix) {
    // Nested instance folder: InstanceName/minecraft/
    const hit = names.find((n) => /\/(minecraft|\.minecraft)\//i.test(n));
    if (hit) {
      const m = hit.match(/^(.*\/)?(minecraft|\.minecraft)\//i);
      if (m) prefix = hit.slice(0, m.index + m[0].length);
    }
  }
  if (!prefix) throw new Error('MMC/Prism pack has no minecraft folder');

  let mods = 0;
  let packs = 0;
  let other = 0;
  for (const entry of zip.getEntries()) {
    if (entry.isDirectory) continue;
    const name = entry.entryName.replace(/\\/g, '/');
    if (!name.startsWith(prefix) || name.endsWith('/')) continue;
    const relative = name.slice(prefix.length);
    if (!relative) continue;
    const dest = safeJoin(gameDir, relative);
    if (!dest) continue;
    ensureParent(dest);
    fs.writeFileSync(dest, entry.getData());
    if (relative.startsWith('mods/') && relative.toLowerCase().endsWith('.jar')) mods += 1;
    else if (relative.startsWith('resourcepacks/')) packs += 1;
    else other += 1;
  }

  let minecraft;
  let fabric;
  let forge;
  let neoforge;
  let quilt;
  try {
    const mmcName = findZipEntryName(names, 'mmc-pack.json');
    const raw = mmcName ? readZipText(zip, mmcName) : null;
    if (raw) {
      const mmc = JSON.parse(raw);
      const components = Array.isArray(mmc.components) ? mmc.components : [];
      for (const c of components) {
        const uid = String(c.uid || '');
        const ver = c.version;
        if (uid === 'net.minecraft') minecraft = ver;
        if (uid === 'net.fabricmc.fabric-loader') fabric = ver;
        if (uid === 'org.quiltmc.quilt-loader') quilt = ver;
        if (uid === 'net.minecraftforge') forge = ver;
        if (uid === 'net.neoforged') neoforge = ver;
      }
    }
  } catch {
    /* ignore */
  }

  onLog?.(
    `[X Client] Extracted Prism/MultiMC pack · ${mods} mod(s), ${packs} resource pack(s), ${other} other`,
  );
  return {
    kind: 'mmc',
    name: 'Prism/MultiMC pack',
    downloaded: mods,
    skipped: 0,
    overrides: packs + other,
    minecraft,
    fabric,
    quilt,
    forge,
    neoforge,
    resourcePacks: listInstalledPackResourcePacks(gameDir),
  };
}

function installBundledZip(zip, gameDir, onLog) {
  let mods = 0;
  let packs = 0;
  let other = 0;
  for (const entry of zip.getEntries()) {
    if (entry.isDirectory) continue;
    const name = entry.entryName.replace(/\\/g, '/');
    if (name.endsWith('/')) continue;
    if (
      /(^|\/)modrinth\.index\.json$/i.test(name) ||
      /(^|\/)manifest\.json$/i.test(name) ||
      /(^|\/)mmc-pack\.json$/i.test(name) ||
      name.startsWith('META-INF/')
    ) {
      continue;
    }

    let relative = name;
    const parts = name.split('/');
    if (
      parts.length > 1 &&
      !['mods', 'resourcepacks', 'shaderpacks', 'config', 'overrides', 'saves'].includes(parts[0])
    ) {
      if (
        ['mods', 'resourcepacks', 'shaderpacks', 'config', 'overrides', 'saves'].includes(parts[1])
      ) {
        relative = parts.slice(1).join('/');
      }
    }

    if (relative.startsWith('overrides/')) {
      relative = relative.slice('overrides/'.length);
    }

    const dest = safeJoin(gameDir, relative);
    if (!dest) continue;
    ensureParent(dest);
    fs.writeFileSync(dest, entry.getData());
    if (relative.startsWith('mods/') && relative.toLowerCase().endsWith('.jar')) mods += 1;
    else if (relative.startsWith('resourcepacks/')) packs += 1;
    else other += 1;
  }
  onLog?.(
    `[X Client] Extracted bundled pack · ${mods} mod(s), ${packs} resource pack(s), ${other} other`,
  );
  return {
    kind: 'bundled',
    name: 'Bundled pack',
    downloaded: mods,
    skipped: 0,
    overrides: packs + other,
    resourcePacks: listInstalledPackResourcePacks(gameDir),
  };
}

/**
 * Detect pack kind from zip entry names.
 * @returns {{ kind: string, entry?: string }}
 */
function isCurseManifest(raw) {
  try {
    const m = JSON.parse(raw || '');
    return m?.manifestType === 'minecraftModpack' || (Array.isArray(m?.files) && Boolean(m?.minecraft));
  } catch {
    return false;
  }
}

function detectPackFormat(names, zip) {
  const mr = findZipEntryName(names, 'modrinth.index.json');
  if (mr) return { kind: 'mrpack', entry: mr };
  const manifest = findZipEntryName(names, 'manifest.json');
  if (manifest && (!zip || isCurseManifest(readZipText(zip, manifest)))) return { kind: 'curseforge', entry: manifest };
  if (
    findZipEntryName(names, 'mmc-pack.json') ||
    names.some((n) => /(^|\/)(minecraft|\.minecraft)\//i.test(n))
  ) {
    return { kind: 'mmc' };
  }
  return { kind: 'bundled' };
}

/**
 * Suggest profile loader/version from an install result.
 */
function inferLoaderFromResult(result) {
  if (!result) return { loader: null, mcVersion: null };
  const mcVersion = result.minecraft || null;
  let loader = null;
  if (result.fabric) loader = 'fabric';
  else if (result.quilt) loader = 'quilt';
  else if (result.neoforge) loader = 'neoforge';
  else if (result.forge) loader = 'forge';
  return { loader, mcVersion };
}

/**
 * Install a modpack archive into the X Client game directory.
 */
async function installModpack(archivePath, gameDir, onLog) {
  if (!archivePath || !fs.existsSync(archivePath)) {
    throw new Error(`Mod pack not found: ${archivePath || '(missing path)'}`);
  }

  const zip = new AdmZip(archivePath);
  const names = zip.getEntries().map((e) => e.entryName.replace(/\\/g, '/'));
  const detected = detectPackFormat(names, zip);

  let result;
  if (detected.kind === 'mrpack') {
    onLog?.(`[X Client] Installing Modrinth pack · ${path.basename(archivePath)}`);
    result = await installMrpack(zip, gameDir, onLog, detected.entry);
  } else if (detected.kind === 'curseforge') {
    onLog?.(`[X Client] Installing CurseForge pack · ${path.basename(archivePath)}`);
    result = await installCurseManifest(zip, gameDir, onLog, detected.entry);
  } else if (detected.kind === 'mmc') {
    onLog?.(`[X Client] Installing Prism/MultiMC pack · ${path.basename(archivePath)}`);
    result = installMmcExport(zip, gameDir, onLog, names);
  } else {
    onLog?.(`[X Client] Installing bundled pack · ${path.basename(archivePath)}`);
    result = installBundledZip(zip, gameDir, onLog);
  }

  const inferred = inferLoaderFromResult(result);
  if (inferred.mcVersion) {
    onLog?.(`[X Client] Pack targets Minecraft ${inferred.mcVersion}${inferred.loader ? ` · ${inferred.loader}` : ''}`);
  }
  if (result.failed) {
    onLog?.(`[X Client] Pack finished with ${result.failed} failed download(s)`);
  }

  // Fix / enable resource packs the pack dropped in
  try {
    const { ensureResourcePacksReady } = require('./resourcePacks.cjs');
    const packs = result.resourcePacks || listInstalledPackResourcePacks(gameDir);
    if (packs.length) ensureResourcePacksReady(gameDir, packs, { onLog });
  } catch {
    /* ignore */
  }

  let warning = null;
  if (inferred.loader === 'forge' || inferred.loader === 'neoforge' || inferred.loader === 'quilt') {
    const name = { forge: 'Forge', neoforge: 'NeoForge', quilt: 'Quilt' }[inferred.loader];
    warning = `This pack is made for ${name}. Its files are installed, but X Client launches Fabric, so it may not start.`;
    onLog?.(`[X Client] ${warning}`);
  }

  return { ...result, ...inferred, warning };
}

/** Copy a user-picked pack into %APPDATA%\.xclient\library-files so the path survives. */
function persistModpackArchive(app, filePath, fileName) {
  if (!filePath || !fs.existsSync(filePath)) {
    return { ok: false, message: 'Mod pack file not found' };
  }
  const root =
    typeof app?.getPath === 'function'
      ? path.join(app.getPath('appData'), '.xclient')
      : path.join(process.env.APPDATA || process.cwd(), '.xclient');
  const destDir = path.join(root, 'library-files');
  fs.mkdirSync(destDir, { recursive: true });
  const base = fileName || path.basename(filePath);
  const dest = path.join(destDir, base);
  if (path.resolve(filePath) !== path.resolve(dest)) {
    fs.copyFileSync(filePath, dest);
  }
  return { ok: true, filePath: dest, fileName: base };
}

module.exports = {
  installModpack,
  detectPackFormat,
  inferLoaderFromResult,
  persistModpackArchive,
  safeJoin,
};
