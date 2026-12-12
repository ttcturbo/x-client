/**
 * Builds the X Client HUD Fabric mod without Gradle: javac against the
 * (unobfuscated) Minecraft 26.2 client jar + libraries from the launcher's game dir,
 * then zips classes + resources into electron/assets/mods.
 *
 *   node mods/xclient-hud/build.cjs
 */
const fs = require('fs');
const path = require('path');
const os = require('os');
const { execFileSync } = require('child_process');
const AdmZip = require('adm-zip');

const MC = process.env.XCLIENT_MC || '26.2';
const root = __dirname;
const gameDir = path.join(process.env.APPDATA || path.join(os.homedir(), 'AppData', 'Roaming'), '.xclient');
const version = JSON.parse(fs.readFileSync(path.join(root, 'src/main/resources/fabric.mod.json'), 'utf8')).version;
/** 26.2 is the base build; other versions add src/mc<MC>/{java,resources} files that replace same-path files. */
const DEFAULT_MC = '26.2';
const versionOverlay = path.join(root, 'src', `mc${MC}`);
const outModsDir = path.join(root, '..', '..', 'electron', 'assets', 'mods', ...(MC === DEFAULT_MC ? [] : [MC]));

function findJdkBin() {
  const rt = path.join(gameDir, 'runtime');
  const stack = [rt];
  while (stack.length) {
    const dir = stack.pop();
    let entries = [];
    try { entries = fs.readdirSync(dir, { withFileTypes: true }); } catch { continue; }
    for (const e of entries) {
      const full = path.join(dir, e.name);
      if (e.isDirectory()) stack.push(full);
      else if (/^javac(\.exe)?$/.test(e.name)) return dir;
    }
  }
  throw new Error(`No javac under ${rt}; launch Minecraft once from X Client to download Java.`);
}

function listJava(dir, out = []) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, e.name);
    if (e.isDirectory()) listJava(full, out);
    else if (e.name.endsWith('.java')) out.push(full);
  }
  return out;
}

const mcJar = path.join(gameDir, 'versions', `fabric-loader-0.19.5-${MC}`, `fabric-loader-0.19.5-${MC}.jar`);
if (!fs.existsSync(mcJar)) throw new Error(`Missing ${mcJar}; launch ${MC} once from X Client.`);
const outDir = path.join(root, 'build', 'classes');
fs.rmSync(path.join(root, 'build'), { recursive: true, force: true });
fs.mkdirSync(outDir, { recursive: true });

const classpath = [
  mcJar,
  ...require('../mcClasspath.cjs').versionLibraries(gameDir, MC, `fabric-loader-0.19.5-${MC}`),
].join(path.delimiter);

/** javac @argfile treats backslashes as escapes, so use forward slashes. */
const quoted = (p) => `"${p.split(path.sep).join('/')}"`;

function javaSources() {
  const base = path.join(root, 'src/main/java');
  const over = path.join(versionOverlay, 'java');
  const byRel = new Map(listJava(base).map((f) => [path.relative(base, f), f]));
  if (fs.existsSync(over)) for (const f of listJava(over)) byRel.set(path.relative(over, f), f);
  // compile-only stand-ins for other mods' classes (removed from the jar below)
  const stubs = path.join(root, "src/stubs/java");
  const stubFiles = fs.existsSync(stubs) ? listJava(stubs) : [];
  return [...byRel.values(), ...stubFiles];
}

const bin = findJdkBin();
const argFile = path.join(root, 'build', 'javac.args');
fs.writeFileSync(
  argFile,
  ['-encoding', 'UTF-8', '--release', '21', '-proc:none', '-nowarn', '-cp', quoted(classpath), '-d', quoted(outDir),
    ...javaSources().map(quoted)].join('\n'),
);
execFileSync(path.join(bin, process.platform === 'win32' ? 'javac.exe' : 'javac'), [`@${argFile}`], { stdio: 'inherit' });

const resDir = path.join(root, 'build', 'resources');
fs.cpSync(path.join(root, 'src/main/resources'), resDir, { recursive: true });
if (fs.existsSync(path.join(versionOverlay, 'resources'))) {
  fs.cpSync(path.join(versionOverlay, 'resources'), resDir, { recursive: true });
}
// This jar is built for one Minecraft version only: say so, so a wrong-version copy is refused (or turned off by
// the launcher) instead of crashing mid-game when a changed method is first used.
(function stampMinecraftRange() {
  const modJson = path.join(resDir, 'fabric.mod.json');
  const json = JSON.parse(fs.readFileSync(modJson, 'utf8'));
  json.depends = { ...(json.depends || {}), minecraft: `~${MC}` };
  fs.writeFileSync(modJson, JSON.stringify(json, null, 2));
})();

// The stand-ins must not ship: the real classes come from those mods.
for (const d of ["net/talkbubbles"]) fs.rmSync(path.join(outDir, d), { recursive: true, force: true });
const zip = new AdmZip();
zip.addLocalFolder(outDir);
zip.addLocalFolder(resDir);
fs.mkdirSync(outModsDir, { recursive: true });
const dest = path.join(outModsDir, `xclient-hud-${version}.jar`);
for (const n of fs.readdirSync(path.dirname(dest))) {
  if (/^xclient-hud-.*\.jar$/.test(n)) fs.unlinkSync(path.join(path.dirname(dest), n));
}
zip.writeZip(dest);
console.log(`Built ${path.relative(process.cwd(), dest)}`);
