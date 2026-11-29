#!/usr/bin/env node
/**
 * Sanity check that the random cases reach the interesting paths (a parity PASS means little
 * if every case takes the boring branch). Runs the Node side only and counts outcomes.
 *   node rust/parity/coverage.cjs
 */
const fs = require('fs');
const os = require('os');
const path = require('path');
const { makeRng } = require('./lib/rng.cjs');
const { buildFixture } = require('./lib/fixtures.cjs');

const ROOT = path.resolve(__dirname, '..', '..');
const tally = {};
const bump = (k) => (tally[k] = (tally[k] || 0) + 1);

function run(name, inspect) {
  const spec = require(`./cases/${name}.cjs`);
  spec.before?.();
  const mod = require(path.join(ROOT, 'electron', spec.module));
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'xclient-cov-'));
  spec.cases(makeRng(1), 1500).forEach((c, i) => {
    const dir = path.join(tmp, String(i));
    if (c.fixture) buildFixture(dir, c.fixture);
    const args = JSON.parse(JSON.stringify(c.args).split('$DIR').join(JSON.stringify(dir).slice(1, -1)));
    const fn = spec.node?.[c.fn] || ((m, a) => m[c.fn](...a));
    try {
      inspect(c.fn, fn(mod, args), bump, args, mod);
    } catch {
      bump(`${name}: threw`);
    }
  });
  spec.after?.();
  fs.rmSync(tmp, { recursive: true, force: true });
}

run('incompatibleMods', (_, r, b) => {
  if (!r) return b('incompatibleMods: null');
  b('incompatibleMods: report');
  for (const f of r.fixes) b(`incompatibleMods: fix ${f.kind}`);
  if (r.issues.some((i) => i.reason.includes('. '))) b('incompatibleMods: merged reasons');
  if (r.subtitle.startsWith('A leftover')) b('incompatibleMods: locked jar');
});
run('optionsVault', (fn, r, b) => {
  if (fn !== 'restoreOptions') return;
  for (const l of r.logs) b(`optionsVault: ${l.replace(/\d+/g, 'N').slice(0, 60)}`);
});
run('playtime', (_, r, b) => {
  for (const x of r) {
    if (x && typeof x === 'object' && x.totalMs > 0) b('playtime: getPlaytime with time');
    if (x && x.running) b('playtime: running session');
    if (typeof x === 'number' && x > 0) b('playtime: endSession counted');
  }
});
run('modOps', (_, r, b) => {
  for (const x of r) {
    if (x.ok?.result?.applied > 0) b('modOps: pending ops applied');
    if (x.ok?.result?.remaining > 0) b('modOps: ops left queued (locked/failed)');
    if (x.ok === true) b('modOps: true results');
  }
});
run('modSanitize', (fn, r, b, args, mod) => {
  if (fn === 'sanitizeModsForVersion') {
    if (r.result.disabled > 0) b('modSanitize: sanitize disabled jars');
    for (const l of r.logs) b(`modSanitize: log ${l.replace(/· [^·]+ · /, '· <jar> · ').replace(/\(?[\d.]+\)?$|for .*$/, '').slice(0, 70)}`);
  }
  if (fn === 'jarWrongForMcVersion' && r) {
    const info = mod.readFabricMod(args[0]);
    const byName = mod.filenameWrongFor(args[1], args[2] || path.basename(args[0]));
    const byRange = info.minecraft && mod.rangeWrongFor(args[1], info.minecraft);
    b(`modSanitize: jarWrong via ${byName ? 'file name' : byRange ? 'own range' : 'nested jar'}`);
  }
  if (fn === 'readFabricMod' && r.nested.length) b('modSanitize: read nested mods');
  if (fn === 'readFabricMod' && r.provides.length > 1) b('modSanitize: read provides');
  if (/WrongFor$/.test(fn)) b(`modSanitize: ${fn} ${r}`);
});
run('hudBridgeInject', (_, r, b) => {
  for (const x of r) {
    if (x?.result?.installed?.length) b('hud: installed jars');
    if (x?.result?.removed?.length) b('hud: removed jars (unsupported version)');
    if (x?.error) b('hud: ensure threw');
    if (x && typeof x === 'object' && 'stale' in x) b(`hud: bridge stale=${x.stale}`);
    for (const l of x?.logs || []) b(`hud: log ${l.replace(/·.*|Minecraft .*|: .*/, '').slice(0, 60)}`);
  }
});
console.log(Object.entries(tally).sort().map(([k, v]) => `${String(v).padStart(5)}  ${k}`).join('\n'));
