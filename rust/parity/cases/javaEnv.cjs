/**
 * launchGame.cjs's Java and Fabric side vs xclient_core::launch_env: guessing Java versions from
 * paths, finding java/javaw in JAVA_HOME, Mojang / X Client runtimes and vendor folders (and on
 * PATH when nothing else turns up), picking the best one for a Minecraft version, the Fabric
 * loader profile from a fake meta.fabricmc.net (or a local one), and the official launcher.
 *
 * APPDATA, LOCALAPPDATA, PROGRAMFILES, PROGRAMFILES(X86), JAVA_HOME and PATH point into the case
 * folder on both sides. The fake java.exe files can't run, so versions come from paths only.
 * Args are [dir, steps, env, modeUrl].
 */
const path = require('path');

const ROOT = path.resolve(__dirname, '..', '..', '..');
const ENV_KEYS = ['APPDATA', 'LOCALAPPDATA', 'PROGRAMFILES', 'PROGRAMFILES(X86)', 'JAVA_HOME', 'PATH'];

async function setMode(url) {
  if (url) await new Promise((resolve) => require('http').get(url, (res) => res.resume().on('end', resolve)).on('error', resolve));
}

async function run(_m, [dir, steps, env, modeUrl]) {
  await setMode(modeUrl);
  const file = path.join(ROOT, 'electron', 'launchGame.cjs');
  delete require.cache[file];
  const m = require(file);
  const t = m.__test;
  const saved = Object.fromEntries(ENV_KEYS.map((k) => [k, process.env[k]]));
  for (const k of ENV_KEYS) {
    if (env[k] === undefined) delete process.env[k];
    else process.env[k] = env[k];
  }
  const realParse = JSON.parse;
  JSON.parse = (...a) => {
    try {
      return realParse(...a);
    } catch (err) {
      if (err instanceof SyntaxError) throw new SyntaxError('<invalid JSON>');
      throw err;
    }
  };
  const out = [];
  try {
    for (const s of steps) {
      let r;
      try {
        switch (s.op) {
          case 'guess':
            r = s.paths.map((p) => [t.guessJavaMajorFromPath(p), t.javaMajorVersion(p)]);
            break;
          case 'candidates':
            r = t.collectJavaCandidates();
            break;
          case 'find':
            r = s.majors.map((n) => m.findJava(n));
            break;
          case 'localFabric':
            r = t.findLocalFabricProfile(path.join(dir, 'game'), s.mc);
            break;
          case 'fabric':
            r = await t.ensureFabricProfile(path.join(dir, 'game'), s.mc);
            break;
          case 'launcher':
            r = t.findOfficialMinecraftLauncher();
            break;
          default:
            throw new Error(`unknown op ${s.op}`);
        }
      } catch (err) {
        r = { threw: err instanceof Error ? err.message : String(err) };
      }
      out.push(r ?? null);
    }
  } finally {
    JSON.parse = realParse;
    for (const k of ENV_KEYS) {
      if (saved[k] === undefined) delete process.env[k];
      else process.env[k] = saved[k];
    }
    delete require.cache[file];
  }
  return out;
}

