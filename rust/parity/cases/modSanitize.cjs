/**
 * modSanitize.cjs vs xclient_core::mod_sanitize: the version-range and filename judges on
 * generated Fabric ranges and jar names, fabric.mod.json reading (odd JSON, nested jars,
 * provides), and whole mods folders sanitized for a Minecraft version: duplicates, disabled
 * copies, protected HUD jars, Essential, wrong-version pins.
 *
 * The jar-info cache goes to a temporary APPDATA, never the real one.
 */
const fs = require('fs');
const os = require('os');
const path = require('path');

const MC = ['26.2', '26.3', '26.1', '26.10', '1.21.11', '1.21.1', '', null];
const RANGES = [
  '*', '', ' ', '>=26.2', '>=26.2 <26.3', '>=26.2- <26.4-', '~26.2', '~ 26.3', '26.2.x', '26.3.x', '26.x', '<=26.2', '< = 26.2',
  '<26.3', '>=26.1 <=26.3', '>=26.3', '>=26.10', '1.21.11', '~1.21', '1.21.x', '>=1.21 <1.22', '26.2', '26.3', '26.2.1',
  '26.2 || 26.3', ' >= 26.3 ', '26.1-26.3', '>=1.21.11 || >=26.2', '26.20', '=26.2', '>1.21', '26.2||', '||', '  ||  ',
  '>=26.2 <26.3 || 1.21.x', 'ⅰ26.2', '26.3a', '>=26.1 <26.10', '26', '0.26.2',
];
const NAMES = [
  'sodium-fabric-0.6.13+mc26.2.jar', 'sodium-fabric-0.6.13+mc26.3.jar', 'iris-1.8.1+26.2.jar', 'crystal+mc26.1-26.3.jar',
  'crystal+mc26.3-26.4.jar', 'lithium-fabric-1.21.11-0.15.jar', 'lithium-1.21.1.jar', 'lithium-1.21.10.jar', 'old_1_21_1.jar',
  'modmenu-26.x.jar', 'modmenu-26.+.jar', 'essential_1.4.jar', 'Essential-26.2.jar', 'shift-fill-first-1.0.jar', 'Shift_Fill_First.jar',
  'xclient-hud-1.2.jar', 'cape-provider-x.jar', 'fps-hud-1.jar.disabled', 'plain.jar', 'Plain.JAR', 'thing+26.2.1.jar', 'thing+26.2.1-26.3.jar',
];
const IDS = ['sodium', 'Sodium', 'iris', 'lithium', 'modmenu', 'essential', 'essential-container', 'shiftfillfirst', 'oneconfig', 'fabric-api', 'polycompose', '', 5, null];
const VERSIONS = ['0.6.13', '1.0.0+build.3', '2', '10.1', '1.10.0', '', 5, '99999999999999999999', '1.2.3.4.5', 'v1-beta2', null];

function rangeValue(rng) {
  const r = rng.int(10);
  if (r === 0) return [rng.pick(RANGES), rng.pick(RANGES)];
  if (r === 1) return rng.pick([null, 5, { x: 1 }, [null, '26.2']]);
  return rng.pick(RANGES);
}

function modJson(rng, depth = 0) {
  const j = {};
  if (rng.chance(0.9)) j.id = rng.pick(IDS);
  if (rng.chance(0.8)) j.version = rng.pick(VERSIONS);
  if (rng.chance(0.3)) j.name = rng.pick(['Sodium', '', 7]);
  const d = rng.int(6);
  if (d < 3) {
    j.depends = {};
    if (rng.chance(0.8)) j.depends.minecraft = rangeValue(rng);
    for (const k of ['fabricloader', 'java', 'oneconfig', 'Fabric-API', 'polycompose', '5', 'iris']) if (rng.chance(0.25)) j.depends[k] = '*';
  } else if (d === 3) j.depends = [rng.pick(['oneconfig', 'minecraft', 'fabric-api']), { mod: 'polycompose' }, { mod: '' }, 5, null];
  else if (d === 4) j.depends = rng.pick(['str', null, 7]);
  const p = rng.int(5);
  if (p === 0) j.provides = [rng.pick(['oneconfig', 'polycompose', 'Sodium']), { id: 'iris' }, { mod: 'lithium' }, { other: 1 }, 3, null];
  else if (p === 1) j.provides = rng.pick(['oneconfig', 'polycompose']);
  const text = rng.chance(0.03) ? rng.pick(['not json', 'null', '5', '[]', '"s"']) : JSON.stringify(j, null, rng.pick([0, 2]));
  return rng.chance(0.05) ? `﻿${text}` : text;
}

function jarEntries(rng) {
  const e = {};
  if (rng.chance(0.92)) e['fabric.mod.json'] = modJson(rng);
  if (rng.chance(0.35)) {
    for (let i = 0; i < rng.int(3) + 1; i++) {
      const inner = rng.pick(['oneconfig-1.0.jar', 'polycompose-2.jar', 'fabric-api-base.jar', 'OneConfig-1.1.jar', 'iris.jar']);
      e[`${rng.pick(['META-INF/jars/', 'meta-inf/JARS/', 'META-INF/jars/sub/'])}${inner}`] = rng.chance(0.9)
        ? { zip: rng.chance(0.9) ? { 'fabric.mod.json': modJson(rng) } : { 'other.txt': 'x' } }
        : 'not a zip';
    }
  }
  if (rng.chance(0.1)) e['assets/x.txt'] = 'x';
  return e;
}

