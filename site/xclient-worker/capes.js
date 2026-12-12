/**
 * Moderated custom capes for X Client.
 *
 * Public / launcher API
 *   POST /xclient/api/capes/challenge   -> { serverId, expiresAt }   (single use, 5 minutes)
 *   POST /xclient/api/capes/submit      { username, serverId, png }   -> { submissionId, status, statusToken }
 *   GET  /xclient/api/capes/status?token=...  -> { status, reason, updatedAt }
 *   POST /xclient/api/capes/withdraw    { username, serverId, uuid, signature, certificate }  -> { ok: true }
 *   GET  /xclient/capes/<uuid>.png      the player's APPROVED cape, otherwise 404
 *
 * Moderation site (Discord login, whitelisted moderators only)
 *   GET  /xclient/admin                 queue / approved / audit log
 *   GET  /xclient/admin/login           -> Discord OAuth2 (state + PKCE)
 *   GET  /xclient/admin/callback
 *   POST /xclient/admin/action          accept | deny | revoke   (CSRF token)
 *   POST /xclient/admin/logout          (CSRF token)
 *   GET  /xclient/admin/cape/<id>.png   submission image (session required)
 *   GET  /xclient/admin/admin.css
 *
 * Storage
 *   CAPES (R2, private)   subs/<submissionId>.png    every pending/approved submission image
 *                         approved/<uuid>.png        the one image the public route serves
 *   CAPES_DB (D1)         see schema.sql
 *
 * Secrets: DISCORD_CLIENT_ID, DISCORD_CLIENT_SECRET, ADMIN_DISCORD_IDS (comma-separated user IDs).
 */

import { PLAYER_CERTIFICATE_KEYS } from './mojangKeys.js';
import { GALLERY_CAPES } from './galleryCapes.js';

const ORIGIN = 'https://xrcsm.online';
// The old domain stays accepted for admin form posts while it still points here.
const ORIGINS = [ORIGIN, 'https://exorcism.site'];
const BASE = '/xclient';
const ADMIN = BASE + '/admin';
const REDIRECT_URI = ORIGIN + ADMIN + '/callback';
const SESSION_COOKIE = '__Host-xc_admin';
const OAUTH_COOKIE = '__Host-xc_oauth';

const CHALLENGE_TTL_MS = 5 * 60 * 1000;
const SESSION_TTL_MS = 12 * 60 * 60 * 1000;
const OAUTH_TTL_MS = 10 * 60 * 1000;
const HOUR = 60 * 60 * 1000;
const DAY = 24 * HOUR;

const MAX_PNG_BYTES = 256 * 1024;
const MAX_SUBMIT_BODY = 400 * 1024;
const MIN_W = 64;
const MAX_W = 2048;
const MAX_FRAMES = 128; // animated capes: 2:1 frames stacked top to bottom
const MAX_RAW_BYTES = 16 * 1024 * 1024; // unpacked pixel data cap, keeps the Worker well inside its memory
const MAX_REASON = 300;

const LIMITS = {
  challengeIp: { windowMs: HOUR, max: 30 },
  submitIp: { windowMs: DAY, max: 20 },
  submitUuid: { windowMs: DAY, max: 5 },
  loginIp: { windowMs: HOUR, max: 30 },
};

// ------------------------------------------------------------------ helpers

const enc = new TextEncoder();

function toHex(bytes) {
  return [...bytes].map((b) => b.toString(16).padStart(2, '0')).join('');
}

function randHex(n) {
  return toHex(crypto.getRandomValues(new Uint8Array(n)));
}

function b64url(bytes) {
  let s = '';
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

async function sha256Hex(text) {
  return toHex(new Uint8Array(await crypto.subtle.digest('SHA-256', enc.encode(text))));
}

function safeEqual(a, b) {
  const x = enc.encode(String(a));
  const y = enc.encode(String(b));
  if (x.length !== y.length || x.length === 0) return false;
  return crypto.subtle.timingSafeEqual(x, y);
}

function normUuid(v) {
  const s = String(v || '').toLowerCase().replace(/-/g, '');
  return /^[0-9a-f]{32}$/.test(s) ? s : null;
}

function dashed(u) {
  return `${u.slice(0, 8)}-${u.slice(8, 12)}-${u.slice(12, 16)}-${u.slice(16, 20)}-${u.slice(20)}`;
}

function ipHash(request) {
  return sha256Hex('xc-ip:' + (request.headers.get('cf-connecting-ip') || 'unknown'));
}

function json(obj, status = 200) {
  return new Response(JSON.stringify(obj), {
    status,
    headers: {
      'content-type': 'application/json; charset=utf-8',
      'cache-control': 'no-store',
      'x-content-type-options': 'nosniff',
    },
  });
}

function apiError(status, error, message) {
  return json({ error, message }, status);
}

/** Sliding-window limit. Returns true when the caller is over the limit (and records nothing). */
async function limited(env, kind, key, { windowMs, max }) {
  const now = Date.now();
  const row = await env.CAPES_DB.prepare('SELECT COUNT(*) AS n FROM rate_events WHERE kind = ? AND key = ? AND at > ?')
    .bind(kind, key, now - windowMs)
    .first();
  if ((row?.n ?? 0) >= max) return true;
  await env.CAPES_DB.prepare('INSERT INTO rate_events (kind, key, at) VALUES (?, ?, ?)').bind(kind, key, now).run();
  return false;
}

async function housekeeping(env) {
  const now = Date.now();
  await env.CAPES_DB.batch([
    env.CAPES_DB.prepare('DELETE FROM challenges WHERE expires_at < ?').bind(now),
    env.CAPES_DB.prepare('DELETE FROM rate_events WHERE at < ?').bind(now - 2 * DAY),
    env.CAPES_DB.prepare('DELETE FROM oauth_states WHERE expires_at < ?').bind(now),
    env.CAPES_DB.prepare('DELETE FROM sessions WHERE expires_at < ?').bind(now),
  ]);
}

async function audit(env, actor, action, sub, detail) {
  await env.CAPES_DB.prepare(
    'INSERT INTO audit (at, actor_id, actor_name, action, submission_id, target_uuid, target_name, detail) VALUES (?, ?, ?, ?, ?, ?, ?, ?)',
  )
    .bind(
      Date.now(),
      actor?.discordId ?? null,
      actor?.name ?? null,
      action,
      sub?.id ?? null,
      sub?.uuid ?? null,
      sub?.username ?? null,
      detail ?? null,
    )
    .run();
}

function publicCacheKey(uuid) {
  return new Request(`${ORIGIN}${BASE}/capes/${uuid}.png`);
}

// ------------------------------------------------------------------ PNG validation

const CRC_TABLE = (() => {
  const t = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    t[n] = c >>> 0;
  }
  return t;
})();

