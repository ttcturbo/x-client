/**
 * shaders.cjs vs xclient_core::shaders: the Shaders tab (listing zip and folder packs, turning
 * one on through iris.properties, adding and downloading packs), Iris keybinds, Fabric version
 * ranges, and the launch step that picks / downloads / upgrades a matching Iris and Sodium
 * against a fake Modrinth (betas, `breaks`, wrong ids, cached jars, disabled and wrong-version
 * copies in mods, failures that turn shaders off for the launch).
 */
const fs = require('fs');
const os = require('os');
const path = require('path');
const { loadAt, ELECTRON } = require('../lib/loadAt.cjs');
const { zipBuffer } = require('../lib/fixtures.cjs');
const { fakeApp } = require('../lib/fakeTime.cjs');

const EXPOSE = '\nmodule.exports.__test = { listShaders, addShaderFiles, downloadShader, satisfies, compareVersions };\n';
const fresh = () => loadAt('shaders.cjs', ELECTRON, EXPOSE);

const mod = (id, version, extra = {}) => ({ 'fabric.mod.json': JSON.stringify({ id, version, depends: { minecraft: '>=26.2' }, ...extra }) });
const jar = (id, version, extra) => zipBuffer(mod(id, version, extra)).toString('base64');
const BLOBS = {
  'iris-1.12.0.jar': jar('iris', '1.12.0', { depends: { minecraft: '>=26.3', sodium: '>=0.9.0' } }),
  'iris-1.11.7.jar': jar('iris', '1.11.7', { depends: { minecraft: '>=26.3', sodium: '0.8.x' } }),
  'iris-1.10.0.jar': jar('iris', '1.10.0', { depends: { minecraft: '26.2', sodium: ['0.7.x', '0.8.x'] } }),
  'sodium-0.9.3.jar': jar('sodium', '0.9.3'),
  'sodium-0.8.4.jar': jar('sodium', '0.8.4', { breaks: { iris: '<=1.11.6' } }),
  'sodium-0.8.5-beta.1.jar': jar('sodium', '0.8.5-beta.1', { breaks: { iris: '<=1.11.7' } }),
  'sodium-0.7.3.jar': jar('sodium', '0.7.3'),
  'not-sodium.jar': jar('notsodium', '1.0'),
  'Complementary_r5.zip': zipBuffer({ 'shaders/final.fsh': 'void main() {}' }).toString('base64'),
};
const v = (version_number, filename, version_type = 'release', url) => ({ version_number, version_type, files: [{ filename, url: url || `$HOST/dl/blob/${filename}`, primary: true }] });
const MOCK = {
  __blobs: BLOBS,
  iris: {
    '26.3': [v('1.12.0+26.3', 'iris-1.12.0.jar', 'beta'), v('1.11.7+mc26.3', 'iris-1.11.7.jar')],
    '26.2': [v('1.10.0', 'iris-1.10.0.jar')],
    '26.4': '500',
  },
  sodium: {
    '26.3': [
      v('mc26.3-0.9.3-fabric', 'sodium-0.9.3.jar'),
      v('mc26.3-0.8.5-beta.1', 'sodium-0.8.5-beta.1.jar', 'beta'),
      v('not-sodium', 'not-sodium.jar'),
      v('mc26.3-0.8.4-fabric', 'sodium-0.8.4.jar'),
    ],
    '26.2': [v('0.7.3', 'sodium-0.7.3.jar'), v('0.7.9', 'sodium-cut.jar', 'release', '$HOST/dl/cut/9000')],
  },
  complementary: { undefined: [{ files: [{ filename: 'readme.txt', url: 'x' }] }, v('r5', 'Complementary_r5.zip')] },
  jaronly: { undefined: [v('1', 'shader.jar')] },
  broken: { undefined: '500' },
};

const PACKS = ['Complementary_r5.zip', 'BSL v8.2.zip', 'bsl.ZIP', 'Folder Pack', 'not a pack', 'notes.txt', 'Älpha.zip'];
const RANGES = ['>=0.6.0 <0.7', '0.6.x', '~1.2', '^1.2', '*', '', ' ', '1.x.3', '>0.9.0-beta.1', '<=1.11.7', '=2.0', '0.8.5-beta.1', ['0.8.x', '>=0.9'], null, 5, '>=a'];
const VERSIONS = ['0.6.13', '0.7.0', '1.2.9', '1.3.0', '0.9.0-beta.2', '0.9.0', '1.11.7', '2', '2.0.0', '0.8.5-beta.1', '0.8.5', '', '1.0.0+build.3', '01.2'];

