/**
 * capeReview.cjs vs xclient_core::cape_review: sending a cape for review on exorcism.site,
 * checking its status and withdrawing it, against a fake cape server and a fake Mojang
 * certificate service. Sign-in (auth.cjs, not ported) is a stub answering what the case says.
 *
 * Each case is a script of steps run on a fresh module (no cached certificate), so certificate
 * caching across steps shows in the request log. The saved state (cape-review.json) starts in
 * every shape: missing, earlier submissions, odd JSON values, broken files, folders in the way.
 *
 * Args are [dir, modeUrl, steps]. A mode "m.<challenge>~<cert>~<submit>~<status>~<withdraw>"
 * picks each fake endpoint's answer.
 */
const crypto = require('crypto');
const path = require('path');

const ROOT = path.resolve(__dirname, '..', '..', '..');
const NOW = 1_760_000_000_000; // 2025-10-09T08:53:20Z
const HEX = '0123456789abcdef0123456789abcdef01234567';

const { privateKey } = crypto.generateKeyPairSync('rsa', { modulusLength: 2048 });
const P8 = privateKey.export({ type: 'pkcs8', format: 'pem' });
const P1 = privateKey.export({ type: 'pkcs1', format: 'pem' });
const B8 = P8.split('\n').slice(1, -2).join('\n');
const B1 = P1.split('\n').slice(1, -2).join('\n');
const wrap = (label, b) => `-----BEGIN ${label}-----\n${b}\n-----END ${label}-----\n`;
const MOJANG_KEY = wrap('RSA PRIVATE KEY', B8);
const PUB = crypto.createPublicKey(privateKey).export({ type: 'spki', format: 'pem' });

const cert = (over = {}, pair = {}) =>
  JSON.stringify({
    keyPair: { privateKey: MOJANG_KEY, publicKey: PUB, ...pair },
    publicKeySignatureV2: 'c2lnbmF0dXJl',
    publicKeySignature: 'old',
    expiresAt: '2030-01-01T00:00:00.123456Z',
    refreshedAfter: '2029-12-31T00:00:00Z',
    ...over,
  });
const j = (v) => JSON.stringify(v);

