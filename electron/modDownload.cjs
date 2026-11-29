const fs = require('fs');
const path = require('path');
const { requestJson, downloadFile, isModrinthOffline } = require('./httpGet.cjs');

const UA = 'X-Client/1.0 (mod downloader)';
// The parity harness points this at a local fake Modrinth.
const API = `${process.env.XCLIENT_MODRINTH_API || 'https://api.modrinth.com'}/v2`;

/** Process-lifetime cache: projectId|mc|loader|kind → resolved version metadata */
const versionResolveCache = new Map();

function libraryFilesDir(app) {
  const dir = path.join(app.getPath('appData'), '.xclient', 'library-files');
  fs.mkdirSync(dir, { recursive: true });
  return dir;
}

/** Exact version only: a 1.21 build is not a 1.21.4 build, so never fall back to a nearby version. */
function versionCandidates(mcVersion) {
  const v = String(mcVersion || '').trim();
  return v ? [v] : [];
}

function projectIdFromLibraryId(id = '') {
  const s = String(id);
  if (s.startsWith('mrrp-')) return s.slice(5);
  if (s.startsWith('mr-')) return s.slice(3);
  return '';
}

function resolveCacheKey(projectId, { mcVersion, loader, kind } = {}) {
  return `${projectId}|${mcVersion || ''}|${loader || 'fabric'}|${kind || 'mod'}`;
}

const projectTitleCache = new Map();

/** Resolve required Modrinth project ids, including version_id-only rows. */
async function requiredDepProjectIds(version) {
  const out = [];
  const seen = new Set();
  for (const d of version?.dependencies || []) {
    if (!d || d.dependency_type !== 'required') continue;
    let projectId = d.project_id;
    if (!projectId && d.version_id) {
      try {
        const ver = await requestJson(
          `${API}/version/${encodeURIComponent(d.version_id)}`,
          { headers: { 'User-Agent': UA } },
        );
        projectId = ver?.project_id;
      } catch (err) {
        if (err?.code === 'LAUNCH_CANCELLED' || err?.code === 'MODRINTH_OFFLINE') throw err;
        projectId = '';
      }
    }
    if (!projectId || seen.has(projectId)) continue;
    seen.add(projectId);
    out.push(projectId);
  }
  return out;
}

async function getProjectTitle(projectId) {
  if (projectTitleCache.has(projectId)) return projectTitleCache.get(projectId);
  try {
    const meta = await requestJson(
      `${API}/project/${encodeURIComponent(projectId)}`,
      { headers: { 'User-Agent': UA } },
    );
    const title = meta?.title || projectId;
    projectTitleCache.set(projectId, title);
    return title;
  } catch (err) {
    if (err?.code === 'LAUNCH_CANCELLED' || err?.code === 'MODRINTH_OFFLINE') throw err;
    projectTitleCache.set(projectId, projectId);
    return projectId;
  }
}

/**
 * Resolve the best matching Modrinth version (does not download).
 */
