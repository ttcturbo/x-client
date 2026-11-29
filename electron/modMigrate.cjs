/**
 * Moving a profile's mods to another Minecraft version.
 *
 * checkModsForVersion: for each mod, ask Modrinth (by the jar's SHA-1, so hand-added jars count too) whether
 * a build exists for the target version. migrateModsToVersion: download those builds into library-files and
 * delete the outdated jars (from library-files and the game's mods folder).
 */
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const { downloadFile } = require('./httpGet.cjs');

// The parity harness points this at a local fake Modrinth.
const API = `${process.env.XCLIENT_MODRINTH_API || 'https://api.modrinth.com'}/v2`;
const UA = 'X-Client/1.0 (version switch)';

function xclientDir(app) {
  return path.join(app.getPath('appData'), '.xclient');
}

function libraryFilesDir(app) {
  return path.join(xclientDir(app), 'library-files');
}

/** X Client's own jars are swapped per version by the launcher; never touch them here. */
function isBundledXClientMod(name) {
  return /^(xclient-(hud|title|viewmodel|video)|armor-hud|fps-hud)-.*\.jar$/i.test(String(name || ''));
}

/** Streamed and async: hashing ~40 jars with readFileSync froze the launcher window ("Not responding"). */
function sha1File(file) {
  return new Promise((resolve, reject) => {
    const hash = crypto.createHash('sha1');
    fs.createReadStream(file)
      .on('data', (d) => hash.update(d))
      .on('error', reject)
      .on('end', () => resolve(hash.digest('hex')));
  });
}

async function postJson(url, body) {
  const res = await fetch(url, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Accept: 'application/json', 'User-Agent': UA },
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(20000),
  });
  if (!res.ok) throw new Error(`Modrinth HTTP ${res.status}`);
  return res.json();
}

async function getJson(url) {
  const res = await fetch(url, {
    headers: { Accept: 'application/json', 'User-Agent': UA },
    signal: AbortSignal.timeout(20000),
  });
  if (!res.ok) throw new Error(`Modrinth HTTP ${res.status}`);
  return res.json();
}

function projectIdFromItemId(id) {
  const m = String(id || '').match(/^mr(?:rp)?-(.+)$/);
  return m ? m[1] : '';
}

function primaryFile(version) {
  const files = Array.isArray(version?.files) ? version.files : [];
  return files.find((f) => f.primary) || files[0] || null;
}

function gameVersionsFor(mcVersion) {
  const v = String(mcVersion || '').trim();
  return [v];
}

/**
 * @param {{ items: Array<{ id: string, title?: string, kind?: string, filePath?: string, fileName?: string }>,
 *   mcVersion: string, loader?: string }} payload
 */
async function checkModsForVersion(app, { items = [], mcVersion, loader = 'fabric' } = {}) {
  const target = String(mcVersion || '').trim();
  if (!target) return { ok: false, message: 'No Minecraft version given', mods: [] };
  const loaders = [loader === 'quilt' ? 'quilt' : 'fabric', ...(loader === 'quilt' ? ['fabric'] : [])];

  const rows = [];
  for (const item of items) {
    if (!item || item.kind === 'modpack') continue;
    const fileName = item.fileName || (item.filePath ? path.basename(item.filePath) : '');
    if (isBundledXClientMod(fileName)) continue;
    let sha1 = '';
    if (item.filePath && fs.existsSync(item.filePath)) {
      try {
        sha1 = await sha1File(item.filePath);
      } catch {
        sha1 = '';
      }
    }
    rows.push({ item, fileName, sha1 });
  }

  // Resource packs are published under the "minecraft" loader on Modrinth, mods under fabric/quilt.
  const loadersFor = (item) => (item.kind === 'resourcepack' ? ['minecraft'] : loaders);
  let current = {};
  let latest = {};
  try {
    const all = rows.map((r) => r.sha1).filter(Boolean);
    if (all.length) current = await postJson(`${API}/version_files`, { hashes: all, algorithm: 'sha1' });
    for (const isPack of [false, true]) {
      const hashes = rows
        .filter((r) => r.sha1 && (r.item.kind === 'resourcepack') === isPack)
        .map((r) => r.sha1);
      if (!hashes.length) continue;
      Object.assign(
        latest,
        await postJson(`${API}/version_files/update`, {
          hashes,
          algorithm: 'sha1',
          loaders: isPack ? ['minecraft'] : loaders,
          game_versions: gameVersionsFor(target),
        }),
      );
    }
  } catch (err) {
    return { ok: false, offline: true, message: err instanceof Error ? err.message : String(err), mods: [] };
  }

  const titles = new Map();
  const needTitles = new Set();
  const mods = [];
  for (const { item, fileName, sha1 } of rows) {
    const cur = sha1 ? current[sha1] : null;
    let next = sha1 ? latest[sha1] : null;
    let projectId = cur?.project_id || next?.project_id || projectIdFromItemId(item.id);

    // Library item whose jar isn't on disk: look the project up by id instead of by hash.
    if (!next && !cur && projectId) {
      try {
        const params = new URLSearchParams({
          loaders: JSON.stringify(loadersFor(item)),
          game_versions: JSON.stringify(gameVersionsFor(target)),
        });
        const list = await getJson(`${API}/project/${encodeURIComponent(projectId)}/version?${params}`);
        next = Array.isArray(list) && list.length ? list[0] : null;
      } catch {
        next = null;
      }
    }

    const nextOk = next && (next.game_versions || []).includes(target);
    const file = nextOk ? primaryFile(next) : null;
    let status;
    if (!projectId) status = 'unknown';
    else if (!nextOk || !file) status = 'missing';
    else if (sha1 && file.hashes?.sha1 === sha1) status = 'current';
    else status = 'update';

    if (projectId) needTitles.add(projectId);
    mods.push({
      id: item.id,
      kind: item.kind === 'resourcepack' ? 'resourcepack' : 'mod',
      title: item.title || fileName || item.id,
      projectId: projectId || null,
      status,
      fromFile: fileName || null,
      fromVersion: cur?.version_number || null,
      toFile: file?.filename || null,
      toVersion: nextOk ? next.version_number : null,
      url: file?.url || null,
      sha1: file?.hashes?.sha1 || null,
    });
  }

  // Nicer names for hand-added jars that turned out to be Modrinth projects.
  const ids = [...needTitles];
  for (let i = 0; i < ids.length; i += 80) {
    try {
      const chunk = ids.slice(i, i + 80);
      const projects = await getJson(`${API}/projects?ids=${encodeURIComponent(JSON.stringify(chunk))}`);
      for (const p of projects || []) titles.set(p.id, p.title);
    } catch {
      /* keep file names */
    }
  }
  for (const m of mods) {
    const t = m.projectId && titles.get(m.projectId);
    if (t && (/\.jar$/i.test(m.title) || m.title === m.id)) m.title = t;
  }

  const count = (s) => mods.filter((m) => m.status === s).length;
  return {
    ok: true,
    mcVersion: target,
    mods,
    summary: { update: count('update'), current: count('current'), missing: count('missing'), unknown: count('unknown') },
  };
}

