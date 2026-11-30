const fs = require('fs');
const path = require('path');
const https = require('https');
const http = require('http');

/** Public cape CDN: other X Client players fetch these in-game via Cape Provider. */
const SUPABASE_URL = 'https://mtljucgqbhnptxncxapl.supabase.co';
const BUCKET = 'xclient-capes';
// Parity harness only: XCLIENT_HOST_PROXY sends fixed hosts to its fake server.
const via = (url) => (process.env.XCLIENT_HOST_PROXY ? url.replace(/^https:\/\//,`${process.env.XCLIENT_HOST_PROXY}/`) : url);

function normalizeUuid(uuid) {
  return String(uuid || '')
    .replace(/-/g, '')
    .toLowerCase()
    .trim();
}

/** UUID with hyphens (Cape Provider `$id`). */
function formatUuid(uuid) {
  const id = normalizeUuid(uuid);
  if (!/^[a-f0-9]{32}$/.test(id)) return '';
  return `${id.slice(0, 8)}-${id.slice(8, 12)}-${id.slice(12, 16)}-${id.slice(16, 20)}-${id.slice(20)}`;
}

/**
 * Approved capes only: moderated on exorcism.site (capeReview.cjs). Hyphenated UUID to match
 * Cape Provider `$id` (do NOT use $idNoHyphen: that mod replaces `$id` first and corrupts it).
 */
function publicCapeUrl(uuid) {
  const dashed = formatUuid(uuid);
  return dashed ? `${require('./capeReview.cjs').API_BASE}/capes/${dashed}.png` : '';
}

/** Cape Provider uriTemplate: the moderated public URL, `$id` only (hyphenated UUID). */
function capeProviderUriTemplate() {
  return require('./capeReview.cjs').capeProviderUriTemplate();
}

function statePath(app) {
  return path.join(app.getPath('appData'), '.xclient', 'cape-sync.json');
}

function uploadKeyPath(app) {
  return path.join(app.getPath('appData'), '.xclient', 'cape-upload.key');
}

/**
 * Upload credential for cape PNGs (storage upsert).
 * Prefer XCLIENT_CAPE_UPLOAD_KEY or %AppData%\.xclient\cape-upload.key.
 * Never use a generic service-role env var from unrelated projects.
 */
function uploadKey(app) {
  if (process.env.XCLIENT_CAPE_UPLOAD_KEY) return process.env.XCLIENT_CAPE_UPLOAD_KEY;
  try {
    const p = uploadKeyPath(app);
    if (fs.existsSync(p)) return fs.readFileSync(p, 'utf8').trim();
  } catch {
    /* ignore */
  }
  // Packaged builds may ship a dedicated cape upload key beside resources
  try {
    const candidates = [
      path.join(process.resourcesPath || '', 'cape-upload.key'),
      path.join(__dirname, 'cape-upload.key'),
    ];
    for (const c of candidates) {
      if (c && fs.existsSync(c)) {
        const key = fs.readFileSync(c, 'utf8').trim();
        if (key) {
          ensureUploadKey(app, key);
          return key;
        }
      }
    }
  } catch {
    /* ignore */
  }
  return '';
}

function ensureUploadKey(app, key) {
  if (!key) return;
  const p = uploadKeyPath(app);
  fs.mkdirSync(path.dirname(p), { recursive: true });
  if (!fs.existsSync(p)) fs.writeFileSync(p, key.trim(), 'utf8');
}

function loadState(app) {
  try {
    const file = statePath(app);
    if (!fs.existsSync(file)) return { activeCapeId: null, activeFilePath: null };
    return { activeCapeId: null, activeFilePath: null, ...JSON.parse(fs.readFileSync(file, 'utf8')) };
  } catch {
    return { activeCapeId: null, activeFilePath: null };
  }
}

function saveState(app, state) {
  const dir = path.dirname(statePath(app));
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(statePath(app), JSON.stringify(state, null, 2), 'utf8');
}

function requestBuffer(url, { method = 'GET', headers = {}, body = null } = {}) {
  return new Promise((resolve, reject) => {
    const dig = (current, redirects = 0) => {
      if (redirects > 8) {
        reject(new Error('Too many redirects'));
        return;
      }
      const u = new URL(current);
      const lib = u.protocol === 'https:' ? https : http;
      const req = lib.request(
        {
          protocol: u.protocol,
          hostname: u.hostname,
          port: u.port || undefined,
          path: u.pathname + u.search,
          method,
          headers,
        },
        (res) => {
          if (res.statusCode && res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
            const next = new URL(res.headers.location, current).toString();
            res.resume();
            dig(next, redirects + 1);
            return;
          }
          const chunks = [];
          res.on('data', (c) => chunks.push(c));
          res.on('end', () => {
            resolve({
              status: res.statusCode || 0,
              headers: res.headers,
              body: Buffer.concat(chunks),
            });
          });
        },
      );
      req.on('error', reject);
      if (body) req.write(body);
      req.end();
    };
    dig(url);
  });
}

function presenceSharingEnabled(app) {
  try {
    return !require('./privacy.cjs').isLocalOnly(app);
  } catch {
    return false;
  }
}

/** 1×1 PNG: cape bucket rejects JSON, so presence is an image object. */
const PRESENCE_PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==',
  'base64',
);

function presenceObjectKey(uuid) {
  const dashed = formatUuid(uuid);
  return dashed ? `presence/${dashed}.png` : '';
}

function publicPresenceUrl(uuid) {
  const key = presenceObjectKey(uuid);
  return key ? `${SUPABASE_URL}/storage/v1/object/public/${BUCKET}/${key}` : '';
}

const PRESENCE_API = process.env.XCLIENT_PRESENCE_API || 'https://exorcism.site/xclient/presence';

/** Random key for this install; the site lets only it refresh or remove this player's X. */
function presenceInstallKey(app) {
  const file = path.join(app.getPath('appData'), '.xclient', 'presence-install.key');
  try {
    const existing = fs.readFileSync(file, 'utf8').trim();
    if (existing.length >= 32) return existing;
  } catch {
    /* make one */
  }
  const key = require('crypto').randomBytes(32).toString('hex');
  try {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, key, 'utf8');
  } catch {
    /* still usable for this session */
  }
  return key;
}