async function resolveModrinthVersion(
  projectId,
  { mcVersion, loader = 'fabric', kind = 'mod' } = {},
) {
  const id = String(projectId || '').trim();
  if (!id) return { ok: false, message: 'Missing Modrinth project id' };
  if (isModrinthOffline()) {
    return { ok: false, offline: true, message: 'Modrinth is not responding', projectId: id };
  }

  const cacheKey = resolveCacheKey(id, { mcVersion, loader, kind });
  if (versionResolveCache.has(cacheKey)) {
    return versionResolveCache.get(cacheKey);
  }

  const loaders =
    kind === 'resourcepack'
      ? ['minecraft']
      : [loader, 'fabric', 'quilt'].filter((v, i, a) => v && a.indexOf(v) === i);

  let lastError = 'No matching version found';
  for (const game of versionCandidates(mcVersion)) {
    const params = new URLSearchParams({
      loaders: JSON.stringify(kind === 'resourcepack' ? ['minecraft'] : loaders),
      game_versions: JSON.stringify([game]),
      limit: '10',
    });
    let versions;
    try {
      versions = await requestJson(
        `${API}/project/${encodeURIComponent(id)}/version?${params}`,
        { headers: { 'User-Agent': UA } },
      );
    } catch (err) {
      if (err?.code === 'LAUNCH_CANCELLED') throw err;
      if (err?.code === 'MODRINTH_OFFLINE') {
        return { ok: false, offline: true, message: err.message, projectId: id };
      }
      lastError = err instanceof Error ? err.message : String(err);
      continue;
    }
    if (!Array.isArray(versions) || versions.length === 0) continue;

    const preferred =
      versions.find((v) => (v.loaders || []).includes(loader)) || versions[0];
    const file = (preferred.files || []).find((f) => f.primary) || (preferred.files || [])[0];
    if (!file?.url) continue;

    let requiredDeps = [];
    try {
      requiredDeps = await requiredDepProjectIds(preferred);
    } catch (err) {
      if (err?.code === 'LAUNCH_CANCELLED') throw err;
      if (err?.code === 'MODRINTH_OFFLINE') {
        return { ok: false, offline: true, message: err.message, projectId: id };
      }
      throw err;
    }

    const result = {
      ok: true,
      projectId: id,
      version: preferred,
      file,
      fileName: file.filename || `${id}-${preferred.version_number}.jar`,
      versionNumber: preferred.version_number,
      gameVersion: game,
      requiredDeps,
    };
    versionResolveCache.set(cacheKey, result);
    return result;
  }

  const miss = { ok: false, message: lastError, projectId: id };
  // Don't cache hard misses forever when network may recover, only cache successes.
  return miss;
}

/**
 * Download the best matching Modrinth version for a project into the library-files cache.
 */
async function downloadModrinthProject(
  app,
  { projectId, mcVersion, loader = 'fabric', kind = 'mod' } = {},
) {
  const resolved = await resolveModrinthVersion(projectId, { mcVersion, loader, kind });
  if (!resolved.ok) return resolved;

  const dest = path.join(libraryFilesDir(app), resolved.fileName);
  if (!fs.existsSync(dest) || fs.statSync(dest).size < 64) {
    try {
      await downloadFile(resolved.file.url, dest, { headers: { 'User-Agent': UA } });
    } catch (err) {
      if (err?.code === 'LAUNCH_CANCELLED' || err?.code === 'MODRINTH_OFFLINE') {
        return { ok: false, offline: true, message: err.message, projectId };
      }
      throw err;
    }
  }

  let title = resolved.projectId;
  try {
    title = await getProjectTitle(resolved.projectId);
  } catch (err) {
    if (err?.code === 'LAUNCH_CANCELLED') throw err;
    if (err?.code === 'MODRINTH_OFFLINE') {
      // Jar is on disk: continue without the display title
      title = resolved.projectId;
    } else {
      throw err;
    }
  }
  return {
    ok: true,
    filePath: dest,
    fileName: resolved.fileName,
    versionNumber: resolved.versionNumber,
    gameVersion: resolved.gameVersion,
    projectId: resolved.projectId,
    title,
    requiredDeps: resolved.requiredDeps,
  };
}

/**
 * Download a mod and all required Modrinth dependencies (recursive).
 * Returns every jar that was resolved (root + deps).
 */
