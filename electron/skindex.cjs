const { spawnSync } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');

const ORIGIN = 'https://www.minecraftskins.com';
const UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36';

const DEFAULT_HEADERS = {
  'User-Agent': UA,
  Accept: 'text/html,application/xhtml+xml;q=0.9,*/*;q=0.8',
  'Accept-Language': 'en-US,en;q=0.9',
  Referer: `${ORIGIN}/`,
};

async function fetchTextViaElectron(url) {
  // Chromium network stack: Cloudflare allows this; Node TLS often gets 403
  // eslint-disable-next-line global-require
  const { net } = require('electron');
  const res = await net.fetch(url, { headers: DEFAULT_HEADERS });
  if (!res.ok) throw new Error(`Skindex request failed (${res.status})`);
  return await res.text();
}

function fetchTextViaCurl(url) {
  const tmp = path.join(os.tmpdir(), `xclient-skindex-${Date.now()}.html`);
  try {
    const result = spawnSync(
      'curl.exe',
      [
        '-sL',
        '-A',
        UA,
        '-H',
        'Accept: text/html,application/xhtml+xml;q=0.9,*/*;q=0.8',
        '-H',
        'Accept-Language: en-US,en;q=0.9',
        '-H',
        `Referer: ${ORIGIN}/`,
        '-o',
        tmp,
        '-w',
        '%{http_code}',
        url,
      ],
      { encoding: 'utf8', windowsHide: true, timeout: 30000 },
    );
    const code = String(result.stdout || '').trim();
    if (result.error) throw result.error;
    if (code !== '200') throw new Error(`Skindex request failed (${code || result.status})`);
    return fs.readFileSync(tmp, 'utf8');
  } finally {
    try {
      fs.unlinkSync(tmp);
    } catch {
      /* ignore */
    }
  }
}

async function fetchText(url) {
  try {
    return await fetchTextViaElectron(url);
  } catch (err) {
    if (process.platform === 'win32') {
      try {
        return fetchTextViaCurl(url);
      } catch {
        throw err;
      }
    }
    throw err;
  }
}

function decodeEntities(text) {
  return String(text || '')
    .replace(/&amp;/g, '&')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&#0*39;/g, "'")
    .replace(/&#x0*27;/gi, "'")
    .replace(/&apos;/g, "'")
    .replace(/&nbsp;/g, ' ')
    .trim();
}

function absUrl(pathOrUrl) {
  if (!pathOrUrl) return '';
  if (/^https?:\/\//i.test(pathOrUrl)) return pathOrUrl;
  return new URL(pathOrUrl, ORIGIN).toString();
}

function textureFromPreview(previewUrl) {
  return absUrl(previewUrl).replace('/uploads/preview-skins/', '/uploads/skins/');
}

/**
 * Skindex has skins only: cape browse uses their search (default "cape").
 * Top skins: / and /N/
 * Search: /search/skin/{query}/{page}/
 */
function listUrl({ query, page, kind = 'skin' }) {
  const p = Math.max(1, page || 1);
  let q = String(query || '')
    .trim()
    .replace(/\s+/g, ' ');
  if (kind === 'cape' && !q) q = 'cape';
  if (q || kind === 'cape') {
    const slug = encodeURIComponent(q || 'cape').replace(/%20/g, '+');
    return `${ORIGIN}/search/skin/${slug}/${p}/`;
  }
  return p <= 1 ? `${ORIGIN}/` : `${ORIGIN}/${p}/`;
}

function detectHasMore(html, page, kind, query) {
  const p = Math.max(1, page || 1);
  const q = String(query || '')
    .trim()
    .replace(/\s+/g, ' ');
  const effectiveQ = kind === 'cape' && !q ? 'cape' : q;

  if (effectiveQ) {
    const slug = encodeURIComponent(effectiveQ).replace(/%20/g, '+');
    const next = new RegExp(`href="/search/skin/${slug.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}/${p + 1}/"`, 'i');
    if (next.test(html)) return true;
    // Any higher page link in pagination
    const re = /href="\/search\/skin\/[^"]+\/(\d+)\/"/gi;
    let m;
    let max = p;
    while ((m = re.exec(html)) !== null) {
      max = Math.max(max, Number(m[1]) || 0);
    }
    return max > p;
  }

  const nextTop = new RegExp(`href="/${p + 1}/"`);
  if (nextTop.test(html)) return true;
  const re = /href="\/(\d+)\/"/g;
  let m;
  let max = p;
  while ((m = re.exec(html)) !== null) {
    max = Math.max(max, Number(m[1]) || 0);
  }
  return max > p;
}

function parseSkindexHtml(html, kind = 'skin') {
  const items = [];
  const seen = new Set();
  const re =
    /href="\/skin\/(\d+)\/([^/"#]+)\/"[\s\S]{0,400}?src="(\/uploads\/preview-skins\/[^"]+)"(?:[^>]*alt="([^"]*)")?/gi;

  let match;
  while ((match = re.exec(html)) !== null) {
    const id = match[1];
    if (seen.has(id)) continue;
    seen.add(id);
    const slug = match[2];
    const previewPath = match[3].split('?')[0];
    const alt = decodeEntities(match[4] || '');
    const title = alt || decodeEntities(slug.replace(/-+/g, ' ')) || `Skin ${id}`;
    const previewUrl = absUrl(previewPath);
    const textureUrl = textureFromPreview(previewPath);
    const isCape = kind === 'cape';
    items.push({
      id: `skindex-${isCape ? 'cape-' : ''}${id}`,
      skinId: id,
      title,
      description: 'minecraftskins.com',
      textureUrl,
      iconUrl: previewUrl,
      kind: isCape ? 'cape' : 'skin',
      source: 'skindex',
      pageUrl: `${ORIGIN}/skin/${id}/${slug}/`,
    });
  }
  return items;
}

async function searchSkindex({ query = '', page = 1, limit = 48, kind = 'skin' } = {}) {
  const type = kind === 'cape' ? 'cape' : 'skin';
  const url = listUrl({ query, page, kind: type });
  const html = await fetchText(url);
  if (/Just a moment|cf-browser-verification|challenge-platform/i.test(html) && !/preview-skins/i.test(html)) {
    throw new Error('minecraftskins.com blocked the request (Cloudflare). Try again.');
  }
  let items = parseSkindexHtml(html, type);
  const hasMore = detectHasMore(html, page, type, query) || items.length >= 40;
  if (limit > 0) items = items.slice(0, limit);
  return {
    ok: true,
    items,
    total: items.length,
    page: Math.max(1, page || 1),
    hasMore,
    source: 'skindex',
    url,
  };
}

module.exports = {
  searchSkindex,
  parseSkindexHtml,
  listUrl,
  ORIGIN,
};