/** Tell exorcism.site this player is on X Client (or no longer is). No shared upload key needed. */
async function sitePresence(app, uuid, method = 'POST') {
  const id = formatUuid(uuid);
  if (!id) return { ok: false, status: 0 };
  try {
    const res = await fetch(PRESENCE_API, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'User-Agent': 'X-Client' },
      body: JSON.stringify({ uuid: id, key: presenceInstallKey(app), remove: method === 'DELETE' }),
      signal: AbortSignal.timeout(10000),
    });
    return { ok: res.ok, status: res.status };
  } catch {
    return { ok: false, status: 0 };
  }
}

async function heartbeatPresence(app, uuid) {
  if (!presenceSharingEnabled(app)) return { ok: false, skipped: true, status: 0 };
  const site = await sitePresence(app, uuid, 'POST');
  const legacy = await heartbeatLegacyPresence(app, uuid).catch(() => ({ ok: false, status: 0 }));
  return { ok: site.ok || legacy.ok, status: site.ok ? site.status : legacy.status || site.status };
}

/** Old Supabase presence file, still read by X Client 1.0.5 and earlier. Needs the upload key. */
async function heartbeatLegacyPresence(app, uuid) {
  const objectKey = presenceObjectKey(uuid);
  const key = uploadKey(app);
  if (!objectKey || !key) return { ok: false, status: 0 };
  const body = PRESENCE_PNG;
  const url = via(`${SUPABASE_URL}/storage/v1/object/${BUCKET}/${objectKey}`);
  const headers = {
    apikey: key,
    Authorization: `Bearer ${key}`,
    'Content-Type': 'image/png',
    'x-upsert': 'true',
    'Content-Length': String(body.length),
  };
  let res = await requestBuffer(url, { method: 'POST', headers, body });
  if (!(res.status >= 200 && res.status < 300)) {
    res = await requestBuffer(url, { method: 'PUT', headers, body });
  }
  return { ok: res.status >= 200 && res.status < 300, status: res.status };
}