async function downloadModrinthWithDeps(
  app,
  {
    projectId,
    mcVersion,
    loader = 'fabric',
    kind = 'mod',
    onLog,
    seen = new Set(),
    depth = 0,
  } = {},
) {
  const id = String(projectId || '').trim();
  if (!id) return { ok: false, message: 'Missing Modrinth project id', files: [] };
  if (isModrinthOffline()) {
    return { ok: false, offline: true, message: 'Modrinth is not responding', files: [] };
  }
  if (seen.has(id)) return { ok: true, files: [], skipped: true };
  if (depth > 12) {
    return { ok: false, message: `Dependency depth exceeded for ${id}`, files: [] };
  }
  seen.add(id);

  const missingDeps = [];

  const root = await downloadModrinthProject(app, { projectId: id, mcVersion, loader, kind });
  if (!root.ok) {
    if (!root.offline) {
      onLog?.(`[X Client] Could not download ${id}: ${root.message}`);
    }
    return {
      ok: false,
      offline: Boolean(root.offline),
      message: root.message,
      files: [],
      missingDeps: depth > 0 ? [{ projectId: id, title: id, message: root.message }] : [],
    };
  }

  const files = [
    {
      projectId: root.projectId,
      title: root.title || root.projectId,
      filePath: root.filePath,
      fileName: root.fileName,
      versionNumber: root.versionNumber,
      isDependency: depth > 0,
    },
  ];

  for (const depId of root.requiredDeps || []) {
    if (seen.has(depId)) continue;
    let depTitle = depId;
    try {
      depTitle = await getProjectTitle(depId);
    } catch (err) {
      if (err?.code === 'LAUNCH_CANCELLED') throw err;
      if (err?.code === 'MODRINTH_OFFLINE') {
        return {
          ok: false,
          offline: true,
          message: err.message,
          files,
          missingDeps,
        };
      }
    }
    onLog?.(
      `[X Client] Dependency · ${depTitle} (required by ${root.title || id})`,
    );
    const nested = await downloadModrinthWithDeps(app, {
      projectId: depId,
      mcVersion,
      loader,
      kind: 'mod',
      onLog,
      seen,
      depth: depth + 1,
    });
    if (nested.ok && Array.isArray(nested.files)) {
      files.push(...nested.files);
      if (Array.isArray(nested.missingDeps) && nested.missingDeps.length) {
        missingDeps.push(...nested.missingDeps);
      }
    } else if (nested.offline) {
      return {
        ok: false,
        offline: true,
        message: nested.message,
        files,
        missingDeps,
      };
    } else if (!nested.ok) {
      onLog?.(
        `[X Client] Missing dependency ${depTitle}: ${nested.message || 'download failed'}`,
      );
      missingDeps.push({
        projectId: depId,
        title: depTitle,
        message: nested.message || 'download failed',
        requiredBy: root.title || id,
      });
    }
  }

  const ok = missingDeps.length === 0;
  return {
    ok: true, // root jar succeeded; missingDeps flags incomplete install
    partial: !ok,
    filePath: root.filePath,
    fileName: root.fileName,
    versionNumber: root.versionNumber,
    gameVersion: root.gameVersion,
    projectId: root.projectId,
    title: root.title,
    files,
    requiredDeps: root.requiredDeps,
    missingDeps,
    message: missingDeps.length
      ? `Downloaded ${root.title || id}, but ${missingDeps.length} required mod(s) failed`
      : undefined,
  };
}

function jarPresentInMods(modsDir, fileName) {
  if (!modsDir || !fileName || !fs.existsSync(modsDir)) return false;
  const dest = path.join(modsDir, fileName);
  if (fs.existsSync(dest) && fs.statSync(dest).size > 64) return true;
  const disabled = `${dest}.disabled`;
  return fs.existsSync(disabled) && fs.statSync(disabled).size > 64;
}

/**
 * Ensure required deps for a list of Modrinth project ids are downloaded + copied into modsDir.
 * Pass `seen` from a prior downloadModrinthWithDeps pass so trees are not walked twice.
 * Projects already covered by `seen` are skipped. When the resolved dependency jar is
 * already in modsDir, only a local copy/re-enable is done (no re-download).
 */
