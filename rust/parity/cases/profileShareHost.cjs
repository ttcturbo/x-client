/**
 * profileShareHost.cjs vs xclient_core::profile_share: publishing a profile to paste.rs (and
 * pastes.dev when that fails) and fetching one back, against fake paste services that answer
 * with every shape seen or imaginable: ids as text, links, Location headers, JSON with key/id
 * of any type, redirects (followed, looping, missing), resets, BOMs, broken UTF-8, and share
 * texts that are or aren't X Client profiles by JSON.parse's rules.
 *
 * Args are [modeUrl, payload?]: the mode picks what each fake service answers for the call.
 * The request log (paths, user agents, POST bodies) must match too.
 */
const RS = 'paste.rs';
const DEV = 'api.pastes.dev';
const ID = 'abc123';

const pack = (extra = {}) => JSON.stringify({ app: 'x-client', v: 1, profile: { name: 'P' }, items: [], ...extra });

/** What paste.rs answers to a publish (POST https://paste.rs). */
const RS_PUBLISH = {
  plain: { body: 'Ab_9-z' },
  link: { status: 201, body: 'https://paste.rs/Xy9k\n' },
  ext: { status: 201, body: 'https://paste.rs/AbCd.TXT' },
  query: { body: 'https://paste.rs/AbCd?x=1' },
  short: { body: 'ab' },
  long: { body: 'a'.repeat(17) },
  empty: { body: '' },
  html: { body: '<html>nope</html>' },
  bom: { body: '\ufeffbomid' },
  nel: { body: '\u0085abcd' },
  nbsp: { body: '\u00a0abcd\u3000' },
  badutf8: { body: Buffer.from([0x61, 0x62, 0xff, 0x63, 0x64]) },
  e500: { status: 500, body: 'oops' },
  e404: { status: 404, body: 'abcd' },
  e206: { status: 206, body: 'partial1' },
  noloc: { status: 302, body: 'abcd' },
};
/** What pastes.dev answers to a publish (POST https://api.pastes.dev/post). */
const DEV_PUBLISH = {
  locPath: { status: 201, headers: { Location: '/devkey1' }, body: '{"key":"other1"}' },
  locUrl: { status: 201, headers: { Location: 'https://pastes.dev/devkey2.json' }, body: '' },
  locBad: { status: 201, headers: { Location: '/x' }, body: '{"key":"fromjson"}' },
  key: { body: '{"key":"k3y_abc"}' },
  id: { body: '{"id":"id-abc"}' },
  keyEmpty: { body: '{"key":"","id":"idwins"}' },
  keyZero: { body: '{"key":0,"id":"zeroid"}' },
  keyNum: { body: '{"key":123456}' },
  keyBig: { body: '{"key":1e21}' },
  keyFloat: { body: '{"key":12345.0}' },
  keyTrue: { body: '{"key":true}' },
  keyArr: { body: '{"key":["arrkey"]}' },
  keyArr2: { body: '{"key":[["a"],null,"b"]}' },
  keyObj: { body: '{"key":{"id":"nested"}}' },
  keyDup: { body: '{"key":"first1","key":"second"}' },
  keySur: { body: '{"key":"\\ud800/surr1"}' },
  keyDeep: { body: `{"key":${'['.repeat(4000)}"deep1"${']'.repeat(4000)}}` },
  keyDeepOk: { body: `{"key":${'['.repeat(50)}"deep2"${']'.repeat(50)}}` },
  nullText: { body: 'null' },
  nullPad: { body: ' null\n' },
  arr: { body: '["arr1"]' },
  str: { body: '"strkey"' },
  num: { body: '424242' },
  plain: { body: 'plainkey' },
  plainBad: { body: 'no way' },
  trailing: { body: '{"key":"tkey"} x' },
  bomJson: { body: '\ufeff{"key":"bomkey"}' },
  e500: { status: 500, body: '{}' },
  e299: { status: 299, body: '{"key":"edge299"}' },
};
/** paste.rs / pastes.dev answers to GET /<id>. */
const FETCH = {
  pack: { body: pack() },
  packFloat: { body: '{"app":"x-client","v":1.0e0,"profile":"p","items":[1]}' },
  packStrV: { body: pack({ v: '1' }) },
  packV2: { body: pack({ v: 2 }) },
  packApp: { body: pack({ app: 'X-Client' }) },
  packAppArr: { body: pack({ app: ['x-client'] }) },
  noProfile: { body: pack({ profile: '' }) },
  zeroProfile: { body: pack({ profile: 0 }) },
  negZero: { body: '{"app":"x-client","v":1,"profile":-0,"items":[]}' },
  nullProfile: { body: pack({ profile: null }) },
  emptyObjProfile: { body: pack({ profile: {} }) },
  itemsObj: { body: pack({ items: {} }) },
  itemsStr: { body: pack({ items: '[]' }) },
  dupApp: { body: '{"app":"nope","v":1,"profile":1,"items":[],"app":"x-client"}' },
  dupAppBad: { body: '{"app":"x-client","v":1,"profile":1,"items":[],"app":"nope"}' },
  surrogate: { body: '{"app":"x-client","v":1,"profile":"\\udc00","items":["\\ud83d\\ude00"]}' },
  deep: { body: `{"app":"x-client","v":1,"profile":1,"items":${'['.repeat(20000)}${']'.repeat(20000)}}` },
  ws: { body: ' \t\r\n' + pack() + '\n ' },
  nbspPad: { body: '\u00a0' + pack() },
  bom: { body: '\ufeff' + pack() },
  bom2: { body: '\ufeff\ufeff' + pack() },
  bom3: { body: '\ufeff\ufeff\ufeff' + pack() },
  halfBom: { body: Buffer.concat([Buffer.from([0xef, 0xbb]), Buffer.from(pack())]) },
  trailing: { body: pack() + 'x' },
  ctrl: { body: '{"app":"x-client\t","v":1,"profile":1,"items":[]}' },
  badEscape: { body: '{"app":"x\\qclient","v":1,"profile":1,"items":[]}' },
  hello: { body: 'hello' },
  blank: { body: '  \n ' },
  nbspOnly: { body: '\u00a0' },
  nel: { body: '\u0085' },
  empty: { body: '' },
  nullText: { body: 'null' },
  arr: { body: '[]' },
  badutf8: { body: Buffer.concat([Buffer.from('{"app":"x-client","v":1,"profile":"'), Buffer.from([0xc3, 0x28]), Buffer.from('","items":[]}')]) },
  e404: { status: 404, body: pack() },
  e500: { status: 500, body: '' },
  noloc: { status: 301, body: pack() },
};
// Redirects and resets, the same for every endpoint.
const SPECIAL = ['reset', 'loop', 'moved'];

