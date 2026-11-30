/**
 * capeSync.cjs vs xclient_core::cape_sync: wearing a custom cape (the saved active cape, Cape
 * Provider's local files, Essential's cosmetics switch, the review submission), clearing and
 * re-wearing it, and the presence heartbeat on a fake exorcism.site and a fake Supabase.
 * Sign-in (auth.cjs, not ported) is a stub answering what each step says.
 *
 * Args are [dir, modeUrl, steps, opts]. A mode "m.<ch>~<cert>~<sub>~<wd>~<site>~<sb>~<n>" picks
 * each fake endpoint's answer; n makes every case's mode unique (the "flip" answer counts
 * requests per case). opts is { now, envKey }.
 */
const crypto = require('crypto');
const path = require('path');
const { validPng, summarize } = require('../lib/pngTools.cjs');

const ROOT = path.resolve(__dirname, '..', '..', '..');
const NOW = 1_760_000_000_000;
const HEX = '0123456789abcdef0123456789abcdef01234567';
const j = (v) => JSON.stringify(v);

const { privateKey } = crypto.generateKeyPairSync('rsa', { modulusLength: 2048 });
const KEY = privateKey.export({ type: 'pkcs8', format: 'pem' });
const PUB = crypto.createPublicKey(privateKey).export({ type: 'spki', format: 'pem' });
const CERT_BODY = j({ keyPair: { privateKey: KEY, publicKey: PUB }, publicKeySignatureV2: 'c2ln', expiresAt: '2030-01-01T00:00:00Z' });

const TABLES = {
  ch: { ok: { body: j({ serverId: HEX }) }, down: { status: 503, body: j({ message: 'down for maintenance' }) } },
  cert: { ok: { body: CERT_BODY }, e401: { status: 401, body: '' } },
  sub: {
    ok: { body: j({ statusToken: 'tok1', submissionId: 's1', status: 'pending' }) },
    approved: { status: 201, body: j({ statusToken: 't2', submissionId: 7, status: 'approved' }) },
    denied: { body: j({ statusToken: 't3', status: 'denied' }) },
    noStatus: { body: j({ statusToken: 't4' }) },
    weird: { body: j({ statusToken: 5, status: { a: 1 } }) },
    msg: { status: 400, body: j({ message: 'too big' }) },
    msgObj: { status: 400, body: j({ message: { why: 1 } }) },
    e500: { status: 500, body: '' },
  },
  wd: { ok: { body: '{}' }, msg: { status: 403, body: j({ message: 'not yours' }) } },
  site: {
    ok: { body: '{}' },
    created: { status: 201, body: '' },
    e500: { status: 500, body: j({ error: 'x' }) },
    e404: { status: 404, body: 'no' },
    noloc: { status: 302, body: '' },
    r307: { status: 307, headers: { Location: '$HOST/exorcism.site/xclient/landed' }, body: '' },
  },
  sb: {
    ok: { body: j({ Key: 'xclient-capes/presence/x.png' }) },
    created: { status: 201, body: '' },
    e400: { status: 400, body: j({ error: 'bad key' }) },
    e409: { status: 409, body: j({ error: 'exists' }) },
    noloc: { status: 302, body: '' },
    r307: { status: 307, headers: { Location: '$HOST/exorcism.site/xclient/landed' }, body: '' },
  },
};
const SPECIAL = ['reset', 'loop', 'moved'];
const raw = { landed: { body: j({ serverId: HEX, statusToken: 'landedTok', status: 'landed' }) } };
for (const [prefix, table] of Object.entries(TABLES)) for (const [k, v] of Object.entries(table)) raw[`${prefix}-${k}`] = v;

