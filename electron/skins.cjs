const fs = require('fs');
const path = require('path');
const { File } = require('node:buffer');
const { getCachedAuth, getLaunchAuth } = require('./auth.cjs');

const PROFILE_URL = 'https://api.minecraftservices.com/minecraft/profile';
const SKINS_URL = 'https://api.minecraftservices.com/minecraft/profile/skins';
const SKIN_ACTIVE_URL = 'https://api.minecraftservices.com/minecraft/profile/skins/active';
const CAPE_ACTIVE_URL = 'https://api.minecraftservices.com/minecraft/profile/capes/active';

async function ensureToken(app, { allowCached = false } = {}) {
  const auth = allowCached ? getCachedAuth(app) : await getLaunchAuth(app);
  if (!auth.ok || !auth.auth?.access_token) {
    if (allowCached) {
      return ensureToken(app, { allowCached: false });
    }
    return {
      ok: false,
      needsLogin: !auth.transient,
      message: auth.message || 'Sign in with Microsoft to manage skins.',
      token: null,
      profile: auth.profile || null,
    };
  }
  return {
    ok: true,
    needsLogin: false,
    message: auth.message,
    token: auth.auth.access_token,
    profile: auth.profile,
  };
}

async function apiJson(token, url, options = {}) {
  const res = await fetch(url, {
    cache: 'no-store',
    ...options,
    headers: {
      Accept: 'application/json',
      Authorization: `Bearer ${token}`,
      'Cache-Control': 'no-cache',
      Pragma: 'no-cache',
      ...(options.headers || {}),
    },
  });
  const text = await res.text();
  let data = null;
  if (text) {
    try {
      data = JSON.parse(text);
    } catch {
      data = { raw: text };
    }
  }
  if (!res.ok) {
    const msg =
      data?.errorMessage ||
      data?.error ||
      data?.message ||
      `Request failed (${res.status})`;
    const err = new Error(msg);
    err.status = res.status;
    err.data = data;
    throw err;
  }
  return data;
}

function rememberedCapePath(app, uuid) {
  const id = String(uuid || '').replace(/-/g, '').toLowerCase();
  return path.join(app.getPath('appData'), '.xclient', `mojang-capes-${id || 'unknown'}.json`);
}

function loadRememberedCapes(app, uuid) {
  try {
    const raw = JSON.parse(fs.readFileSync(rememberedCapePath(app, uuid), 'utf8'));
    return Array.isArray(raw.capes) ? raw.capes : [];
  } catch {
    return [];
  }
}

function saveRememberedCapes(app, uuid, capes) {
  try {
    const file = rememberedCapePath(app, uuid);
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, JSON.stringify({ capes, updatedAt: Date.now() }, null, 2), 'utf8');
  } catch {
    /* ignore */
  }
}

function unionCapes(...lists) {
  const byId = new Map();
  const byUrl = new Map();
  for (const list of lists) {
    if (!Array.isArray(list)) continue;
    for (const cape of list) {
      if (!cape) continue;
      const id = String(cape.id || '');
      const url = String(cape.url || '');
      if (url && byUrl.has(url)) {
        const prev = byUrl.get(url);
        if (String(prev.id).startsWith('session-') && id && !id.startsWith('session-')) {
          byId.delete(prev.id);
          byId.set(id, { ...cape, id, url, state: String(cape.state || prev.state || 'INACTIVE').toUpperCase() });
          byUrl.set(url, byId.get(id));
        }
        continue;
      }
      if (!id && !url) continue;
      const entry = {
        id: id || `session-${url.slice(-16)}`,
        state: String(cape.state || 'INACTIVE').toUpperCase(),
        url,
        alias: String(cape.alias || cape.id || 'Cape'),
      };
      byId.set(entry.id, entry);
      if (url) byUrl.set(url, entry);
    }
  }
  return [...byId.values()];
}

