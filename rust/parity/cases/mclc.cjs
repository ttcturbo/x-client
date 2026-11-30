/**
 * minecraft-launcher-core (with launchGame.cjs's patched startMinecraft) vs xclient_core::mclc:
 * starting the game against a fake Mojang (version manifest, version jsons, client jars,
 * libraries, natives, asset index and objects, log4j configs) and a fake Java
 * (rust/crates/xclient-parity/src/bin/fake_java.rs) that writes what it was started with to
 * `fake-java-run-<n>.json` in the game folder.
 *
 * Downloads run over one connection (`overrides.maxSockets: 1`) so Node's order is fixed.
 * Args are [dir, modeUrl, opts, fixtureNote].
 */
const crypto = require('crypto');
const path = require('path');
const { zipBuffer } = require('../lib/fixtures.cjs');

const ROOT = path.resolve(__dirname, '..', '..', '..');
const TARGET = process.env.CARGO_TARGET_DIR || path.join(process.env.LOCALAPPDATA, 'xclient-rs', 'target');
const FAKE_JAVA = path.join(TARGET, 'debug', 'fake_java.exe');
const sha1 = (b) => crypto.createHash('sha1').update(b).digest('hex');

// ---- the fake Mojang ----
const RAW = {};
const HOSTS = {};
const serve = (url, body, status) => {
  const key = url.replace(/^https:\/\//, '');
  const name = `r${Object.keys(RAW).length}`;
  RAW[name] = { status, body: Buffer.isBuffer(body) ? body : typeof body === 'string' ? body : JSON.stringify(body) };
  HOSTS[key] = `raw:${name}`;
  return url;
};
const jarBytes = (name) => zipBuffer({ 'META-INF/MANIFEST.MF': `Name: ${name}\n` });
const LIB_URL = 'https://libraries.minecraft.net';
const lib = (name, extra = {}) => {
  const [g, a, v, c] = name.split(':');
  const file = `${a}-${v}${c ? `-${c}` : ''}.jar`;
  const p = `${g.replace(/\./g, '/')}/${a}/${v}/${file}`;
  const bytes = jarBytes(name);
  const url = extra.missing ? `${LIB_URL}/missing/${p}` : serve(`${LIB_URL}/${p}`, bytes);
  if (extra.missing) serve(url, 'Not Found', 404);
  return { name, downloads: { artifact: { path: p, url, sha1: sha1(bytes), size: bytes.length } }, ...(extra.rules ? { rules: extra.rules } : {}) };
};
const nativeLib = (name) => {
  const bytes = zipBuffer({ 'lwjgl.dll': 'fake dll', 'META-INF/MANIFEST.MF': 'x' });
  const p = `org/lwjgl/lwjgl/3.2.2/lwjgl-3.2.2-natives-windows.jar`;
  const url = serve(`${LIB_URL}/${p}`, bytes);
  return { name, downloads: { classifiers: { 'natives-windows': { path: p, url, sha1: sha1(bytes) }, 'natives-linux': { path: 'x/linux.jar', url: `${LIB_URL}/x/linux.jar`, sha1: 'x' } } } };
};
const ASSETS = { 'minecraft/sounds/a.ogg': 'sound a', 'icons/icon_16x16.png': 'icon', 'minecraft/lang/en_us.json': '{"a":"b"}', 'minecraft/gone.txt': null };
const assetIndex = (id) => {
  const objects = {};
  for (const [k, v] of Object.entries(ASSETS)) {
    const body = v ?? `gone ${id}`;
    const hash = sha1(body);
    objects[k] = { hash, size: body.length };
    serve(`https://resources.download.minecraft.net/${hash.slice(0, 2)}/${hash}`, v === null ? 'Not Found' : body, v === null ? 404 : undefined);
  }
  return serve(`https://piston-meta.mojang.com/v1/packages/index-${id}.json`, { objects });
};
const GAME_ARGS = [
  '--username', '${auth_player_name}', '--version', '${version_name}', '--gameDir', '${game_directory}', '--assetsDir', '${assets_root}',
  '--assetIndex', '${assets_index_name}', '--uuid', '${auth_uuid}', '--accessToken', '${auth_access_token}', '--clientId', '${clientid}',
  '--xuid', '${auth_xuid}', '--userType', '${user_type}', '--versionType', '${version_type}', '--userProperties', '${user_properties}',
  { rules: [{ action: 'allow', features: { is_demo_user: true } }], value: '--demo' },
  { rules: [{ action: 'allow', features: { has_custom_resolution: true } }], value: ['--width', '${resolution_width}'] },
  { value: ['--extra', '${auth_player_name}'] },
  { value: '${resolution_height}' },
];
const versionJson = (id, extra = {}) => {
  const client = extra.clientMissing ? `https://piston-data.mojang.com/v1/objects/missing/${id}.jar` : serve(`https://piston-data.mojang.com/v1/objects/${id}/client.jar`, jarBytes(`client ${id}`));
  if (extra.clientMissing) serve(client, 'Not Found', 404);
  const libs = [
    lib('com.mojang:brigadier:1.0.18'),
    lib('org.lwjgl:lwjgl:3.3.3'),
    lib('org.lwjgl:lwjgl:3.3.3:natives-windows', { rules: [{ action: 'allow', os: { name: 'windows' } }] }),
    lib('org.lwjgl:lwjgl:3.3.3:natives-linux', { rules: [{ action: 'allow', os: { name: 'linux' } }] }),
    lib('org.lwjgl:lwjgl-tinyfd:3.3.3', { rules: [{ action: 'allow' }, { action: 'disallow', os: { name: 'osx' } }] }),
    lib('net.java:three-rules:1', { rules: [{ action: 'allow' }, { action: 'disallow', os: { name: 'linux' } }] }),
    lib('com.example:gone:1.0', { missing: true }),
    { name: 'com.example:no-artifact:2' },
    ...(extra.natives ? [nativeLib('org.lwjgl:lwjgl:3.2.2')] : []),
  ];
  const base = {
    id,
    type: 'release',
    mainClass: 'net.minecraft.client.main.Main',
    assets: extra.assets || id,
    assetIndex: { id, url: assetIndex(id) },
    downloads: { client: { url: client } },
    libraries: libs,
  };
  if (extra.legacyArgs) base.minecraftArguments = '--username ${auth_player_name} --version ${version_name} --gameDir ${game_directory} --assetsDir ${assets_root} --assetIndex ${assets_index_name} --uuid ${auth_uuid} --accessToken ${auth_access_token} --userType ${user_type} --versionType ${version_type}';
  else base.arguments = { game: GAME_ARGS, jvm: ['-Djava.library.path=${natives_directory}'] };
  return base;
};
const VERSIONS = {
  '1.21.4': versionJson('1.21.4'),
  '26.3': versionJson('26.3', { natives: true }),
  '26.10': versionJson('26.10'),
  '1.16.5': versionJson('1.16.5', { natives: true }),
  '1.12.2': versionJson('1.12.2', { legacyArgs: true, assets: 'legacy' }),
  '1.20.1': versionJson('1.20.1', { clientMissing: true }),
  // Minor version 19 exactly: natives are no longer extracted from here on.
  '1.19.4': versionJson('1.19.4', { natives: true }),
};
const MANIFEST = { latest: { release: '1.21.4' }, versions: Object.keys(VERSIONS).map((id) => ({ id, url: serve(`https://piston-meta.mojang.com/v1/packages/${id}.json`, VERSIONS[id]) })) };
serve('https://launcher.mojang.com/v1/objects/02937d122c86ce73319ef9975b58896fc1b491d1/log4j2_112-116.xml', '<Configuration>112</Configuration>');
serve('https://launcher.mojang.com/v1/objects/dd2b723346a8dcd48e7f4d245f6bf09e98db9696/log4j2_17-111.xml', '<Configuration>17</Configuration>');
const MANIFEST_RAW = `r${Object.keys(RAW).length}`;
RAW[MANIFEST_RAW] = { body: JSON.stringify(MANIFEST) };
HOSTS['launchermeta.mojang.com/mc/game/version_manifest.json'] = { default: `raw:${MANIFEST_RAW}`, 'm.reset': 'reset' };
// Fabric's maven.
for (const name of ['net.fabricmc:fabric-loader:0.16.0', 'org.ow2.asm:asm:9.6', 'com.mojang:brigadier:1.0.99']) {
  const [g, a, v] = name.split(':');
  serve(`https://maven.fabricmc.net/${g.replace(/\./g, '/')}/${a}/${v}/${a}-${v}.jar`, jarBytes(name));
}
const FABRIC = (mc) => ({
  id: `fabric-loader-0.16.0-${mc}`,
  inheritsFrom: mc,
  mainClass: 'net.fabricmc.loader.impl.launch.knot.KnotClient',
  arguments: { game: [], jvm: ['-DFabricMcEmu= net.minecraft.client.main.Main '] },
  libraries: [
    { name: 'net.fabricmc:fabric-loader:0.16.0', url: 'https://maven.fabricmc.net/' },
    { name: 'org.ow2.asm:asm:9.6', url: 'https://maven.fabricmc.net/' },
    { name: 'com.mojang:brigadier:1.0.99', url: 'https://maven.fabricmc.net/' },
    { name: 'com.example:not-on-maven:1', url: 'https://maven.fabricmc.net/' },
  ],
});

// ---- the run ----
async function setMode(url) {
  if (url) await new Promise((resolve) => require('http').get(url, (res) => res.resume().on('end', resolve)).on('error', resolve));
}

/** The fake Java's launch records from the game's working folder, read and removed. */
function takeRuns(opts) {
  const fs = require('fs');
  const cwd = path.resolve(opts.overrides?.cwd || opts.root);
  const runs = [];
  for (let n = 0; fs.existsSync(path.join(cwd, `fake-java-run-${n}.json`)); n++) {
    const f = path.join(cwd, `fake-java-run-${n}.json`);
    runs.push(JSON.parse(fs.readFileSync(f, 'utf8')));
    fs.unlinkSync(f);
  }
  return runs;
}

/**
 * Downloads finish in no fixed order in Node (a 404 settles on its headers, a 200 once written),
 * and minecraft-launcher-core lists each library as it finishes. When the launch downloaded
 * anything the classpath compares as a set; installed launches compare it exactly.
 */
function sortClasspaths(v) {
  const r = v?.ok;
  if (!r?.downloaded) return v;
  const sortCp = (cp) => cp.split(';').sort().join(';');
  for (const run of r.runs || []) {
    const i = run.args.indexOf('-cp');
    if (i >= 0) run.args[i + 1] = sortCp(run.args[i + 1]);
  }
  r.debug = r.debug.map((l) => l.replace(/ -cp (\S+)/, (_, cp) => ` -cp ${sortCp(cp)}`));
  return v;
}

async function run(_m, [dir, modeUrl, opts]) {
  await setMode(modeUrl);
  const H = process.env.XCLIENT_HOST_PROXY;
  const via = (u) => (typeof u === 'string' ? u.replace(/^https:\/\//, `${H}/`) : u);
  const mclcDir = path.dirname(require.resolve('minecraft-launcher-core', { paths: [ROOT] }));
  const requestPath = require.resolve('request', { paths: [path.join(mclcDir, 'components')] });
  const launchFile = path.join(ROOT, 'electron', 'launchGame.cjs');
  const realRequest = require(requestPath);
  let requests = 0;
  const wrap = (fn) => (url, ...rest) => {
    requests += 1;
    return fn(via(url), ...rest);
  };
  const wrapped = wrap(realRequest);
  wrapped.get = wrap(realRequest.get.bind(realRequest));
  wrapped.defaults = (o) => {
    const d = realRequest.defaults(o);
    const f = wrap(d);
    f.get = wrap(d.get.bind(d));
    return f;
  };
  const savedRequest = require.cache[requestPath];
  require.cache[requestPath] = { id: requestPath, filename: requestPath, loaded: true, exports: wrapped };
  for (const k of Object.keys(require.cache)) if (k.startsWith(mclcDir)) delete require.cache[k];
  delete require.cache[launchFile];
  require(launchFile); // patches Client.prototype.startMinecraft
  const { Client } = require(path.join(mclcDir, 'index.js'));
  const realParse = JSON.parse;
  JSON.parse = (...a) => {
    try {
      return realParse(...a);
    } catch (err) {
      if (err instanceof SyntaxError) throw new SyntaxError('<invalid JSON>');
      throw err;
    }
  };
  const debug = [];
  let data = '';
  const closes = [];
  let closed;
  const closedP = new Promise((r) => (closed = r));
  try {
    const c = new Client();
    c.on('debug', (e) => debug.push(String(e)));
    c.on('data', (d) => (data += d));
    c.on('close', (code) => {
      closes.push(code ?? null);
      closed();
    });
    const proc = await c.launch(opts);
    if (proc || closes.length) await Promise.race([closedP, new Promise((r) => setTimeout(r, 15000))]);
    // Let the last output and file writes land.
    await new Promise((r) => setTimeout(r, 100));
    return { debug, data, closes, started: Boolean(proc), downloaded: requests > 0, runs: takeRuns(opts) };
  } finally {
    JSON.parse = realParse;
    if (savedRequest) require.cache[requestPath] = savedRequest;
    else delete require.cache[requestPath];
    for (const k of Object.keys(require.cache)) if (k.startsWith(mclcDir)) delete require.cache[k];
    delete require.cache[launchFile];
  }
}

const AUTH = { access_token: 'tok-123', client_token: 'ct-9', uuid: '0123abcd456789abcdef0123456789ab', name: 'Steve', user_properties: '{}', meta: { type: 'msa', demo: false, xuid: '2535' } };
const MC = '$DIR\\mc';
const base = (number, over = {}) => ({
  root: MC,
  version: { number, type: 'release', ...(over.custom ? { custom: over.custom } : {}) },
  memory: { max: '4G', min: '1G' },
  javaPath: FAKE_JAVA,
  authorization: AUTH,
  overrides: { maxSockets: 1, ...(over.overrides || {}) },
  customEnv: { FJ_SLEEP_MS: '10', ...(over.env || {}) },
  ...Object.fromEntries(Object.entries(over).filter(([k]) => !['custom', 'overrides', 'env'].includes(k))),
});

/** Everything for a version already on disk, so nothing downloads (and Node's order is fixed). */
function installed(id, { custom, keepIndex = true } = {}) {
  const v = VERSIONS[id];
  // The vanilla json is read from the launched version's folder (the Fabric profile's, for Fabric).
  const fx = { [`mc/versions/${custom || id}/${id}.json`]: JSON.stringify(v) };
  const jarDir = custom || id;
  fx[`mc/versions/${jarDir}/${jarDir}.jar`] = { bytes: jarBytes('client').toString('base64') };
  for (const l of v.libraries) if (l.downloads?.artifact) fx[`mc/libraries/${l.downloads.artifact.path}`] = { bytes: jarBytes(l.name).toString('base64') };
  if (keepIndex) {
    const objects = {};
    for (const [k, body] of Object.entries(ASSETS)) {
      const b = body ?? `gone ${id}`;
      objects[k] = { hash: sha1(b) };
      fx[`mc/assets/objects/${sha1(b).slice(0, 2)}/${sha1(b)}`] = b;
    }
    fx[`mc/assets/indexes/${custom || id}.json`] = JSON.stringify({ objects });
  }
  if (custom) {
    fx[`mc/versions/${custom}/${custom}.json`] = JSON.stringify(FABRIC(id));
    for (const l of FABRIC(id).libraries) {
      const [g, a, ver] = l.name.split(':');
      fx[`mc/libraries/${g.replace(/\./g, '/')}/${a}/${ver}/${a}-${ver}.jar`] = 'jar';
    }
  }
  return fx;
}

module.exports = {
  name: 'mclc',
  module: 'launchGame.cjs',
  mock: { __hosts: HOSTS, __raw: RAW },
  unorderedRequests: true,
  // A dropped connection's error text is each HTTP stack's own.
  // Node writes the json caches with fs.writeFile, so where their "Cached" lines land among the
  // others is a race; the cache files themselves are compared on disk.
  normalize: (v) => {
    const out = JSON.parse(JSON.stringify(v).replace(/due to\\nError: [^.]*\. Retrying/g, 'due to\\nTRANSPORT. Retrying'));
    if (Array.isArray(out?.ok?.debug)) out.ok.debug = out.ok.debug.filter((l) => !/^\[MCLC\]: Cached /.test(l));
    return sortClasspaths(out);
  },
  node: { run },
  cases(r) {
    const out = [];
    let n = 0;
    const add = (opts, fixture = {}, mode = 'ok') => out.push({ fn: 'run', args: ['$DIR', `$HOST/mode/m.${mode}~${n++}`, opts], fixture });
    // Everything installed: exact arguments, classpath order, environment, exit codes.
    for (const id of ['1.21.4', '26.3', '26.10', '1.16.5', '1.12.2', '1.19.4']) {
      add(base(id), installed(id));
      add(base(id, { custom: `fabric-loader-0.16.0-${id}` }), installed(id, { custom: `fabric-loader-0.16.0-${id}` }));
    }
    // A profile with some game arguments of its own: under 11 still pulls in the vanilla ones.
    for (const count of [4, 6, 11]) {
      const custom = `fabric-loader-0.16.0-1.21.4`;
      const prof = { ...FABRIC('1.21.4'), arguments: { game: Array.from({ length: count }, (_, i) => (i % 2 ? '${auth_player_name}' : `--own${i}`)), jvm: [] } };
      add(base('1.21.4', { custom }), { ...installed('1.21.4', { custom }), [`mc/versions/${custom}/${custom}.json`]: JSON.stringify(prof) });
    }
    // From nothing: manifest, version json, client jar, libraries, natives, assets, log4j.
    for (const id of Object.keys(VERSIONS)) add(base(id));
    add(base('1.21.4', { custom: 'fabric-loader-0.16.0-1.21.4' }), { 'mc/versions/fabric-loader-0.16.0-1.21.4/fabric-loader-0.16.0-1.21.4.json': JSON.stringify(FABRIC('1.21.4')) });
    // Options.
    const variants = [
      { memory: { max: 4096, min: 1024 } },
      { memory: { max: 512, min: 1024 } },
      { memory: { max: '6G' } },
      { memory: null },
      { customArgs: ['-Dfabric.noGui=true', '-XX:+UseG1GC', 'with space'] },
      { env: { FJ_EXIT: '3', FJ_MODE: 'x y' } },
      { quickPlay: { type: 'multiplayer', identifier: 'play.example.net:25566' } },
      { quickPlay: { type: 'legacy', identifier: 'mc.x' } },
      { quickPlay: { type: 'legacy', identifier: 'mc.x:1', path: 'qp.json' } },
      { quickPlay: { type: 'bad', identifier: 'x' } },
      { authorization: { ...AUTH, meta: { type: 'msa', demo: true } } },
      { authorization: { access_token: 'only' } },
      { authorization: { ...AUTH, client_token: '', meta: { type: 'msa', clientId: 'cid' } } },
      { wrapperCommand: `"${FAKE_JAVA}" --wrapped "a b"` },
      { wrapperCommand: '   ' },
      { overrides: { cwd: '$DIR\\cwd', assetRoot: '$DIR\\shared\\assets', libraryRoot: '$DIR\\shared\\libraries' } },
      { overrides: { natives: '$DIR\\nat', minArgs: 2 } },
      { version: { number: '1.21.4', type: 'snapshot' } },
    ];
    // A cwd that doesn't exist crashes Node (spawn's unhandled 'error' event), so it exists here.
    for (const v of variants) add(base('1.21.4', v), { ...installed('1.21.4'), 'cwd/.keep': '' });
    add(base('1.21.4', { overrides: { cwd: '$DIR\\cwd' } }), { ...installed('1.21.4'), 'cwd/.keep': '' });
    // Failures: bad Java, missing root parent, broken jsons, a manifest that can't be reached.
    add(base('1.21.4', { javaPath: '$DIR\\nope\\java.exe' }), installed('1.21.4'));
    add(base('1.21.4', { root: '$DIR\\no\\such\\mc' }));
    add(base('1.21.4'), { 'mc/versions/1.21.4/1.21.4.json': '{broken' });
    add(base('1.21.4', { custom: 'fabric-loader-x' }), installed('1.21.4'));
    add(base('1.21.4', { custom: 'fabric-loader-0.16.0-1.21.4' }), { ...installed('1.21.4', { custom: 'fabric-loader-0.16.0-1.21.4' }), 'mc/versions/fabric-loader-0.16.0-1.21.4/fabric-loader-0.16.0-1.21.4.json': '{"libraries":{}}' });
    add(base('1.21.4'), {}, 'reset');
    add(base('1.21.4'), { ...installed('1.21.4', { keepIndex: false }), 'mc/assets/indexes/1.21.4.json': '{"objects":null}' });
    // Partly installed: some libraries, a corrupt asset, a non-empty natives folder.
    for (let i = 0; i < 6; i++) {
      const id = r.pick(['1.21.4', '26.3', '1.16.5']);
      const fx = installed(id);
      for (const k of Object.keys(fx)) if (r.chance(0.4)) delete fx[k];
      if (r.chance(0.5)) fx[`mc/assets/objects/${sha1('icon').slice(0, 2)}/${sha1('icon')}`] = 'corrupt';
      if (r.chance(0.5)) fx[`mc/natives/${id}/old.dll`] = 'x';
      add(base(id), fx);
    }
    return out;
  },
};
