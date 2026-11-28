const fs = require('fs');
const path = require('path');
const { Auth, lexicon } = require('msmc');

/**
 * msmc rejects with plain objects ({ ts, response }) or bare lexicon codes, not Errors, so
 * err.message is undefined and every failure used to read as a generic one. Turn them into
 * a sentence the player can act on.
 */
function describeAuthError(err) {
  if (err instanceof Error) return err.message;
  let code = '';
  try {
    code = lexicon.wrapError(err).name || '';
  } catch {
    code = typeof err === 'string' ? err : '';
  }
  const status = err && typeof err === 'object' && err.response ? err.response.status : null;
  if (code === 'error.gui.closed') return 'Sign-in cancelled';
  if (code.startsWith('error.auth.xsts.userNotFound') || code === 'error.auth.xsts.user') {
    return 'This Microsoft account has no Xbox profile yet. Sign in once at xbox.com, then try again.';
  }
  if (code.startsWith('error.auth.xsts.child')) {
    return 'This account is under 18 and needs to be added to a Microsoft Family group by an adult.';
  }
  if (code.startsWith('error.auth.xsts.banned')) return "Xbox Live isn't available in this account's country.";
  if (code === 'error.auth.minecraft.profile') {
    return 'This account has no Minecraft: Java Edition profile. Buy Java Edition or pick another account.';
  }
  let message = code;
  try {
    message = lexicon.getCode(code || 'error');
  } catch {
    /* keep the code */
  }
  return status ? `${message} (HTTP ${status})` : message || 'Microsoft sign-in failed';
}

/** One line per sign-in result, never tokens, so a failed sign-in can be diagnosed later. */
function authLog(app, line) {
  try {
    const file = path.join(app.getPath('appData'), '.xclient', 'logs', 'auth.log');
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.appendFileSync(file, `[${new Date().toISOString()}] ${line}\n`);
  } catch {
    /* logging only */
  }
}

function accountPath(app) {
  return path.join(app.getPath('appData'), '.xclient', 'ms-account.json');
}

function ensureDir(filePath) {
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
}

function normalizeUuid(uuid) {
  if (!uuid) return '';
  return String(uuid).replace(/-/g, '').toLowerCase();
}

function avatarUrlForUuid(uuid) {
  const id = normalizeUuid(uuid);
  if (!id) return null;
  return `https://mc-heads.net/avatar/${id}/64`;
}

function emptyStore() {
  return { version: 2, activeId: null, accounts: {} };
}

function migrateStore(raw) {
  if (!raw || typeof raw !== 'object') return emptyStore();

  // Already multi-account
  if (raw.version >= 2 && raw.accounts && typeof raw.accounts === 'object') {
    const accounts = {};
    for (const [key, value] of Object.entries(raw.accounts)) {
      if (!value || typeof value !== 'object') continue;
      const id = normalizeUuid(value.profile?.uuid || key);
      if (!id) continue;
      accounts[id] = {
        ...value,
        profile: {
          ...value.profile,
          uuid: id,
          skinUrl: avatarUrlForUuid(id) || value.profile?.skinUrl || null,
        },
      };
    }
    let activeId = normalizeUuid(raw.activeId);
    if (!activeId || !accounts[activeId]) {
      activeId = Object.keys(accounts)[0] || null;
    }
    return { version: 2, activeId, accounts };
  }

  // Legacy single-account file
  if (raw.refresh && raw.profile) {
    const id = normalizeUuid(raw.profile.uuid);
    if (!id) return emptyStore();
    return {
      version: 2,
      activeId: id,
      accounts: {
        [id]: {
          refresh: raw.refresh,
          profile: {
            ...raw.profile,
            uuid: id,
            skinUrl: avatarUrlForUuid(id) || raw.profile.skinUrl || null,
          },
          mclc: raw.mclc,
          savedAt: raw.savedAt || Date.now(),
        },
      },
    };
  }

  return emptyStore();
}

function readStoreFile(file) {
  try {
    if (!fs.existsSync(file)) return null;
    const text = fs.readFileSync(file, 'utf8');
    if (!text.trim()) return null;
    return JSON.parse(text);
  } catch {
    return null;
  }
}

/**
 * A half-written or corrupt account file used to read as "no accounts", and the next save
 * then wiped every saved sign-in. Fall back to the last good copy instead.
 */
function loadStore(app) {
  const file = accountPath(app);
  const raw = readStoreFile(file);
  if (raw) return migrateStore(raw);
  const backup = readStoreFile(`${file}.bak`);
  if (backup) {
    if (fs.existsSync(file)) authLog(app, 'account file unreadable · restored from backup');
    return migrateStore(backup);
  }
  return emptyStore();
}