/**
 * A bundle jar (Anchor Optimizer style): its own range is fine, but it packs mods it depends
 * on whose ranges may not be, sometimes several copies of one mod at different versions.
 */
function bundleEntries(rng) {
  const packed = ['oneconfig', 'polycompose', 'fabric-api-base', 'iris'];
  const depends = { minecraft: rng.pick(['>=26.1 <=26.3', '*', '26.2', '>=26.2']) };
  for (const id of packed) if (rng.chance(0.6)) depends[id] = '*';
  const e = { 'fabric.mod.json': JSON.stringify({ id: 'bundle', version: '1.0', depends }) };
  const n = rng.int(4) + 1;
  for (let i = 0; i < n; i++) {
    const id = rng.pick(packed);
    const inner = { id: rng.chance(0.9) ? id : id.toUpperCase(), version: rng.pick(['1.0', '1.2', '2.0', '0.9']), depends: { minecraft: rng.pick(['<=26.2', '26.3', '>=26.2', '~26.2', '1.21.x', '*']) } };
    e[`META-INF/jars/${id}-${i}.jar`] = { zip: { 'fabric.mod.json': JSON.stringify(inner) } };
  }
  return e;
}

/** A standalone copy that may provide a packed mod, which makes the packed range not binding. */
function provider(rng) {
  const j = { id: rng.pick(['oneconfig', 'other']), version: '3.0', depends: { minecraft: rng.pick(['*', '26.3', '1.21.x', '>=26.2']) } };
  if (rng.chance(0.5)) j.provides = [rng.pick(['polycompose', 'iris'])];
  return { zip: { 'fabric.mod.json': JSON.stringify(j) } };
}

function modsFolder(rng, fx, dir) {
  if (rng.chance(0.3)) fx[`${dir}/bundle-${rng.int(3)}.jar`] = { zip: bundleEntries(rng) };
  if (rng.chance(0.3)) fx[`${dir}/standalone-${rng.int(3)}.${rng.pick(['jar', 'jar', 'jar.disabled'])}`] = provider(rng);
  const n = rng.int(8);
  for (let i = 0; i < n; i++) {
    let name = rng.pick(NAMES);
    if (rng.chance(0.15) && !name.endsWith('.disabled')) name += rng.pick(['.disabled', '.DISABLED']);
    // One entry per name (Windows names ignore case; a file and a folder can't share one).
    const key = `${dir}/${name}`.toLowerCase();
    if (Object.keys(fx).some((k) => k.replace(/\/$/, '').toLowerCase() === key)) continue;
    const r = rng.int(20);
    if (r === 0) fx[`${dir}/${name}`] = 'not a zip';
    else if (r === 1) fx[`${dir}/${name}/`] = { dir: true };
    else fx[`${dir}/${name}`] = { zip: jarEntries(rng) };
  }
}

module.exports = {
  name: 'modSanitize',
  module: 'modSanitize.cjs',
  before() {
    // Rust inherits this too, and the cache's delayed write must not reach the real profile.
    process.env.APPDATA = fs.mkdtempSync(path.join(os.tmpdir(), 'xclient-parity-appdata-'));
  },
  node: {
    sanitizeModsForVersion(mod, [dir, mc]) {
      const logs = [];
      const result = mod.sanitizeModsForVersion(dir, mc, { onLog: (m) => logs.push(m) });
      return { result, logs };
    },
  },
  cases(rng, count) {
    const out = [];
    for (let i = 0; i < count; i++) {
      const k = rng.int(12);
      if (k < 2) out.push({ fn: 'rangeWrongFor', args: [rng.pick(MC), rng.pick(RANGES)] });
      else if (k < 3) out.push({ fn: 'minecraftDepWrongFor', args: [rng.pick(MC), rng.pick(RANGES)] });
      else if (k < 5) out.push({ fn: 'filenameWrongFor', args: [rng.pick(MC), rng.pick(NAMES)] });
      else if (k < 6) out.push({ fn: rng.pick(['versionScore', 'isProtectedJar']), args: [rng.pick([...VERSIONS.filter((v) => typeof v === 'string'), ...NAMES])] });
      else if (k < 8) {
        const fx = { '.keep': '' };
        modsFolder(rng, fx, 'mods');
        fx['mods/target.jar'] = { zip: rng.chance(0.5) ? bundleEntries(rng) : jarEntries(rng) };
        out.push({ fn: rng.pick(['readFabricMod', 'jarWrongForMcVersion']), args: ['$DIR\\mods\\target.jar', rng.pick(MC), rng.pick(['', ...NAMES])], fixture: fx });
      } else {
        const fx = { '.keep': '' };
        modsFolder(rng, fx, 'mods');
        modsFolder(rng, fx, 'mods');
        out.push({ fn: 'sanitizeModsForVersion', args: ['$DIR\\mods', rng.pick(MC)], fixture: fx });
      }
    }
    return out;
  },
};
