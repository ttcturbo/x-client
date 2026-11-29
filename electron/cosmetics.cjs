const fs = require('fs');
const path = require('path');
const crypto = require('crypto');
const https = require('https');
const http = require('http');
const { pathToFileURL } = require('url');
const AdmZip = require('adm-zip');

// The parity harness sends fixed hosts to a local fake server (unset: the real ones).
const via = (url) => (process.env.XCLIENT_HOST_PROXY ? url.replace(/^https:\/\//, `${process.env.XCLIENT_HOST_PROXY}/`) : url);
const MODRINTH_API = process.env.XCLIENT_MODRINTH_API || 'https://api.modrinth.com';

function cosmeticsRoot(app) {
  return path.join(app.getPath('appData'), '.xclient', 'cosmetics');
}

function ensureDirs(app) {
  const root = cosmeticsRoot(app);
  for (const sub of ['skins', 'capes', 'cache']) {
    fs.mkdirSync(path.join(root, sub), { recursive: true });
  }
  return root;
}

function indexPath(app) {
  return path.join(cosmeticsRoot(app), 'library.json');
}

function loadIndex(app) {
  ensureDirs(app);
  const file = indexPath(app);
  if (!fs.existsSync(file)) return { skins: [], capes: [] };
  try {
    const raw = JSON.parse(fs.readFileSync(file, 'utf8'));
    return {
      skins: Array.isArray(raw.skins) ? raw.skins : [],
      capes: Array.isArray(raw.capes) ? raw.capes : [],
    };
  } catch {
    return { skins: [], capes: [] };
  }
}

function saveIndex(app, index) {
  ensureDirs(app);
  fs.writeFileSync(indexPath(app), JSON.stringify(index, null, 2), 'utf8');
}

function toDataUrl(filePath) {
  const buf = fs.readFileSync(filePath);
  return `data:image/png;base64,${buf.toString('base64')}`;
}

function entryFromFile(kind, filePath, meta = {}) {
  const id = meta.id || `${kind}-${crypto.createHash('sha1').update(filePath + Date.now()).digest('hex').slice(0, 10)}`;
  return {
    id,
    kind,
    title: meta.title || path.basename(filePath, path.extname(filePath)),
    filePath,
    source: meta.source || 'local',
    projectId: meta.projectId || null,
    addedAt: Date.now(),
    ...(meta.variant ? { variant: meta.variant === 'slim' ? 'slim' : 'classic' } : {}),
    ...(meta.hash ? { hash: meta.hash } : {}),
    dataUrl: toDataUrl(filePath),
  };
}

const LIBRARY_LIMIT = 120;

function hashBuffer(buf) {
  return crypto.createHash('sha1').update(buf).digest('hex');
}

function entryHash(item) {
  if (item.hash) return item.hash;
  try {
    item.hash = hashBuffer(fs.readFileSync(item.filePath));
  } catch {
    item.hash = '';
  }
  return item.hash;
}

/** Newest first; favorites are never pruned, everything else keeps the newest LIBRARY_LIMIT. */
function trimList(list) {
  let kept = 0;
  return list.filter((item) => {
    if (item.favorite || item.source === 'builtin') return true;
    kept += 1;
    return kept <= LIBRARY_LIMIT;
  });
}

/**
 * Adds a freshly written texture to the library. The same picture saved twice reuses the
 * existing entry (moved to the top) instead of filling the library with copies.
 */
function addToLibrary(app, type, dest, meta = {}) {
  const buf = fs.readFileSync(dest);
  const hash = hashBuffer(buf);
  const index = loadIndex(app);
  const key = type === 'cape' ? 'capes' : 'skins';
  const existingIdx = index[key].findIndex(
    (item) => item?.filePath && item.filePath !== dest && fs.existsSync(item.filePath) && entryHash(item) === hash,
  );
  let entry;
  if (existingIdx >= 0) {
    try {
      fs.unlinkSync(dest);
    } catch {
      /* ignore */
    }
    [entry] = index[key].splice(existingIdx, 1);
    if (meta.variant && !entry.variant) entry.variant = meta.variant === 'slim' ? 'slim' : 'classic';
    entry.usedAt = Date.now();
    index[key].unshift(entry);
  } else {
    entry = entryFromFile(type, dest, { ...meta, hash });
    delete entry.dataUrl;
    index[key].unshift(entry);
  }
  index.skins = trimList(index.skins);
  index.capes = trimList(index.capes);
  saveIndex(app, index);
  return { ...entry, kind: type, dataUrl: toDataUrl(entry.filePath), reused: existingIdx >= 0 };
}

/** Star / unstar, remember the model (classic/slim), or rename a saved skin or cape. */
function updateCosmetic(app, { id, kind, favorite, variant, title } = {}) {
  const index = loadIndex(app);
  const key = kind === 'cape' ? 'capes' : 'skins';
  const item = index[key].find((i) => i.id === id);
  if (!item) return { ok: false, message: 'That item is no longer saved.', ...listCosmetics(app) };
  if (typeof favorite === 'boolean') item.favorite = favorite;
  if (variant === 'slim' || variant === 'classic') item.variant = variant;
  if (typeof title === 'string' && title.trim()) item.title = title.trim().slice(0, 48);
  saveIndex(app, index);
  return {
    ok: true,
    message:
      typeof favorite === 'boolean'
        ? favorite
          ? `Added “${item.title}” to favorites`
          : `Removed “${item.title}” from favorites`
        : 'Saved',
    ...listCosmetics(app),
  };
}

const BUILTIN_CAPE_ID = 'builtin-xclient-cape';
const BUILTIN_CAPE_TITLE = 'X Client';

function bundledCapePath() {
  return path.join(__dirname, 'assets', 'x-client-cape.png');
}

function ensureBuiltinCapes(app) {
  const bundled = bundledCapePath();
  if (!fs.existsSync(bundled)) return;

  ensureDirs(app);
  const dest = path.join(cosmeticsRoot(app), 'capes', 'x-client-cape.png');
  try {
    fs.copyFileSync(bundled, dest);
  } catch {
    return;
  }

  const index = loadIndex(app);
  const existingIdx = index.capes.findIndex((c) => c.id === BUILTIN_CAPE_ID);
  const entry = {
    id: BUILTIN_CAPE_ID,
    kind: 'cape',
    title: BUILTIN_CAPE_TITLE,
    filePath: dest,
    source: 'builtin',
    projectId: null,
    addedAt: existingIdx >= 0 ? index.capes[existingIdx].addedAt || Date.now() : Date.now(),
  };

  if (existingIdx >= 0) {
    index.capes[existingIdx] = { ...index.capes[existingIdx], ...entry };
    // Keep branded cape near the top of My files
    if (existingIdx > 0) {
      const [item] = index.capes.splice(existingIdx, 1);
      index.capes.unshift(item);
    }
  } else {
    index.capes.unshift(entry);
  }
  saveIndex(app, index);
}

function listCosmetics(app) {
  ensureBuiltinCapes(app);
  const index = loadIndex(app);
  const hydrate = (items, kind) =>
    items
      .map((item) => {
        if (!item?.filePath || !fs.existsSync(item.filePath)) return null;
        return {
          ...item,
          kind,
          dataUrl: toDataUrl(item.filePath),
        };
      })
      .filter(Boolean);
  return {
    ok: true,
    skins: hydrate(index.skins, 'skin'),
    capes: hydrate(index.capes, 'cape'),
  };
}

function importCosmeticFile(app, { kind, filePath, title, source = 'local', projectId = null, variant } = {}) {
  if (!filePath || !fs.existsSync(filePath)) {
    return { ok: false, message: 'File not found.' };
  }
  if (path.extname(filePath).toLowerCase() !== '.png') {
    return { ok: false, message: 'Please choose a .png file.' };
  }
  const type = kind === 'cape' ? 'cape' : 'skin';
  ensureDirs(app);
  const destDir = path.join(cosmeticsRoot(app), type === 'cape' ? 'capes' : 'skins');
  const base = `${Date.now()}-${path.basename(filePath).replace(/[^\w.-]+/g, '_')}`;
  const dest = path.join(destDir, base.endsWith('.png') ? base : `${base}.png`);
  fs.copyFileSync(filePath, dest);

  const entry = addToLibrary(app, type, dest, { title, source, projectId, variant });
  return {
    ok: true,
    entry,
    filePath: entry.filePath,
    message: type === 'cape' ? `Saved cape “${entry.title}”` : `Saved skin “${entry.title}”`,
    ...listCosmetics(app),
  };
}

function removeCosmetic(app, { id, kind } = {}) {
  const index = loadIndex(app);
  const key = kind === 'cape' ? 'capes' : 'skins';
  const item = index[key].find((i) => i.id === id);
  if (item?.source === 'builtin' || id === BUILTIN_CAPE_ID) {
    return {
      ok: false,
      message: 'The X Client cape can’t be removed.',
      ...listCosmetics(app),
    };
  }
  index[key] = index[key].filter((i) => i.id !== id);
  saveIndex(app, index);
  if (item?.filePath && fs.existsSync(item.filePath)) {
    try {
      fs.unlinkSync(item.filePath);
    } catch {
      /* ignore */
    }
  }
  return { ok: true, message: 'Removed from library', ...listCosmetics(app) };
}

async function downloadBufferViaElectronSession(url) {
  let host = '';
  try {
    host = new URL(url).hostname;
  } catch {
    return null;
  }
  if (!host.includes('skinmc.net')) return null;
  try {
    // eslint-disable-next-line global-require
    const { session } = require('electron');
    const { SESSION_PARTITION } = require('./skinmcCapes.cjs');
    const ses = session.fromPartition(SESSION_PARTITION);
    if (typeof ses.fetch !== 'function') return null;
    const res = await ses.fetch(url, {
      headers: {
        'User-Agent':
          'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/122.0.0.0 Safari/537.36',
        Accept: '*/*',
        Referer: 'https://skinmc.net/capes/custom',
      },
    });
    if (!res.ok) return null;
    const ab = await res.arrayBuffer();
    return Buffer.from(ab);
  } catch {
    return null;
  }
}

function downloadBuffer(url) {
  return downloadBufferViaElectronSession(url).then((viaSession) => {
    if (viaSession && viaSession.length > 0) return viaSession;
    return new Promise((resolve, reject) => {
      const dig = (current, redirects = 0) => {
        if (redirects > 8) {
          reject(new Error('Too many redirects'));
          return;
        }
        const lib = current.startsWith('https') ? https : http;
        let referer = 'https://www.minecraftskins.com/';
        try {
          const host = new URL(current).hostname;
          if (host.includes('skinmc.net')) referer = 'https://skinmc.net/capes/custom';
        } catch {
          /* ignore */
        }
        const req = lib.get(
          current,
          {
            headers: {
              'User-Agent':
                'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/122.0.0.0 Safari/537.36',
              Accept: '*/*',
              Referer: referer,
            },
          },
          (res) => {
            if (res.statusCode && res.statusCode >= 300 && res.statusCode < 400 && res.headers.location) {
              const next = new URL(res.headers.location, current).toString();
              res.resume();
              dig(next, redirects + 1);
              return;
            }
            if (!res.statusCode || res.statusCode >= 400) {
              res.resume();
              reject(new Error(`Download failed (${res.statusCode})`));
              return;
            }
            const chunks = [];
            res.on('data', (c) => chunks.push(c));
            // A dropped connection used to leave the import waiting forever (no 'end' comes).
            res.on('error', reject);
            res.on('aborted', () => reject(new Error('aborted')));
            res.on('end', () => (res.complete ? resolve(Buffer.concat(chunks)) : reject(new Error('aborted'))));
          },
        );
        req.on('error', reject);
      };
      dig(via(url));
    });
  });
}

function fetchJson(url) {
  return downloadBuffer(url).then((buf) => JSON.parse(buf.toString('utf8')));
}

function pngLooksLikeSkin(buf) {
  // PNG signature + IHDR width/height at offset 16
  if (!buf || buf.length < 24) return false;
  if (buf[0] !== 0x89 || buf[1] !== 0x50) return false;
  const w = buf.readUInt32BE(16);
  const h = buf.readUInt32BE(20);
  // Classic skins 64x64 or 64x32; HD multiples
  if (w < 64 || h < 32) return false;
  if (w !== h && w * 2 !== h && h * 2 !== w && w !== h * 2) {
    // allow square HD and 2:1
    if (!(w === h || w === h * 2 || h === w * 2)) return false;
  }
  return w <= 1024 && h <= 1024;
}

function pngLooksLikeCape(buf) {
  if (!buf || buf.length < 24) return false;
  if (buf[0] !== 0x89 || buf[1] !== 0x50) return false;
  const w = buf.readUInt32BE(16);
  const h = buf.readUInt32BE(20);
  // Classic cape 64x32; also accept square-ish cape textures
  if (w >= 22 && h >= 17 && w <= 1024 && h <= 1024) return true;
  // Animated cape: 2:1 frames stacked top to bottom (Cape Provider's "sprite" format).
  return w >= 64 && w <= 1024 && h > w / 2 && h % (w / 2) === 0 && h / (w / 2) <= 128;
}

function pickPngFromZip(buf, prefer) {
  const zip = new AdmZip(buf);
  const entries = zip
    .getEntries()
    .filter((e) => !e.isDirectory && e.entryName.toLowerCase().endsWith('.png'));
  if (entries.length === 0) return null;

  const scored = entries.map((e) => {
    const name = e.entryName.toLowerCase();
    const data = e.getData();
    let score = 0;
    if (prefer === 'cape') {
      if (/cape/.test(name)) score += 50;
      if (pngLooksLikeCape(data)) score += 20;
    } else {
      if (/skin|player|entity\/player/.test(name)) score += 50;
      if (pngLooksLikeSkin(data)) score += 30;
      if (pngLooksLikeCape(data) && !pngLooksLikeSkin(data)) score -= 10;
    }
    // Prefer shallow paths
    score -= name.split('/').length;
    return { e, data, score, name };
  });
  scored.sort((a, b) => b.score - a.score);
  const best = scored[0];
  if (!best || best.score < 5) {
    // fallback first png
    return { name: entries[0].entryName, data: entries[0].getData() };
  }
  return { name: best.e.entryName, data: best.data };
}

/**
 * Resolve a Modrinth project into a local cosmetic PNG and add it to the library.
 */
async function importFromModrinth(app, { projectId, kind = 'skin', title } = {}) {
  if (!projectId) return { ok: false, message: 'Missing project id' };
  const type = kind === 'cape' ? 'cape' : 'skin';
  ensureDirs(app);

  const versions = await fetchJson(
    `${MODRINTH_API}/v2/project/${encodeURIComponent(projectId)}/version`,
  );
  if (!Array.isArray(versions) || versions.length === 0) {
    return { ok: false, message: 'No files found on Modrinth for this project.' };
  }

  const version = versions[0];
  const file =
    (version.files || []).find((f) => f.primary) ||
    (version.files || []).find((f) => /\.(png|zip)$/i.test(f.filename || f.url || '')) ||
    (version.files || [])[0];
  if (!file?.url) return { ok: false, message: 'Modrinth project has no downloadable file.' };

  const buf = await downloadBuffer(file.url);
  let pngBuf = null;
  let pngName = 'texture.png';
  const lower = String(file.filename || file.url).toLowerCase();
  if (lower.endsWith('.png') || (buf[0] === 0x89 && buf[1] === 0x50)) {
    pngBuf = buf;
    pngName = path.basename(file.filename || 'texture.png');
  } else if (lower.endsWith('.zip') || buf[0] === 0x50) {
    const picked = pickPngFromZip(buf, type);
    if (!picked) return { ok: false, message: 'No PNG textures found inside that Modrinth file.' };
    pngBuf = picked.data;
    pngName = path.basename(picked.name);
  } else {
    return { ok: false, message: 'Unsupported Modrinth file type (need PNG or ZIP).' };
  }

  const destDir = path.join(cosmeticsRoot(app), type === 'cape' ? 'capes' : 'skins');
  const dest = path.join(destDir, `${Date.now()}-${pngName.replace(/[^\w.-]+/g, '_')}`);
  fs.writeFileSync(dest, pngBuf);

  const entry = addToLibrary(app, type, dest, {
    title: title || version.name || projectId,
    source: 'modrinth',
    projectId,
  });

  return {
    ok: true,
    entry,
    filePath: entry.filePath,
    message:
      type === 'cape'
        ? `Imported cape “${entry.title}” from Modrinth (preview in X Client)`
        : `Imported skin “${entry.title}” from Modrinth`,
    ...listCosmetics(app),
  };
}

function fileUrlFor(filePath) {
  return pathToFileURL(filePath).href;
}

async function importFromUrl(app, { kind, url, title, source = 'url', variant } = {}) {
  const type = kind === 'cape' ? 'cape' : 'skin';
  let textureUrl = String(url || '').trim();
  const dataMatch = /^data:image\/png;base64,([A-Za-z0-9+/=]+)$/.exec(textureUrl);
  // Mojang serves skins over http but the same host answers on https.
  textureUrl = textureUrl.replace(/^http:\/\/textures\.minecraft\.net\//i, 'https://textures.minecraft.net/');
  if (!dataMatch && !/^https?:\/\//i.test(textureUrl)) {
    return { ok: false, message: 'Invalid texture URL.' };
  }
  if (!dataMatch) try {
    const parsed = new URL(textureUrl);
    if (parsed.protocol !== 'https:') {
      return { ok: false, message: 'Texture URLs must use HTTPS.' };
    }
    const host = parsed.hostname.toLowerCase();
    if (
      host === 'localhost' ||
      host === '127.0.0.1' ||
      host === '::1' ||
      host.endsWith('.local') ||
      /^(10\.|192\.168\.|172\.(1[6-9]|2\d|3[0-1])\.|169\.254\.)/.test(host)
    ) {
      return { ok: false, message: 'Texture URL host is not allowed.' };
    }
  } catch {
    return { ok: false, message: 'Invalid texture URL.' };
  }
  ensureDirs(app);
  const buf = dataMatch ? Buffer.from(dataMatch[1], 'base64') : await downloadBuffer(textureUrl);
  if (buf[0] !== 0x89 || buf[1] !== 0x50) {
    return { ok: false, message: 'URL did not return a PNG texture.' };
  }
  const destDir = path.join(cosmeticsRoot(app), type === 'cape' ? 'capes' : 'skins');
  const safeTitle = String(title || type).replace(/[^\w.-]+/g, '_').slice(0, 40);
  const dest = path.join(destDir, `${Date.now()}-${safeTitle}.png`);
  fs.writeFileSync(dest, buf);

  const entry = addToLibrary(app, type, dest, { title: title || safeTitle, source, variant });

  return {
    ok: true,
    entry,
    filePath: entry.filePath,
    message: type === 'cape' ? `Saved cape “${entry.title}”` : `Saved skin “${entry.title}”`,
    ...listCosmetics(app),
  };
}

module.exports = {
  listCosmetics,
  importCosmeticFile,
  removeCosmetic,
  updateCosmetic,
  importFromModrinth,
  importFromUrl,
  ensureBuiltinCapes,
  cosmeticsRoot,
  fileUrlFor,
  toDataUrl,
};