async function ensureRequiredDependencies(
  app,
  {
    projectIds = [],
    mcVersion,
    loader = 'fabric',
    modsDir,
    onLog,
    seen = new Set(),
    skip = null,
  } = {},
) {
  fs.mkdirSync(modsDir, { recursive: true });
  const installed = [];
  let downloaded = 0;

  for (const rawId of projectIds) {
    const projectId = String(rawId || '').trim();
    if (!projectId) continue;
    if (seen.has(projectId)) continue;
    if (isModrinthOffline()) break;

    let tree;
    try {
      tree = await downloadModrinthWithDeps(app, {
        projectId,
        mcVersion,
        loader,
        kind: 'mod',
        onLog,
        seen,
        depth: 0,
      });
    } catch (err) {
      if (err?.code === 'LAUNCH_CANCELLED') throw err;
      if (err?.code === 'MODRINTH_OFFLINE' || isModrinthOffline()) break;
      onLog?.(
        `[X Client] Dependency check skipped for ${projectId}: ${err instanceof Error ? err.message : err}`,
      );
      continue;
    }
    if (!tree.ok) {
      if (tree.offline) break;
      continue;
    }

    const { jarWrongForMcVersion } = require('./modSanitize.cjs');

    for (const file of tree.files || []) {
      // Root mods are synced separately; only auto-place dependency jars here.
      if (!file.isDependency) continue;
      if (!file.filePath || !fs.existsSync(file.filePath)) continue;
      if (typeof skip === 'function' && skip(file)) {
        onLog?.(`[X Client] Left dependency off (you turned it off) · ${file.fileName}`);
        continue;
      }
      const dest = path.join(modsDir, file.fileName);
      const disabledDest = `${dest}.disabled`;
      // Never resurrect jars the user (or profile sync) disabled.
      if (fs.existsSync(disabledDest) && !fs.existsSync(dest)) {
        onLog?.(`[X Client] Left dependency disabled · ${file.fileName}`);
        continue;
      }
      try {
        const { isBlocked } = require('./modOps.cjs');
        if (isBlocked(path.dirname(modsDir), { fileName: file.fileName, projectId: file.projectId, title: file.title })) {
          onLog?.(`[X Client] Skipped blocked dependency · ${file.fileName}`);
          continue;
        }
      } catch {
        /* ignore */
      }
      const existed = fs.existsSync(dest) && fs.statSync(dest).size > 64;
      const destWrong =
        existed && jarWrongForMcVersion(dest, mcVersion, file.fileName);
      const sameFile =
        path.resolve(file.filePath).toLowerCase() === path.resolve(dest).toLowerCase();
      if (!sameFile && !existed) {
        fs.copyFileSync(file.filePath, dest);
      } else if (!sameFile && existed) {
        try {
          const src = fs.statSync(file.filePath);
          const dst = fs.statSync(dest);
          if (destWrong || src.size !== dst.size) fs.copyFileSync(file.filePath, dest);
        } catch {
          /* leave existing dest */
        }
      } else if (sameFile && destWrong) {
        try {
          fs.copyFileSync(file.filePath, dest);
        } catch {
          /* leave existing dest */
        }
      }
      if (!existed || destWrong) {
        downloaded += 1;
        onLog?.(`[X Client] Installed dependency · ${file.fileName}`);
      }
      installed.push(file);
    }
  }

  return { ok: true, installed, downloaded };
}

/** Copy downloaded jars into the game mods folder (skip self-copy / identical dest). */
function placeFilesInModsDir(modsDir, files = [], { revive = false, onLog } = {}) {
  fs.mkdirSync(modsDir, { recursive: true });
  let placed = 0;
  for (const file of files) {
    if (!file?.filePath || !file?.fileName || !fs.existsSync(file.filePath)) continue;
    const dest = path.join(modsDir, file.fileName);
    const disabledDest = `${dest}.disabled`;
    if (fs.existsSync(disabledDest) && !fs.existsSync(dest)) {
      // Do not resurrect profile-disabled jars, unless the player asked for exactly this mod to be installed:
      // a leftover .disabled copy otherwise made "Install missing mods" change nothing.
      if (!revive) continue;
      try {
        fs.renameSync(disabledDest, dest);
        placed += 1;
        onLog?.(`[X Client] Re-enabled · ${file.fileName}`);
      } catch {
        /* locked: the copy below replaces it */
      }
    }
    const sameFile =
      path.resolve(file.filePath).toLowerCase() === path.resolve(dest).toLowerCase();
    if (!sameFile) {
      const destExists = fs.existsSync(dest) && fs.statSync(dest).size > 64;
      try {
        if (!destExists || fs.statSync(file.filePath).size !== fs.statSync(dest).size) {
          fs.copyFileSync(file.filePath, dest);
          placed += 1;
        }
      } catch {
        /* dest locked by Minecraft: leave the existing jar */
      }
    }
  }
  return placed;
}

