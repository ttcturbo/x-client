const fs = require('fs');
const path = require('path');

const GALLERY_DIR = path.join(__dirname, 'assets', 'capes');

function loadMeta() {
  const metaPath = path.join(GALLERY_DIR, 'gallery.json');
  if (!fs.existsSync(metaPath)) return [];
  try {
    const raw = JSON.parse(fs.readFileSync(metaPath, 'utf8'));
    return Array.isArray(raw) ? raw : [];
  } catch {
    return [];
  }
}

function toDataUrl(filePath) {
  const buf = fs.readFileSync(filePath);
  return `data:image/png;base64,${buf.toString('base64')}`;
}

/**
 * Offline cape browse: SkinMC is Cloudflare-blocked from Electron.
 * Ships a curated set of wear-ready cape PNGs with X Client.
 */
function searchCapeGallery({ query = '', page = 1, limit = 54 } = {}) {
  const q = String(query || '').trim().toLowerCase();
  const all = [];

  for (const entry of loadMeta()) {
    const filePath = path.join(GALLERY_DIR, entry.file || `${entry.id}.png`);
    if (!fs.existsSync(filePath)) continue;
    const title = entry.title || entry.id;
    if (q && !title.toLowerCase().includes(q) && !String(entry.id).toLowerCase().includes(q)) {
      continue;
    }
    let dataUrl;
    try {
      dataUrl = toDataUrl(filePath);
    } catch {
      continue;
    }
    all.push({
      id: `gallery-${entry.id}`,
      skinId: String(entry.id),
      title,
      description: entry.animated ? 'Animated · X Client gallery' : 'X Client gallery',
      animated: Boolean(entry.animated),
      textureUrl: dataUrl,
      iconUrl: dataUrl,
      filePath,
      kind: 'cape',
      source: 'gallery',
      pageUrl: undefined,
    });
  }

  // Always put X Client cape first when present
  all.sort((a, b) => {
    if (a.skinId === 'x-client') return -1;
    if (b.skinId === 'x-client') return 1;
    // Animated capes next.
    if (a.animated !== b.animated) return a.animated ? -1 : 1;
    return a.title.localeCompare(b.title);
  });

  const p = Math.max(1, page || 1);
  const size = Math.min(54, Math.max(1, limit || 48));
  const start = (p - 1) * size;
  const items = all.slice(start, start + size);

  return {
    ok: true,
    items,
    total: all.length,
    page: p,
    hasMore: start + items.length < all.length,
    source: 'gallery',
  };
}

module.exports = {
  searchCapeGallery,
  GALLERY_DIR,
};
