/**
 * skins.cjs vs xclient_core::skins: the account's skins and capes on a fake Mojang profile API,
 * the public session server fallback, remembered capes and last skins, uploads (multipart),
 * links, reset, equipping / hiding capes, and copying a player's skin by name through the
 * cosmetics library. Sign-in is the real auth.cjs + msmc against the same fakes as auth's cases.
 *
 * Args are [dir, modeUrl, steps, opts]. The mode has auth's seven slots, then
 * skins / skins-active / capes-active / session server / username lookup / mc-heads, then a
 * case number. "a+b+c" answers the case's n-th request with the n-th name (the profile URL
 * serves the saved-token check, msmc and the skins page alike).
 */
const path = require('path');
const { validPng } = require('../lib/pngTools.cjs');
const auth = require('./auth.cjs');

const { authEnv, makeHosts, setMode, ROUTES, SPECIAL, account, v2, STORES, UUID, UUID2, NOW } = auth.helpers;
const ROOT = path.resolve(__dirname, '..', '..', '..');
const j = (v) => JSON.stringify(v);
const b64 = (s) => Buffer.from(s, 'utf8').toString('base64');

const SKIN = (over = {}) => ({ id: 'sk1', state: 'ACTIVE', url: 'http://textures.minecraft.net/texture/aa', variant: 'classic', ...over });
const CAPE = (over = {}) => ({ id: 'cp1', state: 'INACTIVE', url: 'http://textures.minecraft.net/texture/cape1', alias: 'Migrator', ...over });
const profile = (over = {}) => ({ id: UUID, name: 'Steve', skins: [SKIN()], capes: [CAPE(), CAPE({ id: 'cp2', url: 'http://textures.minecraft.net/texture/cape2', alias: 'Vanilla' })], ...over });

const texturesValue = (t) => b64(j({ timestamp: 1, profileId: UUID, textures: t }));
const session = (t, over = {}) => j({ id: UUID, name: 'SessionName', properties: [{ name: 'textures', value: texturesValue(t) }], ...over });

let rngSeed = 3;
const rng = {
  int: (n) => {
    rngSeed = (rngSeed * 1103515245 + 12345) % 2147483648;
    return rngSeed % n;
  },
  pick: (a) => a[rng.int(a.length)],
  chance: (p) => rng.int(1000) < p * 1000,
};
const SKIN_PNG = validPng(rng, 64, 64);