async function clearPresence(app, uuid) {
  sitePresence(app, uuid, 'DELETE').catch(() => {});
  const objectKey = presenceObjectKey(uuid);
  const key = uploadKey(app);
  if (!objectKey || !key) return { ok: false };
  const url = via(`${SUPABASE_URL}/storage/v1/object/${BUCKET}/${objectKey}`);
  const headers = {
    apikey: key,
    Authorization: `Bearer ${key}`,
  };
  try {
    await requestBuffer(url, { method: 'DELETE', headers });
  } catch {
    /* ignore */
  }
  return { ok: true };
}

let presenceTimer = null;

function startPresenceHeartbeat(app, uuid, onLog) {
  stopPresenceHeartbeat();
  if (!presenceSharingEnabled(app)) return;
  const id = formatUuid(uuid);
  if (!id) return;
  let announced = false;
  const beat = () => {
    heartbeatPresence(app, id)
      .then((r) => {
        if (announced || typeof onLog !== 'function') return;
        announced = true;
        if (r?.ok) {
          onLog('[X Client] X Client presence posted · others can see your tab X', 'info');
        } else {
          onLog(`[X Client] Presence heartbeat failed (${r?.status || 'no upload key'})`, 'warn');
        }
      })
      .catch((err) => {
        if (announced || typeof onLog !== 'function') return;
        announced = true;
        onLog(`[X Client] Presence heartbeat failed: ${err instanceof Error ? err.message : err}`, 'warn');
      });
  };
  beat();
  // Presence lasts 10 minutes on the site; refresh well inside that.
  presenceTimer = setInterval(beat, 4 * 60 * 1000);
}

function stopPresenceHeartbeat(app, uuid) {
  if (presenceTimer) {
    clearInterval(presenceTimer);
    presenceTimer = null;
  }
  if (app && uuid) {
    clearPresence(app, uuid).catch(() => {});
  }
}

function activeCapePath(app) {
  return path.join(app.getPath('appData'), '.xclient', 'cosmetics', 'active-cape.png');
}

/**
 * Write Cape Provider local files so the worn cape shows in-game for this player.
 * Folder/provider names must be alphanumeric (Cape Provider filters hyphens out).
 * owners.txt only accepts hyphenated UUIDs (length 36) and player names.
 */
function writeLocalCapeProviderFiles(gameDir, uuid, pngBuffer, playerName = '') {
  if (!gameDir || !pngBuffer) return null;
  const dashed = formatUuid(uuid);
  if (!dashed) return null;

  const ownersLines = [dashed];
  const name = String(playerName || '').trim();
  if (name && /^[A-Za-z0-9_]{3,16}$/.test(name)) {
    ownersLines.push(name);
  }
  const ownersText = `${ownersLines.join('\n')}\n`;

  const cfgRoot = path.join(gameDir, 'config', 'cape-provider');
  fs.mkdirSync(cfgRoot, { recursive: true });

  // Default local provider: config/cape-provider/cape.png → id local-simple-fs-default
  fs.writeFileSync(path.join(cfgRoot, 'cape.png'), pngBuffer);
  fs.writeFileSync(path.join(cfgRoot, 'owners.txt'), ownersText, 'utf8');
  fs.writeFileSync(path.join(cfgRoot, 'name.txt'), 'X Client Cape', 'utf8');

  // Extra alphanumeric simple-custom provider
  const dir = path.join(cfgRoot, 'simple-custom', 'xclientworn');
  fs.mkdirSync(dir, { recursive: true });
  fs.writeFileSync(path.join(dir, 'cape.png'), pngBuffer);
  fs.writeFileSync(path.join(dir, 'owners.txt'), ownersText, 'utf8');
  fs.writeFileSync(path.join(dir, 'name.txt'), 'X Client Cape', 'utf8');

  try {
    fs.rmSync(path.join(cfgRoot, 'simple-custom', 'xclient-worn'), { recursive: true, force: true });
  } catch {
    /* ignore */
  }

  return cfgRoot;
}