const BASE = 'exorcism.site/xclient';
const ROUTES = {
  [`${BASE}/api/capes/challenge`]: [0, 'ch'],
  'api.minecraftservices.com/player/certificates': [1, 'cert'],
  [`${BASE}/api/capes/submit`]: [2, 'sub'],
  [`${BASE}/api/capes/withdraw`]: [3, 'wd'],
  [`${BASE}/presence`]: [4, 'site'],
};
const SB_PREFIX = 'mtljucgqbhnptxncxapl.supabase.co/storage/v1/object/xclient-capes/';
let lastMode = null;
let flips = 0;
const hosts = new Proxy(
  {},
  {
    get(_, key) {
      if (typeof key !== 'string') return undefined;
      if (key === `${BASE}/landed`) return 'raw:landed';
      const route = ROUTES[key] || (key.startsWith(SB_PREFIX) ? [5, 'sb'] : null);
      if (!route) return undefined;
      const [idx, prefix] = route;
      return new Proxy(
        {},
        {
          get(__, mode) {
            if (typeof mode !== 'string' || !mode.startsWith('m.')) return undefined;
            if (mode !== lastMode) {
              lastMode = mode;
              flips = 0;
            }
            let name = mode.slice(2).split('~')[idx];
            if (name === 'reset') return 'reset';
            if (name === 'loop') return `redirect:$HOST/${key}`;
            if (name === 'moved') return `redirect:$HOST/${BASE}/landed`;
            // First request fails, later ones work (the legacy POST, then its PUT retry).
            if (name === 'flip') name = flips++ === 0 ? 'e409' : 'ok';
            return `raw:${prefix}-${name}`;
          },
        },
      );
    },
  },
);
const KEYS = { ...Object.fromEntries(Object.entries(TABLES).map(([k, t]) => [k, [...Object.keys(t), ...SPECIAL]])) };
KEYS.sb.push('flip');

let modeNo = 0;
const mode = (o = {}) =>
  `$HOST/mode/m.${o.ch || 'ok'}~${o.cert || 'ok'}~${o.sub || 'ok'}~${o.wd || 'ok'}~${o.site || 'ok'}~${o.sb || 'ok'}~${modeNo++}`;

const UUID = '0123ABCD-4567-89ab-CDEF-0123456789ab';
const UUID2 = 'ffffffff-0000-0000-0000-000000000001';
const AUTHS = {
  good: { ok: true, auth: { access_token: 'tok123', uuid: UUID, name: 'Steve' } },
  other: { ok: true, auth: { access_token: 'tok456', uuid: UUID2, name: 'Alex' } },
  notOk: { ok: false, message: 'Session expired' },
  throws: { $throw: 'auth boom' },
  undef: '$undefined',
};
const ACCOUNTS = {
  steve: { signedIn: true, profile: { name: 'Steve', uuid: 'x' } },
  num: { signedIn: true, profile: { name: 7 } },
  padded: { signedIn: true, profile: { name: '  Steve_1  ' } },
  short: { signedIn: true, profile: { name: 'ab' } },
  bad: { signedIn: true, profile: { name: 'bad name!' } },
  empty: { signedIn: true, profile: { name: '' } },
  arr: { signedIn: true, profile: { name: ['Al', 'ex'] } },
  profStr: { signedIn: true, profile: 'x' },
  signedOut: { signedIn: false, profile: null },
  str: 'x',
  nul: null,
  undef: '$undefined',
  throws: { $throw: 'no store' },
};
const UUIDS = [
  UUID,
  UUID2,
  '0123abcd456789abcdef0123456789ab',
  '  0123ABCD-4567-89AB-CDEF-0123456789AB\t\n',
  '\uFEFF0123abcd456789abcdef0123456789ab\u00a0',
  '0123abcd-4567-89ab-cdef-0123456789ab-',
  '--0123abcd456789abcdef0123456789ab--',
  '0123abcd456789abcdef0123456789a',
  '0123abcd456789abcdef0123456789abc',
  '0123abcd456789abcdef0123456789ag',
  'ΑΣ',
  '',
  'xyz',
  12345,
  0,
  true,
  null,
  [UUID],
  { a: 1 },
];

