/**
 * Get a mod jar from Modrinth for a Minecraft version, kept in a local cache so it still works
 * offline. Shared by the FPS-boost mods (perfMods.cjs) and the cape injector (capeProviderInject.cjs);
 * each used to carry its own copy, and the copies had drifted (one took betas over releases, only
 * one fell back to the cache when offline).
 */
const fs = require('fs');
const path = require('path');
const { requestJson, downloadFile } = require('./httpGet.cjs');

const UA = 'X-Client/1.0 (mod injector)';
// Overridable only so the Rust parity tests can point both versions at a local mock server.
const API = process.env.XCLIENT_MODRINTH_API || 'https://api.modrinth.com';

/**
 * Each project's jars live in their own folder (<cacheDir>/<slug>/), so the offline lookup is
 * exact. Matching file names by prefix picked sodium-extra for sodium and never found
 * ferritecore-*.jar for the ferrite-core project.
 */
function projectCacheDir(cacheDir, projectSlug) {
  return path.join(cacheDir, String(projectSlug).toLowerCase());
}

/** Newest usable jar previously downloaded for this project, or null. */
function findCachedJar(cacheDir, projectSlug) {
  const dir = projectCacheDir(cacheDir, projectSlug);
  try {
    const newest = fs
      .readdirSync(dir)
      .filter((n) => /\.jar$/i.test(n))
      .map((n) => ({ file: path.join(dir, n), stat: fs.statSync(path.join(dir, n)) }))
      .filter((j) => j.stat.size >= 1000)
      .sort((a, b) => b.stat.mtimeMs - a.stat.mtimeMs)[0];
    return newest ? newest.file : null;
  } catch {
    return null;
  }
}

function cachedResult(jarPath, projectSlug, gameVersion) {
  return { ok: true, jarPath, version: path.basename(jarPath), gameVersion, projectSlug, fromCache: true };
}

/**
 * @param {string} projectSlug Modrinth slug or id
 * @param {string[]} gameVersions versions to try in order, e.g. ['26.3.1', '26.3']
 * @param {string[]} loaders e.g. ['fabric'] or ['fabric', 'quilt']
 * @param {string} cacheDir
 * @returns {Promise<{ ok: boolean, jarPath?: string, version?: string, gameVersion?: string, projectSlug: string, fromCache?: boolean, message?: string }>}
 */
async function resolveModrinthJar(projectSlug, gameVersions, loaders, cacheDir) {
  const dir = projectCacheDir(cacheDir, projectSlug);
  fs.mkdirSync(dir, { recursive: true });
  for (const game of gameVersions) {
    const params = new URLSearchParams({
      loaders: JSON.stringify(loaders),
      game_versions: JSON.stringify([game]),
      limit: '20',
    });
    let versions;
    try {
      versions = await requestJson(
        `${API}/v2/project/${encodeURIComponent(projectSlug)}/version?${params}`,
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
    const dest = path.join(dir, path.basename(file.filename || `${projectSlug}-${ver.version_number}.jar`));
    if (!fs.existsSync(dest) || fs.statSync(dest).size < 1000) {
      try {
        await downloadFile(file.url, dest, { headers: { 'User-Agent': UA } });
      } catch (err) {
        if (err?.code === 'LAUNCH_CANCELLED') throw err;
        const cached = findCachedJar(cacheDir, projectSlug);
        if (cached) return cachedResult(cached, projectSlug, game);
        continue;
      }
    }
    return { ok: true, jarPath: dest, version: ver.version_number || path.basename(dest), gameVersion: game, projectSlug };
  }
  // Modrinth unreachable or no build listed: use the last jar we downloaded, if any.
  const cached = findCachedJar(cacheDir, projectSlug);
  if (cached) return cachedResult(cached, projectSlug, gameVersions[0]);
  return {
    ok: false,
    projectSlug,
    message: `No ${projectSlug} build found for Minecraft ${gameVersions[0] || '?'}.`,
  };
}

module.exports = { resolveModrinthJar, findCachedJar };