function removeFromModsDir(app, fileName, kind = 'mod') {
  if (!fileName) return;
  const modsDir = path.join(xclientDir(app), kind === 'resourcepack' ? 'resourcepacks' : 'mods');
  for (const name of [fileName, `${fileName}.disabled`]) {
    try {
      fs.rmSync(path.join(modsDir, name), { force: true });
    } catch {
      /* ignore */
    }
  }
}

/**
 * Download the builds found by checkModsForVersion and delete the outdated jars.
 * @param {{ mods: Array<{ id: string, url: string, toFile: string, sha1?: string, fromFile?: string, fromPath?: string }>,
 *   keepPaths?: string[], onLog?: (line: string) => void }} payload
 */
async function migrateModsToVersion(app, { mods = [], keepPaths = [], onLog } = {}) {
  const log = typeof onLog === 'function' ? onLog : () => {};
  const libDir = libraryFilesDir(app);
  fs.mkdirSync(libDir, { recursive: true });
  const keep = new Set(keepPaths.map((p) => path.resolve(String(p)).toLowerCase()));
  const updated = [];
  const failed = [];

  for (const mod of mods) {
    if (!mod?.url || !mod.toFile) continue;
    const dest = path.join(libDir, path.basename(mod.toFile));
    try {
      // Hash once: reuse a matching file already on disk, otherwise download and check the fresh copy.
      const have = fs.existsSync(dest) && mod.sha1 ? await sha1File(dest) : null;
      if (!fs.existsSync(dest) || (mod.sha1 && have !== mod.sha1)) {
        await downloadFile(mod.url, dest, { headers: { 'User-Agent': UA } });
        if (mod.sha1 && (await sha1File(dest)) !== mod.sha1) {
          fs.rmSync(dest, { force: true });
          throw new Error('download did not match Modrinth checksum');
        }
      }
      // Remove the outdated jar, unless it is the same file or another profile still points at it.
      const oldPath = mod.fromPath ? path.resolve(mod.fromPath) : null;
      if (oldPath && oldPath.toLowerCase() !== path.resolve(dest).toLowerCase()) {
        const inLibrary = path.dirname(oldPath).toLowerCase() === path.resolve(libDir).toLowerCase();
        if (inLibrary && !keep.has(oldPath.toLowerCase())) {
          fs.rmSync(oldPath, { force: true });
        }
      }
      if (mod.fromFile && mod.fromFile !== path.basename(dest)) removeFromModsDir(app, mod.fromFile, mod.kind);
      log(`[X Client] Updated ${mod.title || mod.id} · ${mod.fromFile || '?'} → ${path.basename(dest)}`);
      updated.push({ id: mod.id, filePath: dest, fileName: path.basename(dest), version: mod.toVersion || null });
    } catch (err) {
      const message = err instanceof Error ? err.message : String(err);
      log(`[X Client] Could not update ${mod.title || mod.id}: ${message}`);
      failed.push({ id: mod.id, title: mod.title || mod.id, message });
    }
  }

  return {
    ok: failed.length === 0,
    updated,
    failed,
    message: `Updated ${updated.length} mod${updated.length === 1 ? '' : 's'}${failed.length ? ` · ${failed.length} failed` : ''}`,
  };
}

/** Disabled mods that have no build for the new version: drop them from the game folder too. */
function removeOutdatedFromGame(app, fileNames = []) {
  for (const name of fileNames) removeFromModsDir(app, name);
}

module.exports = { checkModsForVersion, migrateModsToVersion, removeOutdatedFromGame, isBundledXClientMod };
