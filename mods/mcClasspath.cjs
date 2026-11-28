/**
 * The libraries one Minecraft version actually ships (vanilla + Fabric Loader), from the launcher's version
 * JSONs. Compiling against just these, and not every jar in .xclient/libraries, makes javac reject APIs that
 * version doesn't have: 26.3 dropped LWJGL GLFW for SDL, and a build against all libraries compiled fine but
 * would crash in game.
 */
const fs = require('fs');
const path = require('path');

/** Maven coordinate group:artifact:version[:classifier] → relative jar path. */
function mavenPath(name) {
  const [group, artifact, version, classifier] = String(name).split(':');
  if (!group || !artifact || !version) return null;
  const file = `${artifact}-${version}${classifier ? `-${classifier}` : ''}.jar`;
  return path.join(...group.split('.'), artifact, version, file);
}

function versionLibraries(gameDir, mc, loaderDirName) {
  const versionDir = path.join(gameDir, 'versions', loaderDirName);
  const jsons = [path.join(versionDir, `${loaderDirName}.json`), path.join(versionDir, `${mc}.json`)];
  const libRoot = path.join(gameDir, 'libraries');
  const out = new Set();
  let found = false;
  for (const file of jsons) {
    if (!fs.existsSync(file)) continue;
    found = true;
    const json = JSON.parse(fs.readFileSync(file, 'utf8'));
    for (const lib of json.libraries || []) {
      if (/:natives-/.test(lib.name || '')) continue;
      const rel = lib.downloads?.artifact?.path || mavenPath(lib.name);
      if (!rel) continue;
      const full = path.join(libRoot, rel);
      if (fs.existsSync(full)) out.add(full);
    }
  }
  if (!found) throw new Error(`No version JSON for ${mc} in ${versionDir}; launch ${mc} once from X Client.`);
  return [...out];
}

module.exports = { versionLibraries };