function irisProps(rng) {
  const lines = ['# Iris configuration', 'maxShadowRenderDistance=32'];
  if (rng.chance(0.7)) lines.push(`enableShaders${rng.pick(['=', ' = ', '='])}${rng.pick(['true', 'false', 'true '])}`);
  if (rng.chance(0.7)) lines.push(`shaderPack=${rng.pick(['Complementary_r5.zip', 'BSL\\ v8.2.zip', 'Folder\\ Pack', 'gone.zip', ''])}`);
  if (rng.chance(0.2)) lines.push('shaderPack=bsl.ZIP');
  if (rng.chance(0.2)) lines.push('  # comment = with equals', '=novalue', 'key\\:with\\=escapes=a\\:b');
  let text = lines.join(rng.pick(['\n', '\r\n']));
  if (rng.chance(0.5)) text += rng.pick(['\n', '\n\n', '\r\n']);
  return text;
}

function fixture(rng) {
  const fx = { '.keep': '' };
  const x = 'appdata/.xclient';
  for (const p of PACKS) {
    if (!rng.chance(0.35)) continue;
    if (p === 'Folder Pack') fx[`${x}/shaderpacks/Folder Pack/shaders/final.fsh`] = 'x';
    else if (p === 'not a pack') fx[`${x}/shaderpacks/not a pack/readme.txt`] = 'x';
    else fx[`${x}/shaderpacks/${p}`] = { text: `pack ${p}`, mtime: 1_700_000_000 };
  }
  if (rng.chance(0.6)) fx[`${x}/config/iris.properties`] = irisProps(rng);
  const jars = [
    ['iris-1.11.7.jar', 'iris', '1.11.7', { depends: { sodium: '0.8.x' } }],
    ['iris-1.11.0.jar', 'iris', '1.11.0', { depends: { sodium: '0.8.x' } }],
    ['Iris-old.jar.disabled', 'iris', '1.9.0', { depends: { minecraft: '1.21.1' } }],
    ['sodium-0.8.4.jar', 'sodium', '0.8.4', {}],
    ['sodium-0.9.3.jar', 'sodium', '0.9.3', {}],
    ['sodium-0.8.3.jar.disabled', 'sodium', '0.8.3', {}],
    ['sodium-extra-0.6.jar', 'sodium-extra', '0.6', {}],
    ['iris-broken.jar', null],
  ];
  for (const [name, id, version, extra] of jars) {
    if (!rng.chance(0.3)) continue;
    fx[`${x}/mods/${name}`] = id ? { zip: mod(id, version, extra) } : 'not a zip';
  }
  if (rng.chance(0.2)) fx[`${x}/shader-loader-cache/iris-1.11.7.jar`] = { bytes: BLOBS['iris-1.11.7.jar'] };
  if (rng.chance(0.1)) fx[`${x}/shader-loader-cache/sodium-0.8.4.jar`] = 'corrupt cached jar';
  if (rng.chance(0.15)) fx[`${x}/shader-loader-cache/status.json`] = rng.pick(['{"mcVersion":"26.3","message":"Iris isn\'t out"}', 'broken', '{"message":""}']);
  if (rng.chance(0.4)) {
    fx[`${x}/options.txt`] = [
      rng.chance(0.6) ? `key_iris.keybind.reload:${rng.pick(['key.keyboard.f6', 'key.keyboard.k', 'key.keyboard.7', 'key.keyboard.unknown', 'key.mouse.left', 'key.keyboard.f25', '  key.keyboard.p  '])}` : '',
      rng.chance(0.6) ? `key_iris.keybind.shaderPackSelection:${rng.pick(['key.keyboard.o', 'key.keyboard.f12', 'key.keyboard.left.shift'])}` : '',
    ].join(rng.pick(['\n', '\r\n']));
  }
  if (rng.chance(0.03)) {
    for (const k of Object.keys(fx)) if (k.startsWith(`${x}/config/`)) delete fx[k];
    fx[`${x}/config`] = 'a file where the config folder goes';
  }
  return fx;
}

