#!/usr/bin/env node
/**
 * The jar-info cache (%APPDATA%\.xclient\cache\jar-meta.json) outlives the app, so a player
 * moving from the Electron build to the Rust build keeps it. Check both directions: each side
 * must hit the cache file the other wrote (same keys, same format). A tampered entry proves the
 * answer came from the cache, not from reading the jar again.
 *   node rust/parity/cache-check.cjs
 */
const fs = require('fs');
const os = require('os');
const path = require('path');
const { spawnSync } = require('child_process');
const { buildFixture } = require('./lib/fixtures.cjs');

const ROOT = path.resolve(__dirname, '..', '..');
const exe = path.join(process.env.CARGO_TARGET_DIR || path.join(process.env.LOCALAPPDATA, 'xclient-rs', 'target'), 'debug', 'xclient-parity.exe');
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'xclient-cache-check-'));
const appData = path.join(tmp, 'appdata');
const cacheFile = path.join(appData, '.xclient', 'cache', 'jar-meta.json');
const jar = path.join(tmp, 'mods', 'Sodium-1.0.jar.disabled');
buildFixture(tmp, { 'mods/Sodium-1.0.jar.disabled': { zip: { 'fabric.mod.json': '{"id":"sodium","version":"1.0","depends":{"minecraft":"26.2"}}' } } });

function rust(calls) {
  const r = spawnSync(exe, [], { input: JSON.stringify(calls), env: { ...process.env, APPDATA: appData } });
  if (r.status !== 0) throw new Error(String(r.stderr));
  return JSON.parse(r.stdout);
}

function node(script) {
  const r = spawnSync(process.execPath, ['-e', script], { env: { ...process.env, APPDATA: appData }, cwd: ROOT });
  if (r.status !== 0) throw new Error(String(r.stderr));
  return r.stdout.toString();
}

function tamper(id) {
  const raw = JSON.parse(fs.readFileSync(cacheFile, 'utf8'));
  const keys = Object.keys(raw.entries);
  if (keys.length !== 1) throw new Error(`expected one cache entry, got ${keys.length}`);
  raw.entries[keys[0]].id = id;
  fs.writeFileSync(cacheFile, JSON.stringify(raw));
  return keys[0];
}

let failed = 0;
const check = (label, ok, detail) => {
  console.log(`${ok ? 'PASS' : 'FAIL'} ${label}${ok ? '' : `: ${detail}`}`);
  if (!ok) failed++;
};

// Node writes (its timer fires after 1.5 s), Rust reads.
node(`require('./electron/modSanitize.cjs').readFabricMod(${JSON.stringify(jar)}); setTimeout(() => {}, 2500);`);
const nodeKey = tamper('from-node-cache');
const [r1] = rust([{ fn: 'modSanitize.readFabricMod', args: [jar] }]);
check('Rust reads the cache Node wrote', r1.ok?.id === 'from-node-cache', JSON.stringify(r1));

// Rust writes, Node reads.
fs.rmSync(cacheFile);
rust([{ fn: 'modSanitize.readFabricMod', args: [jar] }, { fn: 'modSanitize.flushMetaCache', args: [] }]);
const rustKey = tamper('from-rust-cache');
check('Rust writes the same key as Node', rustKey === nodeKey, `${rustKey} vs ${nodeKey}`);
const id = node(`process.stdout.write(require('./electron/modSanitize.cjs').readFabricMod(${JSON.stringify(jar)}).id)`);
check('Node reads the cache Rust wrote', id === 'from-rust-cache', id);

fs.rmSync(tmp, { recursive: true, force: true });
process.exit(failed ? 1 : 0);
