import type { InstalledItem, Profile } from '../hooks/useLibrary';

export const SHARE_PREFIX = 'XCP1:';
export const SHORT_PREFIX = 'XSH';

const CACHE_KEY = 'xclient.shareCache.v1';
const LAST_KEY = 'xclient.shareLast.v1';
const SHORT_MAX = 20;

export type ShareItem = {
  id: string;
  title: string;
  source: InstalledItem['source'];
  kind: InstalledItem['kind'];
  version?: string;
  loader?: string;
  fileName?: string;
  iconUrl?: string;
  description?: string;
};

export type ProfileSharePack = {
  v: 1;
  app: 'x-client';
  exportedAt: number;
  profile: {
    name: string;
    mcVersion: string;
    loader: string;
    memoryMaxGb: number;
  };
  items: ShareItem[];
};

function bytesToBase64Url(bytes: Uint8Array): string {
  let bin = '';
  for (let i = 0; i < bytes.length; i += 1) {
    bin += String.fromCharCode(bytes[i]!);
  }
  return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/g, '');
}

function base64UrlToBytes(input: string): Uint8Array {
  const pad = input.length % 4 === 0 ? '' : '='.repeat(4 - (input.length % 4));
  const b64 = input.replace(/-/g, '+').replace(/_/g, '/') + pad;
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i += 1) {
    out[i] = bin.charCodeAt(i);
  }
  return out;
}

const B36 = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ';

function utf8ToBase36(text: string): string {
  const bytes = new TextEncoder().encode(text);
  let n = 0n;
  for (const b of bytes) n = (n << 8n) | BigInt(b);
  if (n === 0n) return '0';
  let out = '';
  while (n > 0n) {
    out = B36[Number(n % 36n)] + out;
    n /= 36n;
  }
  return out;
}

function base36ToUtf8(encoded: string): string {
  const s = encoded.toUpperCase().replace(/[^0-9A-Z]/g, '');
  let n = 0n;
  for (const ch of s) {
    const i = B36.indexOf(ch);
    if (i < 0) throw new Error('Invalid share code');
    n = n * 36n + BigInt(i);
  }
  if (n === 0n) return '';
  const bytes: number[] = [];
  while (n > 0n) {
    bytes.unshift(Number(n & 0xffn));
    n >>= 8n;
  }
  return new TextDecoder().decode(new Uint8Array(bytes));
}

/** Build a share pack from a profile + the library items it owns. */
export function buildProfileSharePack(
  profile: Profile,
  library: InstalledItem[],
): ProfileSharePack {
  const owned = new Set(profile.ownedIds ?? profile.enabledIds);
  const enabled = new Set(profile.enabledIds);
  const items: ShareItem[] = library
    .filter((i) => owned.has(i.id))
    .map((i) => ({
      id: i.id,
      title: i.title,
      source: i.source,
      kind: i.kind,
      version: i.version,
      loader: i.loader,
      fileName: i.fileName,
      iconUrl: i.iconUrl,
      description: i.description,
    }));

  items.sort((a, b) => Number(enabled.has(b.id)) - Number(enabled.has(a.id)));

  return {
    v: 1,
    app: 'x-client',
    exportedAt: Date.now(),
    profile: {
      name: profile.name,
      mcVersion: profile.mcVersion,
      loader: profile.loader,
      memoryMaxGb: profile.memoryMaxGb,
    },
    items,
  };
}

/** Legacy long code (still accepted on import). */
export function encodeProfileShareCode(pack: ProfileSharePack): string {
  const json = JSON.stringify(pack);
  const bytes = new TextEncoder().encode(json);
  return `${SHARE_PREFIX}${bytesToBase64Url(bytes)}`;
}

export function isShortShareCode(code: string) {
  const cleaned = code.trim().toUpperCase().replace(/[^0-9A-Z]/g, '');
  return cleaned.startsWith(SHORT_PREFIX) && cleaned.length >= 5 && cleaned.length <= SHORT_MAX;
}

function pasteIdToShortCode(pasteId: string): string {
  const code = `${SHORT_PREFIX}${utf8ToBase36(pasteId)}`;
  if (!isShortShareCode(code)) throw new Error('Share host returned an unusable id.');
  return code;
}