/**
 * After installing `fileName`, switch off older copies of the same mod id (OneConfig 1.8.0 next to a fresh
 * 1.9.0 kept loading first and broke PolyCompose). Newer or equal copies are left alone.
 */
function retireOlderCopies(modsDir, fileName, onLog) {
  const { readFabricMod, versionScore } = require('./modSanitize.cjs');
  const fresh = path.join(modsDir, fileName);
  if (!fs.existsSync(fresh)) return 0;
  const info = readFabricMod(fresh);
  if (!info.id) return 0;
  let retired = 0;
  for (const name of fs.readdirSync(modsDir)) {
    if (!/\.jar$/i.test(name) || name.toLowerCase() === fileName.toLowerCase()) continue;
    const other = readFabricMod(path.join(modsDir, name));
    if (other.id !== info.id || versionScore(other.version) >= versionScore(info.version)) continue;
    try {
      fs.renameSync(path.join(modsDir, name), path.join(modsDir, `${name}.disabled`));
      retired += 1;
      onLog?.(`[X Client] Mod disabled · ${name} · replaced by ${fileName}`);
    } catch {
      onLog?.(`[X Client] Could not disable ${name} (file in use)`);
    }
  }
  return retired;
}

/**
 * Resolve a Fabric/Quilt mod id or Modrinth slug to a Modrinth project.
 */
async function resolveProjectByModId(modId) {
  const raw = String(modId || '').trim();
  if (!raw) return { ok: false, message: 'Missing mod id' };
  if (isModrinthOffline()) {
    return { ok: false, offline: true, message: 'Modrinth is not responding' };
  }

  const candidates = [
    raw,
    raw.replace(/^mod[_-]/i, ''),
    raw.toLowerCase(),
  ].filter((v, i, a) => v && a.indexOf(v) === i);

  for (const slug of candidates) {
    try {
      const meta = await requestJson(
        `${API}/project/${encodeURIComponent(slug)}`,
        { headers: { 'User-Agent': UA } },
      );
      if (meta?.id) {
        return {
          ok: true,
          projectId: meta.id,
          title: meta.title || slug,
          slug: meta.slug || slug,
        };
      }
    } catch (err) {
      if (err?.code === 'LAUNCH_CANCELLED') throw err;
      if (err?.code === 'MODRINTH_OFFLINE') {
        return { ok: false, offline: true, message: err.message };
      }
    }
  }

  try {
    const params = new URLSearchParams({
      query: raw,
      limit: '8',
      facets: JSON.stringify([['project_type:mod']]),
    });
    const search = await requestJson(
      `${API}/search?${params}`,
      { headers: { 'User-Agent': UA } },
    );
    const hits = Array.isArray(search?.hits) ? search.hits : [];
    // Only take a hit that is clearly this mod. Substring matches and "first result" used to
    // install the wrong project for short ids like "api" or "lib".
    const norm = (s) => String(s || '').toLowerCase().replace(/[^a-z0-9]/g, '');
    const want = norm(raw.replace(/^mod[_-]/i, ''));
    const hit =
      hits.find((h) => String(h.slug || '').toLowerCase() === raw.toLowerCase()) ||
      hits.find((h) => want && (norm(h.slug) === want || norm(h.title) === want));
    if (hit?.project_id || hit?.slug) {
      return {
        ok: true,
        projectId: hit.project_id || hit.slug,
        title: hit.title || hit.slug || raw,
        slug: hit.slug || raw,
      };
    }
  } catch (err) {
    if (err?.code === 'LAUNCH_CANCELLED') throw err;
    if (err?.code === 'MODRINTH_OFFLINE') {
      return { ok: false, offline: true, message: err.message };
    }
    return { ok: false, message: err instanceof Error ? err.message : String(err) };
  }

  return { ok: false, message: `No Modrinth project found for ${raw}` };
}