/** The account's live textures from Mojang's public session server (no sign-in needed). */
async function fetchSessionTextures(uuid) {
  const id = String(uuid || '').replace(/-/g, '');
  if (!/^[a-fA-F0-9]{32}$/.test(id)) return null;
  try {
    const res = await fetch(`https://sessionserver.mojang.com/session/minecraft/profile/${id}?unsigned=true`, {
      cache: 'no-store',
      headers: { Accept: 'application/json', 'Cache-Control': 'no-cache' },
      signal: AbortSignal.timeout(8000),
    });
    if (!res.ok) return null;
    const data = await res.json();
    const prop = (data.properties || []).find((p) => p.name === 'textures');
    if (!prop?.value) return null;
    const tex = JSON.parse(Buffer.from(prop.value, 'base64').toString('utf8'))?.textures || {};
    return {
      name: data.name ? String(data.name) : null,
      skinUrl: tex.SKIN?.url ? String(tex.SKIN.url) : null,
      slim: String(tex.SKIN?.metadata?.model || '').toLowerCase() === 'slim',
      capeUrl: tex.CAPE?.url ? String(tex.CAPE.url) : null,
    };
  } catch {
    return null;
  }
}

function sessionCapeEntry(url) {
  return {
    id: `session-${String(url).replace(/\W/g, '').slice(-18)}`,
    state: 'ACTIVE',
    url: String(url),
    alias: 'Account cape',
  };
}

async function fetchSessionCape(uuid) {
  const tex = await fetchSessionTextures(uuid);
  return tex?.capeUrl ? sessionCapeEntry(tex.capeUrl) : null;
}

function lastSkinPath(app, uuid) {
  const id = String(uuid || '').replace(/-/g, '').toLowerCase();
  return path.join(app.getPath('appData'), '.xclient', `mojang-skin-${id || 'unknown'}.json`);
}

/** Remember the last skin Mojang confirmed, so a failed lookup never falls back to a stale copy. */
function saveLastSkin(app, profile) {
  if (!profile?.uuid || !profile.activeSkin?.url) return;
  try {
    fs.writeFileSync(
      lastSkinPath(app, profile.uuid),
      JSON.stringify({ name: profile.name, activeSkin: profile.activeSkin, updatedAt: Date.now() }, null, 2),
      'utf8',
    );
  } catch {
    /* ignore */
  }
}

function loadLastSkin(app, uuid) {
  try {
    const raw = JSON.parse(fs.readFileSync(lastSkinPath(app, uuid), 'utf8'));
    return raw?.activeSkin?.url ? raw : null;
  } catch {
    return null;
  }
}

/**
 * When the signed-in profile API can't be reached, still show the skin the account really
 * has: Mojang's public session server first, then the last skin we saw for this account.
 * (The old fallback, mc-heads.net, caches skins for hours and showed an outdated skin.)
 */
async function fallbackSkinProfile(app, fallbackProfile, remembered, message) {
  const uuid = String(fallbackProfile?.uuid || '').replace(/-/g, '');
  if (!uuid) return null;
  const tex = await fetchSessionTextures(uuid);
  let activeSkin = null;
  if (tex?.skinUrl) {
    activeSkin = { id: 'session-skin', state: 'ACTIVE', url: tex.skinUrl, variant: tex.slim ? 'SLIM' : 'CLASSIC' };
  } else {
    activeSkin = loadLastSkin(app, uuid)?.activeSkin || null;
  }
  if (!activeSkin) return null;
  const sessionCape = tex?.capeUrl ? sessionCapeEntry(tex.capeUrl) : null;
  const capes = unionCapes(remembered, sessionCape ? [sessionCape] : []).map((c) =>
    sessionCape && c.url === sessionCape.url ? { ...c, state: 'ACTIVE' } : { ...c, state: 'INACTIVE' },
  );
  const profile = normalizeProfile(
    { id: uuid, name: tex?.name || fallbackProfile?.name, skins: [activeSkin], capes },
    fallbackProfile,
  );
  return { ...profile, stale: true, message: message || profile.message };
}