function normalize(v) {
  return JSON.parse(
    JSON.stringify(v).replace(/connect ECONNREFUSED [\d.:]+|error sending request for url \([^)]*\)|\baborted\b|socket hang up|error decoding response body|request or response body error/g, 'TRANSPORT'),
  );
}

async function logged(fn) {
  const logs = [];
  try {
    return { result: await fn((l) => logs.push(l)), logs };
  } catch (err) {
    return { error: err?.code === 'LAUNCH_CANCELLED' ? 'cancelled' : 'threw', logs };
  }
}

module.exports = {
  name: 'shaders',
  module: 'shaders.cjs',
  mock: MOCK,
  normalize,
  errorClass: () => 'threw',
  before() {
    process.env.APPDATA = fs.mkdtempSync(path.join(os.tmpdir(), 'xclient-parity-appdata-'));
  },
  node: {
    reset: () => require('../../../electron/httpGet.cjs').resetNetState(),
    list: (_, [dir]) => fresh().__test.listShaders(fakeApp(dir)),
    setActive: (_, [dir, name]) => fresh().setActiveShader(fakeApp(dir), name),
    addFiles: (_, [dir, files]) => fresh().__test.addShaderFiles(fakeApp(dir), files),
    download: (_, [dir, id]) => fresh().__test.downloadShader(fakeApp(dir), id).catch((e) => ({ error: e?.message })),
    ensure: (_, [dir, opts]) => logged((onLog) => fresh().ensureShaderLoader(fakeApp(dir), path.join(dir, '.xclient'), { ...opts, onLog })),
    irisKey: (_, [dir, which]) => fresh().irisKey(fakeApp(dir), which),
    menuState: (_, [dir]) => fresh().shaderMenuState(fakeApp(dir)),
    keeps: (_, [dir, name]) => fresh().keepsShaderLoader(path.join(dir, '.xclient'), name),
    satisfies: (_, [version, range]) => fresh().__test.satisfies(version, range),
    compare: (_, [a, b]) => fresh().__test.compareVersions(a, b),
  },
  cases(rng, count) {
    const out = [{ fn: 'reset', args: [] }];
    const app = '$DIR\\appdata';
    for (let i = 0; i < Math.max(200, Math.floor(count / 5)); i++) {
      const k = rng.int(24);
      if (k < 1) out.push({ fn: 'reset', args: [] });
      else if (k < 3) out.push({ fn: 'satisfies', args: [rng.pick(VERSIONS), rng.pick(RANGES)] });
      else if (k < 4) out.push({ fn: 'compare', args: [rng.pick(VERSIONS), rng.pick(VERSIONS)] });
      else if (k < 7) out.push({ fn: rng.pick(['list', 'menuState']), args: [app], fixture: fixture(rng) });
      else if (k < 9) out.push({ fn: 'setActive', args: [app, rng.pick([...PACKS, null, '', '..\\x.zip', 'shaderpacks\\bsl.ZIP'])], fixture: fixture(rng) });
      else if (k < 10) {
        const fx = fixture(rng);
        fx['picked/New Pack.zip'] = 'new pack';
        fx['picked/readme.md'] = 'x';
        out.push({ fn: 'addFiles', args: [app, ['$DIR\\picked\\New Pack.zip', '$DIR\\picked\\readme.md', '$DIR\\picked\\missing.zip', 5, null].filter(() => rng.chance(0.6))], fixture: fx });
      } else if (k < 12) out.push({ fn: 'download', args: [app, rng.pick(['complementary', 'jaronly', 'broken', 'unknown', 'a b/c'])], fixture: fixture(rng) });
      else if (k < 13) out.push({ fn: 'irisKey', args: [app, rng.pick(['reload', 'packs'])], fixture: fixture(rng) });
      else if (k < 14) out.push({ fn: 'keeps', args: [app, rng.pick(['iris-1.11.7.jar', 'sodium_x.jar', 'sodium-extra.jar', 'lithium.jar', ''])], fixture: fixture(rng) });
      else {
        const opts = { mcVersion: rng.pick(['26.3', '26.3', '26.3.1', '26.2', '26.4', '1.21.1', '']), loader: rng.pick(['fabric', 'fabric', 'Quilt', 'forge', '', null]) };
        if (rng.chance(0.4)) opts.force = true;
        out.push({ fn: 'ensure', args: [app, opts], fixture: fixture(rng) });
      }
    }
    return out;
  },
};