/**
 * Download missing mods by Fabric mod id / Modrinth slug and place them in mods/.
 */
async function installMissingModsByIds(
  app,
  {
    fixes = [],
    mcVersion,
    loader = 'fabric',
    modsDir,
    onLog,
  } = {},
) {
  const installed = [];
  const failed = [];
  const files = [];
  const seen = new Set();

  for (const fix of fixes) {
    const modId = String(fix?.modId || fix?.slug || '').trim();
    if (!modId) continue;
    onLog?.(`[X Client] Looking up missing mod · ${modId}`);
    let resolved;
    try {
      resolved = await resolveProjectByModId(modId);
    } catch (err) {
      if (err?.code === 'LAUNCH_CANCELLED') throw err;
      failed.push({ modId, message: err instanceof Error ? err.message : String(err) });
      continue;
    }
    if (!resolved.ok) {
      failed.push({ modId, message: resolved.message || 'not found' });
      onLog?.(`[X Client] Could not find ${modId}: ${resolved.message}`);
      continue;
    }

    const tree = await downloadModrinthWithDeps(app, {
      projectId: resolved.projectId,
      mcVersion,
      loader,
      kind: 'mod',
      onLog,
      seen,
      depth: 0,
    });
    if (!tree.ok && !tree.files?.length) {
      failed.push({
        modId,
        title: resolved.title,
        message: tree.message || 'download failed',
      });
      continue;
    }

    const treeFiles = Array.isArray(tree.files) ? tree.files : [];
    if (modsDir) {
      placeFilesInModsDir(modsDir, treeFiles, { revive: true, onLog });
      for (const f of treeFiles) {
        if (f?.fileName) retireOlderCopies(modsDir, f.fileName, onLog);
      }
    }
    if (fix?.kind === 'update') {
      onLog?.(`[X Client] Updated · ${resolved.title || modId} → ${tree.versionNumber || tree.fileName}`);
    }
    files.push(...treeFiles);
    installed.push({
      modId,
      projectId: resolved.projectId,
      title: resolved.title || tree.title,
      slug: resolved.slug,
      fileName: tree.fileName,
      filePath: tree.filePath,
      files: treeFiles,
      missingDeps: tree.missingDeps || [],
    });
    if (tree.missingDeps?.length) {
      for (const miss of tree.missingDeps) {
        failed.push({
          modId: miss.projectId || miss.title,
          title: miss.title,
          message: miss.message,
        });
      }
    }
  }

  return {
    ok: failed.length === 0 && installed.length > 0,
    installed,
    failed,
    files,
    message:
      installed.length === 0
        ? failed[0]?.message || 'Could not install missing mods'
        : failed.length
          ? `Installed ${installed.length} mod(s); ${failed.length} still missing`
          : fixes.some((f) => f?.kind === 'update')
            ? 'Mods fixed. Press Play again.'
            : `Installed ${installed.length} missing mod(s)`,
  };
}

module.exports = {
  downloadModrinthProject,
  downloadModrinthWithDeps,
  ensureRequiredDependencies,
  placeFilesInModsDir,
  resolveModrinthVersion,
  resolveProjectByModId,
  installMissingModsByIds,
  projectIdFromLibraryId,
  libraryFilesDir,
  getProjectTitle,
  jarPresentInMods,
};