function normalizeProfile(data, fallbackProfile) {
  const skins = Array.isArray(data?.skins)
    ? data.skins.map((s) => ({
        id: String(s.id || ''),
        state: String(s.state || 'INACTIVE').toUpperCase(),
        url: String(s.url || ''),
        variant: String(s.variant || 'CLASSIC').toUpperCase(),
      }))
    : [];
  const capes = Array.isArray(data?.capes)
    ? data.capes.map((c) => ({
        id: String(c.id || ''),
        state: String(c.state || 'INACTIVE').toUpperCase(),
        url: String(c.url || ''),
        alias: String(c.alias || c.id || 'Cape'),
      }))
    : [];

  const activeSkin = skins.find((s) => s.state === 'ACTIVE') || skins[0] || null;
  const activeCape = capes.find((c) => c.state === 'ACTIVE') || null;
  const uuid = String(data?.id || fallbackProfile?.uuid || '').replace(/-/g, '');
  const name = String(data?.name || fallbackProfile?.name || 'Player');

  return {
    ok: true,
    name,
    uuid,
    skins,
    capes,
    activeSkin,
    activeCape,
    skinUrl: activeSkin?.url || null,
    capeUrl: activeCape?.url || null,
    preview: {
      avatar: uuid ? `https://mc-heads.net/avatar/${uuid}/128` : null,
      body: uuid ? `https://mc-heads.net/body/${uuid}/${Date.now() % 100000}` : null,
      bust: uuid ? `https://mc-heads.net/player/${uuid}/160` : null,
    },
    message: `Loaded skins for ${name}`,
  };
}

async function getSkinProfile(app, { allowCached = false } = {}) {
  const gate = await ensureToken(app, { allowCached });
  if (!gate.ok) {
    if (!gate.needsLogin && gate.profile?.uuid) {
      const fallback = await fallbackSkinProfile(app, gate.profile, loadRememberedCapes(app, gate.profile.uuid), gate.message);
      if (fallback) return fallback;
    }
    return {
      ok: false,
      needsLogin: true,
      message: gate.message,
      skins: [],
      capes: [],
      activeSkin: null,
      activeCape: null,
      preview: { avatar: null, body: null, bust: null },
    };
  }
  const uuid = gate.profile?.uuid || '';
  const remembered = loadRememberedCapes(app, uuid);
  try {
    const data = await apiJson(gate.token, PROFILE_URL);
    const profile = normalizeProfile(data, gate.profile);
    const sessionCape = await fetchSessionCape(profile.uuid || uuid);
    profile.capes = unionCapes(remembered, profile.capes, sessionCape ? [sessionCape] : []);
    if (sessionCape && !profile.activeCape) {
      const match = profile.capes.find((c) => c.url === sessionCape.url);
      if (match) {
        match.state = 'ACTIVE';
        profile.activeCape = match;
        profile.capeUrl = match.url;
      }
    } else if (profile.activeCape) {
      profile.capes = profile.capes.map((c) =>
        c.id === profile.activeCape.id || c.url === profile.activeCape.url
          ? { ...c, state: 'ACTIVE' }
          : { ...c, state: c.state === 'ACTIVE' ? 'INACTIVE' : c.state },
      );
    }
    saveRememberedCapes(app, profile.uuid || uuid, profile.capes);
    saveLastSkin(app, profile);
    return profile;
  } catch (err) {
    if (allowCached && (err.status === 401 || err.status === 403)) {
      return getSkinProfile(app, { allowCached: false });
    }
    // An expired / rejected sign-in must still reach the renderer as needsLogin so it asks to sign in again.
    const authFailed = err.status === 401 || err.status === 403;
    if (!authFailed) {
      const fallback = await fallbackSkinProfile(app, gate.profile, remembered, err instanceof Error ? err.message : '');
      if (fallback) return fallback;
    }
    return {
      ok: false,
      needsLogin: err.status === 401 || err.status === 403,
      message: err instanceof Error ? err.message : 'Could not load skin profile',
      skins: [],
      capes: remembered,
      activeSkin: null,
      activeCape: null,
      preview: { avatar: null, body: null, bust: null },
    };
  }
}