function crc32(bytes, start, end) {
  let c = 0xffffffff;
  for (let i = start; i < end; i++) c = CRC_TABLE[(c ^ bytes[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

const PNG_SIG = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
const CHANNELS = { 0: 1, 2: 3, 3: 1, 4: 2, 6: 4 };
const DEPTHS = { 0: [1, 2, 4, 8, 16], 2: [8, 16], 3: [1, 2, 4, 8], 4: [8, 16], 6: [8, 16] };
// Chunks copied into the stored image; everything else (text, EXIF, ICC, ...) is dropped.
const KEEP = new Set(['IHDR', 'PLTE', 'tRNS', 'IDAT', 'IEND']);

class PngError extends Error {}

async function inflateExact(data, expected) {
  const stream = new Blob([data]).stream().pipeThrough(new DecompressionStream('deflate'));
  const reader = stream.getReader();
  const out = new Uint8Array(expected);
  let n = 0;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      if (n + value.length > expected) {
        reader.cancel().catch(() => {});
        throw new PngError('Image data is larger than its size says.');
      }
      out.set(value, n);
      n += value.length;
    }
  } catch (e) {
    if (e instanceof PngError) throw e;
    throw new PngError('Image data is corrupt.');
  }
  if (n !== expected) throw new PngError('Image data is incomplete.');
  return out;
}

/** Strictly validates a base64 PNG cape. Returns { png, width, height } with metadata chunks stripped. */
export async function validateCapePng(b64) {
  if (typeof b64 !== 'string' || !b64) throw new PngError('Missing PNG.');
  b64 = b64.replace(/^data:image\/png;base64,/, '');
  if (b64.length > Math.ceil(MAX_PNG_BYTES / 3) * 4 + 16) throw new PngError('Cape is larger than 256 KB.');
  let bin;
  try {
    bin = atob(b64);
  } catch {
    throw new PngError('PNG is not valid base64.');
  }
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  if (bytes.length > MAX_PNG_BYTES) throw new PngError('Cape is larger than 256 KB.');
  if (bytes.length < 8 + 25 + 12 || PNG_SIG.some((b, i) => bytes[i] !== b)) throw new PngError('File is not a PNG.');

  const dv = new DataView(bytes.buffer);
  const keep = [];
  const idat = [];
  let ihdr = null;
  let sawPlte = false;
  let sawIend = false;
  let off = 8;
  let index = 0;
  while (off < bytes.length) {
    if (sawIend) throw new PngError('Unexpected data after the end of the PNG.');
    if (off + 12 > bytes.length) throw new PngError('PNG is truncated.');
    const len = dv.getUint32(off);
    if (len > bytes.length - off - 12) throw new PngError('PNG is truncated.');
    const type = String.fromCharCode(bytes[off + 4], bytes[off + 5], bytes[off + 6], bytes[off + 7]);
    if (!/^[A-Za-z]{4}$/.test(type)) throw new PngError('PNG has an invalid chunk.');
    const dataStart = off + 8;
    const end = dataStart + len;
    if (crc32(bytes, off + 4, end) !== dv.getUint32(end)) throw new PngError('PNG checksum mismatch (corrupt file).');
    if (index === 0 && type !== 'IHDR') throw new PngError('PNG header missing.');
    if (type === 'IHDR') {
      if (index !== 0 || len !== 13) throw new PngError('PNG header is invalid.');
      ihdr = {
        width: dv.getUint32(dataStart),
        height: dv.getUint32(dataStart + 4),
        depth: bytes[dataStart + 8],
        color: bytes[dataStart + 9],
        compression: bytes[dataStart + 10],
        filter: bytes[dataStart + 11],
        interlace: bytes[dataStart + 12],
      };
    } else if (type === 'PLTE') {
      if (sawPlte || idat.length || len === 0 || len % 3 !== 0 || len > 768) throw new PngError('PNG palette is invalid.');
      sawPlte = true;
    } else if (type === 'IDAT') {
      idat.push(bytes.subarray(dataStart, end));
    } else if (type === 'IEND') {
      if (len !== 0) throw new PngError('PNG end marker is invalid.');
      sawIend = true;
    } else if (!(bytes[off + 4] & 0x20)) {
      throw new PngError(`PNG uses an unsupported chunk (${type}).`);
    }
    if (KEEP.has(type)) keep.push(bytes.subarray(off, end + 4));
    off = end + 4;
    index++;
  }
  if (!ihdr || !sawIend || !idat.length) throw new PngError('PNG is incomplete.');

  const { width, height, depth, color } = ihdr;
  if (!(color in CHANNELS) || !DEPTHS[color].includes(depth)) throw new PngError('PNG color format is invalid.');
  if (ihdr.compression !== 0 || ihdr.filter !== 0) throw new PngError('PNG header is invalid.');
  if (ihdr.interlace !== 0) throw new PngError('Interlaced PNGs are not supported. Save it without interlacing.');
  if (color === 3 && !sawPlte) throw new PngError('PNG palette is missing.');
  // A normal cape is 2:1; an animated cape stacks 2:1 frames top to bottom (Cape Provider "sprite").
  const frameH = width / 2;
  const frames = Number.isInteger(frameH) && frameH > 0 && height % frameH === 0 ? height / frameH : 0;
  if (width < MIN_W || width > MAX_W || frames < 1 || frames > MAX_FRAMES) {
    throw new PngError(
      `Cape must be 2:1 between 64x32 and 2048x1024, or up to ${MAX_FRAMES} such frames stacked top to bottom (got ${width}x${height}).`,
    );
  }

  const rowBytes = Math.ceil((width * CHANNELS[color] * depth) / 8);
  if (height * (1 + rowBytes) > MAX_RAW_BYTES) {
    throw new PngError(`Animated cape is too big when unpacked (${width}x${height}). Use fewer frames or a smaller width.`);
  }
  const total = idat.reduce((s, c) => s + c.length, 0);
  const compressed = new Uint8Array(total);
  let p = 0;
  for (const c of idat) {
    compressed.set(c, p);
    p += c.length;
  }
  const raw = await inflateExact(compressed, height * (1 + rowBytes));
  for (let y = 0; y < height; y++) {
    if (raw[y * (1 + rowBytes)] > 4) throw new PngError('Image data is corrupt.');
  }

  const outLen = 8 + keep.reduce((s, c) => s + c.length, 0);
  const png = new Uint8Array(outLen);
  png.set(PNG_SIG, 0);
  let q = 8;
  for (const c of keep) {
    png.set(c, q);
    q += c.length;
  }
  return { png, width, height, original: bytes, raw };
}

// ------------------------------------------------------------------ Mojang player certificate proof
//
// Mojang blocks requests from Cloudflare, so hasJoined can't be called from here. Instead the launcher
// sends its Mojang player certificate (POST api.minecraftservices.com/player/certificates): Mojang signs
// (uuid, expiresAt, publicKey) with its services key, and the launcher signs our challenge + the PNG hash
// with the matching private key. Both are verified offline; only the account owner can get a certificate.

class ProofError extends Error {}

function b64ToBytes(s) {
  const bin = atob(String(s).replace(/-----[^-]+-----/g, '').replace(/\s+/g, ''));
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out;
}

function isoToMillis(s) {
  const m = /^(\d{4})-(\d\d)-(\d\d)T(\d\d):(\d\d):(\d\d)(?:\.(\d{1,9}))?Z$/.exec(String(s));
  if (!m) return null;
  const ms = Number(((m[7] || '') + '000').slice(0, 3));
  return Date.UTC(+m[1], +m[2] - 1, +m[3], +m[4], +m[5], +m[6], ms);
}

let mojangKeysPromise;
function mojangKeys() {
  mojangKeysPromise ??= Promise.all(
    PLAYER_CERTIFICATE_KEYS.map((k) =>
      crypto.subtle.importKey('spki', b64ToBytes(k), { name: 'RSASSA-PKCS1-v1_5', hash: 'SHA-1' }, false, ['verify']),
    ),
  );
  return mojangKeysPromise;
}

/** Returns the verified compact UUID, or throws ProofError. */
// The player signs "xclient-cape-v1\n<serverId>\n<uuid>\n<lastLine>", lastLine = sha256 hex of the PNG (submit) or "withdraw".
export async function verifyCertificateProof(body, serverId, lastLine) {
  const uuid = normUuid(body?.uuid);
  const cert = body?.certificate;
  if (!uuid || !cert || typeof cert !== 'object') throw new ProofError('Missing certificate.');
  let spki, mojangSig, sig;
  try {
    spki = b64ToBytes(cert.publicKey);
    mojangSig = b64ToBytes(cert.publicKeySignatureV2);
    sig = b64ToBytes(body.signature);
  } catch {
    throw new ProofError('Certificate is malformed.');
  }
  if (spki.length < 200 || spki.length > 1200 || mojangSig.length > 1024 || sig.length > 1024) throw new ProofError('Certificate is malformed.');
  const expiresAt = isoToMillis(cert.expiresAt);
  if (!expiresAt) throw new ProofError('Certificate is malformed.');
  if (expiresAt < Date.now()) throw new ProofError('Minecraft certificate expired. Sign in again and retry.');

  // Mojang's signed payload: uuid (16 bytes) | expiresAt epoch ms (8 bytes, big endian) | public key DER.
  const payload = new Uint8Array(24 + spki.length);
  for (let i = 0; i < 16; i++) payload[i] = parseInt(uuid.slice(i * 2, i * 2 + 2), 16);
  new DataView(payload.buffer).setBigInt64(16, BigInt(expiresAt));
  payload.set(spki, 24);
  let mojangOk = false;
  for (const key of await mojangKeys()) {
    if (await crypto.subtle.verify('RSASSA-PKCS1-v1_5', key, mojangSig, payload)) {
      mojangOk = true;
      break;
    }
  }
  if (!mojangOk) throw new ProofError('Minecraft certificate was not signed by Mojang.');

  let playerKey;
  try {
    playerKey = await crypto.subtle.importKey('spki', spki, { name: 'RSASSA-PKCS1-v1_5', hash: 'SHA-256' }, false, ['verify']);
  } catch {
    throw new ProofError('Certificate is malformed.');
  }
  const msg = enc.encode(`xclient-cape-v1\n${serverId}\n${uuid}\n${lastLine}`);
  if (!(await crypto.subtle.verify('RSASSA-PKCS1-v1_5', playerKey, sig, msg))) throw new ProofError('Upload signature is invalid.');
  return uuid;
}

/** Consumes the challenge and proves the player owns the account. Returns { uuid, name } or an error Response. */
async function proveOwnership(env, body, username, serverId, lastLine) {
  // Single use: the challenge is gone after this, whatever happens next.
  const ch = await env.CAPES_DB.prepare('DELETE FROM challenges WHERE server_id = ? RETURNING expires_at').bind(serverId).first();
  if (!ch || ch.expires_at < Date.now()) {
    return apiError(400, 'bad_challenge', 'Upload challenge expired or already used. Try again.');
  }
  if (body?.certificate) {
    try {
      // The certificate proves the UUID; the name is the launcher's claim (shown to moderators with the UUID).
      return { uuid: await verifyCertificateProof(body, serverId, lastLine), name: username };
    } catch (e) {
      if (e instanceof ProofError) return apiError(403, 'not_verified', e.message);
      throw e;
    }
  }
  let profile;
  try {
    const res = await fetch(
      `https://sessionserver.mojang.com/session/minecraft/hasJoined?username=${encodeURIComponent(username)}&serverId=${serverId}`,
      { headers: { accept: 'application/json', 'user-agent': 'xclient-capes/1.0' } },
    );
    if (res.status === 204 || res.status === 404) {
      return apiError(403, 'not_verified', 'Minecraft account could not be verified. Sign in again and retry.');
    }
    if (!res.ok) return apiError(502, 'mojang_unavailable', `Minecraft session server returned ${res.status}. Try again later.`);
    profile = await res.json();
  } catch {
    return apiError(502, 'mojang_unavailable', 'Could not reach the Minecraft session server. Try again later.');
  }
  const uuid = normUuid(profile?.id);
  const name = String(profile?.name ?? '');
  if (!uuid || name.toLowerCase() !== username.toLowerCase()) {
    return apiError(403, 'not_verified', 'Minecraft account could not be verified.');
  }
  return { uuid, name };
}

async function readJson(request, max) {
  const len = Number(request.headers.get('content-length') || 0);
  if (len > max) return { error: apiError(413, 'too_large', 'Cape is larger than 256 KB.') };
  const text = await request.text();
  if (text.length > max) return { error: apiError(413, 'too_large', 'Cape is larger than 256 KB.') };
  try {
    return { body: JSON.parse(text) };
  } catch {
    return { error: apiError(400, 'bad_request', 'Body must be JSON.') };
  }
}

function checkIdentityFields(body) {
  const username = String(body?.username ?? '');
  const serverId = String(body?.serverId ?? '');
  if (!/^[A-Za-z0-9_]{1,16}$/.test(username)) return { error: apiError(400, 'bad_request', 'Invalid username.') };
  if (!/^[0-9a-f]{40}$/.test(serverId)) return { error: apiError(400, 'bad_request', 'Invalid serverId.') };
  return { username, serverId };
}

// ------------------------------------------------------------------ public API

async function apiChallenge(request, env, ctx) {
  const ip = await ipHash(request);
  if (await limited(env, 'challenge_ip', ip, LIMITS.challengeIp)) {
    return apiError(429, 'rate_limited', 'Too many requests. Try again later.');
  }
  if (Math.random() < 0.1) ctx.waitUntil(housekeeping(env).catch(() => {}));
  const serverId = randHex(20);
  const expiresAt = Date.now() + CHALLENGE_TTL_MS;
  await env.CAPES_DB.prepare('INSERT INTO challenges (server_id, ip_hash, expires_at) VALUES (?, ?, ?)').bind(serverId, ip, expiresAt).run();
  return json({ serverId, expiresAt });
}

async function apiSubmit(request, env, ctx) {
  const { body, error } = await readJson(request, MAX_SUBMIT_BODY);
  if (error) return error;
  const ids = checkIdentityFields(body);
  if (ids.error) return ids.error;
  const { username, serverId } = ids;

  const ip = await ipHash(request);
  if (await limited(env, 'submit_ip', ip, LIMITS.submitIp)) {
    return apiError(429, 'rate_limited', 'Too many cape uploads from this network today. Try again tomorrow.');
  }

  let cape;
  try {
    cape = await validateCapePng(body?.png);
  } catch (e) {
    if (e instanceof PngError) return apiError(400, 'invalid_png', e.message);
    throw e;
  }

  const pngHash = toHex(new Uint8Array(await crypto.subtle.digest('SHA-256', cape.original)));
  const who = await proveOwnership(env, body, username, serverId, pngHash);
  if (who instanceof Response) return who;
  const { uuid, name } = who;

  const now = Date.now();
  const recent = await env.CAPES_DB.prepare('SELECT COUNT(*) AS n FROM submissions WHERE uuid = ? AND created_at > ?')
    .bind(uuid, now - LIMITS.submitUuid.windowMs)
    .first();
  if ((recent?.n ?? 0) >= LIMITS.submitUuid.max) {
    return apiError(429, 'rate_limited', `You can upload ${LIMITS.submitUuid.max} capes per day. Try again tomorrow.`);
  }

  const id = randHex(16);
  const statusToken = randHex(32);
  const key = `subs/${id}.png`;
  // X Client's own gallery capes are approved straight away; anything else waits for a moderator.
  const galleryId = GALLERY_CAPES.get(toHex(new Uint8Array(await crypto.subtle.digest('SHA-256', cape.raw)))) || null;
  await env.CAPES.put(key, cape.png, { httpMetadata: { contentType: 'image/png' }, customMetadata: { uuid, submission: id } });

  // One pending submission per player: older pending ones are closed and their images deleted.
  const old = await env.CAPES_DB.prepare("SELECT id, r2_key FROM submissions WHERE uuid = ? AND status = 'pending'").bind(uuid).all();
  await env.CAPES_DB.batch([
    env.CAPES_DB.prepare(
      "UPDATE submissions SET status = 'denied', reason = 'Replaced by a newer upload.', updated_at = ? WHERE uuid = ? AND status = 'pending'",
    ).bind(now, uuid),
    env.CAPES_DB.prepare(
      `INSERT INTO submissions (id, uuid, username, status, reason, token_hash, r2_key, width, height, bytes, ip_hash, created_at, updated_at)
       VALUES (?, ?, ?, 'pending', NULL, ?, ?, ?, ?, ?, ?, ?, ?)`,
    ).bind(id, uuid, name, await sha256Hex(statusToken), key, cape.width, cape.height, cape.png.length, ip, now, now),
  ]);
  if (old.results?.length) ctx.waitUntil(env.CAPES.delete(old.results.map((r) => r.r2_key)).catch(() => {}));
  if (galleryId) return autoApprove(env, ctx, { id, uuid, username: name, r2_key: key }, cape, galleryId, statusToken, old.results);
  await audit(env, null, 'submit', { id, uuid, username: name }, `${cape.width}x${cape.height}, ${cape.png.length} bytes${old.results?.length ? ', replaced pending ' + old.results.map((r) => r.id).join(',') : ''}`);

  ctx.waitUntil(notifyModerators(env, name, uuid).catch(() => {}));

  return json({ submissionId: id, status: 'pending', statusToken });
}

/** A gallery cape: approve the just-inserted pending row, replace the player's previous approved cape. */
async function autoApprove(env, ctx, sub, cape, galleryId, statusToken, replacedPending) {
  const now = Date.now();
  const prev = await env.CAPES_DB.prepare("SELECT id, r2_key FROM submissions WHERE uuid = ? AND status = 'approved'").bind(sub.uuid).all();
  await env.CAPES_DB.batch([
    env.CAPES_DB.prepare(
      "UPDATE submissions SET status = 'revoked', reason = 'Replaced by your newer approved cape.', updated_at = ? WHERE uuid = ? AND status = 'approved'",
    ).bind(now, sub.uuid),
    env.CAPES_DB.prepare(
      "UPDATE submissions SET status = 'approved', reason = NULL, updated_at = ?, decided_by = 'auto', decided_at = ? WHERE id = ? AND status = 'pending'",
    ).bind(now, now, sub.id),
  ]);
  if (prev.results?.length) ctx.waitUntil(env.CAPES.delete(prev.results.map((r) => r.r2_key)).catch(() => {}));
  await env.CAPES.put(`approved/${sub.uuid}.png`, cape.png, { httpMetadata: { contentType: 'image/png' }, customMetadata: { submission: sub.id } });
  ctx.waitUntil(caches.default.delete(publicCacheKey(sub.uuid)).catch(() => {}));
  const notes = [`gallery cape ${galleryId}`];
  if (replacedPending?.length) notes.push('replaced pending ' + replacedPending.map((r) => r.id).join(','));
  if (prev.results?.length) notes.push('replaced approved ' + prev.results.map((r) => r.id).join(','));
  await audit(env, { discordId: '', name: 'Auto-approved (gallery)' }, 'accept', sub, notes.join(', '));
  return json({ submissionId: sub.id, status: 'approved', statusToken });
}

/** Optional: ping a Discord channel (secret MOD_WEBHOOK_URL) when a cape is waiting. No image: capes stay private. */
async function notifyModerators(env, name, uuid) {
  const hook = String(env.MOD_WEBHOOK_URL || '');
  if (!/^https:\/\/(?:canary\.|ptb\.)?discord(?:app)?\.com\/api\/webhooks\/\d+\/[\w-]+$/.test(hook)) return;
  const pending = await env.CAPES_DB.prepare("SELECT COUNT(*) AS n FROM submissions WHERE status = 'pending'").first();
  await fetch(hook, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({
      username: 'X Client Capes',
      allowed_mentions: { parse: [] },
      content: `New cape from **${name.replace(/_/g, '\\_')}** (\`${dashed(uuid)}\`) is waiting for review. ${pending?.n ?? 1} in the queue: ${ORIGIN}${ADMIN}`,
    }),
  });
}

/** The player's own cape while it is pending or approved, for previewing on their own model. Needs the status token. */
async function apiPreview(url, env) {
  const token = url.searchParams.get('token') || '';
  if (!/^[0-9a-f]{64}$/.test(token)) return apiError(400, 'bad_request', 'Invalid token.');
  const row = await env.CAPES_DB.prepare("SELECT r2_key FROM submissions WHERE token_hash = ? AND status IN ('pending', 'approved')")
    .bind(await sha256Hex(token))
    .first();
  const obj = row && (await env.CAPES.get(row.r2_key));
  if (!obj) return apiError(404, 'not_found', 'No cape to preview.');
  return new Response(obj.body, {
    headers: {
      'content-type': 'image/png',
      'cache-control': 'private, no-store',
      'x-content-type-options': 'nosniff',
      'content-security-policy': "default-src 'none'",
      'referrer-policy': 'no-referrer',
    },
  });
}

async function apiWithdraw(request, env, ctx) {
  const { body, error } = await readJson(request, 16 * 1024);
  if (error) return error;
  const ids = checkIdentityFields(body);
  if (ids.error) return ids.error;
  const ip = await ipHash(request);
  if (await limited(env, 'submit_ip', ip, LIMITS.submitIp)) {
    return apiError(429, 'rate_limited', 'Too many requests from this network today. Try again tomorrow.');
  }
  const who = await proveOwnership(env, body, ids.username, ids.serverId, 'withdraw');
  if (who instanceof Response) return who;
  const { uuid, name } = who;

  const now = Date.now();
  const rows = await env.CAPES_DB.prepare("SELECT id, status, r2_key FROM submissions WHERE uuid = ? AND status IN ('pending', 'approved')").bind(uuid).all();
  await env.CAPES_DB.batch([
    env.CAPES_DB.prepare("UPDATE submissions SET status = 'denied', reason = 'Withdrawn by you.', updated_at = ? WHERE uuid = ? AND status = 'pending'").bind(now, uuid),
    env.CAPES_DB.prepare("UPDATE submissions SET status = 'revoked', reason = 'Withdrawn by you.', updated_at = ? WHERE uuid = ? AND status = 'approved'").bind(now, uuid),
  ]);
  await env.CAPES.delete([`approved/${uuid}.png`, ...(rows.results || []).map((r) => r.r2_key)]);
  ctx.waitUntil(caches.default.delete(publicCacheKey(uuid)).catch(() => {}));
  const list = (rows.results || []).map((r) => `${r.status} ${r.id}`).join(', ');
  await audit(env, null, 'withdraw', { id: rows.results?.[0]?.id ?? null, uuid, username: name }, 'withdrawn by player' + (list ? ` (${list})` : ' (nothing active)'));
  return json({ ok: true });
}

async function apiStatus(url, env) {
  const token = url.searchParams.get('token') || '';
  if (!/^[0-9a-f]{64}$/.test(token)) return apiError(400, 'bad_request', 'Invalid token.');
  const row = await env.CAPES_DB.prepare('SELECT status, reason, updated_at FROM submissions WHERE token_hash = ?')
    .bind(await sha256Hex(token))
    .first();
  if (!row) return apiError(404, 'not_found', 'Unknown submission.');
  return json({ status: row.status, reason: row.reason ?? null, updatedAt: row.updated_at });
}

async function publicCape(request, env, ctx, rawId) {
  const uuid = normUuid(rawId);
  if (!uuid) return new Response('Not found', { status: 404, headers: { 'cache-control': 'public, max-age=300' } });
  const cache = caches.default;
  const key = publicCacheKey(uuid);
  const hit = await cache.match(key);
  if (hit) {
    // The zone's Browser Cache TTL rewrites Cache-Control on cached copies; put ours back so revocations propagate.
    const out = new Response(request.method === 'HEAD' ? null : hit.body, hit);
    out.headers.set('cache-control', hit.status === 200 ? 'public, max-age=300' : 'public, max-age=60');
    return out;
  }

  const obj = await env.CAPES.get(`approved/${uuid}.png`);
  let res;
  if (!obj) {
    res = new Response('Not found', {
      status: 404,
      headers: { 'content-type': 'text/plain', 'cache-control': 'public, max-age=60', 'access-control-allow-origin': '*' },
    });
  } else {
    res = new Response(obj.body, {
      headers: {
        'content-type': 'image/png',
        'content-length': String(obj.size),
        etag: obj.httpEtag,
        'cache-control': 'public, max-age=300',
        'access-control-allow-origin': '*',
        'x-content-type-options': 'nosniff',
        'content-security-policy': "default-src 'none'",
      },
    });
  }
  ctx.waitUntil(cache.put(key, res.clone()).catch(() => {}));
  return request.method === 'HEAD' ? new Response(null, res) : res;
}

// ------------------------------------------------------------------ admin: auth

function whitelistFromSecret(env) {
  return new Set(
    String(env.ADMIN_DISCORD_IDS || '')
      .split(',')
      .map((s) => s.trim())
      .filter((s) => /^\d{15,22}$/.test(s)),
  );
}

async function isModerator(env, discordId) {
  if (!/^\d{15,22}$/.test(String(discordId))) return false;
  if (whitelistFromSecret(env).has(discordId)) return true;
  const row = await env.CAPES_DB.prepare('SELECT 1 AS ok FROM admins WHERE discord_id = ?').bind(discordId).first();
  return Boolean(row?.ok);
}

function getCookie(request, name) {
  const header = request.headers.get('cookie') || '';
  for (const part of header.split(';')) {
    const i = part.indexOf('=');
    if (i > 0 && part.slice(0, i).trim() === name) return part.slice(i + 1).trim();
  }
  return null;
}

/** Session + whitelist check. Runs on every admin request. */
async function currentModerator(request, env) {
  const sid = getCookie(request, SESSION_COOKIE);
  if (!sid || !/^[0-9a-f]{64}$/.test(sid)) return null;
  const idHash = await sha256Hex(sid);
  const s = await env.CAPES_DB.prepare('SELECT discord_id, discord_name, csrf, expires_at FROM sessions WHERE id_hash = ?').bind(idHash).first();
  if (!s || s.expires_at < Date.now()) return null;
  if (!(await isModerator(env, s.discord_id))) {
    await env.CAPES_DB.prepare('DELETE FROM sessions WHERE id_hash = ?').bind(idHash).run();
    return null;
  }
  return { discordId: s.discord_id, name: s.discord_name, csrf: s.csrf, idHash };
}

function sameOrigin(request) {
  const origin = request.headers.get('origin');
  const site = request.headers.get('sec-fetch-site');
  if (origin && origin !== 'null') return ORIGINS.includes(origin) && (!site || site === 'same-origin');
  return site === 'same-origin';
}

async function readForm(request) {
  const len = Number(request.headers.get('content-length') || 0);
  if (len > 16 * 1024) return null;
  const type = request.headers.get('content-type') || '';
  if (!type.startsWith('application/x-www-form-urlencoded')) return null;
  const text = await request.text();
  if (text.length > 16 * 1024) return null;
  return new URLSearchParams(text);
}

const CSP =
  "default-src 'none'; img-src 'self'; style-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'";

function secHeaders(extra = {}) {
  const h = new Headers({
    'content-type': 'text/html; charset=utf-8',
    'cache-control': 'no-store',
    'content-security-policy': CSP,
    'x-frame-options': 'DENY',
    'x-content-type-options': 'nosniff',
    'referrer-policy': 'same-origin',
    'cross-origin-opener-policy': 'same-origin',
    'cross-origin-resource-policy': 'same-origin',
    'permissions-policy': 'camera=(), microphone=(), geolocation=(), interest-cohort=()',
    'strict-transport-security': 'max-age=31536000',
  });
  for (const [k, v] of Object.entries(extra)) h.set(k, v);
  return h;
}

function html(body, status = 200, headers) {
  return new Response(body, { status, headers: headers || secHeaders() });
}

function redirect(location, headers) {
  const h = headers || secHeaders();
  h.set('location', location);
  return new Response(null, { status: 303, headers: h });
}

async function adminLogin(request, env) {
  if (!env.DISCORD_CLIENT_ID || !env.DISCORD_CLIENT_SECRET) {
    return html(shell('Not configured', `<div class="card"><h2>Not configured</h2><p>Discord login has not been set up yet.</p></div>`), 503);
  }
  if (await limited(env, 'login_ip', await ipHash(request), LIMITS.loginIp)) {
    return html(shell('Slow down', `<div class="card"><h2>Too many attempts</h2><p>Try again later.</p></div>`), 429);
  }
  const state = randHex(32);
  const verifier = b64url(crypto.getRandomValues(new Uint8Array(48)));
  const challenge = b64url(new Uint8Array(await crypto.subtle.digest('SHA-256', enc.encode(verifier))));
  await env.CAPES_DB.prepare('INSERT INTO oauth_states (state, verifier, expires_at) VALUES (?, ?, ?)')
    .bind(state, verifier, Date.now() + OAUTH_TTL_MS)
    .run();
  const q = new URLSearchParams({
    response_type: 'code',
    client_id: String(env.DISCORD_CLIENT_ID).trim(),
    scope: 'identify',
    state,
    redirect_uri: REDIRECT_URI,
    code_challenge: challenge,
    code_challenge_method: 'S256',
    prompt: 'none',
  });
  const h = secHeaders();
  // Lax so the cookie survives the top-level redirect back from discord.com; it only binds the state to this browser.
  h.append('set-cookie', `${OAUTH_COOKIE}=${state}; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=600`);
  h.set('location', 'https://discord.com/oauth2/authorize?' + q);
  return new Response(null, { status: 302, headers: h });
}

function denied(message, status = 403) {
  const h = secHeaders();
  h.append('set-cookie', `${OAUTH_COOKIE}=; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=0`);
  return html(
    shell('Access denied', `<div class="card narrow"><h2>Access denied</h2><p>${message}</p><p><a class="btn ghost" href="${ADMIN}">Back</a></p></div>`),
    status,
    h,
  );
}

async function adminCallback(request, url, env, ctx) {
  const state = url.searchParams.get('state') || '';
  const code = url.searchParams.get('code') || '';
  const cookieState = getCookie(request, OAUTH_COOKIE);
  // Failed logins are recorded (no secrets or codes) so an owner can see why in the audit log.
  const fail = async (why, message) => {
    await audit(env, null, 'login_error', null, why.slice(0, 300)).catch(() => {});
    return denied(message, 400);
  };
  if (url.searchParams.get('error')) {
    return fail(`discord error: ${url.searchParams.get('error')}`, 'Discord login was cancelled.');
  }
  if (!/^[0-9a-f]{64}$/.test(state) || !cookieState || !safeEqual(state, cookieState)) {
    return fail(cookieState ? 'state mismatch' : 'login cookie missing', 'Login session expired or invalid. Please start again.');
  }
  const st = await env.CAPES_DB.prepare('DELETE FROM oauth_states WHERE state = ? RETURNING verifier, expires_at').bind(state).first();
  if (!st || st.expires_at < Date.now()) return fail('state unknown or expired', 'Login session expired. Please start again.');
  if (!code || code.length > 200) return fail('no code', 'Discord login was cancelled.');

  const clientId = String(env.DISCORD_CLIENT_ID).trim();
  const clientSecret = String(env.DISCORD_CLIENT_SECRET).trim();
  const basic = 'Basic ' + btoa(`${encodeURIComponent(clientId)}:${encodeURIComponent(clientSecret)}`);
  const exchange = (withBasic) =>
    fetch('https://discord.com/api/v10/oauth2/token', {
      method: 'POST',
      headers: { 'content-type': 'application/x-www-form-urlencoded', ...(withBasic ? { authorization: basic } : {}) },
      body: new URLSearchParams({
        ...(withBasic ? {} : { client_id: clientId, client_secret: clientSecret }),
        grant_type: 'authorization_code',
        code,
        redirect_uri: REDIRECT_URI,
        code_verifier: st.verifier,
      }),
    });
  // Basic auth first; a client-auth failure doesn't use up the code, so the form-body style can be tried after it.
  let tok = await exchange(true);
  if (tok.status === 401) tok = await exchange(false);
  if (!tok.ok) {
    const body = (await tok.text().catch(() => '')).replace(/\s+/g, ' ').slice(0, 160);
    // Check the ID/secret pair on its own, so the log says whether the secret itself is wrong.
    const probe = await fetch('https://discord.com/api/v10/oauth2/token', {
      method: 'POST',
      headers: { 'content-type': 'application/x-www-form-urlencoded', authorization: basic },
      body: new URLSearchParams({ grant_type: 'client_credentials', scope: 'identify' }),
    }).catch(() => null);
    return fail(
      `token exchange ${tok.status}: ${body} (client ${clientId}, secret ${clientSecret.length} chars, credentials check ${probe ? probe.status : 'n/a'})`,
      'Discord login failed. Please try again.',
    );
  }
  const { access_token: accessToken } = await tok.json();
  const me = await fetch('https://discord.com/api/users/@me', { headers: { authorization: `Bearer ${accessToken}` } });
  if (!me.ok) return fail(`users/@me ${me.status}`, 'Could not read your Discord account. Please try again.');
  const user = await me.json();
  // We only needed the ID; drop Discord's token right away.
  ctx.waitUntil(
    fetch('https://discord.com/api/oauth2/token/revoke', {
      method: 'POST',
      headers: { 'content-type': 'application/x-www-form-urlencoded' },
      body: new URLSearchParams({ client_id: String(env.DISCORD_CLIENT_ID).trim(), client_secret: String(env.DISCORD_CLIENT_SECRET).trim(), token: accessToken }),
    }).catch(() => {}),
  );
  const discordId = String(user?.id ?? '');
  const name = String(user?.global_name || user?.username || discordId).slice(0, 64);
  const actor = { discordId, name };
  if (!(await isModerator(env, discordId))) {
    await audit(env, actor, 'login_denied', null, null);
    return denied(`Your Discord account isn't on the X Client moderator list. (Your Discord user ID is ${esc(discordId)}.)`);
  }

  const sid = randHex(32);
  const now = Date.now();
  await env.CAPES_DB.prepare('INSERT INTO sessions (id_hash, discord_id, discord_name, csrf, created_at, expires_at) VALUES (?, ?, ?, ?, ?, ?)')
    .bind(await sha256Hex(sid), discordId, name, randHex(32), now, now + SESSION_TTL_MS)
    .run();
  await audit(env, actor, 'login', null, null);
  ctx.waitUntil(housekeeping(env).catch(() => {}));

  const h = secHeaders();
  h.append('set-cookie', `${SESSION_COOKIE}=${sid}; Path=/; HttpOnly; Secure; SameSite=Strict; Max-Age=${SESSION_TTL_MS / 1000}`);
  h.append('set-cookie', `${OAUTH_COOKIE}=; Path=/; HttpOnly; Secure; SameSite=Lax; Max-Age=0`);
  // A same-site navigation from our own page, so the SameSite=Strict cookie is sent with it
  // (a 302 straight from Discord's redirect would count as cross-site and drop the cookie).
  return html(
    `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta http-equiv="refresh" content="0;url=${ADMIN}"><title>Signing in…</title><link rel="stylesheet" href="${ADMIN}/admin.css"></head><body><main class="wrap"><p>Signed in. <a href="${ADMIN}">Continue</a></p></main></body></html>`,
    200,
    h,
  );
}

// ------------------------------------------------------------------ admin: actions

/** Owners are the IDs in the ADMIN_DISCORD_IDS secret; only they can add or remove moderators. */
function isOwner(env, discordId) {
  return whitelistFromSecret(env).has(String(discordId));
}

async function moderatorAction(env, mod, action, form) {
  if (!isOwner(env, mod.discordId)) return flash('Only the owner can change the moderator list.');
  const target = (form.get('discord_id') || '').trim();
  if (!/^\d{15,22}$/.test(target)) return flash('Enter a Discord user ID (15–22 digits).');
  const actor = { discordId: mod.discordId, name: mod.name };
  if (action === 'mod_add') {
    const note = (form.get('note') || '').trim().slice(0, 64);
    if (isOwner(env, target)) return flash('That account is already an owner.');
    const res = await env.CAPES_DB.prepare('INSERT OR IGNORE INTO admins (discord_id, note, added_at) VALUES (?, ?, ?)')
      .bind(target, note || null, Date.now())
      .run();
    if (!res.meta.changes) return flash('That Discord ID is already a moderator.');
    await audit(env, actor, 'mod_add', null, `${target}${note ? ' (' + note + ')' : ''}`);
    return flash(`Added moderator ${target}. They can sign in with Discord now.`, true);
  }
  if (isOwner(env, target)) return flash('Owners are set with the ADMIN_DISCORD_IDS secret and cannot be removed here.');
  const res = await env.CAPES_DB.prepare('DELETE FROM admins WHERE discord_id = ?').bind(target).run();
  if (!res.meta.changes) return flash('That Discord ID is not on the list.');
  // Sign them out everywhere right away.
  await env.CAPES_DB.prepare('DELETE FROM sessions WHERE discord_id = ?').bind(target).run();
  await audit(env, actor, 'mod_remove', null, target);
  return flash(`Removed moderator ${target}.`, true);
}

async function adminAction(request, env, ctx, mod) {
  const form = await readForm(request);
  if (!form || !safeEqual(form.get('csrf') || '', mod.csrf)) return html(shell('Error', `<div class="card"><h2>Invalid request</h2><p>Reload the page and try again.</p></div>`), 403);
  const action = form.get('action');
  const id = form.get('id') || '';
  const reason = (form.get('reason') || '').replace(/\r\n/g, '\n').trim();
  if (action === 'mod_add' || action === 'mod_remove') return moderatorAction(env, mod, action, form);
  if (!/^[0-9a-f]{32}$/.test(id) || !['accept', 'deny', 'revoke'].includes(action)) {
    return html(shell('Error', `<div class="card"><h2>Invalid request</h2></div>`), 400);
  }
  if (action !== 'accept' && (!reason || reason.length > MAX_REASON)) {
    return flash(`A reason (1–${MAX_REASON} characters) is required.`);
  }
  const sub = await env.CAPES_DB.prepare('SELECT * FROM submissions WHERE id = ?').bind(id).first();
  if (!sub) return flash('That submission no longer exists.');
  const now = Date.now();
  const actor = { discordId: mod.discordId, name: mod.name };

  if (action === 'accept') {
    if (sub.status !== 'pending') return flash('That cape was already handled.');
    const obj = await env.CAPES.get(sub.r2_key);
    if (!obj) return flash('The cape image is missing; deny it instead.');
    const bytes = await obj.arrayBuffer();
    const upd = await env.CAPES_DB.prepare(
      "UPDATE submissions SET status = 'approved', reason = NULL, updated_at = ?, decided_by = ?, decided_at = ? WHERE id = ? AND status = 'pending'",
    )
      .bind(now, mod.discordId, now, id)
      .run();
    if (!upd.meta.changes) return flash('That cape was already handled.');
    const prev = await env.CAPES_DB.prepare("SELECT id, r2_key FROM submissions WHERE uuid = ? AND status = 'approved' AND id != ?").bind(sub.uuid, id).all();
    if (prev.results?.length) {
      await env.CAPES_DB.prepare(
        "UPDATE submissions SET status = 'revoked', reason = 'Replaced by your newer approved cape.', updated_at = ? WHERE uuid = ? AND status = 'approved' AND id != ?",
      )
        .bind(now, sub.uuid, id)
        .run();
      ctx.waitUntil(env.CAPES.delete(prev.results.map((r) => r.r2_key)).catch(() => {}));
    }
    await env.CAPES.put(`approved/${sub.uuid}.png`, bytes, { httpMetadata: { contentType: 'image/png' }, customMetadata: { submission: id } });
    ctx.waitUntil(caches.default.delete(publicCacheKey(sub.uuid)).catch(() => {}));
    await audit(env, actor, 'accept', sub, prev.results?.length ? 'replaced approved ' + prev.results.map((r) => r.id).join(',') : null);
    return flash(`Approved ${sub.username}'s cape.`, true);
  }

  if (action === 'deny') {
    const upd = await env.CAPES_DB.prepare(
      "UPDATE submissions SET status = 'denied', reason = ?, updated_at = ?, decided_by = ?, decided_at = ? WHERE id = ? AND status = 'pending'",
    )
      .bind(reason, now, mod.discordId, now, id)
      .run();
    if (!upd.meta.changes) return flash('That cape was already handled.');
    await env.CAPES.delete(sub.r2_key);
    await audit(env, actor, 'deny', sub, reason);
    return flash(`Denied ${sub.username}'s cape.`, true);
  }

  // revoke
  const upd = await env.CAPES_DB.prepare(
    "UPDATE submissions SET status = 'revoked', reason = ?, updated_at = ?, decided_by = ?, decided_at = ? WHERE id = ? AND status = 'approved'",
  )
    .bind(reason, now, mod.discordId, now, id)
    .run();
  if (!upd.meta.changes) return flash('That cape is not approved any more.');
  await env.CAPES.delete([`approved/${sub.uuid}.png`, sub.r2_key]);
  ctx.waitUntil(caches.default.delete(publicCacheKey(sub.uuid)).catch(() => {}));
  await audit(env, actor, 'revoke', sub, reason);
  return flash(`Revoked ${sub.username}'s cape.`, true);
}

function flash(message, ok = false) {
  const h = secHeaders();
  // Short-lived, non-sensitive notice for the next page view.
  h.append('set-cookie', `__Host-xc_flash=${encodeURIComponent((ok ? '1' : '0') + message.slice(0, 200))}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=30`);
  return redirect(ADMIN, h);
}

async function adminCapeImage(env, id) {
  const row = await env.CAPES_DB.prepare("SELECT r2_key FROM submissions WHERE id = ? AND status IN ('pending', 'approved')").bind(id).first();
  const obj = row && (await env.CAPES.get(row.r2_key));
  if (!obj) return new Response('Not found', { status: 404, headers: { 'cache-control': 'no-store' } });
  return new Response(obj.body, {
    headers: {
      'content-type': 'image/png',
      'cache-control': 'private, no-store',
      'x-content-type-options': 'nosniff',
      'cross-origin-resource-policy': 'same-origin',
      'content-security-policy': "default-src 'none'",
    },
  });
}

// ------------------------------------------------------------------ admin: pages

function esc(s) {
  return String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
}

function when(ms) {
  return ms ? new Date(ms).toISOString().replace('T', ' ').slice(0, 16) + ' UTC' : '';
}

function shell(title, inner, mod) {
  const bar = mod
    ? `<div class="who">Signed in as <b>${esc(mod.name)}</b>
        <form method="post" action="${ADMIN}/logout"><input type="hidden" name="csrf" value="${esc(mod.csrf)}"><button class="btn ghost small">Sign out</button></form></div>`
    : '';
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex, nofollow">
<title>${esc(title)} · X Client capes</title>
<link rel="icon" href="${BASE}/logo.png?v=2">
<link rel="stylesheet" href="${ADMIN}/admin.css?v=5">
</head>
<body>
<header class="top"><a class="brand" href="${ADMIN}"><img src="${BASE}/logo.png?v=2" alt="" width="28" height="28"><span>X Client</span><em>Cape moderation</em></a>${bar}</header>
<main class="wrap">${inner}</main>
</body>
</html>`;
}

/** Animated capes play at 100 ms per frame (CSS only, so the strict CSP stays intact). */
function capePreview(src, s = {}) {
  const frames = s.width && s.height ? Math.round(s.height / (s.width / 2)) : 1;
  const anim = frames > 1 && frames <= MAX_FRAMES ? ` anim f${frames}` : '';
  return `<div class="tex${anim}"><img src="${src}" alt="Cape texture"></div>
    <div class="views${anim}">
      <figure><div class="crop outside"><img src="${src}" alt=""></div><figcaption>Back</figcaption></figure>
      <figure><div class="crop inside"><img src="${src}" alt=""></div><figcaption>Inside</figcaption></figure>
      <figure><div class="crop elytra"><img src="${src}" alt=""></div><figcaption>Elytra</figcaption></figure>
    </div>`;
}

function ago(ms) {
  const m = Math.max(0, Math.round((Date.now() - ms) / 60000));
  if (m < 60) return `${m} min`;
  const h = Math.round(m / 60);
  return h < 48 ? `${h} h` : `${Math.round(h / 24)} days`;
}

function historyLine(hist) {
  if (!hist) return '<span class="hist new">First upload</span>';
  const parts = ['approved', 'denied', 'revoked'].filter((k) => hist[k]).map((k) => `<span class="hist ${k}">${hist[k]} ${k}</span>`);
  return parts.length ? parts.join(' ') : '<span class="hist new">First upload</span>';
}

function hidden(mod, action, id) {
  return `<input type="hidden" name="csrf" value="${esc(mod.csrf)}"><input type="hidden" name="action" value="${action}"><input type="hidden" name="id" value="${esc(id)}">`;
}

function playerInfo(s, label, hist) {
  return `<div class="info">
      <div class="name">${esc(s.username)} <a class="ext" href="https://namemc.com/profile/${esc(dashed(s.uuid))}" target="_blank" rel="noopener noreferrer">NameMC ↗</a></div>
      <div class="uuid">${esc(dashed(s.uuid))}</div>
      <div class="meta">${label} ${esc(when(s.created_at))} · ${s.width}×${s.height}${s.height > s.width / 2 ? ` · animated, ${Math.round(s.height / (s.width / 2))} frames` : ''} · ${Math.ceil(s.bytes / 1024)} KB</div>
      ${hist === undefined ? '' : `<div class="meta">Waiting ${ago(s.created_at)} · ${historyLine(hist)}</div>`}
    </div>`;
}

/** Downloads of the exe: site downloads (new players) and app self-updates, counted by the Worker. */
function downloadsSection(totals, daily, versions) {
  const t = Object.fromEntries(totals.map((r) => [r.kind, r]));
  const d = t.download || {};
  const u = t.update || {};
  const num = (v) => Number(v || 0).toLocaleString('en-US');
  const sinceDay = [d.since, u.since].filter(Boolean).sort()[0];
  const stat = (value, label) => `<div class="card stat"><b>${num(value)}</b><span>${label}</span></div>`;

  // Last 14 days as bars (downloads solid, updates faint on top).
  const byDay = Object.fromEntries(daily.map((r) => [r.day, r]));
  const days = [];
  for (let i = 13; i >= 0; i--) {
    const day = new Date(Date.now() - i * 86400000).toISOString().slice(0, 10);
    days.push({ day, d: byDay[day]?.d || 0, u: byDay[day]?.u || 0 });
  }
  const peak = Math.max(1, ...days.map((x) => x.d + x.u));
  const bars = days
    .map(
      (x) => `<div class="bar" title="${esc(x.day)}: ${x.d} downloads, ${x.u} updates">
        <div class="stack"><i class="u" style="height:${(x.u / peak) * 100}%"></i><i class="d" style="height:${(x.d / peak) * 100}%"></i></div>
        <span>${esc(x.day.slice(8))}</span></div>`,
    )
    .join('');
  const rows = versions
    .map((v) => `<tr><td class="mono">${esc(v.version)}</td><td>${num(v.d)}</td><td>${num(v.u)}</td><td class="mute">${esc(v.last)}</td></tr>`)
    .join('');

  return `<section><h2>Downloads <span class="count">${num(d.total)}</span></h2>
      <div class="stats">
        ${stat(d.total, 'Total downloads')}
        ${stat(d.today, 'Today')}
        ${stat(d.week, 'Last 7 days')}
        ${stat(u.total, 'App updates')}
      </div>
      <div class="card chart"><div class="bars">${bars}</div>
        <p class="mute legend"><i class="d"></i> downloads <i class="u"></i> updates · last 14 days (UTC)${sinceDay ? ` · counting since ${esc(sinceDay)}` : ' · counting starts with the next download'}</p></div>
      ${rows ? `<div class="card table"><table><thead><tr><th>Version</th><th>Downloads</th><th>Updates</th><th>Last</th></tr></thead><tbody>${rows}</tbody></table></div>` : ''}
    </section>`;
}

async function dashboard(request, env, mod) {
  const db = env.CAPES_DB;
  const today = new Date().toISOString().slice(0, 10);
  const weekAgo = new Date(Date.now() - 6 * 86400000).toISOString().slice(0, 10);
  const twoWeeksAgo = new Date(Date.now() - 13 * 86400000).toISOString().slice(0, 10);
  const [pending, approved, log, counts, admins, history, dlTotals, dlDaily, dlVersions] = await db.batch([
    db.prepare("SELECT * FROM submissions WHERE status = 'pending' ORDER BY created_at ASC LIMIT 100"),
    db.prepare("SELECT * FROM submissions WHERE status = 'approved' ORDER BY decided_at DESC LIMIT 200"),
    db.prepare('SELECT * FROM audit ORDER BY id DESC LIMIT 150'),
    db.prepare("SELECT status, COUNT(*) AS n FROM submissions WHERE status IN ('pending','approved') GROUP BY status"),
    db.prepare('SELECT discord_id, note, added_at FROM admins ORDER BY added_at ASC'),
    db.prepare(
      "SELECT uuid, status, COUNT(*) AS n FROM submissions WHERE status != 'pending' AND (reason IS NULL OR reason NOT IN ('Replaced by a newer upload.', 'Withdrawn by you.', 'Replaced by your newer approved cape.')) AND uuid IN (SELECT uuid FROM submissions WHERE status = 'pending') GROUP BY uuid, status",
    ),
    db
      .prepare(
        "SELECT kind, SUM(n) AS total, SUM(CASE WHEN day = ? THEN n ELSE 0 END) AS today, SUM(CASE WHEN day >= ? THEN n ELSE 0 END) AS week, MIN(day) AS since FROM downloads GROUP BY kind",
      )
      .bind(today, weekAgo),
    db.prepare("SELECT day, SUM(CASE WHEN kind = 'download' THEN n ELSE 0 END) AS d, SUM(CASE WHEN kind = 'update' THEN n ELSE 0 END) AS u FROM downloads WHERE day >= ? GROUP BY day").bind(twoWeeksAgo),
    db.prepare(
      "SELECT version, SUM(CASE WHEN kind = 'download' THEN n ELSE 0 END) AS d, SUM(CASE WHEN kind = 'update' THEN n ELSE 0 END) AS u, MAX(day) AS last FROM downloads GROUP BY version ORDER BY last DESC, version DESC LIMIT 15",
    ),
  ]);
  const downloadsHtml = downloadsSection(dlTotals.results || [], dlDaily.results || [], dlVersions.results || []);
  const hist = {};
  for (const r of history.results || []) (hist[r.uuid] ??= {})[r.status] = r.n;
  const owner = isOwner(env, mod.discordId);
  let modsHtml = '';
  if (owner) {
    const ownerRows = [...whitelistFromSecret(env)]
      .map((id) => `<tr><td class="mono">${esc(id)}</td><td><span class="tag t-owner">owner</span></td><td class="mute">set in the ADMIN_DISCORD_IDS secret</td><td></td></tr>`)
      .join('');
    const modRows = (admins.results || [])
      .map(
        (a) => `<tr><td class="mono">${esc(a.discord_id)}</td><td><span class="tag">moderator</span></td><td>${esc(a.note || '')} <span class="mute">added ${esc(when(a.added_at))}</span></td>
        <td><form method="post" action="${ADMIN}/action"><input type="hidden" name="csrf" value="${esc(mod.csrf)}"><input type="hidden" name="action" value="mod_remove"><input type="hidden" name="discord_id" value="${esc(a.discord_id)}"><button class="btn deny small">Remove</button></form></td></tr>`,
      )
      .join('');
    modsHtml = `<section><h2>Moderators <span class="count">${whitelistFromSecret(env).size + (admins.results?.length || 0)}</span></h2>
      <div class="card">
        <form method="post" action="${ADMIN}/action" class="addmod"><input type="hidden" name="csrf" value="${esc(mod.csrf)}"><input type="hidden" name="action" value="mod_add">
          <input name="discord_id" required inputmode="numeric" pattern="[0-9]{15,22}" maxlength="22" placeholder="Discord user ID" autocomplete="off">
          <input name="note" maxlength="64" placeholder="Name / note (optional)" autocomplete="off">
          <button class="btn accept">Add moderator</button></form>
        <p class="mute hint">In Discord: Settings → Advanced → Developer Mode, then right-click the person → Copy User ID. Moderators can review capes; only owners see this list.</p>
      </div>
      <div class="card table"><table><thead><tr><th>Discord ID</th><th>Role</th><th>Note</th><th></th></tr></thead><tbody>${ownerRows}${modRows}</tbody></table></div></section>`;
  }
  const n = Object.fromEntries((counts.results || []).map((r) => [r.status, r.n]));
  const flashRaw = getCookie(request, '__Host-xc_flash');
  let flashHtml = '';
  if (flashRaw) {
    let msg = '';
    try {
      msg = decodeURIComponent(flashRaw);
    } catch {}
    if (msg) flashHtml = `<div class="flash ${msg[0] === '1' ? 'ok' : 'err'}">${esc(msg.slice(1))}</div>`;
  }

  const pendingHtml = (pending.results || [])
    .map(
      (s) => `<article class="card cape">
      ${capePreview(`${ADMIN}/cape/${s.id}.png`, s)}
      ${playerInfo(s, 'Submitted', hist[s.uuid] ?? null)}
      <div class="actions">
        <form method="post" action="${ADMIN}/action">${hidden(mod, 'accept', s.id)}<button class="btn accept">Accept</button></form>
        <form method="post" action="${ADMIN}/action" class="deny">${hidden(mod, 'deny', s.id)}
          <textarea name="reason" required maxlength="${MAX_REASON}" rows="2" placeholder="Reason (shown to the player)"></textarea>
          <button class="btn deny">Deny</button></form>
      </div>
    </article>`,
    )
    .join('');

  const approvedHtml = (approved.results || [])
    .map(
      (s) => `<article class="card cape small">
      ${capePreview(`${ADMIN}/cape/${s.id}.png`, s)}
      ${playerInfo(s, 'Approved ' + esc(when(s.decided_at)) + ' · submitted')}
      <form method="post" action="${ADMIN}/action" class="deny">${hidden(mod, 'revoke', s.id)}
        <textarea name="reason" required maxlength="${MAX_REASON}" rows="2" placeholder="Reason for revoking (shown to the player)"></textarea>
        <button class="btn deny">Revoke</button></form>
    </article>`,
    )
    .join('');

  const logHtml = (log.results || [])
    .map(
      (a) => `<tr><td>${esc(when(a.at))}</td><td>${a.actor_name ? esc(a.actor_name) + ` <span class="mute">${esc(a.actor_id)}</span>` : '<span class="mute">player</span>'}</td>
      <td><span class="tag t-${esc(a.action)}">${esc(a.action)}</span></td>
      <td>${a.target_name ? esc(a.target_name) + ` <span class="mute">${esc(a.target_uuid ? dashed(a.target_uuid) : '')}</span>` : ''}</td>
      <td class="detail">${esc(a.detail)}</td></tr>`,
    )
    .join('');

  const headers = secHeaders();
  if (flashRaw) headers.append('set-cookie', '__Host-xc_flash=; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age=0');
  return html(
    shell(
      n.pending ? `(${n.pending}) Queue` : 'Queue',
      `${flashHtml}
      ${downloadsHtml}
      <section><h2>Pending <span class="count">${n.pending || 0}</span></h2>
        ${pendingHtml || '<p class="empty">Nothing waiting for review.</p>'}</section>
      <section><h2>Approved <span class="count">${n.approved || 0}</span></h2>
        <div class="grid">${approvedHtml || '<p class="empty">No approved capes yet.</p>'}</div></section>
      ${modsHtml}
      <section><h2>Audit log</h2>
        <div class="card table"><table><thead><tr><th>When</th><th>Who</th><th>Action</th><th>Player</th><th>Detail</th></tr></thead>
        <tbody>${logHtml || '<tr><td colspan="5" class="empty">No activity yet.</td></tr>'}</tbody></table></div></section>`,
      mod,
    ),
    200,
    headers,
  );
}

function loginPage(env) {
  const ready = Boolean(env.DISCORD_CLIENT_ID && env.DISCORD_CLIENT_SECRET);
  return html(
    shell(
      'Sign in',
      `<div class="card narrow login"><h2>Moderator sign-in</h2>
        <p>Only whitelisted X Client moderators can use this page.</p>
        ${ready ? `<a class="btn discord" href="${ADMIN}/login">Sign in with Discord</a>` : '<p class="mute">Discord login is not configured yet.</p>'}
      </div>`,
    ),
  );
}

const CSS = `:root{--bg:#08080b;--panel:#121218;--panel2:#191921;--line:#ffffff14;--text:#f4f4f7;--mute:#8e8e9a;--accent:#a855f7;--accent2:#c084fc;--ok:#22c55e;--bad:#ef4444}
*{box-sizing:border-box}html,body{margin:0;background:var(--bg);color:var(--text);font:15px/1.45 system-ui,-apple-system,"Segoe UI",sans-serif}
body{min-height:100vh;background:radial-gradient(900px 500px at 50% -10%,#a855f72e,transparent 60%),var(--bg)}
a{color:var(--accent2)}
.top{display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap;padding:14px 20px;border-bottom:1px solid var(--line);background:#0b0b10cc}
.brand{display:flex;align-items:center;gap:10px;text-decoration:none;color:var(--text);font-weight:700}
.brand img{filter:drop-shadow(0 0 6px #a855f7aa)}.brand em{font-style:normal;color:var(--mute);font-weight:500}
.who{display:flex;align-items:center;gap:10px;color:var(--mute);font-size:.9rem}.who b{color:var(--text)}.who form{margin:0}
.wrap{max-width:1100px;margin:0 auto;padding:24px 16px 60px}
h2{font-size:1.15rem;margin:28px 0 12px;display:flex;align-items:center;gap:10px}
.count{font-size:.8rem;background:#a855f733;border:1px solid #c084fc66;border-radius:999px;padding:1px 10px;color:var(--accent2)}
.card{background:var(--panel);border:1px solid var(--line);border-radius:14px;padding:16px}
.stats{display:grid;grid-template-columns:repeat(auto-fit,minmax(150px,1fr));gap:12px;margin-bottom:12px}
.stat b{display:block;font-size:1.9rem;line-height:1.1}.stat span{color:var(--mute);font-size:.85rem}
.chart{margin-bottom:12px}.bars{display:flex;align-items:flex-end;gap:6px;height:120px}
.bar{flex:1;display:flex;flex-direction:column;align-items:center;gap:4px;height:100%;min-width:0}
.stack{flex:1;width:100%;display:flex;flex-direction:column;justify-content:flex-end;background:#ffffff08;border-radius:4px;overflow:hidden}
.stack i{display:block;width:100%}.bar span{font-size:.7rem;color:var(--mute)}
i.d{background:var(--accent)}i.u{background:#c084fc55}
.legend{margin:10px 0 0;font-size:.8rem}.legend i{display:inline-block;width:10px;height:10px;border-radius:2px;vertical-align:middle;margin-left:6px}
.narrow{max-width:440px;margin:60px auto;text-align:center}
.cape{display:grid;grid-template-columns:auto auto 1fr auto;gap:18px;align-items:center;margin-bottom:12px}
.grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(330px,1fr));gap:12px}
.cape.small{grid-template-columns:auto 1fr;align-items:start}.cape.small .tex{display:none}.cape.small .deny{grid-column:1/-1}
.tex{width:256px;height:128px;background:repeating-conic-gradient(#1c1c24 0 25%,#24242e 0 50%) 0 0/16px 16px;border-radius:8px;overflow:hidden;border:1px solid var(--line)}
.tex img{width:256px;height:128px;image-rendering:pixelated;display:block}
.views{display:flex;gap:10px}.views figure{margin:0;text-align:center}.views figcaption{color:var(--mute);font-size:.75rem;margin-top:4px}
.crop{width:60px;height:96px;overflow:hidden;position:relative;border-radius:4px;background:#1c1c24;border:1px solid var(--line)}
.crop img{position:absolute;width:384px;height:192px;top:-6px;left:-6px;image-rendering:pixelated;max-width:none}
.crop.inside img{left:-72px}
.crop.elytra{height:120px}.crop.elytra img{left:-144px;top:-12px}.views{align-items:flex-start}
.ext{font-size:.75rem;font-weight:500;margin-left:6px;text-decoration:none;color:var(--mute)}.ext:hover{color:var(--accent2)}
.hist{display:inline-block;border-radius:6px;padding:0 6px;font-size:.75rem;background:#ffffff12}.hist.approved{background:#22c55e22;color:#86efac}.hist.denied,.hist.revoked{background:#ef444422;color:#fca5a5}.hist.new{background:#a855f722;color:var(--accent2)}
.info .name{font-weight:700;font-size:1.05rem}.uuid{font-family:ui-monospace,Consolas,monospace;font-size:.8rem;color:var(--mute);word-break:break-all}
.meta{color:var(--mute);font-size:.8rem;margin-top:4px}
.actions{display:flex;flex-direction:column;gap:8px;min-width:240px}.actions form{margin:0}
form.deny{display:flex;flex-direction:column;gap:6px;margin:0}
textarea{width:100%;resize:vertical;background:var(--panel2);color:var(--text);border:1px solid var(--line);border-radius:8px;padding:8px;font:inherit;font-size:.88rem}
textarea:focus{outline:2px solid #a855f788;border-color:transparent}
.btn{display:inline-flex;justify-content:center;align-items:center;gap:8px;border:0;border-radius:9px;padding:9px 16px;font:inherit;font-weight:700;cursor:pointer;color:#fff;text-decoration:none;width:100%}
.btn.accept{background:linear-gradient(180deg,#34d399,var(--ok))}.btn.deny{background:linear-gradient(180deg,#f87171,var(--bad))}
.btn.discord{background:#5865f2;padding:12px 18px;margin-top:8px}.btn.ghost{background:transparent;border:1px solid var(--line);color:var(--text);width:auto}
.btn.small{padding:5px 12px;font-size:.85rem}.btn:hover{filter:brightness(1.1)}
.flash{padding:10px 14px;border-radius:10px;margin-bottom:8px;border:1px solid}.flash.ok{background:#22c55e1a;border-color:#22c55e55}.flash.err{background:#ef44441a;border-color:#ef444455}
.empty,.mute{color:var(--mute)}
.table{padding:0;overflow-x:auto}table{width:100%;border-collapse:collapse;font-size:.85rem}
th,td{text-align:left;padding:8px 12px;border-bottom:1px solid var(--line);vertical-align:top}th{color:var(--mute);font-weight:600}
td .mute{font-size:.75rem}.detail{max-width:340px;word-break:break-word}
.tag{border-radius:6px;padding:1px 8px;font-size:.78rem;background:#ffffff12}.t-accept{background:#22c55e2a;color:#86efac}.t-deny,.t-revoke,.t-withdraw,.t-login_denied{background:#ef44442a;color:#fca5a5}.t-submit{background:#a855f72a;color:var(--accent2)}
.addmod{display:flex;gap:8px;flex-wrap:wrap;margin:0}.addmod input{flex:1 1 200px;background:var(--panel2);color:var(--text);border:1px solid var(--line);border-radius:8px;padding:9px 10px;font:inherit}.addmod input:focus{outline:2px solid #a855f788;border-color:transparent}.addmod .btn{width:auto}
.hint{font-size:.8rem;margin:10px 0 0}.card.table{margin-top:10px}.mono{font-family:ui-monospace,Consolas,monospace}.t-owner{background:#a855f733;color:var(--accent2)}.t-mod_add{background:#22c55e2a;color:#86efac}.t-mod_remove{background:#ef44442a;color:#fca5a5}
@media (max-width:860px){.cape{grid-template-columns:1fr}.tex{width:100%;height:auto;aspect-ratio:2/1}.tex img{width:100%;height:100%}.actions{min-width:0}}
.anim img{height:auto!important;animation:capeplay 1s steps(1) infinite}
@keyframes capeplay{to{transform:translateY(-100%)}}
@media (prefers-reduced-motion:reduce){.anim img{animation:none}}
` + animCss();

/** One rule per frame count: the strip scrolls one frame every 100 ms. */
function animCss() {
  let out = '';
  for (let n = 2; n <= MAX_FRAMES; n++) out += `.f${n} img{animation-duration:${n / 10}s;animation-timing-function:steps(${n})}`;
  return out;
}

// ------------------------------------------------------------------ router

/** Handles capes + admin paths. `p` is the path after /xclient with trailing slashes removed. Returns null if not ours. */
export async function handleCapes(request, env, ctx, p, url) {
  const method = request.method;

  if (p.startsWith('/api/capes/')) {
    if (p === '/api/capes/challenge' && method === 'POST') return apiChallenge(request, env, ctx);
    if (p === '/api/capes/submit' && method === 'POST') return apiSubmit(request, env, ctx);
    if (p === '/api/capes/status' && method === 'GET') return apiStatus(url, env);
    if (p === '/api/capes/withdraw' && method === 'POST') return apiWithdraw(request, env, ctx);
    if (p === '/api/capes/preview' && method === 'GET') return apiPreview(url, env);
    return apiError(404, 'not_found', 'Not found.');
  }

  const cape = p.match(/^\/capes\/([0-9A-Fa-f-]{32,36})\.png$/);
  if (cape && (method === 'GET' || method === 'HEAD')) return publicCape(request, env, ctx, cape[1]);
  if (p.startsWith('/capes/')) return new Response('Not found', { status: 404, headers: { 'cache-control': 'public, max-age=300' } });

  if (p === '/admin' || p.startsWith('/admin/')) {
    if (p === '/admin/admin.css') {
      return new Response(CSS, { headers: { 'content-type': 'text/css; charset=utf-8', 'cache-control': 'public, max-age=3600', 'x-content-type-options': 'nosniff' } });
    }
    if (p === '/admin/login' && method === 'GET') return adminLogin(request, env);
    if (p === '/admin/callback' && method === 'GET') return adminCallback(request, url, env, ctx);

    if (method === 'POST' && !sameOrigin(request)) return html(shell('Error', `<div class="card"><h2>Invalid request</h2></div>`), 403);
    const mod = await currentModerator(request, env);

    if (p === '/admin' && method === 'GET') return mod ? dashboard(request, env, mod) : loginPage(env);
    if (!mod) {
      // No data on any admin route without a valid, whitelisted session.
      return method === 'GET' && !p.startsWith('/admin/cape/') ? redirect(ADMIN) : new Response('Forbidden', { status: 403, headers: secHeaders({ 'content-type': 'text/plain' }) });
    }
    const img = p.match(/^\/admin\/cape\/([0-9a-f]{32})\.png$/);
    if (img && method === 'GET') return adminCapeImage(env, img[1]);
    if (p === '/admin/action' && method === 'POST') return adminAction(request, env, ctx, mod);
    if (p === '/admin/logout' && method === 'POST') {
      const form = await readForm(request);
      if (!form || !safeEqual(form.get('csrf') || '', mod.csrf)) return html(shell('Error', `<div class="card"><h2>Invalid request</h2></div>`), 403);
      await env.CAPES_DB.prepare('DELETE FROM sessions WHERE id_hash = ?').bind(mod.idHash).run();
      await audit(env, mod, 'logout', null, null);
      const h = secHeaders();
      h.append('set-cookie', `${SESSION_COOKIE}=; Path=/; HttpOnly; Secure; SameSite=Strict; Max-Age=0`);
      return redirect(ADMIN, h);
    }
    return new Response('Not found', { status: 404, headers: secHeaders({ 'content-type': 'text/plain' }) });
  }
  return null;
}