const CHALLENGE = {
  ok: { body: j({ serverId: HEX }) },
  upper: { body: j({ serverId: HEX.toUpperCase() }) },
  created: { status: 201, body: j({ serverId: HEX }) },
  e299: { status: 299, body: j({ serverId: HEX }) },
  arr: { body: j({ serverId: [HEX] }) },
  arr2: { body: j({ serverId: [[HEX]] }) },
  short: { body: j({ serverId: HEX.slice(1) }) },
  long: { body: j({ serverId: HEX + 'a' }) },
  nl: { body: j({ serverId: HEX + '\n' }) },
  notHex: { body: j({ serverId: HEX.slice(1) + 'g' }) },
  num: { body: j({ serverId: 1234 }) },
  zero: { body: j({ serverId: 0, message: 'zero id' }) },
  missing: { body: '{}' },
  okMsg: { body: j({ serverId: 'bad', message: 'try later' }) },
  msg: { status: 503, body: j({ message: 'down for maintenance' }) },
  err: { status: 500, body: j({ error: 'boom' }) },
  msgErr: { status: 500, body: j({ message: '', error: 'second' }) },
  msgObj: { status: 500, body: j({ message: { a: 1 } }) },
  msgArr: { status: 500, body: j({ message: ['x', null, 'y'] }) },
  msgNum: { status: 500, body: j({ message: 42 }) },
  goodButFail: { status: 400, body: j({ serverId: HEX }) },
  notJson: { body: 'nope' },
  e404: { status: 404, body: '<html>404</html>' },
  bom: { body: '﻿' + j({ serverId: HEX }) },
  bom2: { body: '﻿﻿' + j({ serverId: HEX }) },
  nullBody: { body: 'null' },
  str: { body: j(HEX) },
  arrBody: { body: j([HEX]) },
  empty: { body: '' },
  noloc: { status: 302, body: j({ serverId: HEX }) },
  r307: { status: 307, headers: { Location: '$HOST/exorcism.site/xclient/landed' }, body: '' },
};
const CERT = {
  ok: { body: cert() },
  p8: { body: cert({}, { privateKey: P8 }) },
  p1: { body: cert({}, { privateKey: P1 }) },
  crlf: { body: cert({}, { privateKey: P8.replace(/\n/g, '\r\n') }) },
  lead: { body: cert({}, { privateKey: 'junk line\n' + P8 }) },
  spaces: { body: cert({}, { privateKey: wrap('PRIVATE KEY', B8.replace(/\n/g, '\n  ')) }) },
  noTrail: { body: cert({}, { privateKey: P8.trimEnd() }) },
  oneLine: { body: cert({}, { privateKey: `-----BEGIN PRIVATE KEY-----${B8.replace(/\n/g, '')}-----END PRIVATE KEY-----` }) },
  ws: { body: cert({}, { privateKey: '  ' + P8 }) },
  mixed: { body: cert({}, { privateKey: `-----BEGIN PRIVATE KEY-----\n${B8}\n-----END RSA PRIVATE KEY-----\n` }) },
  p1AsP8: { body: cert({}, { privateKey: wrap('PRIVATE KEY', B1) }) },
  badB64: { body: cert({}, { privateKey: wrap('PRIVATE KEY', 'AAAA') }) },
  pub: { body: cert({}, { privateKey: PUB }) },
  garbage: { body: cert({}, { privateKey: 'hello' }) },
  keyNum: { body: cert({}, { privateKey: 5 }) },
  keyFloat: { body: cert({}, { privateKey: 1.5 }) },
  keyTrue: { body: cert({}, { privateKey: true }) },
  noPriv: { body: cert({}, { privateKey: '' }) },
  noPub: { body: cert({}, { publicKey: null }) },
  pubObj: { body: cert({}, { publicKey: { k: 1 } }) },
  noSig: { body: cert({ publicKeySignatureV2: '' }) },
  sigNum: { body: cert({ publicKeySignatureV2: 7 }) },
  pairNull: { body: j({ keyPair: null, publicKeySignatureV2: 'x' }) },
  e401: { status: 401, body: cert() },
  notJson: { body: 'nope' },
  nullBody: { body: 'null' },
  bom: { body: '﻿' + cert() },
  // expiresAt, against NOW + 10 minutes = 2025-10-09T09:03:20Z
  expSoon: { body: cert({ expiresAt: '2025-10-09T09:00:00Z' }) },
  expEdge: { body: cert({ expiresAt: '2025-10-09T09:03:20Z' }) },
  expEdge1: { body: cert({ expiresAt: '2025-10-09T09:03:20.001Z' }) },
  expFrac: { body: cert({ expiresAt: '2025-10-09T09:03:20.0009999Z' }) },
  expLater: { body: cert({ expiresAt: '2025-10-09T09:10:00Z' }) },
  expLocal: { body: cert({ expiresAt: '2025-10-09T12:00:00' }) },
  expLocalPast: { body: cert({ expiresAt: '2025-10-09T00:00:00' }) },
  expDate: { body: cert({ expiresAt: '2025-10-10' }) },
  expDateToday: { body: cert({ expiresAt: '2025-10-09' }) },
  expMonth: { body: cert({ expiresAt: '2025-11' }) },
  expYear: { body: cert({ expiresAt: '2026' }) },
  expOffset: { body: cert({ expiresAt: '2025-10-09T10:00:00+01:00' }) },
  expOffsetNeg: { body: cert({ expiresAt: '2025-10-09T08:00:00-02:00' }) },
  expLower: { body: cert({ expiresAt: '2025-10-09t09:10:00z' }) },
  expSpace: { body: cert({ expiresAt: '2025-10-09 09:10:00Z' }) },
  exp24: { body: cert({ expiresAt: '2025-10-08T24:00:00Z' }) },
  expFeb30: { body: cert({ expiresAt: '2026-02-30T00:00:00Z' }) },
  expMonth13: { body: cert({ expiresAt: '2026-13-01T00:00:00Z' }) },
  expMin60: { body: cert({ expiresAt: '2026-01-01T00:60:00Z' }) },
  expBigYear: { body: cert({ expiresAt: '+002026-01-01T00:00:00Z' }) },
  expDot: { body: cert({ expiresAt: '2026-01-01T00:00:00.Z' }) },
  expWord: { body: cert({ expiresAt: 'soon' }) },
  expEmpty: { body: cert({ expiresAt: '' }) },
  expNull: { body: cert({ expiresAt: null }) },
  expObj: { body: cert({ expiresAt: {} }) },
  expMissing: { body: cert({ expiresAt: undefined }) },
  // Midnight as a date alone (UTC) and as a local date-time; MID_NOW sits between the two.
  expMid: { body: cert({ expiresAt: '2025-10-10' }) },
  expMidLocal: { body: cert({ expiresAt: '2025-10-10T00:00:00' }) },
};
const SUBMIT = {
  ok: { body: j({ statusToken: 'tok/+ =é?&', submissionId: 's1', status: 'pending' }) },
  approved: { status: 201, body: j({ statusToken: 't2', submissionId: 7, status: 'approved' }) },
  noStatus: { body: j({ statusToken: 't3' }) },
  weird: { body: j({ statusToken: 5, submissionId: 0, status: { a: 1 }, reason: 'ignored' }) },
  tokArr: { body: j({ statusToken: ['a b', 'c'], status: '' }) },
  tokFalse: { body: j({ statusToken: false, status: 'pending' }) },
  noTok: { body: j({ status: 'pending' }) },
  big: { body: '{"statusToken":"t4","submissionId":1e21,"status":12.50}' },
  msg: { status: 400, body: j({ message: 'too big' }) },
  err: { status: 413, body: j({ error: 'payload too large' }) },
  msgObj: { status: 400, body: j({ message: { why: 'x' } }) },
  okFail: { status: 409, body: j({ statusToken: 't5', message: 'already' }) },
  notJson: { status: 500, body: 'gateway' },
  nullBody: { body: 'null' },
  e500: { status: 500, body: '' },
};
const STATUS = {
  pending: { body: j({ status: 'pending' }) },
  approved: { body: j({ status: 'approved', reason: null, updatedAt: 1_759_000_000_000 }) },
  denied: { body: j({ status: 'denied', reason: 'not allowed' }) },
  revoked: { body: j({ status: 'revoked', reason: '', updatedAt: 'yesterday' }) },
  statusNum: { body: j({ status: 1, reason: 0, updatedAt: 0 }) },
  statusObj: { body: j({ status: { s: 'x' }, reason: ['r'] }) },
  noStatus: { body: j({ reason: 'x' }) },
  emptyStatus: { body: j({ status: '' }) },
  msg: { status: 404, body: j({ message: 'unknown token' }) },
  err: { status: 410, body: j({ error: 'gone' }) },
  failOk: { status: 500, body: j({ status: 'approved' }) },
  notJson: { body: 'nope' },
  bom: { body: '﻿' + j({ status: 'approved' }) },
};
const WITHDRAW = {
  ok: { body: '{}' },
  okNull: { body: 'null' },
  okText: { status: 204, body: '' },
  msg: { status: 403, body: j({ message: 'not yours' }) },
  err: { status: 400, body: j({ error: 'bad proof' }) },
  msgNum: { status: 400, body: j({ message: 0, error: 0 }) },
  notJson: { status: 500, body: 'x' },
};
// Redirects and resets, the same for every endpoint.
const SPECIAL = ['reset', 'loop', 'moved'];
// A clock 10 minutes before halfway between UTC and local midnight, so reading a date alone as
// local time (or a local date-time as UTC) changes whether the certificate is still fresh.
// It can't tell them apart on a machine set to UTC.
const MID_NOW = (Date.parse('2025-10-10') + Date.parse('2025-10-10T00:00:00')) / 2 - 600_000;