async function uploadSkin(app, { filePath, variant = 'classic' } = {}) {
  const gate = await ensureToken(app);
  if (!gate.ok) {
    return { ok: false, needsLogin: true, message: gate.message };
  }
  if (!filePath || !fs.existsSync(filePath)) {
    return { ok: false, message: 'Pick a valid skin PNG first.' };
  }
  const ext = path.extname(filePath).toLowerCase();
  if (ext !== '.png') {
    return { ok: false, message: 'Skins must be a .png file (64×64 or 64×32).' };
  }

  const model = String(variant).toLowerCase() === 'slim' ? 'slim' : 'classic';
  const buf = fs.readFileSync(filePath);
  if (buf.length < 64 || buf.length > 5_000_000) {
    return { ok: false, message: 'Skin file looks invalid or is too large.' };
  }

  try {
    const form = new FormData();
    form.append('variant', model);
    form.append('file', new File([buf], path.basename(filePath) || 'skin.png', { type: 'image/png' }));

    const res = await fetch(SKINS_URL, {
      method: 'POST',
      headers: {
        Authorization: `Bearer ${gate.token}`,
        Accept: 'application/json',
      },
      body: form,
    });
    const text = await res.text();
    let data = null;
    try {
      data = text ? JSON.parse(text) : null;
    } catch {
      data = null;
    }
    if (!res.ok) {
      return {
        ok: false,
        message: data?.errorMessage || data?.error || `Skin upload failed (${res.status})`,
      };
    }
    const profile = normalizeProfile(data || (await apiJson(gate.token, PROFILE_URL)), gate.profile);
    saveLastSkin(app, profile);
    return {
      ...profile,
      ok: true,
      message: `Skin uploaded for ${profile.name}`,
    };
  } catch (err) {
    return {
      ok: false,
      message: err instanceof Error ? err.message : 'Skin upload failed',
    };
  }
}

async function setSkinFromUrl(app, { url, variant = 'classic' } = {}) {
  const gate = await ensureToken(app);
  if (!gate.ok) {
    return { ok: false, needsLogin: true, message: gate.message };
  }
  const skinUrl = String(url || '').trim();
  if (!/^https:\/\//i.test(skinUrl)) {
    return { ok: false, message: 'Enter a direct HTTPS link to a skin PNG.' };
  }
  const model = String(variant).toLowerCase() === 'slim' ? 'slim' : 'classic';
  try {
    const data = await apiJson(gate.token, SKINS_URL, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ variant: model, url: skinUrl }),
    });
    const profile = normalizeProfile(data, gate.profile);
    return { ...profile, ok: true, message: `Skin applied for ${profile.name}` };
  } catch (err) {
    return { ok: false, message: err instanceof Error ? err.message : 'Could not apply skin URL' };
  }
}

async function resetSkin(app) {
  const gate = await ensureToken(app);
  if (!gate.ok) {
    return { ok: false, needsLogin: true, message: gate.message };
  }
  try {
    const data = await apiJson(gate.token, SKIN_ACTIVE_URL, { method: 'DELETE' });
    const profile = normalizeProfile(data || (await apiJson(gate.token, PROFILE_URL)), gate.profile);
    return { ...profile, ok: true, message: 'Skin reset to default' };
  } catch (err) {
    return { ok: false, message: err instanceof Error ? err.message : 'Could not reset skin' };
  }
}

async function activateCape(app, capeId) {
  const gate = await ensureToken(app);
  if (!gate.ok) {
    return { ok: false, needsLogin: true, message: gate.message };
  }
  const id = String(capeId || '').trim();
  if (!id) return { ok: false, message: 'Pick a cape first.' };
  try {
    const data = await apiJson(gate.token, CAPE_ACTIVE_URL, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ capeId: id }),
    });
    const profile = normalizeProfile(data || (await apiJson(gate.token, PROFILE_URL)), gate.profile);
    const alias = profile.activeCape?.alias || 'Cape';
    return { ...profile, ok: true, message: `Equipped ${alias}` };
  } catch (err) {
    return { ok: false, message: err instanceof Error ? err.message : 'Could not equip cape' };
  }
}