const raw = {};
for (const [k, v] of Object.entries(RS_PUBLISH)) raw[`rsp-${k}`] = v;
for (const [k, v] of Object.entries(DEV_PUBLISH)) raw[`devp-${k}`] = v;
for (const [k, v] of Object.entries(FETCH)) raw[`get-${k}`] = v;

/** Mode "<rs>~<dev>" → each fake endpoint's answer. */
function target(prefix, name, loopPath) {
  if (name === 'reset') return 'reset';
  if (name === 'loop') return `redirect:$HOST/${loopPath}`;
  // A redirect elsewhere: publishes turn into a GET of /landed (which answers like "plain").
  if (name === 'moved') return `redirect:$HOST/${loopPath.split('/')[0]}/landed`;
  return `raw:${prefix}-${name}`;
}
const modes = [];
const rsPub = [...Object.keys(RS_PUBLISH), ...SPECIAL];
const devPub = [...Object.keys(DEV_PUBLISH), ...SPECIAL];
const gets = [...Object.keys(FETCH), ...SPECIAL];
for (const r of rsPub) for (const d of devPub) modes.push(`p.${r}~${d}`);
for (const r of gets) for (const d of gets) modes.push(`g.${r}~${d}`);
const hosts = { [`${RS}/`]: {}, [`${DEV}/post`]: {}, [`${RS}/${ID}`]: {}, [`${DEV}/${ID}`]: {} };
for (const m of modes) {
  const [r, d] = m.slice(2).split('~');
  if (m.startsWith('p.')) {
    hosts[`${RS}/`][m] = target('rsp', r, `${RS}/`);
    hosts[`${DEV}/post`][m] = target('devp', d, `${DEV}/post`);
  } else {
    hosts[`${RS}/${ID}`][m] = target('get', r, `${RS}/${ID}`);
    hosts[`${DEV}/${ID}`][m] = target('get', d, `${DEV}/${ID}`);
  }
}
hosts[`${RS}/landed`] = 'raw:landed';
hosts[`${DEV}/landed`] = 'raw:landed-dev';
raw.landed = { body: 'landed1' };
raw['landed-dev'] = { headers: { Location: '/landed2' }, body: pack() };

