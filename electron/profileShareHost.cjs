/** Publish / fetch profile share payloads from the main process (no renderer CORS). */

// The parity harness points fixed hosts at its fake server (no effect in the app).
const via = (url) => (process.env.XCLIENT_HOST_PROXY ? url.replace(/^https:\/\//, `${process.env.XCLIENT_HOST_PROXY}/`) : url);

const PASTE_ID = /^[A-Za-z0-9_-]{3,16}$/;

function cleanPasteId(raw) {
  const id = String(raw || '')
    .trim()
    .split(/[/?#]/)
    .filter(Boolean)
    .pop()
    ?.replace(/\.(txt|json|md)$/i, '');
  if (!id || !PASTE_ID.test(id)) return '';
  return id;
}

async function postText(url, { headers, body }) {
  const res = await fetch(via(url), {
    method: 'POST',
    headers,
    body,
    redirect: 'follow',
  });
  const text = await res.text();
  return { res, text };
}

async function publishPasteRs(body) {
  const { res, text } = await postText('https://paste.rs', {
    headers: { 'Content-Type': 'application/json', Accept: 'text/plain' },
    body,
  });
  if (!res.ok) throw new Error(`paste.rs ${res.status}`);
  const id = cleanPasteId(text);
  if (!id) throw new Error('paste.rs returned no id');
  return { host: 'paste.rs', pasteId: id };
}

async function publishPastesDev(body) {
  const { res, text } = await postText('https://api.pastes.dev/post', {
    headers: {
      'Content-Type': 'application/json',
      Accept: 'application/json',
      'User-Agent': 'X-Client',
    },
    body,
  });
  if (!res.ok) throw new Error(`pastes.dev ${res.status}`);
  const loc = res.headers.get('location') || '';
  let id = cleanPasteId(loc);
  if (!id) {
    try {
      const json = JSON.parse(text);
      id = cleanPasteId(json.key || json.id || '');
    } catch {
      id = cleanPasteId(text);
    }
  }
  if (!id) throw new Error('pastes.dev returned no id');
  return { host: 'pastes.dev', pasteId: id };
}

async function fetchPasteRs(pasteId) {
  const res = await fetch(via(`https://paste.rs/${pasteId}`), {
    headers: { Accept: 'text/plain, application/json' },
  });
  if (!res.ok) throw new Error(`paste.rs ${res.status}`);
  return res.text();
}

async function fetchPastesDev(pasteId) {
  const res = await fetch(via(`https://api.pastes.dev/${pasteId}`), {
    headers: { Accept: 'text/plain, application/json', 'User-Agent': 'X-Client' },
  });
  if (!res.ok) throw new Error(`pastes.dev ${res.status}`);
  return res.text();
}

function looksLikeSharePack(text) {
  try {
    const parsed = JSON.parse(text);
    return Boolean(
      parsed &&
        parsed.app === 'x-client' &&
        parsed.v === 1 &&
        parsed.profile &&
        Array.isArray(parsed.items),
    );
  } catch {
    return false;
  }
}

async function publishShare(payload = {}) {
  const body = typeof payload.body === 'string' ? payload.body : JSON.stringify(payload.body || {});
  if (!body.trim()) return { ok: false, message: 'Nothing to publish.' };

  const errors = [];
  for (const fn of [publishPasteRs, publishPastesDev]) {
    try {
      const published = await fn(body);
      return { ok: true, ...published };
    } catch (err) {
      errors.push(err instanceof Error ? err.message : String(err));
    }
  }
  return {
    ok: false,
    message: `Could not create a short share code (${errors.join('; ') || 'offline'}).`,
  };
}

async function fetchShare(payload = {}) {
  const pasteId = cleanPasteId(payload.pasteId);
  if (!pasteId) return { ok: false, message: 'Invalid share code.' };

  const errors = [];
  for (const fn of [fetchPasteRs, fetchPastesDev]) {
    try {
      const text = await fn(pasteId);
      if (text && looksLikeSharePack(text)) return { ok: true, text };
      if (text && text.trim()) errors.push('response was not an X Client profile');
    } catch (err) {
      errors.push(err instanceof Error ? err.message : String(err));
    }
  }
  return {
    ok: false,
    message: `Share code not found (${errors.join('; ') || 'offline'}).`,
  };
}

module.exports = { publishShare, fetchShare, cleanPasteId };