const SKIN_TABLES = {
  prof: {
    sk: { body: j(profile()) },
    skNoActive: { body: j(profile({ skins: [SKIN({ state: 'inactive' }), SKIN({ id: 'sk2', state: '' })] })) },
    skCapeOn: { body: j(profile({ capes: [CAPE({ state: 'active' }), CAPE({ id: 'cp2', url: 'u2', state: 'ACTIVE' })] })) },
    skNoLists: { body: j({ id: '0123ABCD-4567-89ab-cdef-0123456789ab', name: 7 }) },
    skNullSkin: { body: j(profile({ skins: [null] })) },
    skOdd: { body: j(profile({ skins: [5, 'x', { state: 'ACTIVE' }], capes: [{ id: 0, alias: 0 }, { url: 'only-url' }, null] })) },
    skUpper: { body: j(profile({ skins: [SKIN({ variant: 'slim', state: 'active' })] })) },
    errMsg: { status: 500, body: j({ errorMessage: 'Server melted' }) },
    errObj: { status: 400, body: j({ error: { a: 1 } }) },
    rawText: { status: 502, body: 'Bad Gateway' },
    emptyOk: { body: '' },
    nullOk: { body: 'null' },
  },
  skn: {
    ok: { body: j(profile({ skins: [SKIN({ id: 'new', url: 'http://textures.minecraft.net/texture/new' })] })) },
    empty: { body: '' },
    falsy: { body: '0' },
    e400: { status: 400, body: j({ errorMessage: 'Invalid skin' }) },
    e400err: { status: 400, body: j({ error: 'BAD' }) },
    rawText: { status: 400, body: 'bad' },
    e401: { status: 401, body: '' },
    nullSkin: { body: j({ skins: [null] }) },
  },
  ska: { ok: { body: j(profile({ skins: [] })) }, empty: { body: '' }, e500: { status: 500, body: '' } },
  cpa: {
    ok: { body: j(profile({ capes: [CAPE({ state: 'ACTIVE' })] })) },
    noActive: { body: j(profile()) },
    noAlias: { body: j(profile({ capes: [{ id: 'cpX', state: 'ACTIVE', url: 'x' }] })) },
    empty: { body: '' },
    e400: { status: 400, body: j({ errorMessage: 'Cape not owned' }) },
    e404: { status: 404, body: '' },
  },
  ses: {
    full: { body: session({ SKIN: { url: 'http://textures.minecraft.net/texture/sess', metadata: { model: 'SLIM' } }, CAPE: { url: 'http://textures.minecraft.net/texture/cape1' } }) },
    newCape: { body: session({ SKIN: { url: 'http://s/skin' }, CAPE: { url: 'https://x.y/cape-Z_9!' } }) },
    skinOnly: { body: session({ SKIN: { url: 'http://s/skin' } }) },
    capeOnly: { body: session({ CAPE: { url: 'http://textures.minecraft.net/texture/cape2' } }) },
    noTextures: { body: j({ id: UUID, name: 'N', properties: [{ name: 'other', value: 'x' }] }) },
    noProps: { body: j({ id: UUID }) },
    propsObj: { body: j({ properties: { find: 1 } }) },
    propNull: { body: j({ properties: [null] }) },
    valueNum: { body: j({ properties: [{ name: 'textures', value: 5 }] }) },
    valueArr: { body: j({ properties: [{ name: 'textures', value: [...Buffer.from(j({ textures: { SKIN: { url: 'arr' } } }))] }] }) },
    badB64: { body: j({ properties: [{ name: 'textures', value: '!!!!' }] }) },
    texNull: { body: j({ name: 0, properties: [{ name: 'textures', value: b64('null') }] }) },
    e404: { status: 404, body: '' },
    e204: { status: 204, body: '' },
    nul: { body: 'null' },
    notJson: { body: 'nope' },
  },
  usr: {
    ok: { body: j({ id: UUID2, name: 'Alex' }) },
    dashed: { body: j({ id: 'ffffffff-0000-0000-0000-000000000001', name: 'Alex' }) },
    noName: { body: j({ id: UUID2 }) },
    noId: { body: j({ name: 'Alex' }) },
    e204: { status: 204, body: '' },
    e404: { status: 404, body: '' },
    e429: { status: 429, body: '' },
    nul: { body: 'null' },
    notJson: { body: 'nope' },
  },
  mch: {
    png: { body: SKIN_PNG },
    notPng: { body: 'hello' },
    e404: { status: 404, body: '' },
  },
};
const raw = { ...auth.helpers.raw };
for (const [prefix, table] of Object.entries(SKIN_TABLES)) for (const [k, v] of Object.entries(table)) raw[`${prefix}-${k}`] = v;
const SKIN_ROUTES = {
  ...ROUTES,
  'api.minecraftservices.com/minecraft/profile/skins': [7, 'skn'],
  'api.minecraftservices.com/minecraft/profile/skins/active': [8, 'ska'],
  'api.minecraftservices.com/minecraft/profile/capes/active': [9, 'cpa'],
};
const hosts = makeHosts(SKIN_ROUTES, [
  ['sessionserver.mojang.com/session/minecraft/profile/', 10, 'ses'],
  ['api.mojang.com/users/profiles/minecraft/', 11, 'usr'],
  ['mc-heads.net/skin/', 12, 'mch'],
]);
let modeNo = 0;
const mode = (o = {}) =>
  `$HOST/mode/m.${o.ms || 'ok'}~ok~ok~ok~${o.prof || 'live+sk'}~game~ok~${o.skn || 'ok'}~${o.ska || 'ok'}~${o.cpa || 'ok'}~${o.ses || 'full'}~${o.usr || 'ok'}~${o.mch || 'png'}~${modeNo++}`;
const KEYS = Object.fromEntries(Object.entries(SKIN_TABLES).map(([k, t]) => [k, [...Object.keys(t), ...SPECIAL]]));

const X = 'appdata/.xclient';
const SIGNED = {
  one: STORES.one,
  expired: STORES.expired,
  none: {},
  two: STORES.two,
};
const REMEMBERED = {
  none: {},
  capes: { [`${X}/mojang-capes-${UUID}.json`]: j({ capes: [CAPE({ id: 'session-old', url: 'http://textures.minecraft.net/texture/cape1' }), CAPE({ id: 'cp9', url: 'http://old/9', state: 'ACTIVE' }), null, { alias: 'no id or url' }] }) },
  sessionOnly: { [`${X}/mojang-capes-${UUID}.json`]: j({ capes: [{ id: 'session-x', url: 'http://textures.minecraft.net/texture/cape2' }] }) },
  notArr: { [`${X}/mojang-capes-${UUID}.json`]: j({ capes: 'x' }) },
  nul: { [`${X}/mojang-capes-${UUID}.json`]: 'null' },
  lastSkin: { [`${X}/mojang-skin-${UUID}.json`]: j({ name: 'Steve', activeSkin: { id: 'last', state: 'ACTIVE', url: 'http://last/skin', variant: 'SLIM' } }) },
  lastSkinNoUrl: { [`${X}/mojang-skin-${UUID}.json`]: j({ activeSkin: { id: 'last' } }) },
  capesDir: { [`${X}/mojang-capes-${UUID}.json`]: { dir: true } },
  skinDir: { [`${X}/mojang-skin-${UUID}.json`]: { dir: true } },
};
const FILES = {
  'skins/a.png': { bytes: SKIN_PNG.toString('base64') },
  'skins/UP.PNG': { bytes: SKIN_PNG.toString('base64') },
  'skins/q x;é.png': { bytes: SKIN_PNG.toString('base64') },
  'skins/tiny.png': 'tiny',
  'skins/a.txt': 'text',
  'skins/dir.png': { dir: true },
};
const file = (n) => `$DIR\\skins\\${n}`;

