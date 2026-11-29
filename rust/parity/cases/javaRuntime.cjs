/**
 * javaRuntime.cjs vs xclient_core::java_runtime: which Java a version needs, finding Java in
 * runtime folders and Program Files JDKs, installing Mojang runtimes from a fake manifest
 * (good, bad checksum, missing link, no javaw, redirects, dropped connections, files already
 * there), and Temurin 25 updates (fresh/stale/broken markers, lookup failures, bad checksum,
 * archives without Java), with the progress events the app shows.
 *
 * Downloads run ten at a time, so progress events compare as a sorted list without the file
 * name. Node answers at the first failed file while the other lanes keep going; a final
 * "wait" case lets those finish before the folders are compared.
 */
const fs = require('fs');
const os = require('os');
const path = require('path');
const crypto = require('crypto');
const { install, uninstall, setNow, fakeApp } = require('../lib/fakeTime.cjs');
const { zipBuffer } = require('../lib/fixtures.cjs');
const { bytes } = require('../lib/mockServer.cjs');
const { ELECTRON } = require('../lib/loadAt.cjs');

const NOW = 1_760_000_000_000;
const b64 = (b) => Buffer.from(b).toString('base64');
const sha1 = (b) => crypto.createHash('sha1').update(b).digest('hex');
const sha256 = (b) => crypto.createHash('sha256').update(b).digest('hex');
const blob = (n) => `$HOST/dl/blob/${n}`;

const FILES = { 'javaw.exe': 'fake javaw', 'java.exe': 'fake java', modules: 'm'.repeat(300), 'release.txt': 'JAVA_VERSION=21' };
const file = (name, extra = {}) => ({ type: 'file', downloads: { raw: { url: blob(name), sha1: sha1(FILES[name]) } }, ...extra });
const MANIFESTS = {
  delta: {
    files: {
      bin: { type: 'directory' },
      'bin/javaw.exe': file('javaw.exe', { executable: true }),
      'bin/java.exe': file('java.exe'),
      'lib/modules': file('modules'),
      release: { type: 'file', downloads: { raw: { url: '$HOST/dl/redirect/2', sha1: sha1(bytes(2000)) } } },
      'legal/notice': { type: 'link', target: '../release' },
      'conf/no-sum.txt': { type: 'file', downloads: { raw: { url: blob('release.txt') } } },
    },
  },
  gamma: { files: { 'bin/javaw.exe': file('javaw.exe'), 'lib/bad': { type: 'file', downloads: { raw: { url: blob('modules'), sha1: 'f'.repeat(40) } } } } },
  legacy: { files: { 'bin/java.exe': file('java.exe'), 'lib/nolink': { type: 'file', downloads: {} } } },
  epsilon: { files: { 'lib/modules': file('modules'), 'readme.txt': file('release.txt') } },
  alpha: { files: { 'bin/javaw.exe': { type: 'file', downloads: { raw: { url: '$HOST/dl/cut/40000', sha1: 'a'.repeat(40) } } } } },
};
const ALL = {
  'windows-x64': {
    'java-runtime-delta': [{ manifest: { url: blob('delta.json') } }],
    'java-runtime-gamma': [{ manifest: { url: blob('gamma.json') } }],
    'jre-legacy': [{ manifest: { url: blob('legacy.json') } }],
    'java-runtime-epsilon': [{ manifest: { url: blob('epsilon.json') } }],
    'java-runtime-alpha': [{ manifest: { url: blob('alpha.json') } }],
  },
  'windows-x86': { 'java-runtime-delta': [] },
};