const BASE = 'exorcism.site/xclient';
const ENDPOINTS = [
  ['ch', `${BASE}/api/capes/challenge`, CHALLENGE],
  ['cert', 'api.minecraftservices.com/player/certificates', CERT],
  ['sub', `${BASE}/api/capes/submit`, SUBMIT],
  ['st', `${BASE}/api/capes/status`, STATUS],
  ['wd', `${BASE}/api/capes/withdraw`, WITHDRAW],
];
const raw = {};
const names = ENDPOINTS.map(([prefix, , table]) => {
  for (const [k, v] of Object.entries(table)) raw[`${prefix}-${k}`] = v;
  return [...Object.keys(table), ...SPECIAL];
});
// A redirect elsewhere: POSTs turn into a GET of /landed, which answers for every endpoint.
raw.landed = { body: j({ serverId: HEX, statusToken: 'landedTok', status: 'landed' }) };
const hosts = { [`${BASE}/landed`]: 'raw:landed' };
ENDPOINTS.forEach(([prefix, key], idx) => {
  hosts[key] = new Proxy(
    {},
    {
      get(_, mode) {
        if (typeof mode !== 'string' || !mode.startsWith('m.')) return undefined;
        const name = mode.slice(2).split('~')[idx];
        if (name === 'reset') return 'reset';
        if (name === 'loop') return `redirect:$HOST/${key}`;
        if (name === 'moved') return `redirect:$HOST/${BASE}/landed`;
        return `raw:${prefix}-${name}`;
      },
    },
  );
});

