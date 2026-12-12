/**
 * Publish a new X Client build (the native Rust launcher) to xrcsm.online/xclient.
 *
 *   node scripts/release.cjs               bump the patch version, build, upload
 *   node scripts/release.cjs --no-bump     publish the current version as-is
 *   node scripts/release.cjs --no-upload   build only: build/X-Client.exe, nothing is published
 *
 * Steps: bump package.json version → pack electron/assets + electron/overlay + ffmpeg into
 * rust/crates/xclient-app/payload.zip (embedded in the exe) → cargo build --release (target kept
 * outside OneDrive) → upload files/X-Client-<version>.exe and latest.json to the xclient-releases
 * R2 bucket → copy the exe to build/X-Client.exe. Close X Client before running.
 * The old Electron pipeline is scripts/release-electron.cjs.
 */
const fs = require('fs');
const os = require('os');
const path = require('path');
const crypto = require('crypto');
const { execSync } = require('child_process');
const AdmZip = require('adm-zip');

const root = path.join(__dirname, '..');
const BUCKET = 'xclient-releases';
const bump = !process.argv.includes('--no-bump');
const upload = !process.argv.includes('--no-upload');

function run(cmd, opts = {}) {
  console.log(`\n> ${cmd}`);
  execSync(cmd, { cwd: root, stdio: 'inherit', ...opts });
}

function r2Put(key, file, contentType) {
  run(
    `npx -y wrangler@4 r2 object put "${BUCKET}/${key}" --file "${file}" --content-type "${contentType}" --remote`,
    { cwd: path.join(root, 'site', 'xclient-worker') },
  );
}

const pkgPath = path.join(root, 'package.json');
const pkgText = fs.readFileSync(pkgPath, 'utf8');
const pkg = JSON.parse(pkgText);
if (bump && upload) {
  const [a, b, c] = pkg.version.split('.').map((n) => parseInt(n, 10) || 0);
  const next = `${a}.${b}.${c + 1}`;
  fs.writeFileSync(pkgPath, pkgText.replace(`"version": "${pkg.version}"`, `"version": "${next}"`));
  pkg.version = next;
}
const version = pkg.version;
console.log(`Building X Client ${version}`);

// The assets the exe carries.
const zip = new AdmZip();
zip.addLocalFolder(path.join(root, 'electron', 'assets'), 'electron/assets');
zip.addLocalFolder(path.join(root, 'electron', 'overlay'), 'electron/overlay');
for (const f of ['x-client-logo.png', 'totem-preview.png']) zip.addLocalFile(path.join(root, 'public', f), 'public');
zip.addLocalFile(path.join(root, 'resources', 'icon.png'), 'resources');
const ffmpeg = path.join(root, 'node_modules', 'ffmpeg-static', 'ffmpeg.exe');
if (!fs.existsSync(ffmpeg)) throw new Error('ffmpeg-static is not installed (npm install)');
zip.addLocalFile(ffmpeg);
const payload = path.join(root, 'rust', 'crates', 'xclient-app', 'payload.zip');
zip.writeZip(payload);
console.log(`payload ${(fs.statSync(payload).size / 1048576).toFixed(1)} MB`);

const target = path.join(process.env.LOCALAPPDATA || os.tmpdir(), 'xclient-rs', 'target');
const cargo = path.join(os.homedir(), '.cargo', 'bin', 'cargo.exe');
run(`"${cargo}" build --release -p xclient-app`, { cwd: path.join(root, 'rust'), env: { ...process.env, CARGO_TARGET_DIR: target } });

const built = path.join(target, 'release', 'xclient-app.exe');
if (!fs.existsSync(built)) throw new Error(`Build did not produce ${built}`);
const outDir = path.join(os.tmpdir(), 'xclient-release');
fs.rmSync(outDir, { recursive: true, force: true });
fs.mkdirSync(outDir, { recursive: true });
const exe = path.join(outDir, 'X-Client.exe');
fs.copyFileSync(built, exe);
const buf = fs.readFileSync(exe);
const sha256 = crypto.createHash('sha256').update(buf).digest('hex');
const file = `X-Client-${version}.exe`;

if (upload) {
  r2Put(`files/${file}`, exe, 'application/vnd.microsoft.portable-executable');
  r2Put('logo.png', path.join(root, 'site', 'xclient-worker', 'logo.png'), 'image/png');
  const feed = { version, file, url: `/xclient/files/${file}`, sha256, size: buf.length, publishedAt: new Date().toISOString() };
  const feedPath = path.join(outDir, 'latest.json');
  fs.writeFileSync(feedPath, JSON.stringify(feed, null, 2));
  r2Put('latest.json', feedPath, 'application/json');
}

fs.mkdirSync(path.join(root, 'build'), { recursive: true });
try {
  fs.copyFileSync(exe, path.join(root, 'build', 'X-Client.exe'));
} catch (err) {
  console.warn(`(Could not refresh build/X-Client.exe: ${err.code || err.message}. Close X Client to update it.)`);
}
console.log(`\n${upload ? 'Published' : 'Built'} X Client ${version} · ${(buf.length / 1048576).toFixed(1)} MB · sha256 ${sha256}`);
if (upload) console.log('https://xrcsm.online/xclient');