const JRE_ZIP = zipBuffer({ 'jdk-25.0.2+10-jre/bin/javaw.exe': 'temurin javaw', 'jdk-25.0.2+10-jre/lib/modules': 'mods', 'jdk-25.0.2+10-jre/release': 'JAVA_VERSION="25.0.2"' });
const NOJAVA_ZIP = zipBuffer({ 'jdk-25.0.2+10-jre/lib/modules': 'no java here' });
const asset = (zip, extra = {}) => [{ release_name: 'jdk-25.0.2+10', binary: { package: { name: 'OpenJDK25U-jre_x64_windows.zip', link: blob(zip), checksum: sha256(Buffer.from(BLOBS_RAW[zip], 'base64')).toUpperCase() } }, ...extra }];
const BLOBS_RAW = {
  'jre.zip': JRE_ZIP.toString('base64'),
  'nojava.zip': NOJAVA_ZIP.toString('base64'),
  'notzip.zip': b64('this is not a zip archive'),
};
const ADOPTIUM = {
  ok: asset('jre.zip'),
  newer: [{ ...asset('jre.zip')[0], release_name: 'jdk-25.0.3+9' }],
  badsum: [{ ...asset('jre.zip')[0], binary: { package: { name: 'x.zip', link: blob('jre.zip'), checksum: 'abc' } } }],
  nosum: [{ ...asset('jre.zip')[0], binary: { package: { name: 'x.zip', link: blob('jre.zip') } } }],
  tar: [{ release_name: 'jdk-25', binary: { package: { name: 'x.tar.gz', link: blob('jre.zip') } } }, null, { binary: {} }],
  norelease: [{ binary: asset('jre.zip')[0].binary }],
  nojava: asset('nojava.zip'),
  notzip: asset('notzip.zip'),
  deadlink: [{ ...asset('jre.zip')[0], binary: { package: { name: 'x.zip', link: '$HOST/dl/status/404', checksum: 'x' } } }],
  object: { not: 'a list' },
};

const MOCK = {
  __blobs: {
    ...Object.fromEntries(Object.entries(FILES).map(([k, v]) => [k, b64(v)])),
    ...Object.fromEntries(Object.entries(MANIFESTS).map(([k, v]) => [`${k}.json`, b64(JSON.stringify(v))])),
    'all.json': b64(JSON.stringify(ALL)),
    ...BLOBS_RAW,
    ...Object.fromEntries(Object.entries(ADOPTIUM).map(([k, v]) => [`adoptium-${k}.json`, b64(JSON.stringify(v))])),
  },
  __hosts: {
    'launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json': 'all.json',
    'api.adoptium.net/v3/assets/latest/25/hotspot': {
      default: 'adoptium-ok.json',
      down: 'missing-blob',
      ...Object.fromEntries(Object.keys(ADOPTIUM).map((k) => [k, `adoptium-${k}.json`])),
    },
  },
};

const RT = 'appdata/.xclient/runtime/windows-x64';

function runtimeFixture(rng, fx) {
  if (rng.chance(0.25)) fx[`${RT}/java-runtime-delta/bin/javaw.exe`] = 'installed';
  if (rng.chance(0.2)) fx[`${RT}/java-runtime-delta/lib/modules`] = rng.pick([FILES.modules, 'stale']);
  if (rng.chance(0.2)) fx[`${RT}/jre-legacy/x/y/bin/java.exe`] = 'old java';
  if (rng.chance(0.15)) fx[`${RT}/java-runtime-gamma/bin/`] = { dir: true };
  if (rng.chance(0.1)) fx[`${RT}/stray-file.txt`] = 'x';
  if (rng.chance(0.15)) fx[`${RT}/custom-jdk/a/b/c/d/e/f/g/h/i/bin/javaw.exe`] = 'too deep';
  if (rng.chance(0.15)) fx[`${RT}/custom-jdk/bin/java.exe`] = 'custom';
  const t = rng.int(6);
  if (t < 3) fx[`${RT}/temurin-25/jdk-25.0.1+8-jre/bin/javaw.exe`] = 'old temurin';
  const m = rng.int(7);
  if (m === 0) fx[`${RT}/temurin-25/.xclient-release.json`] = JSON.stringify({ release: 'jdk-25.0.2+10', checkedAt: NOW - 1000 });
  else if (m === 1) fx[`${RT}/temurin-25/.xclient-release.json`] = JSON.stringify({ release: 'jdk-25.0.1+8', checkedAt: NOW - 8 * 86400000 });
  else if (m === 2) fx[`${RT}/temurin-25/.xclient-release.json`] = JSON.stringify({ release: 'jdk-25.0.2+10', checkedAt: NOW - 8 * 86400000 });
  else if (m === 3) fx[`${RT}/temurin-25/.xclient-release.json`] = rng.pick(['broken', 'null', '5', '{"checkedAt":"' + (NOW - 5) + '"}', '{}']);
  if (rng.chance(0.1)) fx[`${RT}/temurin-25.new/leftover.txt`] = 'from a failed update';
}