const exe = 'not really an exe';
const J = {
  none: {},
  home: { 'jh/bin/javaw.exe': exe, 'jh/bin/java.exe': exe },
  homeJavaOnly: { 'jh/bin/java.exe': exe },
  // java.exe found first, javaw.exe later with the same version: only javaw's half point decides.
  tie: { 'jh/jdk-21/bin/java.exe': exe, 'pf/Java/jdk-21.0.1/bin/javaw.exe': exe },
  mojang: {
    'ad/.minecraft/runtime/java-runtime-delta/windows-x64/java-runtime-delta/bin/javaw.exe': exe,
    'ad/.minecraft/runtime/java-runtime-gamma/windows-x64/java-runtime-gamma/bin/java.exe': exe,
    'ad/.minecraft/runtime/jre-legacy/windows-x64/jre-legacy/bin/javaw.exe': exe,
  },
  xclient: { 'ad/.xclient/runtime/java-runtime-epsilon/bin/javaw.exe': exe, 'ad/.xclient/runtime/temurin-25/bin/javaw.exe': exe },
  vendors: {
    'pf/Eclipse Adoptium/jdk-21.0.4.7-hotspot/bin/javaw.exe': exe,
    'pf/Microsoft/jdk-17.0.9/bin/java.exe': exe,
    'pf/Java/jre1.8.0_392/bin/javaw.exe': exe,
    'pf/Zulu/zulu-21/bin/javaw.exe': exe,
    'pf/Amazon Corretto/jdk25/bin/javaw.exe': exe,
    'pfx/Java/jdk-11/bin/java.exe': exe,
    'la/Programs/Eclipse Adoptium/OpenJDK21U/bin/javaw.exe': exe,
    'pf/BellSoft/LibericaJDK-21/bin/javaw.exe': exe,
    'pf/Semeru/mystery/bin/javaw.exe': exe,
  },
  deep: { 'pf/Java/a/b/c/d/e/f/g/h/bin/javaw.exe': exe, 'pf/Java/a/b/c/d/e/f/g/h/i/bin/javaw.exe': exe },
  binFile: { 'pf/Java/jdk-21/bin': 'a file named bin' },
  path: { 'pathbin/javaw.exe': exe, 'pathbin/java.exe': exe },
  store: { 'la/Packages/Microsoft.4297127D64EC6_8wekyb3d8bbwe/LocalCache/Local/runtime/java-runtime-delta/bin/javaw.exe': exe },
  launcher: { 'pfx/Minecraft Launcher/MinecraftLauncher.exe': exe, 'la/Programs/Minecraft Launcher/MinecraftLauncher.exe': exe },
  launcherLocal: { 'la/Programs/Minecraft Launcher/MinecraftLauncher.exe': exe },
};
const ENVS = {
  full: { APPDATA: '$DIR\\ad', LOCALAPPDATA: '$DIR\\la', PROGRAMFILES: '$DIR\\pf', 'PROGRAMFILES(X86)': '$DIR\\pfx', JAVA_HOME: '$DIR\\jh', PATH: '$DIR\\pathbin;C:\\Windows\\System32' },
  noHome: { APPDATA: '$DIR\\ad', LOCALAPPDATA: '$DIR\\la', PROGRAMFILES: '$DIR\\pf', 'PROGRAMFILES(X86)': '$DIR\\pfx', PATH: 'C:\\Windows\\System32' },
  homeJdk: { PROGRAMFILES: '$DIR\\pf', 'PROGRAMFILES(X86)': '$DIR\\nope', JAVA_HOME: '$DIR\\jh\\jdk-21', PATH: 'C:\\Windows\\System32' },
  bare: { PATH: '$DIR\\pathbin;C:\\Windows\\System32', PROGRAMFILES: '$DIR\\nope', 'PROGRAMFILES(X86)': '$DIR\\nope' },
  homeSlash: { APPDATA: '$DIR/ad', PROGRAMFILES: '$DIR/pf', 'PROGRAMFILES(X86)': '$DIR\\nope', JAVA_HOME: '$DIR/jh/', PATH: 'C:\\Windows\\System32' },
};
const PATHS = [
  'C:\\x\\java-runtime-epsilon\\bin\\javaw.exe',
  '/opt/java-runtime-DELTA/java',
  'C:\\r\\java-runtime-gamma\\bin\\java.exe',
  'C:\\r\\java-runtime-beta\\bin\\java.exe',
  'C:\\r\\java-runtime-alpha\\bin\\java.exe',
  'C:\\Program Files\\Eclipse Adoptium\\jdk-21.0.4.7-hotspot\\bin\\javaw.exe',
  'C:\\Program Files\\Java\\jre1.8.0_392\\bin\\java.exe',
  'C:\\Program Files\\Zulu\\zulu-17-jre\\bin\\javaw.exe',
  'C:\\Program Files\\Microsoft\\jdk-11.0.20.8-hotspot\\bin\\java.exe',
  'C:\\Program Files\\Amazon Corretto\\jdk25.0.1_8\\bin\\javaw.exe',
  'C:\\temurin21\\bin\\java.exe',
  'D:\\java-17\\bin\\java.exe',
  'D:\\jre-8u392\\bin\\java.exe',
  'D:\\openjdk 123\\bin\\java.exe',
  'D:\\semeru_99x\\bin\\java.exe',
  'C:\\nothing\\bin\\java.exe',
  '',
];