function shortCodeToPasteId(code: string): string {
  const cleaned = code.trim().toUpperCase().replace(/[^0-9A-Z]/g, '');
  if (!cleaned.startsWith(SHORT_PREFIX)) {
    throw new Error('Invalid short share code.');
  }
  const pasteId = base36ToUtf8(cleaned.slice(SHORT_PREFIX.length));
  if (!pasteId) throw new Error('Invalid short share code.');
  return pasteId;
}

function readCache(): Record<string, ProfileSharePack> {
  try {
    const raw = localStorage.getItem(CACHE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as Record<string, ProfileSharePack>;
    return parsed && typeof parsed === 'object' ? parsed : {};
  } catch {
    return {};
  }
}

function packFingerprint(pack: ProfileSharePack): string {
  return JSON.stringify({
    profile: pack.profile,
    items: pack.items.map((i) => i.id).sort(),
  });
}

function readLastShort(): { fingerprint: string; code: string } | null {
  try {
    const raw = localStorage.getItem(LAST_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as { fingerprint?: string; code?: string };
    if (!parsed.fingerprint || !parsed.code || !isShortShareCode(parsed.code)) return null;
    return { fingerprint: parsed.fingerprint, code: parsed.code };
  } catch {
    return null;
  }
}

function writeLastShort(fingerprint: string, code: string) {
  try {
    localStorage.setItem(LAST_KEY, JSON.stringify({ fingerprint, code }));
  } catch {
    /* ignore */
  }
}

function writeCache(code: string, pack: ProfileSharePack) {
  try {
    const all = readCache();
    all[code.toUpperCase()] = pack;
    const keys = Object.keys(all);
    if (keys.length > 80) {
      for (const k of keys.slice(0, keys.length - 80)) delete all[k];
    }
    localStorage.setItem(CACHE_KEY, JSON.stringify(all));
  } catch {
    /* ignore quota */
  }
}

function assertPack(parsed: unknown): ProfileSharePack {
  if (!parsed || typeof parsed !== 'object') {
    throw new Error('Invalid profile code.');
  }
  const pack = parsed as Partial<ProfileSharePack>;
  if (pack.v !== 1 || pack.app !== 'x-client' || !pack.profile) {
    throw new Error('This code is not an X Client profile share.');
  }
  if (!pack.profile.name || !pack.profile.mcVersion || !pack.profile.loader) {
    throw new Error('Profile code is missing required settings.');
  }
  if (!Array.isArray(pack.items)) {
    throw new Error('Profile code is missing the mods list.');
  }

  return {
    v: 1,
    app: 'x-client',
    exportedAt: typeof pack.exportedAt === 'number' ? pack.exportedAt : Date.now(),
    profile: {
      name: String(pack.profile.name),
      mcVersion: String(pack.profile.mcVersion),
      loader: String(pack.profile.loader),
      memoryMaxGb:
        Number.isFinite(Number(pack.profile.memoryMaxGb)) && Number(pack.profile.memoryMaxGb) >= 1
          ? Math.min(32, Math.round(Number(pack.profile.memoryMaxGb)))
          : 4,
    },
    items: pack.items
      .filter((i) => i && typeof i === 'object' && i.id && i.title && i.kind)
      .map((i) => ({
        id: String(i.id),
        title: String(i.title),
        source: (i.source || 'local') as ShareItem['source'],
        kind: i.kind as ShareItem['kind'],
        version: i.version ? String(i.version) : undefined,
        loader: i.loader ? String(i.loader) : undefined,
        fileName: i.fileName ? String(i.fileName) : undefined,
        iconUrl: i.iconUrl ? String(i.iconUrl) : undefined,
        description: i.description ? String(i.description) : undefined,
      })),
  };
}

export function decodeProfileShareCode(raw: string): ProfileSharePack {
  const trimmed = raw.trim().replace(/\s+/g, '');
  if (!trimmed) throw new Error('Paste an X Client profile code first.');

  let payload = trimmed.replace(/^["']|["']$/g, '');
  if (payload.toUpperCase().startsWith('XCP1:')) {
    payload = payload.slice(5);
  } else if (payload.toUpperCase().startsWith(SHARE_PREFIX.toUpperCase())) {
    payload = payload.slice(SHARE_PREFIX.length);
  }

  let parsed: unknown;
  try {
    const json = new TextDecoder().decode(base64UrlToBytes(payload));
    parsed = JSON.parse(json);
  } catch {
    throw new Error('Invalid profile code. Check the code and try again.');
  }

  return assertPack(parsed);
}

async function fetchPastePack(pasteId: string): Promise<ProfileSharePack> {
  const viaMain = window.xclient?.fetchShareCode;
  if (viaMain) {
    const result = await viaMain({ pasteId });
    if (!result.ok || !result.text) {
      throw new Error(result.message || 'Share code not found. It may have expired or been mistyped.');
    }
    try {
      return assertPack(JSON.parse(result.text));
    } catch {
      throw new Error('Share code payload is invalid.');
    }
  }

  const res = await fetch(`https://paste.rs/${pasteId}`, {
    headers: { Accept: 'text/plain, application/json' },
  });
  if (!res.ok) {
    throw new Error('Share code not found. It may have expired or been mistyped.');
  }
  const text = await res.text();
  try {
    return assertPack(JSON.parse(text));
  } catch {
    throw new Error('Share code payload is invalid.');
  }
}

async function publishPasteId(body: string): Promise<string> {
  const viaMain = window.xclient?.publishShareCode;
  if (viaMain) {
    const result = await viaMain({ body });
    if (!result.ok || !result.pasteId) {
      throw new Error(result.message || 'Could not create a short share code. Check your internet and try again.');
    }
    return result.pasteId;
  }

  const res = await fetch('https://paste.rs', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Accept: 'text/plain' },
    body,
  });
  if (!res.ok) throw new Error(`Publish failed (${res.status})`);
  const pasteId = (await res.text()).trim().split('/').filter(Boolean).pop()?.replace(/\.(txt|json)$/i, '');
  if (!pasteId || pasteId.length > 16) throw new Error('Publish returned no id');
  return pasteId;
}

/** Publish a pack and return a short ~10–15 character code. Never returns the long XCP1 payload. */
export async function publishProfileShareCode(pack: ProfileSharePack): Promise<{
  code: string;
  short: boolean;
}> {
  const fingerprint = packFingerprint(pack);
  const last = readLastShort();
  if (last && last.fingerprint === fingerprint) {
    writeCache(last.code, pack);
    return { code: last.code, short: true };
  }

  const pasteId = await publishPasteId(JSON.stringify(pack));
  const code = pasteIdToShortCode(pasteId);
  writeCache(code, pack);
  writeLastShort(fingerprint, code);
  return { code, short: true };
}

/** Resolve short (XSH…) or legacy (XCP1:) share codes into a pack. */
export async function resolveProfileShareCode(raw: string): Promise<ProfileSharePack> {
  const trimmed = raw.trim().replace(/\s+/g, '').replace(/^["']|["']$/g, '');
  if (!trimmed) throw new Error('Paste an X Client profile code first.');

  const upper = trimmed.toUpperCase().replace(/[^0-9A-Z:]/g, '');

  // Legacy long payload
  if (upper.startsWith('XCP1:')) {
    return decodeProfileShareCode(trimmed);
  }

  // Short code
  if (isShortShareCode(upper)) {
    const cached = readCache()[upper];
    if (cached) return assertPack(cached);
    const pasteId = shortCodeToPasteId(upper);
    const pack = await fetchPastePack(pasteId);
    writeCache(upper, pack);
    return pack;
  }

  // Bare paste.rs id (advanced)
  if (/^[0-9A-Za-z]{4,16}$/.test(trimmed) && !trimmed.includes(':')) {
    const cached = readCache()[trimmed.toUpperCase()];
    if (cached) return assertPack(cached);
    try {
      const pack = await fetchPastePack(trimmed);
      writeCache(pasteIdToShortCode(trimmed), pack);
      return pack;
    } catch {
      /* fall through */
    }
  }

  // Last resort: treat as legacy base64 body without prefix
  try {
    return decodeProfileShareCode(trimmed);
  } catch {
    throw new Error('Invalid profile code. Use a short XSH… code from X Client.');
  }
}

export function exportProfileCode(profile: Profile, library: InstalledItem[]): string {
  return encodeProfileShareCode(buildProfileSharePack(profile, library));
}

export async function exportProfileShortCode(
  profile: Profile,
  library: InstalledItem[],
): Promise<{ code: string; short: boolean }> {
  return publishProfileShareCode(buildProfileSharePack(profile, library));
}