/** Write to a temp file and rename over the original so a crash never leaves a truncated file. */
function saveStore(app, store) {
  const file = accountPath(app);
  ensureDir(file);
  const tmp = `${file}.tmp`;
  fs.writeFileSync(tmp, JSON.stringify(store, null, 2), 'utf8');
  try {
    if (readStoreFile(file)) fs.copyFileSync(file, `${file}.bak`);
  } catch {
    /* backup is best-effort */
  }
  try {
    fs.renameSync(tmp, file);
  } catch {
    // Windows can refuse the rename while antivirus/indexer holds the file; write directly.
    fs.writeFileSync(file, JSON.stringify(store, null, 2), 'utf8');
    try {
      fs.unlinkSync(tmp);
    } catch {
      /* ignore */
    }
  }
}

/** Load, change one account, save, re-reading first so a parallel switch/login isn't lost. */
function updateStore(app, mutate) {
  const store = loadStore(app);
  mutate(store);
  saveStore(app, store);
  return store;
}

function profileFromMinecraft(mc) {
  const auth = mc.mclc();
  const uuid = normalizeUuid(auth.uuid || mc.profile?.id || '');

  return {
    name: auth.name || mc.profile?.name || 'Player',
    uuid,
    skinUrl: avatarUrlForUuid(uuid),
    demo: Boolean(mc.isDemo?.() || mc.profile?.demo),
    xuid: mc.xuid || '',
  };
}

/** Shape msmc tokens the way minecraft-launcher-core expects. */
function normalizeMclc(mclc, profile) {
  if (!mclc?.access_token) return null;
  const uuid = normalizeUuid(mclc.uuid || profile?.uuid);
  const name = mclc.name || profile?.name;
  if (!uuid || !name) return null;
  return {
    access_token: mclc.access_token,
    client_token: mclc.client_token || 'x-client',
    uuid,
    name,
    user_properties: mclc.user_properties || '{}',
    meta: {
      ...(mclc.meta && typeof mclc.meta === 'object' ? mclc.meta : {}),
      type: 'msa',
      demo: Boolean(mclc.meta?.demo || profile?.demo),
    },
  };
}

/** 'live' | 'dead' (401/403) | 'unknown' (offline, rate-limited, server error). */
async function tokenStatus(accessToken) {
  if (!accessToken) return 'dead';
  try {
    const res = await fetch('https://api.minecraftservices.com/minecraft/profile', {
      headers: {
        Authorization: `Bearer ${accessToken}`,
        'User-Agent': 'X-Client/1.0',
      },
      signal: AbortSignal.timeout(8000),
    });
    if (res.ok) return 'live';
    if (res.status === 401 || res.status === 403) return 'dead';
    return 'unknown';
  } catch {
    return 'unknown';
  }
}

/** Minecraft access tokens last 24h; msmc reports 23h. Older saves only have savedAt. */
const MC_TOKEN_LIFETIME = 23 * 60 * 60 * 1000;
const REFRESH_MARGIN = 30 * 60 * 1000;

function tokenExpiry(entry) {
  if (Number.isFinite(entry?.mcExp)) return entry.mcExp;
  if (Number.isFinite(entry?.savedAt)) return entry.savedAt + MC_TOKEN_LIFETIME;
  return 0;
}

/** Rate limits, timeouts and outages are temporary, they must never read as "signed out". */
function isTransientAuthError(err, msg) {
  const status = err && typeof err === 'object' && err.response ? err.response.status : null;
  if (status === 429 || (status && status >= 500)) return true;
  return /\b(429|5\d\d)\b|rate|too many|timeout|timed out|network|fetch failed|ENOTFOUND|ECONNRESET|ETIMEDOUT|EAI_AGAIN/i.test(
    msg || '',
  );
}

function listProfiles(store) {
  return Object.values(store.accounts).map((entry) => ({
    ...entry.profile,
    skinUrl: avatarUrlForUuid(entry.profile?.uuid) || entry.profile?.skinUrl || null,
    active: normalizeUuid(entry.profile?.uuid) === store.activeId,
  }));
}

function getActiveEntry(store) {
  if (!store.activeId) return null;
  return store.accounts[store.activeId] || null;
}

/**
 * Interactive Microsoft login via Electron popup.
 * Adds or updates the account and makes it active.
 */