const mode = (ch = 'ok', ce = 'ok', sub = 'ok', st = 'pending', wd = 'ok') => `$HOST/mode/m.${ch}~${ce}~${sub}~${st}~${wd}`;

const GOOD = { ok: true, auth: { access_token: 'tok123', uuid: '0123ABCD-4567-89ab-CDEF-0123456789ab', name: 'Steve' } };
const OTHER = { ok: true, auth: { access_token: 'tok456', uuid: 'ffffffff-0000-0000-0000-000000000001', name: 'Alex' } };
const AUTHS = {
  good: GOOD,
  other: OTHER,
  uuidNum: { ok: true, auth: { ...GOOD.auth, uuid: 12345 } },
  uuidArr: { ok: true, auth: { ...GOOD.auth, uuid: ['a-b', 'c'] } },
  nameNum: { ok: true, auth: { ...GOOD.auth, name: 7 } },
  sigma: { ok: true, auth: { ...GOOD.auth, uuid: 'ΑΣ-ΒΣ Σ' } },
  okStr: { ok: 'yes', auth: GOOD.auth, extra: 1 },
  notOk: { ok: false, message: 'Session expired' },
  notOkAuth: { ok: false, auth: GOOD.auth },
  msgObj: { ok: false, message: { a: 1 } },
  msgArr: { ok: false, message: ['a', 'b'] },
  noMsg: { ok: false },
  noToken: { ok: true, auth: { ...GOOD.auth, access_token: '' } },
  noUuid: { ok: true, auth: { ...GOOD.auth, uuid: 0 } },
  noName: { ok: true, auth: { access_token: 'a', uuid: 'b' } },
  authStr: { ok: true, auth: 'token' },
  nul: null,
  undef: '$undefined',
  str: 'yes',
  throws: { $throw: 'auth boom' },
  throwsObj: { $throw: { a: 1 } },
};

const PNG_A = Buffer.from('89504e470d0a1a0a' + 'aa'.repeat(40), 'hex');
const PNG_B = Buffer.from('89504e470d0a1a0a' + 'bb'.repeat(33), 'hex');
const hashA = crypto.createHash('sha256').update(PNG_A).digest('hex');
const submit = (png = PNG_A, auth = 'good') => ({ op: 'submit', png: png.toString('hex'), auth: AUTHS[auth] });
const withdraw = (auth = 'good') => ({ op: 'withdraw', auth: AUTHS[auth] });
const status = { op: 'status' };
const state = { op: 'state' };

