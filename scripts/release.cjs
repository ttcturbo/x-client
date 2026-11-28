/**
 * Publish a new X Client build to exorcism.site/xclient.
 *
 *   node scripts/release.cjs            bump the patch version, build, upload
 *   node scripts/release.cjs --no-bump  publish the current version as-is
 *
 * Steps: bump package.json version → npm run build → electron-builder (packaged outside
 * OneDrive, native rebuild off) → upload files/X-Client-<version>.exe to the
 * xclient-releases R2 bucket → upload latest.json (the feed installed copies check) →
 * copy the exe to build/X-Client.exe. Close X Client before running.
 */
const fs = require('fs');
const os = require('os');
const path = require('path');
const crypto = require('crypto');
const { execSync } = require('child_process');

const root = path.join(__dirname, '..');
const BUCKET = 'xclient-releases';
const bump = !process.argv.includes('--no-bump');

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
if (bump) {
  const [a, b, c] = pkg.version.split('.').map((n) => parseInt(n, 10) || 0);
  const next = `${a}.${b}.${c + 1}`;
  fs.writeFileSync(pkgPath, pkgText.replace(`"version": "${pkg.version}"`, `"version": "${next}"`));
  pkg.version = next;
}
const version = pkg.version;
console.log(`Releasing X Client ${version}`);

run('npm run build');
const outDir = path.join(os.tmpdir(), 'xclient-release');
fs.rmSync(outDir, { recursive: true, force: true });
run(`npx electron-builder --win "--config.npmRebuild=false" "--config.directories.output=${outDir}"`);

const exe = path.join(outDir, 'X-Client.exe');
if (!fs.existsSync(exe)) throw new Error(`Build did not produce ${exe}`);
const buf = fs.readFileSync(exe);
const sha256 = crypto.createHash('sha256').update(buf).digest('hex');
const file = `X-Client-${version}.exe`;

r2Put(`files/${file}`, exe, 'application/vnd.microsoft.portable-executable');
r2Put('logo.png', path.join(root, 'site', 'xclient-worker', 'logo.png'), 'image/png');

const feed = {
  version,
  file,
  url: `/xclient/files/${file}`,
  sha256,
  size: buf.length,
  publishedAt: new Date().toISOString(),
};
const feedPath = path.join(outDir, 'latest.json');
fs.writeFileSync(feedPath, JSON.stringify(feed, null, 2));
r2Put('latest.json', feedPath, 'application/json');

fs.mkdirSync(path.join(root, 'build'), { recursive: true });
try {
  fs.copyFileSync(exe, path.join(root, 'build', 'X-Client.exe'));
} catch (err) {
  // The release is already uploaded; build/X-Client.exe is just a local copy and is locked while it runs.
  console.warn(`(Could not refresh build/X-Client.exe: ${err.code || err.message}. Close X Client to update it.)`);
}
console.log(`\nPublished X Client ${version} · ${(buf.length / 1048576).toFixed(1)} MB · sha256 ${sha256}`);
console.log('https://exorcism.site/xclient');