async function loginWithMicrosoft(app) {
  const authManager = new Auth('select_account');

  let icon = path.join(__dirname, '../public/x-client-logo.png');
  if (!fs.existsSync(icon) && process.resourcesPath) {
    icon = path.join(process.resourcesPath, 'x-client-logo.png');
  }

  let xbox;
  try {
    xbox = await authManager.launch('electron', {
      width: 520,
      height: 700,
      title: 'X Client: Sign in with Microsoft',
      icon: fs.existsSync(icon) ? icon : undefined,
      backgroundColor: '#050508',
    });
  } catch (err) {
    const msg = describeAuthError(err);
    authLog(app, `login: Microsoft step failed · ${msg}`);
    if (/cancel|closed|abort/i.test(msg)) {
      return { ok: false, message: 'Sign-in cancelled' };
    }
    return { ok: false, message: msg };
  }

  let mc;
  try {
    mc = await xbox.getMinecraft();
  } catch (err) {
    const msg = describeAuthError(err);
    authLog(app, `login: Xbox/Minecraft step failed · ${msg}`);
    return { ok: false, message: msg };
  }
  if (mc.isDemo?.()) {
    return {
      ok: false,
      message: 'This Microsoft account does not own Minecraft: Java Edition.',
    };
  }

  const profile = profileFromMinecraft(mc);
  const mclc = normalizeMclc(mc.mclc(), profile);
  const refresh = xbox.save();
  const id = normalizeUuid(profile.uuid);
  if (!id || !mclc) {
    return { ok: false, message: 'Microsoft login succeeded but no Minecraft profile UUID was returned.' };
  }

  let existed = false;
  const store = updateStore(app, (s) => {
    existed = Boolean(s.accounts[id]);
    s.accounts[id] = {
      refresh,
      profile,
      mclc,
      mcExp: Number.isFinite(mc.exp) ? mc.exp : Date.now() + MC_TOKEN_LIFETIME,
      savedAt: Date.now(),
    };
    s.activeId = id;
  });
  authLog(app, `login: signed in as ${profile.name}`);

  return {
    ok: true,
    profile,
    accounts: listProfiles(store),
    message: existed
      ? `Switched to ${profile.name}`
      : `Signed in as ${profile.name}`,
  };
}

/**
 * Full Microsoft → Xbox → Minecraft refresh. Microsoft rotates the refresh token on every
 * use, so the new one is saved the moment we get it, before the Xbox/Minecraft steps,
 * which are the ones that hit rate limits. Losing it used to strand the account.
 */
async function refreshEntry(app, id, entry) {
  const authManager = new Auth('select_account');
  const xbox = await authManager.refresh(entry.refresh);
  const rotated = xbox.save();
  if (rotated && rotated !== entry.refresh) {
    updateStore(app, (s) => {
      if (s.accounts[id]) s.accounts[id].refresh = rotated;
    });
  }
  const mc = await xbox.getMinecraft();
  if (mc.isDemo?.()) {
    throw new Error('This Microsoft account does not own Minecraft: Java Edition.');
  }
  const profile = profileFromMinecraft(mc);
  const mclc = normalizeMclc(mc.mclc(), profile);
  if (!mclc) {
    throw new Error('Microsoft refresh succeeded but no Minecraft session token was returned.');
  }
  return {
    refresh: rotated || entry.refresh,
    profile,
    mclc,
    mcExp: Number.isFinite(mc.exp) ? mc.exp : Date.now() + MC_TOKEN_LIFETIME,
    savedAt: Date.now(),
  };
}

/** One refresh per account at a time, parallel refreshes race on the rotating token. */
const inflight = new Map();

function okResult(entry) {
  return {
    ok: true,
    auth: normalizeMclc(entry.mclc, entry.profile),
    profile: entry.profile,
    message: `Using account ${entry.profile.name}`,
  };
}

async function resolveLaunchAuth(app, id) {
  const entry = loadStore(app).accounts[id];
  if (!entry?.refresh) {
    return { ok: false, auth: null, profile: null, message: 'Sign in with Microsoft to play online.' };
  }

  // Reuse the saved Minecraft token while it is still valid. Refreshing on every launch and
  // skin action is what tripped Mojang's rate limit (HTTP 429) and looked like a sign-out.
  const cached = normalizeMclc(entry.mclc, entry.profile);
  const exp = tokenExpiry(entry);
  if (cached && exp - Date.now() > REFRESH_MARGIN) {
    const status = await tokenStatus(cached.access_token);
    if (status !== 'dead') return okResult(entry);
    authLog(app, 'saved Minecraft token rejected · refreshing');
  }

  try {
    const updated = await refreshEntry(app, id, entry);
    const newId = normalizeUuid(updated.profile.uuid) || id;
    updateStore(app, (s) => {
      if (newId !== id) delete s.accounts[id];
      s.accounts[newId] = updated;
      if (s.activeId === id) s.activeId = newId;
    });
    return okResult(updated);
  } catch (err) {
    const msg = describeAuthError(err);
    const transient = isTransientAuthError(err, msg);
    authLog(app, `refresh failed${transient ? ' (temporary)' : ''} · ${msg}`);
    if (transient) {
      // Still inside the token's lifetime → play with it rather than blocking the player.
      if (cached && exp > Date.now()) return okResult(entry);
      return {
        ok: false,
        auth: null,
        transient: true,
        profile: entry.profile || null,
        message: `Microsoft is busy right now. You're still signed in, so try again in a minute. (${msg})`,
      };
    }
    return {
      ok: false,
      auth: null,
      profile: entry.profile || null,
      message: `Session expired. Sign in with Microsoft again. (${msg})`,
    };
  }
}