async function setMode(url) {
  if (url) await new Promise((resolve) => require('http').get(url, (res) => res.resume().on('end', resolve)).on('error', resolve));
}
const withMode = (fn) => async (m, [mode, ...rest]) => {
  await setMode(mode);
  return m[fn](...rest);
};

const BODIES = [
  'hello',
  pack(),
  '',
  '   ',
  '\u00a0\u3000\ufeff',
  '\u0085',
  '\n\t',
  'émoji 😀 ünïcode',
  '{"a":"\\u0000"}',
];
const BODY_VALUES = [{ app: 'x-client', items: [1, 2] }, [], [null, 'x'], 0, 5, 1.5e300, null, false, true, {}];
const PASTE_IDS = [
  ID,
  `https://paste.rs/${ID}`,
  `https://pastes.dev/${ID}.json`,
  `  ${ID}.MD  `,
  `${ID}.txt?raw=1`,
  `${ID}#frag`,
  `${ID}/`,
  `\u00a0${ID}\ufeff`,
  `\u0085${ID}`,
  `x/${ID}.txt.txt`,
  'ab',
  'a'.repeat(17),
  'bad id!',
  'ünï',
  '',
  null,
  123456,
  [ID],
  [[ID], null],
  { pasteId: ID },
  true,
  'otherid',
];

module.exports = {
  name: 'profileShareHost',
  module: 'profileShareHost.cjs',
  mock: { __hosts: hosts, __raw: raw },
  normalize: (v) => v,
  node: {
    publishShare: withMode('publishShare'),
    fetchShare: withMode('fetchShare'),
    cleanPasteId: (m, args) => m.cleanPasteId(...args),
  },
  cases(rng, count) {
    const out = [];
    const mode = (m) => `$HOST/mode/${m}`;
    // cleanPasteId on its own, including undefined (no argument).
    out.push({ fn: 'cleanPasteId', args: [] });
    for (const raw of PASTE_IDS) out.push({ fn: 'cleanPasteId', args: [raw] });
    for (const b of BODIES) out.push({ fn: 'cleanPasteId', args: [b] });

    // Every paste.rs answer with pastes.dev failing, and every pastes.dev answer after
    // paste.rs failed: each branch of both publishers on every seed.
    for (const r of rsPub) out.push({ fn: 'publishShare', args: [mode(`p.${r}~e500`), { body: 'hello' }] });
    for (const d of devPub) out.push({ fn: 'publishShare', args: [mode(`p.e500~${d}`), { body: 'hello' }] });
    for (const r of gets) out.push({ fn: 'fetchShare', args: [mode(`g.${r}~e500`), { pasteId: ID }] });
    for (const d of gets) out.push({ fn: 'fetchShare', args: [mode(`g.e404~${d}`), { pasteId: ID }] });
    // Payload shapes: undefined, null (a TypeError), non-objects, bodies of every type.
    out.push({ fn: 'publishShare', args: [mode('p.plain~e500')] });
    out.push({ fn: 'fetchShare', args: [mode('g.pack~e500')] });
    for (const p of [null, 'str', 7, [], false]) {
      out.push({ fn: 'publishShare', args: [mode('p.plain~e500'), p] });
      out.push({ fn: 'fetchShare', args: [mode('g.pack~e500'), p] });
    }
    for (const b of [...BODIES, ...BODY_VALUES]) out.push({ fn: 'publishShare', args: [mode('p.plain~key'), { body: b }] });
    for (const id of PASTE_IDS) out.push({ fn: 'fetchShare', args: [mode('g.pack~pack'), { pasteId: id }] });

    // Random pairs.
    const n = Math.max(20, Math.floor(count / 8));
    for (let i = 0; i < n; i++) {
      if (rng.chance(0.5)) {
        const body = rng.chance(0.8) ? rng.pick(BODIES) : rng.pick(BODY_VALUES);
        out.push({ fn: 'publishShare', args: [mode(`p.${rng.pick(rsPub)}~${rng.pick(devPub)}`), { body }] });
      } else {
        const pasteId = rng.chance(0.85) ? ID : rng.pick(PASTE_IDS);
        out.push({ fn: 'fetchShare', args: [mode(`g.${rng.pick(gets)}~${rng.pick(gets)}`), { pasteId }] });
      }
    }
    return out;
  },
};