const FILE = 'appdata/.xclient/cape-review.json';
const prior = (over = {}) => ({ [FILE]: j({ submittedHash: hashA, statusToken: 'oldTok', submissionId: 'x', status: 'pending', reason: null, submittedAt: 1, updatedAt: 2, uuid: 'u', ...over }) });
const STATES = {
  none: {},
  pending: prior(),
  denied: prior({ status: 'denied', reason: 'nope' }),
  revoked: prior({ status: 'revoked' }),
  approved: prior({ status: 'approved' }),
  statusEmpty: prior({ status: '', reason: 'r' }),
  statusZero: prior({ status: 0 }),
  statusObj: prior({ status: {} }),
  statusDeniedUpper: prior({ status: 'Denied' }),
  tokEmpty: prior({ statusToken: '' }),
  tokZero: prior({ statusToken: 0 }),
  tokNum: prior({ statusToken: 12.5 }),
  tokArr: prior({ statusToken: ['a b', null, 'c/d'] }),
  tokObj: prior({ statusToken: { t: 1 } }),
  tokUnicode: prior({ statusToken: 'ü😀 &=#' }),
  hashUpper: prior({ submittedHash: hashA.toUpperCase() }),
  hashOther: prior({ submittedHash: 'abc' }),
  noHash: prior({ submittedHash: null }),
  corrupt: { [FILE]: '{bad' },
  nullFile: { [FILE]: 'null' },
  zero: { [FILE]: '0' },
  falseFile: { [FILE]: 'false' },
  emptyStr: { [FILE]: '""' },
  str: { [FILE]: '"abc"' },
  num: { [FILE]: '42' },
  trueFile: { [FILE]: 'true' },
  arr: { [FILE]: '[1,"two",null]' },
  emptyFile: { [FILE]: '' },
  bom: { [FILE]: '﻿' + j({ status: 'approved', statusToken: 't' }) },
  proto: { [FILE]: '{"__proto__":{"x":1},"status":"approved","statusToken":"t"}' },
  intKeys: { [FILE]: '{"2":"b","status":"pending","1":"a","statusToken":"t","10":"c","01":"d"}' },
  numbers: { [FILE]: '{"submittedAt":1.5e21,"updatedAt":-0,"x":1e-7,"y":0.1,"z":100,"statusToken":"t","status":"approved"}' },
  dup: { [FILE]: '{"status":"denied","statusToken":"t","status":"approved"}' },
  nested: { [FILE]: j({ status: 'approved', statusToken: 't', extra: { a: [1, { b: 'ü\n"' }], c: '' } }) },
  ctrl: { [FILE]: j({ status: 'a\u0001\u007f ', statusToken: 't' }) },
  badUtf8: { [FILE]: { bytes: Buffer.concat([Buffer.from('{"status":"'), Buffer.from([0xc3, 0x28, 0xff]), Buffer.from('","statusToken":"t"}')]).toString('base64') } },
  dirInWay: { [`${FILE}/`]: { dir: true } },
  fileInWay: { 'appdata/.xclient': 'a file' },
  appdataFile: { appdata: 'a file' },
};

const SCRIPTS = [
  [state],
  [submit()],
  [submit(), submit()],
  [submit(), status, state],
  [submit(), withdraw(), state],
  [status],
  [status, state],
  [withdraw(), state],
  [submit(), submit(PNG_B)],
  [withdraw(), withdraw('other')],
  [submit(PNG_B), status, status, withdraw(), submit(PNG_B)],
  [submit(Buffer.alloc(0))],
];

async function setMode(url) {
  if (url) await new Promise((resolve) => require('http').get(url, (res) => res.resume().on('end', resolve)).on('error', resolve));
}

