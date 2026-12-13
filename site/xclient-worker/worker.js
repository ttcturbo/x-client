/**
 * xrcsm.online/xclient: X Client download page and release feed.
 *
 *   /xclient               download page (always the newest build)
 *   /xclient/download      the newest X-Client.exe
 *   /xclient/latest.json   update feed the app checks
 *   /xclient/files/<name>  a specific release file
 *   /xclient/presence      POST/DELETE: "I'm playing on X Client" (owned by one install key)
 *   /xclient/presence/check  POST {uuids}: which of these players use X Client
 *   /xclient/api/capes/*, /xclient/capes/<uuid>.png, /xclient/admin*  moderated capes (capes.js)
 *
 * Releases live in the R2 bucket bound as RELEASES (see scripts/release.cjs).
 */

import { handleCapes } from './capes.js';

const BASE = '/xclient';

async function latest(env) {
  const obj = await env.RELEASES.get('latest.json');
  if (!obj) return null;
  try {
    return JSON.parse(await obj.text());
  } catch {
    return null;
  }
}

async function serveFile(env, key, request, downloadName) {
  const range = request.headers.get('range');
  const obj = await env.RELEASES.get(key, range ? { range: request.headers } : undefined);
  if (!obj) return new Response('Not found', { status: 404 });
  const headers = new Headers();
  obj.writeHttpMetadata(headers);
  headers.set('etag', obj.httpEtag);
  headers.set('content-type', 'application/vnd.microsoft.portable-executable');
  headers.set('content-disposition', `attachment; filename="${downloadName}"`);
  headers.set('accept-ranges', 'bytes');
  // Versioned files never change; cache them hard at the edge.
  headers.set('cache-control', 'public, max-age=31536000, immutable');
  if (obj.range && 'offset' in obj.range) {
    const start = obj.range.offset;
    const end = start + obj.range.length - 1;
    headers.set('content-range', `bytes ${start}-${end}/${obj.size}`);
    headers.set('content-length', String(obj.range.length));
    return new Response(request.method === 'HEAD' ? null : obj.body, { status: 206, headers });
  }
  headers.set('content-length', String(obj.size));
  return new Response(request.method === 'HEAD' ? null : obj.body, { headers });
}

/** Bumps today's counter in D1 (shown on /xclient/admin). Updates from the app count separately. */
async function recordDownload(env, request, file) {
  try {
    const ua = request.headers.get('user-agent') || '';
    const kind = ua.includes('X-Client-Updater') ? 'update' : 'download';
    const version = (file.match(/^X-Client-(.+)\.exe$/i) || [])[1] || file;
    const day = new Date().toISOString().slice(0, 10);
    await env.CAPES_DB.prepare(
      'INSERT INTO downloads (day, kind, version, n) VALUES (?, ?, ?, 1) ON CONFLICT (day, kind, version) DO UPDATE SET n = n + 1',
    )
      .bind(day, kind, version)
      .run();
  } catch (e) {
    console.log('download count failed', String(e));
  }
}

// ---------------------------------------------------------------- presence
//
// Lets X Client players see each other's X on name tags. Mojang refuses requests from
// Cloudflare, so the site can't check a Minecraft login. Instead each launcher has a random
// install key: the first install to register a player owns that entry, and only it can refresh
// or remove it. Stored as R2 objects presence/<uuid> with the time last seen.

const PRESENCE_TTL_MS = 10 * 60 * 1000;
const CHECK_CACHE_S = 60;
const MAX_CHECK = 256;

function normUuid(v) {
  const s = String(v || '').toLowerCase().replace(/-/g, '');
  return /^[0-9a-f]{32}$/.test(s) ? s : null;
}

async function sha256(text) {
  const buf = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  return [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, '0')).join('');
}

async function presencePost(request, env, ctx) {
  const body = await request.json().catch(() => ({}));
  const id = normUuid(body?.uuid);
  const key = String(body?.key || '');
  if (!id || key.length < 32 || key.length > 128) {
    return Response.json({ ok: false, error: 'bad request' }, { status: 400 });
  }
  const keyHash = await sha256(key);
  const existing = await env.RELEASES.head('presence/' + id);
  const owner = existing?.customMetadata?.owner;
  const lastSeen = Number(existing?.customMetadata?.seen || 0);
  // A new install (reinstall, second PC) can take over once the old one has been gone a week.
  const ownerActive = Date.now() - Math.max(lastSeen, existing?.uploaded?.getTime?.() || 0) < 7 * 24 * 60 * 60 * 1000;
  if (owner && owner !== keyHash && ownerActive) {
    return Response.json({ ok: false, error: 'owned by another install' }, { status: 403 });
  }
  if (request.method === 'DELETE' || body?.remove === true) {
    // Keep the owner so nobody else can claim this player while they're offline.
    await env.RELEASES.put('presence/' + id, '0', { customMetadata: { seen: '0', owner: keyHash } });
  } else {
    await env.RELEASES.put('presence/' + id, '1', { customMetadata: { seen: String(Date.now()), owner: keyHash } });
  }
  ctx.waitUntil(caches.default.delete(new Request('https://xclient-presence.internal/seen/' + id)));
  return Response.json({ ok: true, uuid: id });
}