async function run(_m, [dir, modeUrl, steps, opts = {}]) {
  await setMode(modeUrl);
  const env = authEnv(dir, opts, ['skins.cjs', 'cosmetics.cjs']);
  const m = require(path.join(ROOT, 'electron', 'skins.cjs'));
  const out = [];
  try {
    for (const s of steps) {
      try {
        out.push(await step(m, env.app, s));
      } catch (err) {
        out.push({ threw: err instanceof Error ? err.message : String(err) });
      }
    }
  } finally {
    env.restore();
  }
  return out;
}

function step(m, app, s) {
  switch (s.op) {
    case 'profile':
      return m.getSkinProfile(app, 'cached' in s ? { allowCached: s.cached } : undefined);
    case 'upload':
      return m.uploadSkin(app, s.o);
    case 'url':
      return m.setSkinFromUrl(app, s.o);
    case 'reset':
      return m.resetSkin(app);
    case 'activate':
      return m.activateCape(app, s.capeId);
    case 'hide':
      return m.hideCape(app);
    case 'byName':
      return m.fetchSkinByUsername(app, s.o);
    default:
      throw new Error(`unknown op ${s.op}`);
  }
}

module.exports = {
  name: 'skins',
  module: 'skins.cjs',
  mock: { __hosts: hosts, __raw: raw },
  node: { run },
  // undici's multipart boundary is random.
  normalizeRequest: (line) => line.replace(/formdata-undici-0\d{11}/g, 'formdata-undici-0<boundary>'),
  // As in cosmetics' cases: its download errors are each HTTP stack's own words, and library
  // entry ids are random.
  normalize: (v) =>
    JSON.parse(JSON.stringify(v).replace(/connect ECONNREFUSED [\d.:]+|error sending request for url \([^)]*\)|\baborted\b|socket hang up|error decoding response body|request or response body error/g, 'TRANSPORT')),
  normalizeText: (s) => s.replace(/(skin|cape)-[0-9a-f]{10}/g, '$1-<id>'),
  cases(r, count) {
    const out = [];
    const add = (m, steps, fixture = {}) => out.push({ fn: 'run', args: ['$DIR', m, steps, { electronDir: path.join(ROOT, 'electron') }], fixture: { ...FILES, ...fixture } });
    const profileStep = (cached) => ({ op: 'profile', ...(cached === undefined ? {} : { cached }) });

    // Loading the profile: every answer, with the saved-token check first (or not, cached).
    for (const k of KEYS.prof) {
      add(mode({ prof: `live+${k}` }), [profileStep()], SIGNED.one);
      add(mode({ prof: k }), [profileStep(true)], { ...SIGNED.one, ...REMEMBERED.capes });
    }
    for (const k of KEYS.ses) {
      add(mode({ ses: k }), [profileStep(), profileStep(true)], { ...SIGNED.one, ...REMEMBERED.capes });
      add(mode({ prof: 'live+e500', ses: k }), [profileStep()], { ...SIGNED.one, ...REMEMBERED.lastSkin });
    }
    for (const rem of Object.values(REMEMBERED)) {
      for (const prof of ['live+sk', 'live+skCapeOn', 'live+errMsg', 'live+dead401', 'dead401+ok+sk']) {
        for (const ses of ['full', 'capeOnly', 'e404']) add(mode({ prof, ses }), [profileStep(r.chance(0.5))], { ...SIGNED.one, ...rem });
      }
    }
    // Signed out, expired and refreshing, transient Microsoft trouble (falls back to the session).
    for (const [name, st] of Object.entries(SIGNED)) {
      add(mode({ prof: 'dead401+ok+sk' }), [profileStep(), profileStep(true)], st);
      add(mode({ ms: 'e503', prof: 'dead401' }), [profileStep(), { op: 'reset' }], { ...st, ...REMEMBERED.lastSkin });
      if (name !== 'one') add(mode({ ms: 'e503' }), [profileStep(true), { op: 'hide' }], st);
    }
    // Uploads: files of every kind, variants, every answer.
    const variants = [undefined, 'slim', 'SLIM', 'classic', null, 5];
    for (const f of [...Object.keys(FILES).map((k) => k.slice(6)), 'missing.png'])
      add(mode(), [{ op: 'upload', o: { filePath: file(f), variant: r.pick(variants) } }], SIGNED.one);
    add(mode(), [{ op: 'upload', o: {} }, { op: 'upload' }, { op: 'upload', o: { filePath: 5 } }], SIGNED.one);
    for (const k of KEYS.skn) add(mode({ skn: k, prof: 'live+live+sk' }), [{ op: 'upload', o: { filePath: file('a.png'), variant: 'slim' } }, { op: 'url', o: { url: ' https://x.y/s.png ', variant: 'Slim' } }], SIGNED.one);
    for (const u of [undefined, '', 'http://x/y.png', 'HTTPS://X/Y.png', 'ftp://x', 7, ['https://a']]) add(mode(), [{ op: 'url', o: { url: u } }], SIGNED.one);
    // Reset, equip, hide.
    for (const k of KEYS.ska) add(mode({ ska: k, prof: 'live+sk' }), [{ op: 'reset' }], SIGNED.one);
    for (const k of KEYS.cpa) add(mode({ cpa: k, prof: 'live+sk' }), [{ op: 'activate', capeId: ' cp1 ' }, { op: 'hide' }], SIGNED.one);
    for (const id of [undefined, '', '  ', 0, 'x', ['a', 'b']]) add(mode(), [{ op: 'activate', capeId: id }], SIGNED.one);
    // By username: lookups, previews, downloads into the library, uploads.
    for (const k of KEYS.usr) add(mode({ usr: k }), [{ op: 'byName', o: { name: 'Alex', apply: false } }, { op: 'byName', o: { name: 'Alex' } }], SIGNED.one);
    for (const k of KEYS.mch) for (const skn of ['ok', 'e400']) add(mode({ mch: k, skn }), [{ op: 'byName', o: { name: ' Alex ', variant: 'slim' } }], SIGNED.one);
    for (const n of [undefined, '', 'a b', 'x'.repeat(17), 'Ünï', 'ok_1', 5]) add(mode(), [{ op: 'byName', o: { name: n, apply: null } }], SIGNED.one);
    add(mode(), [{ op: 'byName', o: { name: 'Alex' } }], SIGNED.none);
    add(mode(), [{ op: 'byName', o: { name: 'Alex' } }], { ...SIGNED.one, [`${X}/cosmetics`]: 'a file' });

    // Random scripts.
    const n = Math.max(30, Math.floor(count / 4));
    const ops = ['profile', 'profile', 'upload', 'url', 'reset', 'activate', 'hide', 'byName'];
    for (let i = 0; i < n; i++) {
      const steps = [];
      for (let k = 0; k < 1 + r.int(3); k++) {
        const op = r.pick(ops);
        if (op === 'profile') steps.push(profileStep(r.pick([undefined, true, false])));
        else if (op === 'upload') steps.push({ op, o: { filePath: file(r.pick(['a.png', 'a.png', 'tiny.png', 'UP.PNG'])), variant: r.pick(variants) } });
        else if (op === 'url') steps.push({ op, o: { url: r.pick(['https://x/s.png', 'nope']) } });
        else if (op === 'activate') steps.push({ op, capeId: r.pick(['cp1', '', 'cp2']) });
        else if (op === 'byName') steps.push({ op, o: { name: r.pick(['Alex', 'Notch', '!!']), apply: r.chance(0.7) } });
        else steps.push({ op });
      }
      const seq = (key, n2) => Array.from({ length: n2 }, () => r.pick(KEYS[key])).join('+');
      const m = mode({
        ms: r.chance(0.8) ? 'ok' : r.pick(['e503', 'e400', 'reset']),
        prof: r.chance(0.5) ? `live+${seq('prof', 3)}` : seq('prof', 3),
        skn: r.pick(KEYS.skn),
        ska: r.pick(KEYS.ska),
        cpa: r.pick(KEYS.cpa),
        ses: r.pick(KEYS.ses),
        usr: r.chance(0.7) ? 'ok' : r.pick(KEYS.usr),
        mch: r.chance(0.7) ? 'png' : r.pick(KEYS.mch),
      });
      const fixture = { ...r.pick(Object.values(SIGNED)) };
      if (r.chance(0.5)) Object.assign(fixture, r.pick(Object.values(REMEMBERED)));
      add(m, steps, fixture);
    }
    return out;
  },
};