function programFiles(rng, fx) {
  for (const [vendor, name, exe] of [
    ['Java', 'jdk-25.0.9', 'javaw.exe'], ['Java', 'jdk-25.0.10', 'java.exe'], ['Java', 'JDK-25', 'javaw.exe'], ['Java', 'jdk-21.0.5', 'javaw.exe'],
    ['Eclipse Adoptium', 'jdk-25.0.1.8-hotspot', 'javaw.exe'], ['Microsoft', 'jdk-25.0.2-ms', 'java.exe'], ['Java', 'jdk-25-empty', null],
  ]) {
    if (!rng.chance(0.3)) continue;
    fx[exe ? `pf/${vendor}/${name}/bin/${exe}` : `pf/${vendor}/${name}/`] = exe ? 'jdk' : { dir: true };
  }
  if (rng.chance(0.1)) fx['pf/Java/jdk-25.0.11'] = 'a file named like a JDK';
}

let sink = null;
let savedPf;
function withProgress(fn) {
  const events = [];
  sink = events;
  const logs = [];
  return Promise.resolve()
    .then(() => fn((l) => logs.push(l)))
    .then(
      (result) => ({ result: JSON.parse(JSON.stringify(result)), logs, progress: events.slice() }),
      (err) => ({ error: err?.message || String(err), logs }),
    );
}

async function setMode(url) {
  if (url) await new Promise((resolve) => require('http').get(url, (res) => res.resume().on('end', resolve)).on('error', resolve));
}

function normalize(v) {
  const out = JSON.parse(
    JSON.stringify(v).replace(/connect ECONNREFUSED [\d.:]+|error sending request for url \([^)]*\)|\baborted\b|socket hang up|error decoding response body|request or response body error/g, 'TRANSPORT'),
  );
  const o = out?.ok;
  if (o && Array.isArray(o.progress)) {
    // Objects, not strings: the harness swaps the temp folder path inside them afterwards.
    o.progress = o.progress
      .map((p) => Object.fromEntries(Object.entries(p).filter(([k]) => k !== 'file')))
      .sort((a, b) => (JSON.stringify(a) < JSON.stringify(b) ? -1 : JSON.stringify(a) > JSON.stringify(b) ? 1 : 0));
  }
  // With several failing files, which one is reported first depends on timing.
  if (o && typeof o.error === 'string') {
    const known = /^(Missing download for|Checksum failed for|Download failed|TRANSPORT|No Mojang Java runtime|Installed Java|Request failed|Too many redirects)/.exec(o.error);
    o.error = known ? known[1] : 'threw';
  }
  if (o?.result?.message && /^Java update skipped: /.test(o.result.message)) {
    const known = /^Java update skipped: (checksum mismatch|javaw\.exe missing from the download|Download failed|TRANSPORT)/.exec(o.result.message);
    o.result.message = known ? known[0] : 'Java update skipped: threw';
    o.progress = o.progress?.map((p) => (typeof p.message === 'string' ? { ...p, message: p.message.replace(/Java update skipped: .*/, 'Java update skipped') } : p));
    o.logs = o.logs.map((l) => l.replace(/Java update skipped: .*/, 'Java update skipped'));
  }
  if (o?.result?.message && /^Temurin lookup failed: /.test(o.result.message) && !/Request failed|no Windows x64 JRE listed/.test(o.result.message)) {
    o.result.message = 'Temurin lookup failed: threw';
  }
  return out;
}