module.exports = {
  name: 'javaEnv',
  module: 'launchGame.cjs',
  mock: {
    __hosts: new Proxy(
      {},
      {
        get(_, key) {
          if (typeof key !== 'string' || !key.startsWith('meta.fabricmc.net/v2/versions/loader/')) return undefined;
          const isProfile = key.endsWith('/profile/json');
          return new Proxy({}, { get: (__, mode) => (typeof mode === 'string' && mode.startsWith('f.') ? `raw:${isProfile ? 'p' : 'l'}-${mode.slice(2).split('~')[isProfile ? 1 : 0]}` : undefined) });
        },
      },
    ),
    __raw: {
      'l-ok': { body: JSON.stringify([{ loader: { version: '0.16.1', stable: false } }, { loader: { version: '0.16.0', stable: true } }]) },
      'l-noStable': { body: JSON.stringify([{ loader: { version: '0.17.0-beta' } }]) },
      'l-empty': { body: '[]' },
      'l-obj': { body: '{"loader":1}' },
      'l-nullFirst': { body: '[null]' },
      'l-noLoader': { body: '[{}]' },
      'l-numVersion': { body: JSON.stringify([{ loader: { version: 17, stable: true } }]) },
      'l-e404': { status: 404, body: '' },
      'l-notJson': { body: 'nope' },
      'p-ok': { body: JSON.stringify({ id: 'fabric-loader-x', inheritsFrom: '26.3', libraries: [{ name: 'net.fabricmc:fabric-loader:0.16.0' }] }) },
      'p-e500': { status: 500, body: '' },
      'p-notJson': { body: '{' },
    },
  },
  node: { run },
  cases(r, count) {
    const out = [];
    const add = (steps, env, fixture = {}, mode) => out.push({ fn: 'run', args: ['$DIR', steps, env, ...(mode ? [mode] : [])], fixture });
    add([{ op: 'guess', paths: PATHS }], ENVS.bare);
    for (const [ename, env] of Object.entries(ENVS)) {
      for (const [jname, fx] of Object.entries(J)) {
        add([{ op: 'candidates' }, { op: 'find', majors: [21, 17, 8, 25, 26, undefined] }, { op: 'launcher' }], env, fx);
      }
      add([{ op: 'candidates' }, { op: 'find', majors: [21, 8] }], env, { ...J.mojang, ...J.vendors, ...J.xclient, ...J.home, ...J.deep, ...J.store, ...J.launcher });
      add([{ op: 'launcher' }], env, J.launcherLocal);
    }
    // Fabric profiles: remote answers of every shape, local ones by mtime, written files.
    const local = (name, mtime) => ({ [`game/versions/${name}/${name}.json`]: { text: '{}', mtime } });
    const LOCAL = [
      {},
      local('fabric-loader-0.15.0-26.3', 1_700_000_000),
      { ...local('fabric-loader-0.15.0-26.3', 1_700_000_000), ...local('fabric-loader-0.16.5-26.3', 1_700_000_500), ...local('fabric-loader-0.17.0-26.2', 1_800_000_000) },
      { 'game/versions/fabric-loader-0.14.0-26.3/other.json': '{}' },
      { 'game/versions': 'a file' },
    ];
    const LOADERS = ['ok', 'noStable', 'empty', 'obj', 'nullFirst', 'noLoader', 'numVersion', 'e404', 'notJson'];
    let n = 0;
    for (const lname of LOADERS) {
      for (const pname of ['ok', 'e500', 'notJson']) {
        for (const loc of LOCAL) {
          add([{ op: 'localFabric', mc: '26.3' }, { op: 'fabric', mc: '26.3' }, { op: 'fabric', mc: '26.3' }], ENVS.bare, loc, `$HOST/mode/f.${lname}~${pname}~${n++}`);
        }
      }
    }
    add([{ op: 'fabric', mc: '26.3' }], ENVS.bare, { ...local('fabric-loader-0.16.0-26.3', 1_700_000_000), 'game/versions/fabric-loader-0.16.0-26.3/fabric-loader-0.16.0-26.3.json': 'already here' }, `$HOST/mode/f.ok~e500~${n++}`);
    for (const mc of ['26.2', '1.21 x', '', 'a/b']) add([{ op: 'localFabric', mc }, { op: 'fabric', mc }], ENVS.bare, LOCAL[2], `$HOST/mode/f.ok~ok~${n++}`);

    // Random install sets.
    for (let i = 0; i < Math.max(15, Math.floor(count / 40)); i++) {
      const fx = {};
      for (const set of Object.values(J)) if (r.chance(0.3)) Object.assign(fx, set);
      add([{ op: 'candidates' }, { op: 'find', majors: [r.pick([8, 17, 21, 25])] }], r.pick(Object.values(ENVS)), fx);
    }
    return out;
  },
};