// Deterministic PNGs for the fixtures.
let seed = 7;
const rng = {
  int: (n) => {
    seed = (seed * 1103515245 + 12345) % 2147483648;
    return seed % n;
  },
  pick: (a) => a[rng.int(a.length)],
  chance: (p) => rng.int(1000) < p * 1000,
};
const b64 = (buf) => ({ bytes: buf.toString('base64') });
const PNG_A = validPng(rng, 64, 32);
const PNG_B = validPng(rng, 22, 17);
const PNG_BIG = validPng(rng, 128, 64);
const CAPES = {
  'capes/a.png': b64(PNG_A),
  'capes/b.png': b64(PNG_B),
  'capes/big.png': b64(PNG_BIG),
  'capes/two.bin': b64(Buffer.from([0x89, 0x50])),
  'capes/one.bin': b64(Buffer.from([0x89])),
  'capes/empty.png': '',
  'capes/text.png': 'hello',
  'capes/folder.png': { dir: true },
};
const FILES = ['a.png', 'a.png', 'b.png', 'big.png', 'two.bin', 'one.bin', 'empty.png', 'text.png', 'folder.png', 'missing.png'];
const file = (name) => `$DIR\\capes\\${name}`;

const X = 'appdata/.xclient';
const PRIV_ON = { [`${X}/privacy.json`]: '{"localOnly":false}' };
const PRIV = {
  on: PRIV_ON,
  off: {},
  offFile: { [`${X}/privacy.json`]: '{"localOnly":true}' },
  broken: { [`${X}/privacy.json`]: '{' },
};
const INSTALL = {
  none: {},
  good: { [`${X}/presence-install.key`]: 'k'.repeat(40) },
  short: { [`${X}/presence-install.key`]: '  short  ' },
  bom: { [`${X}/presence-install.key`]: '\uFEFF' + 'a'.repeat(32) + '\n' },
  emoji: { [`${X}/presence-install.key`]: '😀'.repeat(16) },
  emojiShort: { [`${X}/presence-install.key`]: '😀'.repeat(15) + 'a' },
  dir: { [`${X}/presence-install.key`]: { dir: true } },
  badUtf8: { [`${X}/presence-install.key`]: b64(Buffer.concat([Buffer.alloc(31, 0x61), Buffer.from([0xff, 0xfe])])) },
};
const UPLOAD = {
  none: {},
  file: { [`${X}/cape-upload.key`]: ' upk \n' },
  empty: { [`${X}/cape-upload.key`]: '' },
  // An empty key file still wins over a shipped key (no legacy presence at all).
  emptyShipped: { [`${X}/cape-upload.key`]: ' \n', 'res/cape-upload.key': 'shipped' },
  dirThenShipped: { [`${X}/cape-upload.key`]: { dir: true }, 'res/cape-upload.key': 'shipped\n' },
  shipped: { 'res/cape-upload.key': '\tshipped-key\r\n' },
  shippedBlank: { 'res/cape-upload.key': '   ' },
  shippedDir: { 'res/cape-upload.key': { dir: true } },
  shippedNoCopy: { 'res/cape-upload.key': 'shipped', [X]: 'a file' },
};
const ESSENTIAL = {
  none: {},
  off: { 'game/essential/config.toml': 'disable_cosmetics = false\nother = 1\n' },
  on: { 'game/essential/config.toml': '[x]\r\ndisable_cosmetics=true\r\n' },
  upper: { 'game/essential/config.toml': 'DISABLE_COSMETICS = TRUE\n' },
  mixed: { 'game/essential/config.toml': 'Disable_cosmetics = TRUE\ndisable_cosmetics = false\n' },
  maybe: { 'game/essential/config.toml': 'disable_cosmetics = maybe\n' },
  nbsp: { 'game/essential/config.toml': 'disable_cosmetics\t=\u00a0true # x\n' },
  falsey: { 'game/essential/config.toml': 'disable_cosmetics = falsey\n' },
  longS: { 'game/essential/config.toml': 'disable_cosmetics = true\ndiſable_cosmetics = false\n' },
  dir: { 'game/essential/config.toml': { dir: true } },
  badUtf8: { 'game/essential/config.toml': b64(Buffer.from('disable_cosmetics = false \xff\xfe\n', 'latin1')) },
};
const GAME = {
  none: {},
  caches: {
    'game/.mods/cape-provider/texture-cache/a.png': 'x',
    'game/config/cape-provider/texture-cache/b/c': 'y',
    'game/config/cape-provider/simple-custom/xclient-worn/cape.png': 'old',
    'game/config/cape-provider/simple-custom/other/cape.png': 'keep',
    'game/config/cape-provider/config.json': '{}',
  },
  configFile: { 'game/config': 'a file' },
  capePngDir: { 'game/config/cape-provider/cape.png': { dir: true } },
  wornDir: { 'game/config/cape-provider/simple-custom/xclientworn/owners.txt': { dir: true } },
  gameFile: { game: 'a file' },
};
const APP = {
  none: {},
  cosmeticsFile: { [`${X}/cosmetics`]: 'a file' },
  activeDir: { [`${X}/cosmetics/active-cape.png`]: { dir: true } },
  stateDir: { [`${X}/cape-sync.json`]: { dir: true } },
  xclientFile: { [X]: 'a file' },
};
const SYNC = {
  none: {},
  prior: { [`${X}/cape-sync.json`]: j({ activeCapeId: 'c1', activeFilePath: '$JDIR\\capes\\b.png', title: 'Old', playerName: 'Alex', extra: 1 }) },
  priorMissing: { [`${X}/cape-sync.json`]: j({ activeCapeId: 'c1', activeFilePath: 'C:\\nope\\x.png', title: '', playerName: '' }) },
  priorNum: { [`${X}/cape-sync.json`]: j({ activeFilePath: 5, title: 0, playerName: 7, activeCapeId: false }) },
  nul: { [`${X}/cape-sync.json`]: 'null' },
  arr: { [`${X}/cape-sync.json`]: '[1,2]' },
  str: { [`${X}/cape-sync.json`]: '"ab"' },
  broken: { [`${X}/cape-sync.json`]: 'broken{' },
  saved: { [`${X}/cosmetics/active-cape.png`]: b64(PNG_B), [`${X}/cape-sync.json`]: j({ activeCapeId: 'c9', title: 'Saved', playerName: 'Notch' }) },
};
const REVIEW = {
  none: {},
  pending: { [`${X}/cape-review.json`]: j({ statusToken: 'old', status: 'pending', submittedHash: 'x' }) },
  approved: { [`${X}/cape-review.json`]: j({ statusToken: 'old', status: 'approved' }) },
  emptyStatus: { [`${X}/cape-review.json`]: j({ statusToken: 'old', status: '' }) },
};

