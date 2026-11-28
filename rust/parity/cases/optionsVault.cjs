/**
 * optionsVault.cjs vs xclient_core::options_vault.
 * Random options.txt files (CRLF, lone CR, BOM, duplicates, keys with odd characters) and
 * vault files of many shapes, captured and restored.
 */
const { install, uninstall, withNow } = require('../lib/fakeTime.cjs');

const NOW = 1_750_000_000_000;
const KEYS = [
  'version', 'key_key.jump', 'key_key.sprint', 'key_sodium.menu', 'gamma', 'fov', 'lang', 'resourcePacks', '12', '0', '01',
  '__proto__', 'ünï', 'key_😀', 'a b', ' spaced', 'x:y',
];
const VALUES = ['1.0', 'key.keyboard.space', '["vanilla"]', '', ' padded ', ':colon:', 'ü😀', 'true'];
const EOLS = ['\n', '\n', '\r\n', '\r\n', '\r'];

function optionsText(rng) {
  const lines = [];
  for (let i = rng.int(9); i > 0; i--) {
    const r = rng.int(10);
    if (r === 0) lines.push('');
    else if (r === 1) lines.push(':nokey');
    else if (r === 2) lines.push('no colon here');
    else lines.push(`${rng.pick(KEYS)}:${rng.pick(VALUES)}`);
  }
  const eol = rng.pick(EOLS);
  let text = lines.join(eol);
  if (rng.chance(0.5)) text += eol;
  if (rng.chance(0.1)) text = `﻿${text}`;
  return text;
}

function vaultText(rng) {
  const r = rng.int(12);
  if (r === 0) return 'not json';
  if (r === 1) return JSON.stringify({ savedAt: 1, options: null });
  if (r === 2) return JSON.stringify(null);
  if (r === 3) return JSON.stringify({ savedAt: 1 });
  if (r === 4) return '{"options":{"__proto__":"x","key_a":"1"}}';
  const options = {};
  for (let i = rng.int(8); i > 0; i--) {
    options[rng.pick(KEYS)] = rng.chance(0.15) ? rng.pick([5, 1.5, true, null, 1e21]) : rng.pick(VALUES);
  }
  return JSON.stringify({ savedAt: 123, options }, null, rng.pick([0, 1, 2]));
}

function fixture(rng) {
  const fx = { '.keep': '' };
  const r = rng.int(10);
  if (r === 0) fx['options.txt/'] = { dir: true };
  else if (r > 1) fx['options.txt'] = optionsText(rng);
  if (rng.chance(0.7)) fx['options-vault.json'] = vaultText(rng);
  return fx;
}

const withLogs = (fn) => (mod, [dir]) => {
  const logs = [];
  withNow(NOW, () => mod[fn](dir, (m) => logs.push(m)));
  return { logs };
};

function normalize(v) {
  return JSON.parse(
    JSON.stringify(v).replace(/(\[X Client\] Could not (?:back up|restore) settings): [^"]*/g, '$1: <os error>'),
  );
}

module.exports = {
  name: 'optionsVault',
  module: 'optionsVault.cjs',
  before: install,
  after: uninstall,
  normalize,
  node: {
    parseOptions: (mod, [text]) => [...mod.parseOptions(text)],
    captureOptions: withLogs('captureOptions'),
    restoreOptions: withLogs('restoreOptions'),
  },
  cases(rng, count) {
    const out = [];
    const n = Math.max(40, Math.floor(count / 4));
    for (let i = 0; i < n; i++) out.push({ fn: 'parseOptions', args: [optionsText(rng)] });
    for (let i = 0; i < n; i++) out.push({ fn: 'captureOptions', args: ['$DIR'], fixture: fixture(rng) });
    for (let i = 0; i < n; i++) out.push({ fn: 'restoreOptions', args: ['$DIR'], fixture: fixture(rng) });
    return out;
  },
};
