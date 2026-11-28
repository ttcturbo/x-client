/**
 * Keep resource packs loadable on modern Minecraft (26.x+):
 * - patch pack.mcmeta when min_format/max_format are missing
 * - never auto-select packs: the in-game Selected list is the player's choice
 */
const fs = require('fs');
const path = require('path');
const AdmZip = require('adm-zip');

function packEntryName(fileName) {
  const base = path.basename(String(fileName || ''));
  if (!base) return '';
  return base.startsWith('file/') ? base : `file/${base}`;
}

function readOptions(gameDir) {
  const file = path.join(gameDir, 'options.txt');
  try {
    if (fs.existsSync(file)) return fs.readFileSync(file, 'utf8');
  } catch {
    /* ignore */
  }
  return '';
}

function writeOptions(gameDir, text) {
  const file = path.join(gameDir, 'options.txt');
  fs.mkdirSync(gameDir, { recursive: true });
  fs.writeFileSync(file, text.endsWith('\n') ? text : `${text}\n`, 'utf8');
}

function parseJsonLine(text, key) {
  const re = new RegExp(`^${key}:(.*)$`, 'm');
  const m = text.match(re);
  if (!m) return { re, match: null, arr: [] };
  try {
    const parsed = JSON.parse(m[1]);
    return { re, match: m, arr: Array.isArray(parsed) ? parsed.map(String) : [] };
  } catch {
    return { re, match: m, arr: [] };
  }
}

function upsertJsonLine(text, key, arr) {
  const line = `${key}:${JSON.stringify(arr)}`;
  const { re, match } = parseJsonLine(text, key);
  // A function replacement, so `$&`/`$1`/`$$` in pack names are written as-is.
  if (match) return text.replace(re, () => line);
  return `${String(text || '').trimEnd()}\n${line}\n`;
}

/**
 * Turn one pack on or off in the resourcePacks list without reordering anything else.
 * The in-game Selected list is the player's load order (last entry = top = wins), so a pack
 * that is already there keeps its place; a new one goes on top. Writers used to remove and
 * re-append their entry, which reshuffled the player's order on every launch.
 */
function setPackInList(arr, entry, enable) {
  const list = arr.map(String);
  const has = list.includes(entry);
  let next = list;
  if (enable && !has) next = [...list, entry];
  if (!enable && has) next = list.filter((x) => x !== entry);
  // Minecraft expects the base game pack; add it underneath everything only if it's missing.
  if (!next.includes('vanilla')) next = ['vanilla', ...next];
  return next;
}

/** options.txt text in, text out: setPackInList on the resourcePacks line. */
function setPackSelected(text, entry, enable) {
  const packs = parseJsonLine(String(text || ''), 'resourcePacks');
  const next = setPackInList(packs.arr, entry, enable);
  if (packs.match && JSON.stringify(next) === JSON.stringify(packs.arr)) return text;
  return upsertJsonLine(String(text || ''), 'resourcePacks', next);
}

/**
 * Minecraft 26.x rejects packs that claim formats > 64 without min_format/max_format.
 * @returns {boolean} true when the zip was rewritten
 */