async function isOnline(env, ctx, id) {
  const cache = caches.default;
  const key = new Request('https://xclient-presence.internal/seen/' + id);
  const hit = await cache.match(key);
  if (hit) return (await hit.text()) === '1';
  const obj = await env.RELEASES.head('presence/' + id);
  const seen = Number(obj?.customMetadata?.seen || 0);
  const online = Boolean(obj) && Date.now() - seen < PRESENCE_TTL_MS;
  ctx.waitUntil(cache.put(key, new Response(online ? '1' : '0', { headers: { 'cache-control': 'max-age=' + CHECK_CACHE_S } })));
  return online;
}

async function presenceCheck(request, env, ctx) {
  const body = await request.json().catch(() => null);
  const ids = [...new Set((Array.isArray(body?.uuids) ? body.uuids : []).map(normUuid).filter(Boolean))].slice(0, MAX_CHECK);
  const flags = await Promise.all(ids.map((id) => isOnline(env, ctx, id)));
  return Response.json({ online: ids.filter((_, i) => flags[i]) }, { headers: { 'cache-control': 'no-store' } });
}

function fmtSize(bytes) {
  return bytes ? `${(bytes / 1024 / 1024).toFixed(0)} MB` : '';
}

function esc(s) {
  return String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
}

function page(rel) {
  const ready = Boolean(rel?.version);
  const meta = ready
    ? [`Version ${esc(rel.version)}`, fmtSize(rel.size)]
        .filter(Boolean)
        .join(' · ')
    : 'No build published yet';
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>X Client</title>
<meta name="description" content="X Client: a Minecraft client with a HUD, mod menu, capes, skins and better FPS.">
<link rel="icon" href="${BASE}/logo.png?v=2">
<meta name="theme-color" content="#a855f7">
<meta property="og:type" content="website">
<meta property="og:site_name" content="xrcsm.online">
<meta property="og:title" content="X Client">
<meta property="og:description" content="Out now in beta, and free while it is. A Minecraft client with a HUD, a mod menu (Right Shift), capes, skins and way better FPS.">
<meta property="og:url" content="https://xrcsm.online${BASE}">
<meta property="og:image" content="https://xrcsm.online${BASE}/logo.png?v=2">
<meta property="og:image:width" content="192">
<meta property="og:image:height" content="192">
<meta property="og:image:alt" content="X Client logo">
<meta name="twitter:card" content="summary">
<meta name="twitter:title" content="X Client">
<meta name="twitter:image" content="https://xrcsm.online${BASE}/logo.png?v=2">
<style>
  :root { --bg:#08080b; --panel:#121218; --line:#ffffff14; --text:#f4f4f7; --mute:#8e8e9a; --accent:#a855f7; --accent2:#c084fc; }
  * { box-sizing: border-box; }
  html, body { margin:0; background:var(--bg); color:var(--text); font-family: system-ui, -apple-system, "Segoe UI", sans-serif; }
  body { min-height:100vh; display:grid; place-items:center; padding:24px 16px;
    background: radial-gradient(900px 500px at 50% -10%, #a855f72e, transparent 60%), var(--bg); }
  main { width:100%; max-width:560px; text-align:center; }
  .logo { width:112px; height:112px; filter: drop-shadow(0 0 10px #a855f7aa) drop-shadow(0 0 28px #a855f766); }
  h1 { font-size: clamp(2rem, 6vw, 2.8rem); margin: 14px 0 6px; letter-spacing:-0.02em; color:var(--accent2);
    text-shadow: 0 0 8px #a855f7cc, 0 0 22px #a855f799, 0 0 44px #a855f755; }
  p.lead { color:var(--mute); margin:0 0 28px; line-height:1.5; }
  .card { background:var(--panel); border:1px solid var(--line); border-radius:14px; padding:22px; }
  a.dl { display:inline-flex; align-items:center; justify-content:center; gap:10px; width:100%;
    padding:14px 18px; border-radius:10px; background:linear-gradient(180deg,var(--accent2),var(--accent));
    color:#fff; font-weight:700; font-size:1.05rem; text-decoration:none; box-shadow:0 8px 28px #a855f744; }
  a.dl:hover { filter:brightness(1.08); }
  a.dl[aria-disabled="true"] { opacity:.6; pointer-events:none; cursor:default; }
  .meta { color:var(--mute); font-size:.85rem; margin-top:6px; }
  .beta { display:inline-block; margin:0 0 14px; padding:4px 12px; border-radius:999px; font-size:.82rem; font-weight:700;
    letter-spacing:.04em; text-transform:uppercase; color:#fff; background:#a855f733; border:1px solid #c084fc88;
    box-shadow:0 0 18px #a855f755; }
  .free { color:var(--accent2); font-weight:600; font-size:.92rem; margin-top:14px; }
  ul { list-style:none; padding:0; margin:22px 0 0; display:grid; gap:8px; text-align:left; color:#c9c9d2; font-size:.92rem; }
  li::before { content:"✕"; color:var(--accent2); font-weight:800; margin-right:10px; }
  .note { color:var(--mute); font-size:.8rem; margin-top:18px; line-height:1.5; }
  code { background:#ffffff10; padding:1px 6px; border-radius:5px; }
</style>
</head>
<body>
<main>
  <img class="logo" src="${BASE}/logo.png?v=2" alt="X Client logo" width="112" height="112">
  <h1>X Client</h1>
  <div class="beta">Out now in beta!</div>
  <p class="lead">A Minecraft client. Comes with a HUD, a mod menu (Right Shift), capes, skins and way better FPS.</p>
  <div class="card">
    <a class="dl" href="${BASE}/download"${ready ? '' : ' aria-disabled="true"'}>Download for Windows</a>
    <div class="free">X Client is free right now while it's in beta</div>
    <div class="meta">${meta}</div>
    <ul>
      <li>One portable <code>X-Client.exe</code>: no installer</li>
      <li>Updates itself: new versions install when you close it</li>
      <li>Sign in with your Microsoft account</li>
    </ul>
  </div>
  <p class="note">Windows may warn about an unrecognized app the first time. Click <b>More info → Run anyway</b>.</p>
</main>
</body>
</html>`;
}

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);
    let p = url.pathname.replace(/\/+$/, '');
    if (!p.startsWith(BASE)) return new Response('Not found', { status: 404 });
    p = p.slice(BASE.length) || '/';

    if (p === '/presence' && (request.method === 'POST' || request.method === 'DELETE')) {
      return presencePost(request, env, ctx);
    }

    if (p === '/presence/check' && request.method === 'POST') {
      return presenceCheck(request, env, ctx);
    }

    if (p === '/') {
      const rel = await latest(env);
      return new Response(page(rel), {
        headers: { 'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-cache' },
      });
    }

    if (p === '/latest.json') {
      const rel = await latest(env);
      if (!rel) return Response.json({ error: 'no release' }, { status: 404 });
      return Response.json(rel, { headers: { 'cache-control': 'no-cache', 'access-control-allow-origin': '*' } });
    }

    if (p === '/download') {
      const rel = await latest(env);
      if (!rel?.file) return new Response('No build published yet', { status: 404 });
      // Redirect to the versioned file so browsers and the edge cache never mix versions.
      return Response.redirect(`${url.origin}${BASE}/files/${encodeURIComponent(rel.file)}`, 302);
    }

    if (p === '/logo.png') {
      const obj = await env.RELEASES.get('logo.png');
      if (!obj) return new Response('Not found', { status: 404 });
      return new Response(obj.body, { headers: { 'content-type': 'image/png', 'cache-control': 'public, max-age=86400' } });
    }

    // The sponsor banner on X Client's Home page (set with scripts/sponsor.cjs).
    if (p === '/sponsor.json') {
      const obj = await env.RELEASES.get('sponsor.json');
      if (!obj) return Response.json({ error: 'no sponsor' }, { status: 404, headers: { 'cache-control': 'public, max-age=60' } });
      return new Response(obj.body, { headers: { 'content-type': 'application/json', 'cache-control': 'public, max-age=300' } });
    }

    const ad = p.match(/^\/sponsor\/([A-Za-z0-9_-]+\.(png|jpg|gif|webp))$/);
    if (ad) {
      const obj = await env.RELEASES.get(`sponsor/${ad[1]}`);
      if (!obj) return new Response('Not found', { status: 404 });
      const type = { png: 'image/png', jpg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp' }[ad[2]];
      // each ad gets a new file name, so the image itself never changes
      return new Response(obj.body, { headers: { 'content-type': type, 'cache-control': 'public, max-age=86400' } });
    }

    const capes = await handleCapes(request, env, ctx, p, url);
    if (capes) return capes;

    const m = p.match(/^\/files\/([A-Za-z0-9._-]+\.exe)$/);
    if (m) {
      // Count each download once: skip HEAD and resumed (mid-file) range requests.
      const range = request.headers.get('range');
      // Link-preview bots (Discord, Slack, etc.) fetch pasted links too; those aren't downloads.
      const ua = request.headers.get('user-agent') || '';
      const isBot = !ua || /bot|crawl|spider|preview|facebookexternalhit|embedly|whatsapp|curl\/|wget|python-requests|go-http-client/i.test(ua);
      if (request.method === 'GET' && !isBot && (!range || /^bytes=0-/.test(range))) {
        ctx.waitUntil(recordDownload(env, request, m[1]));
      }
      return serveFile(env, `files/${m[1]}`, request, 'X-Client.exe');
    }

    return new Response('Not found', { status: 404 });
  },
};