/**
 * Return a valid MCLC authorization, refreshing only when needed. Pass { accountId } to use a
 * saved account other than the active one (e.g. a second game running at the same time).
 */
async function getLaunchAuth(app, { accountId } = {}) {
  const store = loadStore(app);
  const id = normalizeUuid(accountId) || store.activeId;
  if (!id || !store.accounts[id]?.refresh) {
    return { ok: false, auth: null, profile: null, message: 'Sign in with Microsoft to play online.' };
  }
  if (!inflight.has(id)) {
    inflight.set(
      id,
      resolveLaunchAuth(app, id).finally(() => inflight.delete(id)),
    );
  }
  return inflight.get(id);
}

/** Stored session only: no Microsoft refresh, no live profile ping. */
function getCachedAuth(app) {
  const store = loadStore(app);
  const entry = getActiveEntry(store);
  if (!entry?.profile) {
    return {
      ok: false,
      auth: null,
      profile: null,
      message: 'Sign in with Microsoft to play online.',
    };
  }
  const auth = normalizeMclc(entry.mclc, entry.profile);
  if (!auth?.access_token || tokenExpiry(entry) <= Date.now()) {
    return {
      ok: false,
      auth: null,
      profile: entry.profile,
      message: 'Session expired. Sign in with Microsoft again.',
    };
  }
  return {
    ok: true,
    auth,
    profile: entry.profile,
    message: `Using account ${entry.profile.name}`,
  };
}

function getAccountInfo(app) {
  const store = loadStore(app);
  const entry = getActiveEntry(store);
  const accounts = listProfiles(store);
  if (!entry?.profile) {
    return { signedIn: false, profile: null, accounts };
  }
  const profile = {
    ...entry.profile,
    skinUrl: avatarUrlForUuid(entry.profile.uuid) || entry.profile.skinUrl || null,
  };
  return { signedIn: true, profile, accounts };
}

function switchAccount(app, uuid) {
  const store = loadStore(app);
  const id = normalizeUuid(uuid);
  if (!id || !store.accounts[id]) {
    return {
      ok: false,
      message: 'Account not found',
      ...getAccountInfo(app),
    };
  }
  store.activeId = id;
  saveStore(app, store);
  const info = getAccountInfo(app);
  return {
    ok: true,
    message: `Switched to ${info.profile?.name || 'account'}`,
    ...info,
  };
}

/** Remove one saved account. If it was active, activate another (or sign out). */
function removeAccount(app, uuid) {
  const store = loadStore(app);
  const id = normalizeUuid(uuid);
  if (!id || !store.accounts[id]) {
    return {
      ok: false,
      message: 'Account not found',
      ...getAccountInfo(app),
    };
  }
  const name = store.accounts[id].profile?.name || 'account';
  delete store.accounts[id];
  if (store.activeId === id) {
    store.activeId = Object.keys(store.accounts)[0] || null;
  }
  saveStore(app, store);
  const info = getAccountInfo(app);
  return {
    ok: true,
    message: info.signedIn
      ? `Removed ${name} · now using ${info.profile?.name}`
      : `Removed ${name}`,
    ...info,
  };
}

/** Sign out of the active account only (keeps other saved accounts). */
function logoutMicrosoft(app) {
  const store = loadStore(app);
  if (!store.activeId || !store.accounts[store.activeId]) {
    saveStore(app, emptyStore());
    return { ok: true, message: 'Signed out', signedIn: false, profile: null, accounts: [] };
  }
  const name = store.accounts[store.activeId].profile?.name || 'account';
  delete store.accounts[store.activeId];
  store.activeId = Object.keys(store.accounts)[0] || null;
  saveStore(app, store);
  const info = getAccountInfo(app);
  return {
    ok: true,
    message: info.signedIn
      ? `Signed out of ${name} · switched to ${info.profile?.name}`
      : `Signed out of ${name}`,
    ...info,
  };
}

module.exports = {
  loginWithMicrosoft,
  getLaunchAuth,
  getCachedAuth,
  getAccountInfo,
  logoutMicrosoft,
  switchAccount,
  removeAccount,
  accountPath,
};
