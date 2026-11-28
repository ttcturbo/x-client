const { spawnSync } = require('child_process');
const fs = require('fs');
const os = require('os');
const path = require('path');

const ORIGIN = 'https://skinmc.net';
const UA =
  'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/122.0.0.0 Safari/537.36';

const DEFAULT_HEADERS = {
  'User-Agent': UA,
  Accept: 'text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,*/*;q=0.8',
  'Accept-Language': 'en-US,en;q=0.9',
  Referer: `${ORIGIN}/capes/custom`,
  'Sec-Fetch-Dest': 'document',
  'Sec-Fetch-Mode': 'navigate',
  'Sec-Fetch-Site': 'none',
  'Upgrade-Insecure-Requests': '1',
};

const SESSION_PARTITION = 'persist:xclient-skinmc';
let browserFetchQueue = Promise.resolve();

function isChallengeHtml(html) {
  const t = String(html || '');
  return (
    /Just a moment/i.test(t) ||
    /cf-mitigated|challenge-platform|Performing security verification/i.test(t) ||
    /Enable JavaScript and cookies to continue/i.test(t)
  );
}

async function fetchTextViaElectron(url) {
  // eslint-disable-next-line global-require
  const { session } = require('electron');
  const ses = session.fromPartition(SESSION_PARTITION);
  // Prefer session.fetch so Cloudflare cookies from the browser unlock stick.
  const fetcher = typeof ses.fetch === 'function' ? ses.fetch.bind(ses) : null;
  if (!fetcher) {
    const { net } = require('electron');
    const res = await net.fetch(url, { headers: DEFAULT_HEADERS });
    if (!res.ok) throw new Error(`SkinMC request failed (${res.status})`);
    const text = await res.text();
    if (isChallengeHtml(text)) throw new Error('SkinMC request failed (403)');
    return text;
  }
  const res = await fetcher(url, { headers: DEFAULT_HEADERS });
  if (!res.ok) throw new Error(`SkinMC request failed (${res.status})`);
  const text = await res.text();
  if (isChallengeHtml(text)) {
    throw new Error('SkinMC request failed (403)');
  }
  return text;
}

/**
 * Load SkinMC in a hidden Chromium window so Cloudflare can clear,
 * then return the page HTML. Reuses a persistent session for later net.fetch.
 */
function fetchTextViaBrowser(url) {
  browserFetchQueue = browserFetchQueue
    .catch(() => {})
    .then(() => fetchTextViaBrowserUnlocked(url));
  return browserFetchQueue;
}

function fetchTextViaBrowserUnlocked(url) {
  // eslint-disable-next-line global-require
  const { BrowserWindow, session } = require('electron');
  const ses = session.fromPartition(SESSION_PARTITION);

  return new Promise((resolve, reject) => {
    let settled = false;
    let pollTimer = null;
    let hardTimer = null;

    const win = new BrowserWindow({
      show: false,
      width: 1100,
      height: 800,
      webPreferences: {
        session: ses,
        nodeIntegration: false,
        contextIsolation: true,
        sandbox: true,
      },
    });

    const finish = (err, html) => {
      if (settled) return;
      settled = true;
      if (pollTimer) clearInterval(pollTimer);
      if (hardTimer) clearTimeout(hardTimer);
      try {
        if (!win.isDestroyed()) win.destroy();
      } catch {
        /* ignore */
      }
      if (err) reject(err);
      else resolve(html);
    };

    const tryRead = async () => {
      if (settled || win.isDestroyed()) return;
      try {
        const title = await win.webContents.executeJavaScript('document.title', true);
        const html = await win.webContents.executeJavaScript(
          'document.documentElement.outerHTML',
          true,
        );
        if (!html || isChallengeHtml(html) || /Just a moment/i.test(String(title || ''))) {
          return;
        }
        // Prefer pages that actually list capes
        if (/\/cape\/\d+|renders\/capes\//i.test(html) || html.length > 20000) {
          finish(null, html);
        }
      } catch {
        /* still loading */
      }
    };

    hardTimer = setTimeout(() => {
      finish(new Error('SkinMC request failed (403)'));
    }, 55000);

    win.webContents.on('did-finish-load', () => {
      void tryRead();
      if (!pollTimer) {
        pollTimer = setInterval(() => void tryRead(), 900);
      }
    });

    win.webContents.on('did-fail-load', (_e, code, desc) => {
      if (code === -3) return; // aborted
      finish(new Error(`SkinMC request failed (${desc || code})`));
    });

    win.loadURL(url, {
      userAgent: UA,
      httpReferrer: `${ORIGIN}/capes/custom`,
    }).catch((err) => finish(err));
  });
}

