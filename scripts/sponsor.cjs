/**
 * Set or remove the sponsor banner on X Client's Home page. Players get the change within about
 * 30 minutes (or on their next start); no new release is needed.
 *
 *   node scripts/sponsor.cjs --image ad.png --link https://example.com [--title "..."] [--text "..."]
 *   node scripts/sponsor.cjs --clear        take the banner down
 *   node scripts/sponsor.cjs --show         print the live sponsor.json
 *
 * The image shows 104 px tall across the side panel and is cropped to fill it: use about 900 x 300
 * (3:1), png / jpg / gif / webp, under 3 MB. The link must start with https://.
 * Files go to the xclient-releases R2 bucket: sponsor.json and sponsor/<id>.<ext>.
 */
const fs = require('fs');
const os = require('os');
const path = require('path');
const crypto = require('crypto');
const { execSync } = require('child_process');

const root = path.join(__dirname, '..');
const BUCKET = 'xclient-releases';
const workerDir = path.join(root, 'site', 'xclient-worker');

function arg(name) {
  const i = process.argv.indexOf(`--${name}`);
  return i >= 0 ? process.argv[i + 1] : undefined;
}

function wrangler(cmd) {
  console.log(`\n> wrangler ${cmd}`);
  execSync(`npx -y wrangler@4 ${cmd}`, { cwd: workerDir, stdio: 'inherit' });
}

if (process.argv.includes('--show')) {
  fetch('https://xrcsm.online/xclient/sponsor.json', { cache: 'no-store' })
    .then(async (r) => console.log(r.status, await r.text()))
    .catch((e) => console.error(e.message));
} else if (process.argv.includes('--clear')) {
  wrangler(`r2 object delete "${BUCKET}/sponsor.json" --remote`);
  console.log('\nBanner removed. Players stop seeing it within about 30 minutes.');
} else {
  const image = arg('image');
  const link = arg('link');
  const title = (arg('title') || '').slice(0, 60);
  const text = (arg('text') || '').slice(0, 120);
  if (!image || !link) {
    console.error('Need --image <file> and --link <https://...>. See the top of this file.');
    process.exit(1);
  }
  if (!/^https:\/\/[A-Za-z0-9.-]+([:/?#]|$)/.test(link)) {
    console.error('The link must start with https://');
    process.exit(1);
  }
  const bytes = fs.readFileSync(image);
  if (bytes.length > 3 * 1024 * 1024) {
    console.error('The image must be under 3 MB.');
    process.exit(1);
  }
  const ext =
    bytes[0] === 0x89 && bytes.toString('latin1', 1, 4) === 'PNG' ? 'png'
    : bytes[0] === 0xff && bytes[1] === 0xd8 ? 'jpg'
    : bytes.toString('latin1', 0, 4) === 'GIF8' ? 'gif'
    : bytes.toString('latin1', 0, 4) === 'RIFF' && bytes.toString('latin1', 8, 12) === 'WEBP' ? 'webp'
    : null;
  if (!ext) {
    console.error('The image must be a png, jpg, gif or webp.');
    process.exit(1);
  }
  const types = { png: 'image/png', jpg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp' };
  // a new id for every ad, so players' cached images never mix up
  const id = `${Date.now().toString(36)}-${crypto.createHash('sha256').update(bytes).digest('hex').slice(0, 8)}`;
  wrangler(`r2 object put "${BUCKET}/sponsor/${id}.${ext}" --file "${path.resolve(image)}" --content-type "${types[ext]}" --remote`);
  const feed = { id, image: `/xclient/sponsor/${id}.${ext}`, link, title, text, setAt: new Date().toISOString() };
  const feedPath = path.join(os.tmpdir(), 'xclient-sponsor.json');
  fs.writeFileSync(feedPath, JSON.stringify(feed, null, 2));
  wrangler(`r2 object put "${BUCKET}/sponsor.json" --file "${feedPath}" --content-type "application/json" --remote`);
  console.log('\nBanner set:', feed);
  console.log('Players see it within about 30 minutes, or on their next start.');
}
