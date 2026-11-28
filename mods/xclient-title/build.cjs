/**
 * Builds the X Client title screen Fabric mod without Gradle: javac against the
 * (unobfuscated) Minecraft 26.2 client jar + libraries from the launcher's game dir,
 * then zips classes + resources into electron/assets/mods.
 *
 *   node mods/xclient-title/build.cjs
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

/** Fabric API ships its modules as nested jars; pull out the ones we compile against. */
function fabricApiModules(names) {
  const modsDir = path.join(gameDir, 'mods');
  const apiDirs = [modsDir, path.join(gameDir, 'library-files')];
  let apiPath = null;
  for (const dir of apiDirs) {
    const hit = fs.existsSync(dir) && fs.readdirSync(dir).find((n) => n.startsWith('fabric-api-') && n.endsWith(`+${MC}.jar`));
    if (hit) { apiPath = path.join(dir, hit); break; }
  }
  if (!apiPath) throw new Error(`No fabric-api for ${MC} in ${apiDirs.join(' or ')}; install it from the X Client mod browser.`);
  const depDir = path.join(root, 'build', 'deps');
  fs.mkdirSync(depDir, { recursive: true });
  const out = [];
  for (const entry of new AdmZip(apiPath).getEntries()) {
    const base = path.basename(entry.entryName);
    if (!entry.entryName.startsWith('META-INF/jars/') || !names.some((n) => base.startsWith(`${n}-`))) continue;
    const dest = path.join(depDir, base);
    fs.writeFileSync(dest, entry.getData());
    out.push(dest);
  }
  return out;
}

const classpath = [
  mcJar,
  ...require('../mcClasspath.cjs').versionLibraries(gameDir, MC, `fabric-loader-0.19.5-${MC}`),
  ...fabricApiModules(['fabric-rendering-v1']),
].join(path.delimiter);

/** javac @argfile treats backslashes as escapes, so use forward slashes. */
const quoted = (p) => `"${p.split(path.sep).join('/')}"`;

function javaSources() {
  const base = path.join(root, 'src/main/java');
  const over = path.join(versionOverlay, 'java');
  const byRel = new Map(listJava(base).map((f) => [path.relative(base, f), f]));
  if (fs.existsSync(over)) for (const f of listJava(over)) byRel.set(path.relative(over, f), f);
  return [...byRel.values()];
}

const bin = findJdkBin();
const argFile = path.join(root, 'build', 'javac.args');
fs.writeFileSync(
  argFile,
  ['-encoding', 'UTF-8', '--release', '21', '-proc:none', '-nowarn', '-cp', quoted(classpath), '-d', quoted(outDir),
    ...javaSources().map(quoted)].join('\n'),
);
execFileSync(path.join(bin, process.platform === 'win32' ? 'javac.exe' : 'javac'), [`@${argFile}`], { stdio: 'inherit' });

/**
 * Bakes the launcher's X logo (src/data/xMark.ts) as a white/grey mask. In game it's drawn
 * tinted by the accent colour, so white becomes the accent and grey a darker shade of it.
 */
function bakeXMark(outPng) {
  const { createCanvas, Path2D } = require('@napi-rs/canvas');
  const src = fs.readFileSync(path.join(root, '..', '..', 'src', 'data', 'xMark.ts'), 'utf8');
  const body = src.match(/X_PATH_D\s*=\s*'([^']+)'/)[1];
  const slits = [...src.match(/X_SLITS\s*=\s*\[([\s\S]*?)\]/)[1].matchAll(/'([^']+)'/g)].map((m) => m[1]);
  // Logo bounds in its 1024 space, plus a little room for the edge stroke.
  const x0 = 110, y0 = 138, w = 812, h = 742;
  const size = 256;
  const k = size / Math.max(w, h);
  const canvas = createCanvas(size, size);
  const ctx = canvas.getContext('2d');
  ctx.translate((size - w * k) / 2, (size - h * k) / 2);
  ctx.scale(k, k);
  ctx.translate(-x0, -y0);
  const grad = ctx.createLinearGradient(0, y0, 0, y0 + h);
  grad.addColorStop(0, '#ffffff');
  grad.addColorStop(1, '#c8c8c8');
  ctx.fillStyle = grad;
  ctx.fill(new Path2D(body));
  ctx.lineJoin = 'miter';
  ctx.lineWidth = 14;
  ctx.strokeStyle = '#ffffff';
  ctx.stroke(new Path2D(body));
  ctx.fillStyle = '#4a4a4a';
  for (const d of slits) ctx.fill(new Path2D(d));
  fs.mkdirSync(path.dirname(outPng), { recursive: true });
  fs.writeFileSync(outPng, canvas.toBuffer('image/png'));
}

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
bakeXMark(path.join(resDir, 'assets', 'xclienttitle', 'textures', 'gui', 'x_mark.png'));

const zip = new AdmZip();
zip.addLocalFolder(outDir);
zip.addLocalFolder(resDir);
fs.mkdirSync(outModsDir, { recursive: true });
const dest = path.join(outModsDir, `xclient-title-${version}.jar`);
for (const n of fs.readdirSync(path.dirname(dest))) {
  if (/^xclient-title-.*\.jar$/.test(n)) fs.unlinkSync(path.join(path.dirname(dest), n));
}
zip.writeZip(dest);
console.log(`Built ${path.relative(process.cwd(), dest)}`);