async function run(_m, [dir, modeUrl, steps, now = NOW]) {
  await setMode(modeUrl);
  process.env.XCLIENT_CAPE_API = `${process.env.XCLIENT_HOST_PROXY}/exorcism.site/xclient`;
  const file = path.join(ROOT, 'electron', 'capeReview.cjs');
  const authFile = path.join(ROOT, 'electron', 'auth.cjs');
  let answer;
  const getLaunchAuth = async () => {
    if (answer && typeof answer === 'object' && '$throw' in answer) throw new Error(answer.$throw);
    if (answer === undefined || answer === '$undefined') return undefined;
    return JSON.parse(JSON.stringify(answer));
  };
  require.cache[authFile] = { id: authFile, filename: authFile, loaded: true, exports: { getLaunchAuth } };
  delete require.cache[file];
  const m = require(file);
  const app = { getPath: () => path.join(dir, 'appdata') };
  const realNow = Date.now;
  Date.now = () => now;
  const out = [];
  try {
    for (const s of steps) {
      answer = s.auth;
      if (s.op === 'submit') out.push(await m.submitForReview(app, Buffer.from(s.png, 'hex')));
      else if (s.op === 'status') out.push(await m.refreshStatus(app));
      else if (s.op === 'withdraw') out.push(await m.withdraw(app));
      else if (s.op === 'state') out.push(m.reviewState(app));
      else if (s.op === 'template') out.push(m.capeProviderUriTemplate());
    }
  } finally {
    Date.now = realNow;
    delete require.cache[authFile];
    delete require.cache[file];
  }
  return out;
}

module.exports = {
  name: 'capeReview',
  module: 'capeReview.cjs',
  mock: { __hosts: hosts, __raw: raw },
  node: { run },
  cases(rng, count) {
    const out = [];
    const add = (m, steps, fixture = {}) => out.push({ fn: 'run', args: ['$DIR', m, steps], fixture: { ...fixture } });
    const pickKey = (t) => rng.pick([...Object.keys(t), ...SPECIAL]);

    add(mode(), [{ op: 'template' }, state]);
    for (const k of ['expMid', 'expMidLocal', 'expDate', 'expLocal', 'expOffset', 'ok']) {
      out.push({ fn: 'run', args: ['$DIR', mode('ok', k), [submit(), withdraw(), submit(PNG_B)], MID_NOW], fixture: {} });
    }
    // Every answer of every endpoint, the others answering well.
    for (const k of names[0]) add(mode(k), [submit(), state]);
    for (const k of names[1]) add(mode('ok', k), [submit(), withdraw()]);
    for (const k of names[2]) add(mode('ok', 'ok', k), [submit(), state, status]);
    for (const k of names[3]) add(mode('ok', 'ok', 'ok', k), [status, state, status], STATES.pending);
    for (const k of names[4]) add(mode('ok', 'ok', 'ok', 'pending', k), [withdraw(), state], STATES.approved);
    // Every sign-in answer, for a submit and a withdraw.
    for (const a of Object.keys(AUTHS)) {
      add(mode(), [submit(PNG_A, a), state]);
      add(mode(), [withdraw(a), submit(PNG_B, a)], STATES.pending);
    }
    // Every starting state, through the main paths.
    for (const st of Object.values(STATES)) {
      add(mode(), [state, submit(), state], st);
      add(mode('ok', 'ok', 'ok', 'approved'), [status, state], st);
      add(mode(), [withdraw(), state], st);
    }
    for (const sc of SCRIPTS) add(mode(), sc, STATES.pending);

    // Random everything.
    const n = Math.max(30, Math.floor(count / 2));
    const stateList = Object.values(STATES);
    const authKeys = Object.keys(AUTHS);
    for (let i = 0; i < n; i++) {
      const steps = [];
      const len = 1 + rng.int(4);
      for (let s = 0; s < len; s++) {
        const auth = rng.chance(0.8) ? rng.pick(['good', 'other']) : rng.pick(authKeys);
        const op = rng.pick(['submit', 'submit', 'status', 'withdraw', 'state']);
        if (op === 'submit') steps.push(submit(rng.chance(0.6) ? PNG_A : PNG_B, auth));
        else if (op === 'withdraw') steps.push(withdraw(auth));
        else steps.push(op === 'status' ? status : state);
      }
      const m = rng.chance(0.6)
        ? mode(rng.chance(0.8) ? 'ok' : pickKey(CHALLENGE), rng.chance(0.6) ? 'ok' : pickKey(CERT), pickKey(SUBMIT), pickKey(STATUS), pickKey(WITHDRAW))
        : mode('ok', pickKey(CERT));
      add(m, steps, rng.chance(0.7) ? rng.pick(stateList) : {});
    }
    return out;
  },
};