const wear = (o = {}, auth = 'good', account = 'steve') => ({ op: 'wear', o: { uuid: UUID, filePath: file('a.png'), gameDir: '$DIR\\game', ...o }, auth: AUTHS[auth], account: ACCOUNTS[account] });
const clear = (o = {}, auth = 'good') => ({ op: 'clear', o: { uuid: UUID, gameDir: '$DIR\\game', ...o }, auth: AUTHS[auth] });
const state = { op: 'state' };
const heartbeat = (uuid = UUID) => ({ op: 'heartbeat', uuid });

async function setMode(url) {
  if (url) await new Promise((resolve) => require('http').get(url, (res) => res.resume().on('end', resolve)).on('error', resolve));
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

async function run(_m, [dir, modeUrl, steps, opts = {}]) {
  await setMode(modeUrl);
  const H = process.env.XCLIENT_HOST_PROXY;
  process.env.XCLIENT_CAPE_API = `${H}/exorcism.site/xclient`;
  process.env.XCLIENT_PRESENCE_API = `${H}/exorcism.site/xclient/presence`;
  if (opts.envKey != null) process.env.XCLIENT_CAPE_UPLOAD_KEY = opts.envKey;
  else delete process.env.XCLIENT_CAPE_UPLOAD_KEY;
  const mods = ['capeSync.cjs', 'capeReview.cjs', 'privacy.cjs'].map((f) => path.join(ROOT, 'electron', f));
  const authFile = path.join(ROOT, 'electron', 'auth.cjs');
  let answer;
  let account;
  const stub = (v) => {
    if (v && typeof v === 'object' && '$throw' in v) throw new Error(v.$throw);
    if (v === undefined || v === '$undefined') return undefined;
    return JSON.parse(JSON.stringify(v));
  };
  require.cache[authFile] = {
    id: authFile,
    filename: authFile,
    loaded: true,
    exports: { getLaunchAuth: async () => stub(answer), getAccountInfo: () => stub(account) },
  };
  for (const f of mods) delete require.cache[f];
  const m = require(mods[0]);
  const app = { getPath: () => path.join(dir, 'appdata') };
  const realNow = Date.now;
  const realRandom = crypto.randomBytes;
  const realRes = process.resourcesPath;
  Date.now = () => opts.now ?? NOW;
  crypto.randomBytes = (n) => Buffer.alloc(n, 0xab);
  process.resourcesPath = path.join(dir, 'res');
  const out = [];
  try {
    for (const s of steps) {
      answer = s.auth;
      account = s.account;
      try {
        out.push(await step(m, app, s));
      } catch (err) {
        out.push({ threw: err instanceof Error ? err.message : String(err) });
      }
    }
  } finally {
    m.stopPresenceHeartbeat();
    Date.now = realNow;
    crypto.randomBytes = realRandom;
    process.resourcesPath = realRes;
    delete require.cache[authFile];
    for (const f of mods) delete require.cache[f];
  }
  return out;
}

async function step(m, app, s) {
  switch (s.op) {
    case 'wear':
      return m.wearCustomCape(app, s.o);
    case 'clear':
      return m.clearCustomCape(app, s.o);
    case 'republish':
      return m.republishActiveCape(app, s.uuid, s.gameDir, s.playerName);
    case 'state':
      return m.getCapeSyncState(app);
    case 'heartbeat':
      return m.heartbeatPresence(app, s.uuid);
    case 'start': {
      const logs = [];
      m.startPresenceHeartbeat(app, s.uuid, (line, level) => logs.push([line, level]));
      const until = realTime() + 800;
      while (!logs.length && realTime() < until) await sleep(20);
      return logs;
    }
    case 'stop':
      m.stopPresenceHeartbeat(s.app ? app : undefined, s.uuid);
      await sleep(300);
      return null;
    case 'writeLocal':
      return m.writeLocalCapeProviderFiles(s.gameDir, s.uuid, Buffer.from(s.png || '', 'hex'), s.playerName);
    case 'clearLocal':
      return m.clearLocalCapeProviderFiles(s.gameDir);
    case 'clearCache':
      return m.clearCapeProviderTextureCache(s.gameDir);
    case 'essential':
      return m.setEssentialCosmeticsDisabled(s.gameDir, s.disabled);
    case 'clearPublished':
      return m.clearPublishedCape(app, s.uuid);
    case 'ensureKey':
      return m.ensureUploadKey(app, s.key);
    case 'pure':
      return [m.normalizeUuid(s.v), m.formatUuid(s.v), m.publicCapeUrl(s.v), m.publicPresenceUrl(s.v), m.capeProviderUriTemplate()];
    default:
      throw new Error(`unknown op ${s.op}`);
  }
}
// Date.now is frozen during a run; waits use the real clock.
const realTime = () => Number(process.hrtime.bigint() / 1_000_000n);

module.exports = {
  name: 'capeSync',
  module: 'capeSync.cjs',
  mock: { __hosts: hosts, __raw: raw },
  node: { run },
  // clearPresence doesn't wait for the site before its Supabase DELETE.
  unorderedRequests: true,
  // A worn cape is re-encoded after baking its elytra, and Node's zlib (Chromium's fork)
  // compresses differently from Rust's: the PNG's bytes, its hash and so the signature differ.
  // Uploads compare by pixels instead, and each signature must be valid for the PNG it came
  // with. The saved hash is blanked (it is the uploaded PNG's, which is checked here).
  normalizeRequest(line) {
    const at = line.indexOf(' body={');
    if (at < 0 || !line.includes('"png":"')) return line;
    const body = JSON.parse(line.slice(at + 6));
    const png = Buffer.from(body.png, 'base64');
    const hash = crypto.createHash('sha256').update(png).digest('hex');
    const message = `xclient-cape-v1\n${body.serverId}\n${body.uuid}\n${hash}`;
    let sig;
    try {
      sig = crypto.verify('sha256', Buffer.from(message), body.certificate.publicKey, Buffer.from(body.signature, 'base64')) ? 'valid' : 'INVALID';
    } catch (err) {
      sig = `unverifiable: ${err.message}`;
    }
    return `${line.slice(0, at)} body=${JSON.stringify({ ...body, png: summarize(png), signature: sig })}`;
  },
  normalizeText: (s) => s.replace(/(submittedHash\\*"\s*:\s*\\*")[0-9a-f]{64}/g, '$1<sha256 of the uploaded png>'),
  cases(r, count) {
    const out = [];
    const add = (m, steps, fixture = {}, opts) => out.push({ fn: 'run', args: ['$DIR', m, steps, ...(opts ? [opts] : [])], fixture: { ...CAPES, ...fixture } });

    // Pure helpers over odd UUIDs (and a missing one).
    add(mode(), [...UUIDS.map((v) => ({ op: 'pure', v })), { op: 'pure' }]);
    // Every cape file.
    for (const f of FILES) add(mode(), [wear({ filePath: file(f), title: f }), state], GAME.caches);
    add(mode(), [wear({ filePath: 5 }), wear({ filePath: '' }), wear({ filePath: null }), wear({ uuid: '' }), wear({ uuid: 'xyz' }), wear({ uuid: 42 })]);
    // Player names: given, or from the account when not.
    for (const p of ['Steve', '  Steve  ', 'ab', 'abc', 'x'.repeat(16), 'x'.repeat(17), 'bad name', 'Ünï_name', 7, '', null]) add(mode(), [wear({ playerName: p }), state]);
    for (const a of Object.keys(ACCOUNTS)) add(mode(), [wear({}, 'good', a), state]);
    // Titles and cape ids.
    for (const t of [undefined, 'Red', '', 0, ['a', 'b'], { x: 1 }, 'quote “x”', 12.5]) add(mode(), [wear({ title: t, capeId: t }), state]);
    // Review answers and sign-in answers.
    for (const k of KEYS.sub) add(mode({ sub: k }), [wear(), wear({ filePath: file('b.png') }), state]);
    for (const k of KEYS.ch) add(mode({ ch: k }), [wear(), state]);
    for (const k of KEYS.cert) add(mode({ cert: k }), [wear()]);
    for (const a of Object.keys(AUTHS)) add(mode(), [wear({}, a), clear({}, a), state], REVIEW.pending);
    // Game folders and app data in every shape.
    for (const g of Object.values(GAME)) add(mode(), [wear(), state, clear(), state], g);
    for (const g of Object.values(APP)) add(mode(), [wear(), state, clear(), state], g);
    add(mode(), [wear({ gameDir: undefined }), state, clear({ gameDir: '' }), state]);
    for (const e of Object.values(ESSENTIAL)) {
      add(mode(), [wear(), clear(), wear()], e);
      add(mode(), [
        { op: 'essential', gameDir: '$DIR\\game', disabled: true },
        { op: 'essential', gameDir: '$DIR\\game', disabled: false },
        { op: 'essential', gameDir: '$DIR\\nope', disabled: true },
      ], e);
    }
    // Saved state: get, clear, republish.
    for (const st of Object.values(SYNC)) {
      add(mode(), [state, { op: 'republish', uuid: UUID, gameDir: '$DIR\\game' }, state], st);
      add(mode(), [{ op: 'republish', uuid: UUID2, playerName: 'Alex', account: ACCOUNTS.steve }, clear({ uuid: UUID2 }), state], st);
      add(mode(), [{ op: 'republish', uuid: '', gameDir: '$DIR\\game' }], st);
    }
    add(mode(), [{ op: 'republish', uuid: UUID }], APP.activeDir);
    // Withdrawing on clear.
    for (const rv of Object.values(REVIEW)) {
      for (const k of KEYS.wd) add(mode({ wd: k }), [clear(), { op: 'clearPublished', uuid: UUID, auth: AUTHS.good }, state], rv);
      add(mode(), [{ op: 'clearPublished', uuid: 'bad', auth: AUTHS.good }, clear({ uuid: 'nope' }), clear({ uuid: undefined })], rv);
    }
    // Cape Provider's files directly.
    const hex = PNG_A.toString('hex');
    for (const g of Object.values(GAME)) {
      add(mode(), [
        { op: 'writeLocal', gameDir: '$DIR\\game', uuid: UUID, png: hex, playerName: 'Steve' },
        { op: 'writeLocal', gameDir: '$DIR\\game', uuid: 'bad', png: hex },
        { op: 'writeLocal', gameDir: '', uuid: UUID, png: hex },
        { op: 'writeLocal', gameDir: '$DIR\\game2', uuid: UUID2, png: '', playerName: ' x_y_z ' },
        { op: 'clearCache', gameDir: '$DIR\\game' },
        { op: 'clearLocal', gameDir: '$DIR\\game' },
        { op: 'clearLocal', gameDir: '' },
      ], g);
    }
    // Upload key: written once, never replaced.
    for (const ap of [APP.none, APP.xclientFile, UPLOAD.file, { [`${X}/cape-upload.key`]: { dir: true } }]) {
      add(mode(), [{ op: 'ensureKey', key: '  k1  ' }, { op: 'ensureKey', key: 'k2' }, { op: 'ensureKey', key: '' }], ap);
    }
    // Presence: privacy, both servers' answers, both keys.
    for (const p of Object.values(PRIV)) add(mode(), [heartbeat(), heartbeat('bad')], { ...p, ...UPLOAD.file });
    for (const k of KEYS.site) for (const sb of ['ok', 'e400', 'reset']) add(mode({ site: k, sb }), [heartbeat()], { ...PRIV_ON, ...UPLOAD.file });
    for (const k of KEYS.sb) for (const site of ['ok', 'e500']) add(mode({ site, sb: k }), [heartbeat()], { ...PRIV_ON, ...UPLOAD.file });
    // .xclient as a file: no privacy.json can turn presence on, but clearing still runs.
    add(mode({ site: 'e500' }), [{ op: 'stop', app: true, uuid: UUID }], UPLOAD.shippedNoCopy);
    for (const u of Object.values(UPLOAD)) {
      if (u === UPLOAD.shippedNoCopy) continue;
      add(mode({ site: 'e500' }), [heartbeat(), heartbeat()], { ...PRIV_ON, ...u });
      add(mode({ site: 'e500' }), [heartbeat()], { ...PRIV_ON, ...u }, { envKey: 'envk' });
    }
    add(mode({ site: 'e500' }), [heartbeat()], { ...PRIV_ON, ...UPLOAD.file }, { envKey: '' });
    for (const ik of Object.values(INSTALL)) add(mode(), [heartbeat(), heartbeat(UUID2)], { ...PRIV_ON, ...ik });
    // The heartbeat timer: first result logged once; stopping clears the presence.
    add(mode(), [{ op: 'start', uuid: UUID }, { op: 'stop', app: true, uuid: UUID }], { ...PRIV_ON, ...UPLOAD.file });
    add(mode({ site: 'e500' }), [{ op: 'start', uuid: UUID }, { op: 'start', uuid: UUID2 }, { op: 'stop' }], { ...PRIV_ON, ...UPLOAD.file });
    add(mode({ site: 'reset' }), [{ op: 'start', uuid: UUID }, { op: 'stop', app: true, uuid: 'bad' }], PRIV_ON);
    add(mode({ site: 'e404', sb: 'e400' }), [{ op: 'start', uuid: UUID }, { op: 'stop', app: true, uuid: UUID }], { ...PRIV_ON, ...UPLOAD.shipped });
    add(mode(), [{ op: 'start', uuid: UUID }, { op: 'start', uuid: 'bad' }, { op: 'stop', app: true }], PRIV.off);
    add(mode({ site: 'loop', sb: 'loop' }), [{ op: 'stop', app: true, uuid: UUID }, state], { ...PRIV_ON, ...UPLOAD.file, ...INSTALL.none });

    // Random scripts.
    const n = Math.max(30, Math.floor(count / 3));
    const pools = [GAME, APP, SYNC, REVIEW, ESSENTIAL, UPLOAD, INSTALL, PRIV];
    for (let i = 0; i < n; i++) {
      const steps = [];
      const len = 1 + r.int(4);
      for (let k = 0; k < len; k++) {
        const uuid = r.chance(0.85) ? r.pick([UUID, UUID2]) : r.pick(UUIDS);
        const auth = r.chance(0.85) ? 'good' : r.pick(Object.keys(AUTHS));
        const op = r.pick(['wear', 'wear', 'wear', 'clear', 'republish', 'state', 'heartbeat', 'clearPublished', 'essential']);
        if (op === 'wear') {
          steps.push(wear({ uuid, filePath: file(r.pick(FILES)), title: r.pick([undefined, 'T', '']), playerName: r.pick([undefined, '', 'Steve', 'no!']), gameDir: r.pick(['$DIR\\game', undefined]) }, auth, r.pick(Object.keys(ACCOUNTS))));
        } else if (op === 'clear') steps.push(clear({ uuid, gameDir: r.pick(['$DIR\\game', undefined]) }, auth));
        else if (op === 'republish') steps.push({ op, uuid, gameDir: r.pick(['$DIR\\game', undefined]), playerName: r.pick([undefined, 'Alex']), auth: AUTHS[auth], account: ACCOUNTS[r.pick(Object.keys(ACCOUNTS))] });
        else if (op === 'heartbeat') steps.push(heartbeat(uuid));
        else if (op === 'clearPublished') steps.push({ op, uuid, auth: AUTHS[auth] });
        else if (op === 'essential') steps.push({ op, gameDir: '$DIR\\game', disabled: r.chance(0.5) });
        else steps.push(state);
      }
      const fixture = {};
      for (const pool of pools) if (r.chance(0.35)) Object.assign(fixture, r.pick(Object.values(pool)));
      // A file can't also be a folder holding another fixture's files: the folder wins.
      for (const k of Object.keys(fixture)) if (Object.keys(fixture).some((o) => o.startsWith(`${k}/`))) delete fixture[k];
      const m = mode({
        ch: r.chance(0.9) ? 'ok' : r.pick(KEYS.ch),
        sub: r.chance(0.6) ? 'ok' : r.pick(KEYS.sub),
        wd: r.pick(KEYS.wd),
        site: r.pick(KEYS.site),
        sb: r.pick(KEYS.sb),
      });
      add(m, steps, fixture, r.chance(0.1) ? { envKey: 'envk' } : undefined);
    }
    return out;
  },
};
