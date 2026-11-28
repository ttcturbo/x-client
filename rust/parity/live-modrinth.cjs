#!/usr/bin/env node
/**
 * Live check against the real Modrinth API (not part of the regular parity run, which is
 * offline): both versions resolve the same mods and must download byte-identical jars.
 *   node rust/parity/live-modrinth.cjs
 */
const fs = require('fs');
const os = require('os');
const path = require('path');
const crypto = require('crypto');
const { spawnSync } = require('child_process');
const { resolveModrinthJar } = require('../../electron/modrinthJar.cjs');

const target = process.env.CARGO_TARGET_DIR || path.join(process.env.LOCALAPPDATA, 'xclient-rs', 'target');
const exe = path.join(target, 'debug', 'xclient-parity.exe');
const sha = (f) => crypto.createHash('sha256').update(fs.readFileSync(f)).digest('hex').slice(0, 16);
const MODS = [
  ['sodium', ['1.21.4'], ['fabric']],
  ['lithium', ['1.21.4'], ['fabric']],
  ['ferrite-core', ['1.21.4'], ['fabric']],
];

(async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'xclient-live-'));
  let bad = 0;
  for (const [slug, games, loaders] of MODS) {
    const node = await resolveModrinthJar(slug, games, loaders, path.join(tmp, 'node'));
    const r = spawnSync(exe, [], {
      input: JSON.stringify([{ fn: 'modrinthJar.resolveModrinthJar', args: [slug, games, loaders, path.join(tmp, 'rust')] }]),
      encoding: 'utf8',
    });
    const rust = JSON.parse(r.stdout)[0].ok;
    const same = node.ok && rust?.ok && node.version === rust.version && sha(node.jarPath) === sha(rust.jarPath);
    if (!same) bad += 1;
    console.log(`${same ? 'SAME' : 'DIFF'} ${slug}: node ${node.version} ${node.ok ? sha(node.jarPath) : node.message} | rust ${rust?.version} ${rust?.ok ? sha(rust.jarPath) : JSON.stringify(rust)}`);
  }
  fs.rmSync(tmp, { recursive: true, force: true });
  process.exit(bad ? 1 : 0);
})();