function clearLocalCapeProviderFiles(gameDir) {
  if (!gameDir) return;
  const cfgRoot = path.join(gameDir, 'config', 'cape-provider');
  for (const rel of [
    'cape.png',
    'owners.txt',
    'name.txt',
    path.join('simple-custom', 'xclientworn'),
    path.join('simple-custom', 'xclient-worn'),
  ]) {
    try {
      fs.rmSync(path.join(cfgRoot, rel), { recursive: true, force: true });
    } catch {
      /* ignore */
    }
  }
}

function clearCapeProviderTextureCache(gameDir) {
  if (!gameDir) return;
  const candidates = [
    path.join(gameDir, '.mods', 'cape-provider', 'texture-cache'),
    path.join(gameDir, 'config', 'cape-provider', 'texture-cache'),
  ];
  for (const dir of candidates) {
    try {
      fs.rmSync(dir, { recursive: true, force: true });
    } catch {
      /* ignore */
    }
  }
}

/**
 * Essential cosmetics override Cape Provider. While an X Client cape is worn,
 * disable Essential cosmetics so the custom cape can render.
 */
function setEssentialCosmeticsDisabled(gameDir, disabled) {
  const cfgPath = path.join(gameDir, 'essential', 'config.toml');
  if (!fs.existsSync(cfgPath)) return { ok: false, skipped: true };
  try {
    let text = fs.readFileSync(cfgPath, 'utf8');
    if (!/disable_cosmetics\s*=/.test(text)) return { ok: false, skipped: true };
    text = text.replace(
      /disable_cosmetics\s*=\s*(true|false)/i,
      `disable_cosmetics = ${disabled ? 'true' : 'false'}`,
    );
    fs.writeFileSync(cfgPath, text, 'utf8');
    return { ok: true, disabled };
  } catch (err) {
    return { ok: false, message: err instanceof Error ? err.message : String(err) };
  }
}

async function clearPublishedCape(app, uuid) {
  // Stop other players seeing it: withdraws the cape (pending and approved) from review.
  if (!formatUuid(uuid)) return { ok: false, message: 'Invalid UUID' };
  const review = require('./capeReview.cjs');
  if (!review.reviewState(app).status) return { ok: true, skipped: true };
  return review.withdraw(app);
}