module.exports = {
  name: 'javaRuntime',
  module: 'javaRuntime.cjs',
  mock: MOCK,
  normalize,
  unorderedRequests: true,
  errorClass: () => 'threw',
  before() {
    install();
    setNow(NOW);
    savedPf = process.env.PROGRAMFILES;
    // The Node module broadcasts progress through Electron; capture it instead.
    const electronPath = require.resolve('electron', { paths: [ELECTRON] });
    require.cache[electronPath] = {
      id: electronPath,
      filename: electronPath,
      loaded: true,
      exports: { BrowserWindow: { getAllWindows: () => [{ webContents: { send: (_ch, p) => sink?.push(JSON.parse(JSON.stringify(p))) } }] } },
    };
  },
  after() {
    uninstall();
    process.env.PROGRAMFILES = savedPf;
  },
  node: {
    wait: () => new Promise((r) => setTimeout(() => r(null), 1500)),
    findJdk25(mod, [pf]) {
      process.env.PROGRAMFILES = pf;
      return mod.findJdk25UnderProgramFiles();
    },
    listInstalledRuntimes: (mod, [dir]) => mod.listInstalledRuntimes(fakeApp(dir)),
    getJavaRequirement(mod, [dir, mc, pf, system]) {
      process.env.PROGRAMFILES = pf;
      const fn = system === undefined ? undefined : (major) => (system === '$MAJOR' ? `system-java-${major}` : system);
      return mod.getJavaRequirement(fakeApp(dir), mc, fn);
    },
    async install(mod, [dir, opts, modeUrl]) {
      await setMode(modeUrl);
      return withProgress((onLog) => mod.installJavaRuntime(fakeApp(dir), { ...opts, onLog }));
    },
    async ensureTemurin(mod, [dir, , modeUrl]) {
      await setMode(modeUrl);
      return withProgress((onLog) => mod.ensureTemurin25(fakeApp(dir), { onLog }));
    },
  },
  cases(rng, count) {
    const out = [];
    const app = '$DIR\\appdata';
    for (let i = 0; i < Math.max(140, Math.floor(count / 6)); i++) {
      const k = rng.int(20);
      const fx = { '.keep': '' };
      if (k < 2) out.push({ fn: 'requiredJavaMajor', args: [rng.pick(['26.1', '26.0', '27.2', '26.3-snapshot-4', '25.4', '1.21.4', '1.20.6', '1.17', '1.16.5', '1.12.2', '1.8', '2.0', '100.1', '10.5', 'x', '', null])] });
      else if (k < 3) out.push({ fn: 'componentForMajor', args: [rng.pick([25, 30, 21, 22, 17, 16, 8, 7, 0, -1])] });
      else if (k < 5) {
        runtimeFixture(rng, fx);
        out.push({ fn: 'findJavaInDir', args: [rng.pick([`$DIR\\${RT.replace(/\//g, '\\')}`, `$DIR\\${RT.replace(/\//g, '\\')}\\custom-jdk`, '$DIR\\missing', ''])], fixture: fx });
      } else if (k < 7) {
        programFiles(rng, fx);
        out.push({ fn: 'findJdk25', args: ['$DIR\\pf'], fixture: fx });
      } else if (k < 8) {
        runtimeFixture(rng, fx);
        out.push({ fn: 'listInstalledRuntimes', args: [app], fixture: fx });
      } else if (k < 11) {
        runtimeFixture(rng, fx);
        programFiles(rng, fx);
        const args = [app, rng.pick(['26.3', '1.21.4', '1.18.2', '1.12.2', '', null]), '$DIR\\pf'];
        const r = rng.int(4);
        if (r === 1) args.push('$MAJOR');
        else if (r === 2) args.push(null);
        out.push({ fn: 'getJavaRequirement', args, fixture: fx });
      } else if (k < 16) {
        runtimeFixture(rng, fx);
        const opts = {};
        const major = rng.pick([21, 21, 17, 8, 25, 16, 0, undefined]);
        if (major !== undefined) opts.major = major;
        out.push({ fn: 'install', args: [app, opts, '$HOST/mode/default'], fixture: fx });
      } else {
        runtimeFixture(rng, fx);
        const mode = rng.pick(['default', 'ok', 'newer', 'badsum', 'nosum', 'tar', 'norelease', 'nojava', 'notzip', 'deadlink', 'object', 'down']);
        out.push({ fn: 'ensureTemurin', args: [app, null, `$HOST/mode/${mode}`], fixture: fx });
      }
    }
    out.push({ fn: 'wait', args: [] });
    return out;
  },
};
