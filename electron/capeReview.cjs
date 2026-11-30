/**
 * Moderated custom capes. A cape is sent to exorcism.site for review and other X Client
 * players only see it after a moderator approves it (Cape Provider loads
 * https://exorcism.site/xclient/capes/<uuid>.png, which serves approved capes only).
 *
 * Ownership is proven with the account's Mojang player certificate (the key Minecraft signs chat
 * with): the launcher signs a one-time serverId from the site plus the PNG hash, and the site
 * checks Mojang's signature on the certificate. The token only ever goes to Mojang, and nobody
 * can submit or remove a cape for someone else's account.
 */
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');

const API_BASE = process.env.XCLIENT_CAPE_API || 'https://exorcism.site/xclient';
const MOJANG_CERTS = 'https://api.minecraftservices.com/player/certificates';
// Parity harness only: XCLIENT_HOST_PROXY sends fixed hosts to its fake server.
const via = (url) => (process.env.XCLIENT_HOST_PROXY ? url.replace(/^https:\/\//,`${process.env.XCLIENT_HOST_PROXY}/`) : url);

function statePath(app) {
  return path.join(app.getPath('appData'), '.xclient', 'cape-review.json');
}

function loadState(app) {
  try {
    return JSON.parse(fs.readFileSync(statePath(app), 'utf8')) || {};
  } catch {
    return {};
  }
}

function saveState(app, patch) {
  const next = { ...loadState(app), ...patch };
  const p = statePath(app);
  fs.mkdirSync(path.dirname(p), { recursive: true });
  fs.writeFileSync(p, JSON.stringify(next, null, 2), 'utf8');
  return next;
}

function sha256(buf) {
  return crypto.createHash('sha256').update(buf).digest('hex');
}

/** Cape Provider template: approved capes only. */
function capeProviderUriTemplate() {
  return `${API_BASE}/capes/$id.png`;
}

async function postJson(url, body) {
  const res = await fetch(url, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', 'User-Agent': 'X-Client launcher' },
    body: JSON.stringify(body || {}),
  });
  let data = null;
  try {
    data = await res.json();
  } catch {
    data = null;
  }
  return { status: res.status, ok: res.ok, data };
}

/** Fresh launch auth (refreshes the Microsoft session when needed). */
async function accountAuth(app) {
  const { getLaunchAuth } = require('./auth.cjs');
  const res = await getLaunchAuth(app);
  const auth = res?.auth;
  if (!res?.ok || !auth?.access_token || !auth?.uuid || !auth?.name) {
    throw new Error(res?.message || 'Sign in with Microsoft to share a cape.');
  }
  return auth;
}

/** Mojang player certificate (the key pair Minecraft uses to sign chat), cached until near expiry. */
let certCache = null;
async function playerCertificate(auth) {
  if (certCache && certCache.uuid === auth.uuid && Date.parse(certCache.cert.expiresAt) - Date.now() > 10 * 60 * 1000) {
    return certCache.cert;
  }
  const res = await fetch(via(MOJANG_CERTS), { method: 'POST', headers: { Authorization: `Bearer ${auth.access_token}`, 'Content-Length': '0' } });
  const data = await res.json().catch(() => null);
  if (!res.ok || !data?.keyPair?.privateKey || !data?.keyPair?.publicKey || !data?.publicKeySignatureV2) {
    throw new Error(`Minecraft could not confirm your account (${res.status}). Sign in again and retry.`);
  }
  certCache = { uuid: auth.uuid, cert: data };
  return data;
}

/**
 * Proof the request comes from the account owner: a one-time serverId from the site, signed with
 * the account's Mojang certificate key. The site checks Mojang's signature on the certificate
 * offline and never sees the token. `extra` is the last signed line (PNG hash, or "withdraw").
 */
async function proveOwnership(app, extra) {
  const auth = await accountAuth(app);
  const ch = await postJson(`${API_BASE}/api/capes/challenge`, {});
  const serverId = ch.data?.serverId;
  if (!ch.ok || !/^[0-9a-f]{40}$/i.test(String(serverId || ''))) {
    throw new Error(ch.data?.message || ch.data?.error || `The cape server is not available (${ch.status}).`);
  }
  const cert = await playerCertificate(auth);
  const uuid = String(auth.uuid).replace(/-/g, '').toLowerCase();
  const message = `xclient-cape-v1\n${serverId}\n${uuid}\n${extra}`;
  const signature = crypto.createSign('SHA256').update(Buffer.from(message, 'utf8')).sign(cert.keyPair.privateKey).toString('base64');
  return {
    username: auth.name,
    serverId,
    uuid,
    signature,
    certificate: { publicKey: cert.keyPair.publicKey, publicKeySignatureV2: cert.publicKeySignatureV2, expiresAt: cert.expiresAt },
  };
}

/**
 * Send a cape for review, unless this exact image was already sent and isn't denied.
 * Returns { ok, status, reason, skipped, message }.
 */
async function submitForReview(app, pngBuffer) {
  const hash = sha256(pngBuffer);
  const state = loadState(app);
  if (state.submittedHash === hash && state.statusToken && state.status !== 'denied' && state.status !== 'revoked') {
    return { ok: true, skipped: true, status: state.status || 'pending', reason: state.reason || null };
  }
  try {
    const proof = await proveOwnership(app, hash);
    const res = await postJson(`${API_BASE}/api/capes/submit`, { ...proof, png: pngBuffer.toString('base64') });
    if (!res.ok || !res.data?.statusToken) {
      return { ok: false, message: res.data?.message || res.data?.error || `The cape server refused the cape (${res.status}).` };
    }
    saveState(app, {
      submittedHash: hash,
      statusToken: res.data.statusToken,
      submissionId: res.data.submissionId || null,
      status: res.data.status || 'pending',
      reason: null,
      submittedAt: Date.now(),
      updatedAt: Date.now(),
      uuid: proof.uuid,
    });
    return { ok: true, status: res.data.status || 'pending', reason: null };
  } catch (err) {
    return { ok: false, message: err instanceof Error ? err.message : String(err) };
  }
}

/** Latest review result for the last submitted cape. */
async function refreshStatus(app) {
  const state = loadState(app);
  if (!state.statusToken) {
    return { ok: true, status: null, reason: null };
  }
  try {
    const res = await fetch(`${API_BASE}/api/capes/status?token=${encodeURIComponent(state.statusToken)}`, {
      headers: { 'User-Agent': 'X-Client launcher' },
    });
    const data = await res.json().catch(() => null);
    if (!res.ok || !data?.status) {
      return { ok: false, status: state.status || null, reason: state.reason || null, message: data?.message || data?.error || `Status check failed (${res.status}).` };
    }
    const next = saveState(app, { status: data.status, reason: data.reason || null, updatedAt: data.updatedAt || Date.now() });
    return { ok: true, status: next.status, reason: next.reason };
  } catch (err) {
    return { ok: false, status: state.status || null, reason: state.reason || null, message: err instanceof Error ? err.message : String(err) };
  }
}

/** Remove your cape (pending and approved) from what other players see. */
async function withdraw(app) {
  try {
    const proof = await proveOwnership(app, 'withdraw');
    const res = await postJson(`${API_BASE}/api/capes/withdraw`, proof);
    if (!res.ok) {
      return { ok: false, message: res.data?.message || res.data?.error || `Could not remove your shared cape (${res.status}).` };
    }
    saveState(app, { submittedHash: null, statusToken: null, submissionId: null, status: null, reason: null, updatedAt: Date.now() });
    return { ok: true };
  } catch (err) {
    return { ok: false, message: err instanceof Error ? err.message : String(err) };
  }
}

function reviewState(app) {
  const s = loadState(app);
  return { status: s.status || null, reason: s.reason || null, submittedAt: s.submittedAt || null, updatedAt: s.updatedAt || null };
}

module.exports = { API_BASE, capeProviderUriTemplate, submitForReview, refreshStatus, withdraw, reviewState };