function ensurePackMetaCompatible(zipPath) {
  if (!zipPath || !fs.existsSync(zipPath) || !/\.zip$/i.test(zipPath)) return false;
  try {
    const zip = new AdmZip(zipPath);
    const entry =
      zip.getEntry('pack.mcmeta') ||
      zip.getEntries().find((e) => String(e.entryName || '').replace(/\\/g, '/') === 'pack.mcmeta');
    if (!entry) return false;

    let raw = entry.getData().toString('utf8').replace(/^\uFEFF/, '');
    let json;
    try {
      json = JSON.parse(raw);
    } catch {
      return false;
    }
    const pack = json?.pack && typeof json.pack === 'object' ? json.pack : null;
    if (!pack) return false;

    const supported = pack.supported_formats;
    let min = Number(pack.min_format);
    let max = Number(pack.max_format);
    let packFormat = Number(pack.pack_format);
    let changed = false;

    if (supported && typeof supported === 'object' && !Array.isArray(supported)) {
      if (!Number.isFinite(min)) {
        min = Number(supported.min_inclusive);
        if (Number.isFinite(min)) {
          pack.min_format = min;
          changed = true;
        }
      }
      if (!Number.isFinite(max)) {
        max = Number(supported.max_inclusive);
        if (Number.isFinite(max)) {
          pack.max_format = max;
          changed = true;
        }
      }
    }

    if (!Number.isFinite(packFormat) || packFormat < 1) {
      pack.pack_format = 34;
      packFormat = 34;
      changed = true;
    }

    // Modern clients require these whenever the pack claims formats above 64.
    const claimsHigh =
      (Number.isFinite(max) && max > 64) ||
      (Number.isFinite(packFormat) && packFormat > 64) ||
      (Array.isArray(supported) && supported.some((n) => Number(n) > 64));

    if (claimsHigh || !Number.isFinite(Number(pack.min_format)) || !Number.isFinite(Number(pack.max_format))) {
      if (!Number.isFinite(Number(pack.min_format))) {
        pack.min_format = Number.isFinite(min) ? min : 15;
        changed = true;
      }
      if (!Number.isFinite(Number(pack.max_format))) {
        pack.max_format = Number.isFinite(max) ? max : 99;
        changed = true;
      }
    }

    if (!pack.supported_formats || typeof pack.supported_formats !== 'object') {
      pack.supported_formats = {
        min_inclusive: Number(pack.min_format) || 15,
        max_inclusive: Number(pack.max_format) || 99,
      };
      changed = true;
    }

    if (!changed) return false;

    json.pack = pack;
    const next = `${JSON.stringify(json, null, 2)}\n`;
    zip.updateFile(entry.entryName, Buffer.from(next, 'utf8'));
    zip.writeZip(zipPath);
    return true;
  } catch {
    return false;
  }
}

/**
 * Enable resource pack zips in options.txt and drop them from incompatibleResourcePacks.
 * @param {string} gameDir
 * @param {string[]} fileNames zip basenames (with or without file/ prefix)
 */
function enableResourcePacksInOptions(gameDir, fileNames = []) {
  if (!gameDir) return { enabled: 0 };
  const wanted = [
    ...new Set(
      (fileNames || [])
        .map((n) => packEntryName(n))
        .filter(Boolean),
    ),
  ];
  if (!wanted.length) return { enabled: 0 };

  let text = readOptions(gameDir);
  for (const entry of wanted) text = setPackSelected(text, entry, true);

  const incompat = parseJsonLine(text, 'incompatibleResourcePacks');
  const drop = new Set(wanted);
  const nextIncompat = incompat.arr.filter((x) => !drop.has(String(x)));
  text = upsertJsonLine(text, 'incompatibleResourcePacks', nextIncompat);

  writeOptions(gameDir, text);
  return { enabled: wanted.length };
}

/**
 * Patch every pack zip under resourcepacks/ so Minecraft can load it.
 * Does NOT touch options.txt: new packs show up under "Available" and whatever the
 * player moves into "Selected" in-game is saved by Minecraft and left alone.
 * @param {string} gameDir
 * @param {string[]} [wantedPacks] basenames; when empty, all .zip packs on disk
 * @param {{ onLog?: (msg: string) => void }} [opts]
 */
function ensureResourcePacksReady(gameDir, wantedPacks = [], opts = {}) {
  const onLog = typeof opts.onLog === 'function' ? opts.onLog : () => {};
  const packsDir = path.join(gameDir, 'resourcepacks');
  if (!gameDir || !fs.existsSync(packsDir)) {
    return { fixed: 0, enabled: 0 };
  }

  const wanted = new Set(
    (wantedPacks || []).map((n) => path.basename(String(n || ''))).filter(Boolean),
  );
  const names = fs
    .readdirSync(packsDir)
    .filter((n) => /\.zip$/i.test(n) && !/\.disabled$/i.test(n))
    .filter((n) => !wanted.size || wanted.has(n));

  let fixed = 0;
  for (const name of names) {
    const full = path.join(packsDir, name);
    if (ensurePackMetaCompatible(full)) {
      fixed += 1;
      onLog(`[X Client] Resource pack metadata fixed · ${name}`);
    }
  }

  return { fixed, enabled: 0 };
}

module.exports = {
  setPackInList,
  setPackSelected,
  ensurePackMetaCompatible,
  enableResourcePacksInOptions,
  ensureResourcePacksReady,
  packEntryName,
};