async function hideCape(app) {
  const gate = await ensureToken(app);
  if (!gate.ok) {
    return { ok: false, needsLogin: true, message: gate.message };
  }
  try {
    const data = await apiJson(gate.token, CAPE_ACTIVE_URL, { method: 'DELETE' });
    const profile = normalizeProfile(data || (await apiJson(gate.token, PROFILE_URL)), gate.profile);
    return { ...profile, ok: true, message: 'Cape hidden' };
  } catch (err) {
    return { ok: false, message: err instanceof Error ? err.message : 'Could not hide cape' };
  }
}

/**
 * Look up a Minecraft username and pull their current skin texture.
 * When apply=true, downloads into the cosmetics library and uploads to the signed-in account.
 */
async function fetchSkinByUsername(app, { name, variant = 'classic', apply = true } = {}) {
  const username = String(name || '').trim();
  if (!/^[A-Za-z0-9_]{1,16}$/.test(username)) {
    return {
      ok: false,
      message: 'Enter a valid Minecraft username (1 to 16 letters, numbers, or _).',
    };
  }

  let uuid = '';
  let correctName = username;
  try {
    const res = await fetch(
      `https://api.mojang.com/users/profiles/minecraft/${encodeURIComponent(username)}`,
      { headers: { Accept: 'application/json' } },
    );
    if (res.status === 204 || res.status === 404) {
      return { ok: false, message: `No Minecraft account named “${username}”` };
    }
    if (!res.ok) {
      return { ok: false, message: `Could not look up “${username}” (${res.status})` };
    }
    const data = await res.json();
    uuid = String(data.id || '').replace(/-/g, '');
    correctName = String(data.name || username);
    if (!uuid) {
      return { ok: false, message: `No Minecraft account named “${username}”` };
    }
  } catch (err) {
    return {
      ok: false,
      message: err instanceof Error ? err.message : 'Player lookup failed',
    };
  }

  // Stable direct PNG: works for preview and download
  const skinUrl = `https://mc-heads.net/skin/${uuid}`;
  const headUrl = `https://mc-heads.net/avatar/${uuid}/64`;

  if (!apply) {
    return {
      ok: true,
      message: `Found ${correctName}`,
      playerName: correctName,
      uuid,
      skinUrl,
      headUrl,
      previewUrl: skinUrl,
    };
  }

  try {
    const { importFromUrl } = require('./cosmetics.cjs');
    const saved = await importFromUrl(app, {
      kind: 'skin',
      url: skinUrl,
      title: `${correctName}'s skin`,
      source: 'player',
    });
    if (!saved?.ok || !saved.filePath) {
      // Fallback: ask Mojang to pull the texture URL themselves
      const applied = await setSkinFromUrl(app, { url: skinUrl, variant });
      return {
        ...applied,
        playerName: correctName,
        uuid,
        skinUrl,
        headUrl,
        previewUrl: skinUrl,
        message: applied.ok
          ? `Applied ${correctName}'s skin`
          : saved?.message || applied.message || 'Could not download that skin',
      };
    }

    const uploaded = await uploadSkin(app, {
      filePath: saved.filePath,
      variant,
    });
    return {
      ...uploaded,
      playerName: correctName,
      uuid,
      skinUrl,
      headUrl,
      previewUrl: saved.entry?.dataUrl || skinUrl,
      entry: saved.entry,
      skins: saved.skins,
      capes: saved.capes,
      message: uploaded.ok
        ? `Applied ${correctName}'s skin`
        : uploaded.message || 'Skin downloaded but upload failed',
    };
  } catch (err) {
    return {
      ok: false,
      playerName: correctName,
      uuid,
      skinUrl,
      headUrl,
      previewUrl: skinUrl,
      message: err instanceof Error ? err.message : 'Could not fetch that skin',
    };
  }
}

module.exports = {
  getSkinProfile,
  uploadSkin,
  setSkinFromUrl,
  fetchSkinByUsername,
  resetSkin,
  activateCape,
  hideCape,
};