function fetchTextViaCurl(url) {
  const tmp = path.join(os.tmpdir(), `xclient-skinmc-${Date.now()}.html`);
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
        `Referer: ${ORIGIN}/capes/custom`,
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
    if (code !== '200') throw new Error(`SkinMC request failed (${code || result.status})`);
    const html = fs.readFileSync(tmp, 'utf8');
    if (isChallengeHtml(html)) throw new Error('SkinMC request failed (403)');
    return html;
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
  } catch (netErr) {
    try {
      return await fetchTextViaBrowser(url);
    } catch (browserErr) {
      if (process.platform === 'win32') {
        try {
          return fetchTextViaCurl(url);
        } catch {
          /* fall through */
        }
      }
      throw browserErr instanceof Error ? browserErr : netErr;
    }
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

function listUrl({ query, page }) {
  const p = Math.max(1, page || 1);
  const q = String(query || '').trim();
  const params = new URLSearchParams();
  if (p > 1) params.set('page', String(p));
  if (q) params.set('q', q);
  const qs = params.toString();
  return qs ? `${ORIGIN}/capes/custom?${qs}` : `${ORIGIN}/capes/custom`;
}

function parseSkinMcCapes(html) {
  const items = [];
  const seen = new Set();
  // Card link + render image
  const cardRe =
    /href="https?:\/\/skinmc\.net\/cape\/(\d+)"[^>]*>[\s\S]{0,1200}?src="(https:\/\/skinmc\.net\/api\/v1\/renders\/capes\/\1\/[^"]+)"/gi;
  let match;
  while ((match = cardRe.exec(html)) !== null) {
    const id = match[1];
    if (seen.has(id)) continue;
    seen.add(id);
    items.push({
      id: `skinmc-cape-${id}`,
      skinId: id,
      title: `Cape ${id}`,
      description: 'skinmc.net',
      textureUrl: `${ORIGIN}/capes/${id}/download`,
      iconUrl: match[2].split('?')[0] + '?v=1',
      kind: 'cape',
      source: 'skinmc',
      pageUrl: `${ORIGIN}/cape/${id}`,
    });
  }

  // Title links: <a href=".../cape/ID" title="Name"
  const titleRe = /href="https?:\/\/skinmc\.net\/cape\/(\d+)"[^>]*title="([^"]+)"/gi;
  const titles = new Map();
  while ((match = titleRe.exec(html)) !== null) {
    titles.set(match[1], decodeEntities(match[2]));
  }
  for (const item of items) {
    const t = titles.get(item.skinId);
    if (t) item.title = t;
  }

  // Fallback if card regex missed, build from title links + render URLs
  if (items.length === 0) {
    const renderRe = /https:\/\/skinmc\.net\/api\/v1\/renders\/capes\/(\d+)\/face\/\d+/gi;
    while ((match = renderRe.exec(html)) !== null) {
      const id = match[1];
      if (seen.has(id)) continue;
      seen.add(id);
      items.push({
        id: `skinmc-cape-${id}`,
        skinId: id,
        title: titles.get(id) || `Cape ${id}`,
        description: 'skinmc.net',
        textureUrl: `${ORIGIN}/capes/${id}/download`,
        iconUrl: `https://skinmc.net/api/v1/renders/capes/${id}/face/320`,
        kind: 'cape',
        source: 'skinmc',
        pageUrl: `${ORIGIN}/cape/${id}`,
      });
    }
  }

  // Absolute-path hrefs without domain
  if (items.length === 0) {
    const relRe = /href="\/cape\/(\d+)"[^>]*title="([^"]+)"/gi;
    while ((match = relRe.exec(html)) !== null) {
      const id = match[1];
      if (seen.has(id)) continue;
      seen.add(id);
      items.push({
        id: `skinmc-cape-${id}`,
        skinId: id,
        title: decodeEntities(match[2]) || `Cape ${id}`,
        description: 'skinmc.net',
        textureUrl: `${ORIGIN}/capes/${id}/download`,
        iconUrl: `https://skinmc.net/api/v1/renders/capes/${id}/face/320`,
        kind: 'cape',
        source: 'skinmc',
        pageUrl: `${ORIGIN}/cape/${id}`,
      });
    }
  }

  return items;
}

function detectHasMore(html, page) {
  const p = Math.max(1, page || 1);
  if (new RegExp(`href="[^"]*capes/custom\\?[^"]*page=${p + 1}"`, 'i').test(html)) return true;
  if (new RegExp(`href="https://skinmc\\.net/capes/custom\\?page=${p + 1}"`, 'i').test(html)) return true;
  const re = /capes\/custom\?[^"']*page=(\d+)/gi;
  let m;
  let max = p;
  while ((m = re.exec(html)) !== null) {
    max = Math.max(max, Number(m[1]) || 0);
  }
  return max > p;
}

async function searchSkinMcCapes({ query = '', page = 1, limit = 54 } = {}) {
  const url = listUrl({ query, page });
  const html = await fetchText(url);
  let items = parseSkinMcCapes(html);
  const hasMore = detectHasMore(html, page) || items.length >= 40;
  if (limit > 0) items = items.slice(0, limit);
  if (items.length === 0) {
    return {
      ok: false,
      items: [],
      total: 0,
      page: Math.max(1, page || 1),
      hasMore: false,
      source: 'skinmc',
      url,
      message: 'No capes found. SkinMC may still be verifying, so try Search again in a moment.',
    };
  }
  return {
    ok: true,
    items,
    total: items.length,
    page: Math.max(1, page || 1),
    hasMore,
    source: 'skinmc',
    url,
  };
}

/** Quietly clear Cloudflare once so Browse → Capes is faster. */
function warmSkinMcSession() {
  const url = `${ORIGIN}/capes/custom`;
  fetchTextViaBrowser(url).catch(() => {
    /* best-effort */
  });
}

module.exports = {
  searchSkinMcCapes,
  parseSkinMcCapes,
  warmSkinMcSession,
  ORIGIN,
  SESSION_PARTITION,
};