async function wearCustomCape(app, { uuid, filePath, capeId, title, gameDir, playerName } = {}) {
  const id = normalizeUuid(uuid);
  if (!id) return { ok: false, message: 'Sign in before wearing a cape.' };
  if (!filePath || !fs.existsSync(filePath)) {
    return { ok: false, message: 'Cape file not found.' };
  }

  const resolvedGameDir =
    gameDir || path.join(app.getPath('appData'), '.xclient');
  fs.mkdirSync(resolvedGameDir, { recursive: true });

  let buf = fs.readFileSync(filePath);
  if (!buf.length || buf[0] !== 0x89 || buf[1] !== 0x50) {
    return { ok: false, message: 'Cape file is not a PNG.' };
  }
  try {
    const { bakeElytraPng } = require('./elytraBake.cjs');
    buf = bakeElytraPng(buf);
  } catch {
    /* keep original cape if bake fails */
  }

  // Canonical saved cape: this is what launch re-applies every time
  const savedPath = activeCapePath(app);
  fs.mkdirSync(path.dirname(savedPath), { recursive: true });
  fs.writeFileSync(savedPath, buf);

  let player = String(playerName || '').trim();
  if (!player) {
    try {
      const { getAccountInfo } = require('./auth.cjs');
      player = getAccountInfo(app)?.profile?.name || '';
    } catch {
      player = '';
    }
  }

  try {
    writeLocalCapeProviderFiles(resolvedGameDir, id, buf, player);
    clearCapeProviderTextureCache(resolvedGameDir);
    setEssentialCosmeticsDisabled(resolvedGameDir, true);
  } catch (err) {
    return {
      ok: false,
      message: `Could not equip cape in-game: ${err instanceof Error ? err.message : err}`,
    };
  }

  // Share with other X Client players: sent for review, visible to others only once a moderator
  // approves it. The same image is not resent (launch re-applies the worn cape every time).
  let publishedUrl = null;
  let shareNote = '';
  const review = await require('./capeReview.cjs').submitForReview(app, buf);
  if (!review.ok) {
    shareNote = ` Not shared yet: ${review.message}`;
  } else if (review.status === 'approved') {
    publishedUrl = publicCapeUrl(id);
    shareNote = ' Approved: other X Client players can see it.';
  } else if (review.status === 'pending') {
    shareNote = ' Sent for review: other players see it once a moderator approves it. Until then only you can see it.';
  }

  saveState(app, {
    activeCapeId: capeId || null,
    activeFilePath: savedPath,
    sourceFilePath: filePath,
    title: title || null,
    publishedUrl,
    playerName: player || null,
    updatedAt: Date.now(),
    gameDir: resolvedGameDir,
  });

  return {
    ok: true,
    url: publishedUrl,
    gameDir: resolvedGameDir,
    filePath: savedPath,
    message: `Equipped “${title || 'cape'}” as your cape.${shareNote} Restart Minecraft (Fabric) if it’s already open.`,
    ...loadState(app),
  };
}

async function clearCustomCape(app, { uuid, gameDir } = {}) {
  const id = normalizeUuid(uuid);
  const resolvedGameDir =
    gameDir || path.join(app.getPath('appData'), '.xclient');
  if (id) await clearPublishedCape(app, id);
  try {
    const saved = activeCapePath(app);
    if (fs.existsSync(saved)) fs.unlinkSync(saved);
  } catch {
    /* ignore */
  }
  clearLocalCapeProviderFiles(resolvedGameDir);
  clearCapeProviderTextureCache(resolvedGameDir);
  setEssentialCosmeticsDisabled(resolvedGameDir, false);
  saveState(app, {
    activeCapeId: null,
    activeFilePath: null,
    sourceFilePath: null,
    publishedUrl: null,
    title: null,
    updatedAt: Date.now(),
  });
  return { ok: true, message: 'Cleared your X Client cape.' };
}

function getCapeSyncState(app) {
  return {
    ok: true,
    ...loadState(app),
    publicTemplate: capeProviderUriTemplate(),
    configured: true,
    review: require('./capeReview.cjs').reviewState(app),
    activeCapePath: activeCapePath(app),
  };
}

async function republishActiveCape(app, uuid, gameDir, playerName) {
  const state = loadState(app);
  const saved = activeCapePath(app);
  const filePath =
    (fs.existsSync(saved) && saved) ||
    (state.activeFilePath && fs.existsSync(state.activeFilePath) && state.activeFilePath) ||
    null;
  if (!filePath) {
    return { ok: true, skipped: true };
  }
  return wearCustomCape(app, {
    uuid,
    filePath,
    capeId: state.activeCapeId,
    title: state.title,
    gameDir,
    playerName: playerName || state.playerName,
  });
}

module.exports = {
  heartbeatPresence,
  wearCustomCape,
  clearCustomCape,
  getCapeSyncState,
  republishActiveCape,
  ensureUploadKey,
  writeLocalCapeProviderFiles,
  clearLocalCapeProviderFiles,
  clearCapeProviderTextureCache,
  setEssentialCosmeticsDisabled,
  activeCapePath,
  publicCapeUrl,
  capeProviderUriTemplate,
  startPresenceHeartbeat,
  stopPresenceHeartbeat,
  clearPublishedCape,
  publicPresenceUrl,
  normalizeUuid,
  formatUuid,
  BUCKET,
  SUPABASE_URL,
};
