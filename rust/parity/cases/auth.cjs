/**
 * auth.cjs (with the real msmc) vs xclient_core::auth: Microsoft → Xbox Live → XSTS → Minecraft
 * sign-in and refresh against a fake of each service, the saved-token check, and the accounts
 * file (switch, remove, sign out, backups, legacy files).
 *
 * msmc's Electron window is replaced by a stub that answers the case's code (or rejects with
 * msmc's window error code); everything after it is msmc's own code. Its node-fetch and the
 * global fetch are pointed at the fake server. JSON syntax errors are reworded "<invalid JSON>"
 * on both sides (V8 words each differently).
 *
 * Args are [dir, modeUrl, steps, opts]. A mode "m.<ms>~<xbl>~<xsts>~<mcl>~<prof>~<ent>~<soc>~<n>"
 * picks each endpoint's answer; "a+b" answers a to the first request of the case and b to the
 * rest (the profile endpoint serves both the saved-token check and msmc).
 */
const path = require('path');

const ROOT = path.resolve(__dirname, '..', '..', '..');
const NOW = 1_760_000_000_000;
const HOUR = 3_600_000;
const j = (v) => JSON.stringify(v);
const b64url = (s) => Buffer.from(s, 'utf8').toString('base64').replace(/=+$/, '').replace(/\+/g, '-').replace(/\//g, '_');
const jwt = (payload) => `eyJhbGciOiJIUzI1NiJ9.${typeof payload === 'string' ? payload : b64url(j(payload))}.sig`;

const UUID = '0123abcd456789abcdef0123456789ab';
const UUID2 = 'ffffffff000000000000000000000001';

const TABLES = {
  ms: {
    ok: { body: j({ access_token: 'msA', refresh_token: 'rt2', expires_in: 3600 }) },
    same: { body: j({ access_token: 'msA', refresh_token: 'rt1' }) },
    noRt: { body: j({ access_token: 'msA' }) },
    rtNum: { body: j({ access_token: 'msA', refresh_token: 5 }) },
    rtObj: { body: j({ access_token: { a: 1 }, refresh_token: { refresh_token: 'inner' } }) },
    e400: { status: 400, body: j({ error: 'invalid_grant' }) },
    e429: { status: 429, body: '' },
    e503: { status: 503, body: 'busy' },
    notJson: { body: 'nope' },
    bom: { body: '﻿' + j({ access_token: 'msA', refresh_token: 'rt2' }) },
    nul: { body: 'null' },
    str: { body: j('text') },
    empty: { body: '' },
  },
  xbl: {
    ok: { body: j({ Token: 'xblT', DisplayClaims: { xui: [{ uhs: 'u1' }] } }) },
    noToken: { body: '{}' },
    e401: { status: 401, body: '' },
    e500: { status: 500, body: '' },
    nul: { body: 'null' },
    notJson: { body: '<html>' },
  },
  xsts: {
    ok: { body: j({ Token: 'xstsT', DisplayClaims: { xui: [{ uhs: 'uh1' }] } }) },
    userNotFound: { status: 401, body: j({ XErr: 2148916233, Message: '' }) },
    banned: { status: 401, body: j({ XErr: 2148916235 }) },
    childSK: { status: 401, body: j({ XErr: 2148916236 }) },
    childSK2: { status: 401, body: j({ XErr: 2148916237 }) },
    child: { status: 401, body: j({ XErr: 2148916238 }) },
    other: { status: 401, body: j({ XErr: 1 }) },
    xerrStr: { status: 401, body: j({ XErr: '2148916233' }) },
    xerrZero: { body: j({ XErr: 0, Token: 't0', DisplayClaims: { xui: [{ uhs: 'z' }] } }) },
    noClaims: { body: j({ Token: 't' }) },
    claimsNull: { body: j({ Token: 't', DisplayClaims: null }) },
    xuiEmpty: { body: j({ Token: 't', DisplayClaims: { xui: [] } }) },
    xuiStr: { body: j({ Token: 't', DisplayClaims: { xui: 'ab' } }) },
    xuiNull: { body: j({ DisplayClaims: { xui: [null] } }) },
    tokenObj: { body: j({ Token: { a: 1 }, DisplayClaims: { xui: [{ uhs: ['p', 'q'] }] } }) },
    e500ok: { status: 500, body: j({ Token: 'late', DisplayClaims: { xui: [{ uhs: 'h' }] } }) },
    notJson: { body: 'nope' },
    nul: { body: 'null' },
  },
  mcl: {
    ok: { body: j({ access_token: jwt({ xuid: '2535' }), username: 'mcUser' }) },
    xuidNum: { body: j({ access_token: jwt({ xuid: 77, other: [1] }), username: 'u' }) },
    noXuid: { body: j({ access_token: jwt({}), username: 'u' }) },
    payloadNull: { body: j({ access_token: jwt('bnVsbA'), username: 'u' }) },
    payloadBad: { body: j({ access_token: jwt('bm9wZQ'), username: 'u' }) },
    payloadUtf8: { body: j({ access_token: jwt({ xuid: 'é→😀' }), username: 'u' }) },
    payloadBadUtf8: { body: j({ access_token: jwt(Buffer.from([0x7b, 0xff, 0x7d]).toString('base64')), username: 'u' }) },
    payloadJunk: { body: j({ access_token: `a.${b64url(j({ xuid: 'j' }))}!!*.b`, username: 'u' }) },
    noDot: { body: j({ access_token: 'abc', username: 'u' }) },
    tokNum: { body: j({ access_token: 5, username: 'u' }) },
    noTok: { body: j({ username: 'u' }) },
    e401: { status: 401, body: '' },
    e429: { status: 429, body: '' },
    e500: { status: 500, body: '' },
    notJson: { body: 'nope' },
  },
  prof: {
    ok: { body: j({ id: UUID, name: 'Steve', skins: [] }) },
    dashed: { body: j({ id: '0123ABCD-4567-89AB-CDEF-0123456789AB', name: 'Steve' }) },
    other: { body: j({ id: UUID2, name: 'Alex' }) },
    demo: { body: j({ id: UUID, name: 'Steve', demo: true }) },
    error200: { body: j({ error: 'NOT_FOUND', errorMessage: 'x' }) },
    e404: { status: 404, body: j({ error: 'NOT_FOUND' }) },
    noName: { body: j({ id: UUID }) },
    noId: { body: j({ name: 'Steve' }) },
    nameNum: { body: j({ id: UUID, name: 7 }) },
    idNum: { body: j({ id: 12345, name: 'Num' }) },
    nul: { body: 'null' },
    str: { body: j('x') },
    notJson: { body: 'nope' },
    live: { body: j({ id: UUID, name: 'Steve' }) },
    dead401: { status: 401, body: '' },
    dead403: { status: 403, body: '' },
    e429: { status: 429, body: '' },
    e500: { status: 500, body: '' },
  },
  ent: {
    game: { body: j({ items: [{ name: 'product_x' }, { name: 'game_minecraft' }] }) },
    product: { body: j({ items: [{ name: 'product_minecraft' }] }) },
    none: { body: j({ items: [] }) },
    other: { body: j({ items: [{ name: 'x' }, {}] }) },
    noItems: { body: '{}' },
    itemsStr: { body: j({ items: 'abc' }) },
    itemNull: { body: j({ items: [null] }) },
    nul: { body: 'null' },
    e500: { status: 500, body: '' },
    notJson: { body: 'nope' },
  },
  soc: {
    ok: { body: j({ profileUsers: [{ id: 'x1', settings: [{ id: 'Gamertag', value: 'GamerTag1' }, { id: 'GameDisplayName', value: 'Shown' }, { id: 'GameDisplayPicRaw', value: 'p' }, { id: 'Gamerscore', value: '10' }] }] }) },
    arrId: { body: j({ profileUsers: [{ id: 'x1', settings: [{ id: ['Gamertag'], value: 'Arr' }, { id: 'GameDisplayPicRaw', value: 'p' }, { id: 'Gamerscore', value: 1 }] }] }) },
    noTag: { body: j({ profileUsers: [{ id: 'x1', settings: [{ id: 'GameDisplayPicRaw', value: 'p' }, { id: 'Gamerscore', value: 1 }] }] }) },
    noPic: { body: j({ profileUsers: [{ id: 'x1', settings: [{ id: 'Gamertag', value: 'G' }] }] }) },
    nullSetting: { body: j({ profileUsers: [{ id: 'x1', settings: [null] }] }) },
    settingsObj: { body: j({ profileUsers: [{ id: 'x1', settings: {} }] }) },
    noUsers: { body: j({ profileUsers: [] }) },
    nul: { body: 'null' },
    notJson: { body: 'nope' },
  },
};
const SPECIAL = ['reset', 'loop', 'moved'];
const raw = { landed: { body: j({ access_token: 'landed', refresh_token: 'rtL', Token: 'L', DisplayClaims: { xui: [{ uhs: 'L' }] } }) } };
for (const [prefix, table] of Object.entries(TABLES)) for (const [k, v] of Object.entries(table)) raw[`${prefix}-${k}`] = v;

const ROUTES = {
  'login.live.com/oauth20_token.srf': [0, 'ms'],
  'user.auth.xboxlive.com/user/authenticate': [1, 'xbl'],
  'xsts.auth.xboxlive.com/xsts/authorize': [2, 'xsts'],
  'api.minecraftservices.com/authentication/login_with_xbox': [3, 'mcl'],
  'api.minecraftservices.com/minecraft/profile': [4, 'prof'],
  'api.minecraftservices.com/entitlements/mcstore': [5, 'ent'],
  'profile.xboxlive.com/users/me/profile/settings': [6, 'soc'],
};
/**
 * Fake hosts answering by mode: `routes` maps a host/path to [mode slot, table prefix];
 * `prefixRoutes` is [[host/path prefix, slot, table prefix]] for paths that end in an id.
 */
function makeHosts(routes, prefixRoutes = []) {
  let lastMode = null;
  let seen = {};
  return new Proxy(
  {},
  {
    get(_, key) {
      if (typeof key !== 'string') return undefined;
      if (key === 'login.live.com/landed') return 'raw:landed';
      const pre = prefixRoutes.find(([p]) => key.startsWith(p));
      const route = routes[key] || (pre && [pre[1], pre[2]]);
      if (!route) return undefined;
      const [idx, prefix] = route;
      return new Proxy(
        {},
        {
          get(__, mode) {
            if (typeof mode !== 'string' || !mode.startsWith('m.')) return undefined;
            if (mode !== lastMode) {
              lastMode = mode;
              seen = {};
            }
            const spec = mode.slice(2).split('~')[idx];
            // "a+b+c": the n-th request of the case gets the n-th answer, the last one repeats.
            const parts = spec.split('+');
            const n = (seen[prefix] = (seen[prefix] || 0) + 1);
            const name = parts[Math.min(n, parts.length) - 1];
            if (name === 'reset') return 'reset';
            if (name === 'loop') return `redirect:$HOST/${key}`;
            if (name === 'moved') return 'redirect:$HOST/login.live.com/landed';
            return `raw:${prefix}-${name}`;
          },
        },
      );
    },
  },
  );
}
const hosts = makeHosts(ROUTES);
let modeNo = 0;
const mode = (o = {}) =>
  `$HOST/mode/m.${o.ms || 'ok'}~${o.xbl || 'ok'}~${o.xsts || 'ok'}~${o.mcl || 'ok'}~${o.prof || 'ok'}~${o.ent || 'game'}~${o.soc || 'ok'}~${modeNo++}`;
const KEYS = Object.fromEntries(Object.entries(TABLES).map(([k, t]) => [k, [...Object.keys(t), ...SPECIAL]]));

// Saved accounts.
const FILE = 'appdata/.xclient/ms-account.json';
const mclc = (uuid, name, over = {}) => ({ access_token: `tok-${name}`, client_token: 'c', uuid, name, user_properties: '{}', meta: { type: 'msa', demo: false }, ...over });
const account = (uuid, name, over = {}) => ({
  refresh: 'rt1',
  profile: { name, uuid, skinUrl: 'old', demo: false, xuid: '1' },
  mclc: mclc(uuid, name),
  mcExp: NOW + 10 * HOUR,
  savedAt: NOW - HOUR,
  ...over,
});
const v2 = (accounts, activeId = Object.keys(accounts)[0]) => ({ [FILE]: j({ version: 2, activeId, accounts }) });
const STORES = {
  none: {},
  one: v2({ [UUID]: account(UUID, 'Steve') }),
  two: v2({ [UUID]: account(UUID, 'Steve'), [UUID2]: account(UUID2, 'Alex') }, UUID2),
  expired: v2({ [UUID]: account(UUID, 'Steve', { mcExp: NOW - 1 }) }),
  margin: v2({ [UUID]: account(UUID, 'Steve', { mcExp: NOW + 20 * 60_000 }) }),
  savedOnly: v2({ [UUID]: account(UUID, 'Steve', { mcExp: 'soon', savedAt: NOW - 22 * HOUR }) }),
  noTimes: v2({ [UUID]: account(UUID, 'Steve', { mcExp: undefined, savedAt: undefined }) }),
  noMclc: v2({ [UUID]: account(UUID, 'Steve', { mclc: undefined }) }),
  oddMclc: v2({ [UUID]: account(UUID, 'Steve', { mclc: { access_token: 'a', meta: ['x', 'y'], user_properties: 0, name: 'Other', client_token: '' } }) }),
  mclcStr: v2({ [UUID]: account(UUID, 'Steve', { mclc: 'token' }) }),
  noRefresh: v2({ [UUID]: account(UUID, 'Steve', { refresh: '' }) }),
  refreshNum: v2({ [UUID]: account(UUID, 'Steve', { refresh: 42, mcExp: 0 }) }),
  refreshObj: v2({ [UUID]: account(UUID, 'Steve', { refresh: { refresh_token: 'objRt' }, mcExp: 0 }) }),
  refreshArr: v2({ [UUID]: account(UUID, 'Steve', { refresh: ['a'], mcExp: 0 }) }),
  dashedKeys: v2({ '0123ABCD-4567-89ab-cdef-0123456789AB': account('0123ABCD-4567-89ab-cdef-0123456789AB', 'Steve') }, '0123ABCD-4567-89AB-CDEF-0123456789AB'),
  intKeys: v2({ zed: account('zed', 'Zed'), 45: account(undefined, 'FortyFive'), 7: account(7, 'Seven') }, 'zed'),
  badActive: v2({ [UUID]: account(UUID, 'Steve'), [UUID2]: account(UUID2, 'Alex') }, 'nope'),
  ctorActive: v2({ [UUID]: account(UUID, 'Steve') }, 'constructor'),
  arrAccounts: { [FILE]: j({ version: 2, activeId: '1', accounts: [account('q', 'Q'), 5, account(UUID, 'Steve')] }) },
  oddEntries: { [FILE]: j({ version: '3', activeId: null, accounts: { a: null, b: 'str', c: { profile: 'x' }, d: { profile: { uuid: '' } }, e: { refresh: 'r' } } }) },
  version1: { [FILE]: j({ version: 1, accounts: { [UUID]: account(UUID, 'Steve') } }) },
  legacy: { [FILE]: j({ refresh: 'legacyRt', profile: { uuid: '0123ABCD-4567-89ab-cdef-0123456789ab', name: 'Old', skinUrl: 's' }, mclc: mclc(UUID, 'Old'), savedAt: NOW - HOUR }) },
  legacyNoUuid: { [FILE]: j({ refresh: 'r', profile: { name: 'Old' } }) },
  legacyNoTime: { [FILE]: j({ refresh: 'r', profile: { uuid: UUID, name: 'Old' } }) },
  nul: { [FILE]: 'null' },
  zero: { [FILE]: '0' },
  arr: { [FILE]: '[1]' },
  blank: { [FILE]: '  \n' },
  broken: { [FILE]: '{"version":2,' },
  brokenWithBak: { [FILE]: '{"version":2,', [`${FILE}.bak`]: j({ version: 2, activeId: UUID2, accounts: { [UUID2]: account(UUID2, 'Alex') } }) },
  missingWithBak: { [`${FILE}.bak`]: j({ version: 2, accounts: { [UUID2]: account(UUID2, 'Alex') } }) },
  bakBroken: { [FILE]: '', [`${FILE}.bak`]: 'nope' },
  fileDir: { [FILE]: { dir: true } },
  tmpDir: { ...v2({ [UUID]: account(UUID, 'Steve') }), [`${FILE}.tmp`]: { dir: true } },
  bakDir: { ...v2({ [UUID]: account(UUID, 'Steve') }), [`${FILE}.bak`]: { dir: true } },
  logsFile: { ...v2({ [UUID]: account(UUID, 'Steve', { mcExp: 0 }) }), 'appdata/.xclient/logs': 'a file' },
  xclientFile: { 'appdata/.xclient': 'a file' },
};

const CODES = {
  ok: 'M.C123_abc',
  plus: 'a+b&c=d',
  closed: { $reject: 'error.gui.closed' },
  abort: { $reject: 'error.gui.aborted' },
  other: { $reject: 'error.state.invalid.gui' },
  weird: { $reject: 'something' },
};
const login = (code = 'ok') => ({ op: 'login', code: CODES[code] });
const launch = (accountId) => ({ op: 'launch', ...(accountId !== undefined ? { accountId } : {}) });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function setMode(url) {
  if (url) await new Promise((resolve) => require('http').get(url, (res) => res.resume().on('end', resolve)).on('error', resolve));
}

/**
 * auth.cjs loaded fresh with msmc's window stubbed, node-fetch and fetch pointed at the fake
 * server, a frozen clock, a fixed Math.random and reworded JSON syntax errors. `others` are more
 * electron/ files to load fresh after it (skins.cjs uses this). Call restore() when done.
 */
function authEnv(dir, opts = {}, others = []) {
  const H = process.env.XCLIENT_HOST_PROXY;
  const via = (u) => (typeof u === 'string' ? u.replace(/^https:\/\//, `${H}/`) : u);
  const nodeModules = path.join(ROOT, 'node_modules');
  const msmcPath = require.resolve('msmc', { paths: [ROOT] });
  const nfPath = require.resolve('node-fetch', { paths: [path.dirname(msmcPath)] });
  for (const k of Object.keys(require.cache)) if (k.startsWith(path.join(nodeModules, 'msmc'))) delete require.cache[k];
  const authFile = path.join(ROOT, 'electron', 'auth.cjs');
  delete require.cache[authFile];
  delete require.cache[nfPath];
  const realNf = require(nfPath);
  const nf = (url, o) => realNf(via(url), o);
  Object.assign(nf, realNf);
  Object.defineProperty(nf, '__esModule', { value: true });
  nf.default = nf;
  require.cache[nfPath] = { id: nfPath, filename: nfPath, loaded: true, exports: nf };
  const msmc = require(msmcPath);
  let code;
  msmc.Auth.prototype.launch = async function launch() {
    if (code && typeof code === 'object') throw code.$reject;
    return this.login(code);
  };
  const otherFiles = others.map((f) => path.join(ROOT, 'electron', f));
  for (const f of otherFiles) delete require.cache[f];
  const m = require(authFile);
  const app = { getPath: () => path.join(dir, 'appdata') };

  const real = { now: Date.now, Date: global.Date, random: Math.random, parse: JSON.parse, fetch: global.fetch, log: console.log };
  const now = opts.now ?? NOW;
  global.Date = class extends real.Date {
    constructor(...args) {
      super(...(args.length ? args : [now]));
    }
    static now() {
      return now;
    }
  };
  Math.random = () => 0.5;
  JSON.parse = (...a) => {
    try {
      return real.parse(...a);
    } catch (err) {
      if (err instanceof SyntaxError) throw new SyntaxError('<invalid JSON>');
      throw err;
    }
  };
  global.fetch = (url, o) => real.fetch(via(url), o);
  console.log = () => {};
  const restore = () => {
    global.Date = real.Date;
    Math.random = real.random;
    JSON.parse = real.parse;
    global.fetch = real.fetch;
    console.log = real.log;
    delete require.cache[authFile];
    delete require.cache[nfPath];
    for (const f of otherFiles) delete require.cache[f];
    for (const k of Object.keys(require.cache)) if (k.startsWith(path.join(nodeModules, 'msmc'))) delete require.cache[k];
  };
  return { app, m, setCode: (c) => (code = c), restore };
}

async function run(_m, [dir, modeUrl, steps, opts = {}]) {
  await setMode(modeUrl);
  const env = authEnv(dir, opts);
  const out = [];
  try {
    for (const s of steps) {
      env.setCode(s.code);
      try {
        out.push(await step(env.m, env.app, s));
      } catch (err) {
        out.push({ threw: err instanceof Error ? err.message : String(err) });
      }
    }
  } finally {
    env.restore();
  }
  return out;
}

async function step(m, app, s) {
  switch (s.op) {
    case 'login':
      return m.loginWithMicrosoft(app);
    case 'launch':
      return m.getLaunchAuth(app, 'accountId' in s ? { accountId: s.accountId } : undefined);
    case 'parallel':
      return Promise.all([m.getLaunchAuth(app), m.getLaunchAuth(app)]);
    case 'cached':
      return m.getCachedAuth(app);
    case 'info':
      return m.getAccountInfo(app);
    case 'switch':
      return m.switchAccount(app, s.uuid);
    case 'remove':
      return m.removeAccount(app, s.uuid);
    case 'logout':
      return m.logoutMicrosoft(app);
    case 'path':
      return m.accountPath(app);
    default:
      throw new Error(`unknown op ${s.op}`);
  }
}

module.exports = {
  name: 'auth',
  module: 'auth.cjs',
  mock: { __hosts: hosts, __raw: raw },
  node: { run },
  // For skins.cjs's cases, which sign in through the same fakes.
  helpers: { authEnv, makeHosts, setMode, TABLES, ROUTES, SPECIAL, raw, account, v2, STORES, UUID, UUID2, NOW, HOUR, FILE },
  cases(r, count) {
    const out = [];
    const add = (m, steps, fixture = {}, opts) => out.push({ fn: 'run', args: ['$DIR', m, steps, ...(opts ? [opts] : [])], fixture: { ...fixture } });

    add(mode(), [{ op: 'path' }, { op: 'info' }, { op: 'cached' }, launch(), { op: 'logout' }]);
    // Every answer of every service, through a sign-in and a refresh.
    for (const k of KEYS.ms) {
      add(mode({ ms: k }), [login(), { op: 'info' }]);
      add(mode({ ms: k }), [launch(), { op: 'info' }], STORES.expired);
    }
    for (const k of KEYS.xbl) add(mode({ xbl: k }), [login(), launch()], STORES.expired);
    for (const k of KEYS.xsts) add(mode({ xsts: k }), [login(), launch()], STORES.expired);
    for (const k of KEYS.mcl) add(mode({ mcl: k }), [login(), launch()], STORES.expired);
    for (const k of KEYS.prof) add(mode({ prof: k }), [login(), launch(), { op: 'cached' }], STORES.expired);
    for (const k of KEYS.ent) for (const prof of ['error200', 'e404', 'demo']) add(mode({ prof, ent: k }), [login(), launch()], STORES.expired);
    for (const k of KEYS.soc) add(mode({ prof: 'error200', soc: k }), [login(), { op: 'info' }]);
    for (const c of Object.keys(CODES)) add(mode(), [login(c), { op: 'info' }], STORES.one);
    // The saved-token check before refreshing.
    for (const p of ['live', 'dead401', 'dead403', 'e429', 'e500', 'reset', 'loop', 'notJson']) {
      for (const then of ['ok', 'e500']) add(mode({ prof: `${p}+ok`, ms: then }), [launch(), launch(), { op: 'cached' }], STORES.one);
    }
    // Refresh failures that are temporary (keep playing inside the token's life) or not.
    for (const st of ['one', 'margin', 'expired', 'savedOnly', 'noTimes', 'noMclc']) {
      for (const ms of ['e429', 'e503', 'e400', 'reset', 'notJson']) add(mode({ ms, prof: 'dead401' }), [launch(), { op: 'cached' }], STORES[st]);
    }
    // Shared refresh for two calls at once; a refresh that moves the account to another UUID.
    add(mode({ prof: 'dead401+ok' }), [{ op: 'parallel' }, { op: 'info' }], STORES.one);
    add(mode({ prof: 'other' }), [launch(), { op: 'info' }], STORES.expired);
    add(mode({ prof: 'other' }), [launch(UUID), { op: 'info' }], STORES.two);
    // Every saved file, through every account action.
    const ids = [UUID, UUID2, '0123ABCD-4567-89AB-CDEF-0123456789AB', 'nope', '', null, 45, 'constructor', 'zed', '7'];
    for (const st of Object.values(STORES)) {
      add(mode(), [{ op: 'info' }, { op: 'cached' }, launch()], st);
      add(mode({ prof: 'dead401+ok' }), [launch(), { op: 'info' }], st);
      add(mode(), [{ op: 'switch', uuid: r.pick(ids) }, { op: 'remove', uuid: r.pick(ids) }, { op: 'info' }], st);
      add(mode(), [{ op: 'logout' }, { op: 'logout' }, { op: 'info' }], st);
      add(mode(), [login(), { op: 'info' }], st);
    }
    // A number-like account id added after lettered ones: JS lists it first, so signing out
    // of the active account falls back to it, not to the oldest.
    const lettered = v2({ zed: account('zed', 'Zed'), abc: account('abc', 'Abc') }, 'abc');
    add(mode({ prof: 'idNum' }), [login(), { op: 'switch', uuid: 'abc' }, { op: 'logout' }, { op: 'info' }], lettered);
    add(mode({ prof: 'idNum' }), [login(), { op: 'remove', uuid: '12345' }, { op: 'switch', uuid: 'zed' }, login(), { op: 'remove', uuid: 'zed' }, { op: 'info' }], lettered);
    for (const id of ids) {
      add(mode(), [{ op: 'switch', uuid: id }, { op: 'remove', uuid: id }, launch(id)], STORES.two);
      add(mode(), [{ op: 'remove', uuid: id }, { op: 'info' }], STORES.intKeys);
    }

    // Random scripts.
    const n = Math.max(30, Math.floor(count / 4));
    const stores = Object.values(STORES);
    for (let i = 0; i < n; i++) {
      const steps = [];
      const len = 1 + r.int(4);
      for (let k = 0; k < len; k++) {
        const op = r.pick(['login', 'launch', 'launch', 'cached', 'info', 'switch', 'remove', 'logout', 'parallel']);
        if (op === 'login') steps.push(login(r.chance(0.85) ? 'ok' : r.pick(Object.keys(CODES))));
        else if (op === 'launch') steps.push(r.chance(0.7) ? launch() : launch(r.pick(ids)));
        else if (op === 'switch' || op === 'remove') steps.push({ op, uuid: r.pick(ids) });
        else steps.push({ op });
      }
      const pick = (key, p) => (r.chance(p) ? r.pick(KEYS[key]) : undefined);
      const prof = r.chance(0.5) ? `${r.pick(['live', 'dead401', 'e500'])}+${r.pick(KEYS.prof)}` : pick('prof', 0.5);
      const m = mode({ ms: pick('ms', 0.3), xbl: pick('xbl', 0.15), xsts: pick('xsts', 0.25), mcl: pick('mcl', 0.25), prof, ent: pick('ent', 0.5), soc: pick('soc', 0.5) });
      add(m, steps, r.chance(0.85) ? r.pick(stores) : {}, r.chance(0.1) ? { now: NOW + 9 * HOUR } : undefined);
    }
    return out;
  },
};
