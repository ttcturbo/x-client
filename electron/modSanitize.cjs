/**
 * Disable jars that will crash Fabric on the launch Minecraft version:
 * wrong-game-version duplicates and leftover 1.21.x builds.
 */
const fs = require('fs');
const path = require('path');
const AdmZip = require('adm-zip');

function isProtectedJar(fileName) {
  const n = String(fileName || '').replace(/\.disabled$/i, '');
  return (
    /^cape-provider.*\.jar$/i.test(n) ||
    /^xclient-hud-.*\.jar$/i.test(n) ||
    /^xclient-title-.*\.jar$/i.test(n) ||
    /^xclient-viewmodel-.*\.jar$/i.test(n) ||
    /^xclient-video-.*\.jar$/i.test(n) ||
    /^armor-hud-.*\.jar$/i.test(n) ||
    /^fps-hud-.*\.jar$/i.test(n) ||
    /^crosshair-hud-.*\.jar$/i.test(n) ||
    /^keystrokes-hud-.*\.jar$/i.test(n)
  );
}

function sleepSync(ms) {
  const end = Date.now() + Math.max(0, ms);
  while (Date.now() < end) {
    /* spin: short waits only, used after a failed rename */
  }
}

function minecraftRange(json) {
  const mc = json?.depends?.minecraft;
  return Array.isArray(mc) ? mc.join(' || ') : String(mc || '');
}

/**
 * Jar info cache. Opening a jar reads the whole file synchronously (and Windows Defender scans it on first open),
 * and launches / mod toggles look at every jar in mods: with ~70 jars that blocked the launcher window long enough
 * for Windows to mark it "Not responding". A jar's info only changes when the file does, so it is cached by
 * name + size + modified time (a .disabled rename keeps both), in memory and on disk across restarts.
 */
const META_CACHE_VERSION = 3;
let metaCache = null;
let metaCacheDirty = false;
let metaCacheTimer = null;

function metaCacheFile() {
  const root = process.env.APPDATA || require('os').homedir();
  return path.join(root, '.xclient', 'cache', 'jar-meta.json');
}

function loadMetaCache() {
  if (metaCache) return metaCache;
  metaCache = new Map();
  try {
    const raw = JSON.parse(fs.readFileSync(metaCacheFile(), 'utf8'));
    if (raw?.v === META_CACHE_VERSION && raw.entries && typeof raw.entries === 'object') {
      for (const [k, v] of Object.entries(raw.entries)) metaCache.set(k, v);
    }
  } catch {
    /* first run or unreadable: start empty */
  }
  return metaCache;
}

function saveMetaCacheSoon() {
  metaCacheDirty = true;
  if (metaCacheTimer) return;
  metaCacheTimer = setTimeout(() => {
    metaCacheTimer = null;
    if (!metaCacheDirty || !metaCache) return;
    metaCacheDirty = false;
    // Keep the newest entries only, so the file can't grow forever.
    const entries = Object.fromEntries([...metaCache.entries()].slice(-1500));
    const file = metaCacheFile();
    fs.promises
      .mkdir(path.dirname(file), { recursive: true })
      .then(() => fs.promises.writeFile(file, JSON.stringify({ v: META_CACHE_VERSION, entries })))
      .catch(() => {});
  }, 1500);
  metaCacheTimer.unref?.();
}

function metaCacheKey(jarPath) {
  try {
    const st = fs.statSync(jarPath);
    const name = path.basename(jarPath).replace(/\.disabled$/i, '').toLowerCase();
    return `${path.dirname(path.resolve(jarPath)).toLowerCase()}|${name}|${st.size}|${Math.round(st.mtimeMs)}`;
  } catch {
    return null;
  }
}

/** Comparable form of a mod id or jar name: lower case, separators dropped. */
const squash = (s) => String(s || '').toLowerCase().replace(/[^a-z0-9]/g, '');

/**
 * Mods packed inside the jar (META-INF/jars) when the outer mod depends on something: their id, version and the
 * Minecraft range each one demands. Fabric API modules (fabric-*, ~100 in Fabric API alone) are not unpacked; a
 * newer copy elsewhere always replaces them.
 */
function nestedMods(zip, depends) {
  const out = [];
  if (!(depends || []).some((d) => d && !squash(d).startsWith('fabric'))) return out;
  for (const entry of zip.getEntries()) {
    const name = String(entry.entryName || '');
    if (!/^META-INF\/jars\/[^/]+\.jar$/i.test(name)) continue;
    if (squash(name.slice('META-INF/jars/'.length)).startsWith('fabric')) continue;
    try {
      const inner = new AdmZip(entry.getData()).getEntry('fabric.mod.json');
      if (!inner) continue;
      const json = JSON.parse(inner.getData().toString('utf8').replace(/^\uFEFF/, ''));
      out.push({ id: String(json.id || '').toLowerCase(), version: String(json.version || ''), minecraft: minecraftRange(json) });
    } catch {
      /* unreadable nested jar */
    }
  }
  return out;
}

function readFabricModUncached(jarPath) {
  try {
    const zip = new AdmZip(jarPath);
    const entry = zip.getEntry('fabric.mod.json');
    if (!entry) return { id: '', version: '', minecraft: '', name: '', depends: [], provides: [], nested: [] };
    const json = JSON.parse(entry.getData().toString('utf8').replace(/^\uFEFF/, ''));
    return {
      id: String(json.id || '').toLowerCase(),
      version: String(json.version || ''),
      minecraft: minecraftRange(json),
      name: String(json.name || json.id || ''),
      depends: dependencyIds(json),
      provides: providedIds(json),
      nested: nestedMods(zip, dependencyIds(json)),
    };
  } catch {
    return { id: '', version: '', minecraft: '', name: '', depends: [], provides: [], nested: [] };
  }
}

function readFabricMod(jarPath) {
  const key = metaCacheKey(jarPath);
  const cache = loadMetaCache();
  if (key && cache.has(key)) {
    // Move to the newest end, so the jars read every launch are never the ones trimmed away.
    const hit = cache.get(key);
    cache.delete(key);
    cache.set(key, hit);
    return hit;
  }
  const info = readFabricModUncached(jarPath);
  if (key) {
    cache.delete(key);
    cache.set(key, info);
    saveMetaCacheSoon();
  }
  return info;
}

const META_DEPENDS = new Set([
  'minecraft',
  'java',
  'fabricloader',
  'fabric-loader',
  'quilt_loader',
  'quilt-loader',
]);

function providedIds(json) {
  const ids = [];
  if (json?.id) ids.push(json.id);
  const provides = json?.provides;
  if (Array.isArray(provides)) {
    for (const item of provides) {
      if (typeof item === 'string') ids.push(item);
      else if (item && typeof item === 'object' && (item.id || item.mod)) ids.push(item.id || item.mod);
    }
  } else if (typeof provides === 'string') {
    ids.push(provides);
  }
  return [...new Set(ids.map((id) => String(id || '').toLowerCase()).filter(Boolean))];
}

function dependencyIds(json) {
  const raw = json?.depends;
  const ids = [];
  if (Array.isArray(raw)) {
    for (const item of raw) {
      if (typeof item === 'string') ids.push(item);
      else if (item && typeof item === 'object' && item.mod) ids.push(item.mod);
    }
  } else if (raw && typeof raw === 'object') {
    ids.push(...Object.keys(raw));
  }
  return [
    ...new Set(
      ids
        .map((id) => String(id || '').toLowerCase())
        .filter((id) => id && !META_DEPENDS.has(id)),
    ),
  ];
}

function versionScore(ver) {
  const parts = String(ver || '')
    .split(/[^\d]+/)
    .filter(Boolean)
    .map((n) => Number(n) || 0);
  let n = 0;
  for (let i = 0; i < 4; i += 1) n = n * 1000 + (parts[i] || 0);
  return n;
}

function mentions26(text) {
  return /26[._-]\d/.test(String(text || ''));
}

function parse26Minor(mcVersion) {
  const m = String(mcVersion || '').match(/^26\.(\d+)/);
  return m ? Number(m[1]) : null;
}

/** True when a fabric.mod.json minecraft clause accepts this 26.x minor. */
function clauseAccepts26Minor(clause, targetMinor) {
  const c = String(clause || '').trim().toLowerCase();
  if (!c || c === '*') return true;
  if (/\b26\.x\b/.test(c)) return true;

  const upper = c.match(/<\s*=\s*26\.(\d+)|<\s*26\.(\d+)/);
  if (upper) {
    const cap = Number(upper[1] || upper[2]);
    if (Number.isFinite(cap) && targetMinor > cap) return false;
  }

  const tilde = c.match(/~\s*26\.(\d+)/);
  if (tilde) return Number(tilde[1]) === targetMinor;

  const dotX = c.match(/26\.(\d+)\.x\b/);
  if (dotX) return Number(dotX[1]) === targetMinor;

  if (/^>=\s*26\.(\d+)/.test(c)) {
    const m = c.match(/^>=\s*26\.(\d+)/);
    if (m && Number(m[1]) <= targetMinor) {
      const hardCap = c.match(/<\s*26\.(\d+)/);
      if (hardCap && targetMinor >= Number(hardCap[1])) return false;
      return true;
    }
  }

  const pins = [...c.matchAll(/\b26\.(\d+)\b/g)].map((m) => Number(m[1]));
  if (pins.length && pins.includes(targetMinor)) return true;

  return false;
}

/** fabric.mod.json minecraft range does not include profile 26.x minor (e.g. 26.2 jar on 26.3). */
function minecraftDepWrongFor(mcVersion, range) {
  const targetMinor = parse26Minor(mcVersion);
  if (targetMinor == null) return false;
  const raw = String(range || '').trim();
  if (!raw || raw === '*') return false;
  if (!/26\.\d/.test(raw)) return false;

  const clauses = raw.split(/\|\|/).map((s) => s.trim()).filter(Boolean);
  const list = clauses.length ? clauses : [raw];
  return !list.some((c) => clauseAccepts26Minor(c, targetMinor));
}

function filenamePinWrongFor(mcVersion, fileName) {
  const targetMinor = parse26Minor(mcVersion);
  if (targetMinor == null) return false;
  const n = String(fileName || '').toLowerCase();
  // "+26.3" (Modrinth pin) or "+mc26.3" (Iris / Sodium builds)
  // "+mc26.1-26.3" is a range (Marlow's Crystal Optimizer): fine for any minor inside it
  const range = n.match(/\+(?:mc)?(26\.\d+)(?:\.\d+)?-(26\.\d+)/);
  if (range) {
    const lo = parse26Minor(range[1]);
    const hi = parse26Minor(range[2]);
    if (lo != null && hi != null) return targetMinor < lo || targetMinor > hi;
  }
  const plus = n.match(/\+(?:mc)?(26\.\d+(?:\.\d+)?)/);
  if (plus) {
    const pinMinor = parse26Minor(plus[1]);
    if (pinMinor != null && pinMinor !== targetMinor) return true;
  }
  return false;
}

function filenameWrongFor(mcVersion, fileName) {
  const n = String(fileName || '').toLowerCase();
  if (!/^26\.\d/.test(String(mcVersion || ''))) return false;
  if (filenamePinWrongFor(mcVersion, fileName)) return true;
  if (mentions26(n) || /26[._-]x/.test(n) || /26\.\+/.test(n)) {
    // Filename mentions 26.x but not the +26.N Modrinth pin, judged via fabric.mod.json
    return false;
  }
  if (/1[._-]21[._-]11/.test(n)) return true;
  if (/1[._-]21[._-]1(?!\d)/.test(n)) return true;
  return false;
}

function rangeWrongFor(mcVersion, range) {
  const r = String(range || '').toLowerCase();
  if (!r || r === '*') return false;
  if (/^26\.\d/.test(String(mcVersion || ''))) {
    if (minecraftDepWrongFor(mcVersion, range)) return true;
    if (!mentions26(r)) {
      if (/~1\.21/.test(r)) return true;
      if (/1\.21\.x/.test(r)) return true;
      if (/1\.21\.\d+/.test(r)) return true;
    }
    return false;
  }
  if (mentions26(r)) return false;
  if (/~1\.21/.test(r)) return true;
  if (/1\.21\.x/.test(r)) return true;
  if (/1\.21\.\d+/.test(r)) return true;
  return false;
}

/** Another enabled jar next to this one provides the mod id and fits the Minecraft version. */
function providedElsewhere(jarPath, id, mcVersion) {
  const dir = path.dirname(jarPath);
  const self = path.basename(jarPath).replace(/\.disabled$/i, '').toLowerCase();
  let names = [];
  try {
    names = fs.readdirSync(dir).filter((n) => /\.jar$/i.test(n) && n.toLowerCase() !== self);
  } catch {
    return false;
  }
  for (const n of names) {
    const other = readFabricMod(path.join(dir, n));
    if (!(other.provides || []).includes(id)) continue;
    if (!other.minecraft || !rangeWrongFor(mcVersion, other.minecraft)) return true;
  }
  return false;
}

/** True when jar filename or fabric.mod.json targets a different 26.x minor than the profile. */
function jarWrongForMcVersion(jarPath, mcVersion, fileName) {
  const base = fileName || (jarPath ? path.basename(jarPath) : '');
  if (filenameWrongFor(mcVersion, base)) return true;
  if (!jarPath || !fs.existsSync(jarPath)) return false;
  const info = readFabricMod(jarPath);
  if (info.minecraft && rangeWrongFor(mcVersion, info.minecraft)) return true;
  // A bundle jar can claim a range its own packed mod doesn't allow (Anchor Optimizer "26.1-26.3" carries a
  // mod limited to <=26.2), and Fabric enforces the packed one. Library modules (fabric-*) are skipped: a newer
  // copy elsewhere in mods replaces them, so their range is not binding.
  const own = new Set(info.depends || []);
  // A bundle may pack several copies of one mod; Fabric loads the newest, so judge only that one.
  const newest = new Map();
  for (const n of info.nested || []) {
    const prev = newest.get(n.id);
    if (!prev || versionScore(n.version) > versionScore(prev.version)) newest.set(n.id, n);
  }
  for (const n of newest.values()) {
    if (!n.id || !own.has(n.id) || n.id.startsWith('fabric')) continue;
    // Fabric uses a newer standalone copy when one is installed, so the packed range only binds when there is none.
    if (n.minecraft && rangeWrongFor(mcVersion, n.minecraft) && !providedElsewhere(jarPath, n.id, mcVersion)) return true;
  }
  return false;
}

function isBrokenShiftClickMod(id, fileName) {
  const i = String(id || '').toLowerCase();
  const n = String(fileName || '').toLowerCase();
  return (
    i === 'shiftfillfirst' ||
    i === 'shift-fill-first' ||
    /^shift[-_]fill[-_]first/.test(n)
  );
}

function isEssentialMod(id, fileName) {
  const i = String(id || '').toLowerCase();
  const n = String(fileName || '').toLowerCase();
  return (
    i === 'essential' ||
    i === 'essential-container' ||
    i === 'essential-loader' ||
    /^essential[_-]/.test(n)
  );
}

function tryRename(src, dest) {
  for (let attempt = 0; attempt < 8; attempt += 1) {
    try {
      if (fs.existsSync(dest) && src !== dest) {
        try {
          fs.unlinkSync(dest);
        } catch {
          /* keep going: rename may still succeed */
        }
      }
      fs.renameSync(src, dest);
      return true;
    } catch {
      sleepSync(120 * (attempt + 1));
    }
  }
  return false;
}

function disableFile(modsDir, baseName, onLog, reason) {
  const src = path.join(modsDir, baseName);
  if (!fs.existsSync(src)) return false;
  if (/\.disabled$/i.test(baseName)) return true;
  const dest = `${src}.disabled`;
  if (tryRename(src, dest)) {
    onLog?.(`[X Client] Mod disabled · ${baseName} · ${reason}`);
    return true;
  }
  onLog?.(`[X Client] Could not disable ${baseName} (file in use) · ${reason}`);
  return false;
}

function listModFiles(modsDir) {
  if (!modsDir || !fs.existsSync(modsDir)) return [];
  return fs.readdirSync(modsDir).filter((n) => {
    const lower = n.toLowerCase();
    return lower.endsWith('.jar') || lower.endsWith('.jar.disabled');
  });
}

/**
 * @param {string} modsDir
 * @param {string} mcVersion
 * @param {{ onLog?: (msg: string) => void }} [opts]
 */
function sanitizeModsForVersion(modsDir, mcVersion, opts = {}) {
  const onLog = typeof opts.onLog === 'function' ? opts.onLog : () => {};
  const files = listModFiles(modsDir);
  if (!files.length) return { disabled: 0, enabled: 0 };

  /** @type {Array<{ name: string, base: string, disabled: boolean, id: string, version: string, minecraft: string, wrong: boolean, protected: boolean }>} */
  const rows = [];
  for (const name of files) {
    const disabled = /\.disabled$/i.test(name);
    const base = disabled ? name.slice(0, -'.disabled'.length) : name;
    const full = path.join(modsDir, name);
    const info = readFabricMod(full);
    const essential = isEssentialMod(info.id, base);
    const ghostCursor = isBrokenShiftClickMod(info.id, base);
    // Essential 1.4+ ships 26.x builds. Do not blanket-disable it on 26.2:
    // that left no winner, so either every jar was disabled (menu missing) or a
    // leftover 1.21.x container stayed loaded (duplicate / crash). Judge the
    // filename and fabric.mod.json range like any other mod.
    const wrong =
      ghostCursor ||
      filenameWrongFor(mcVersion, base) ||
      rangeWrongFor(mcVersion, info.minecraft);
    rows.push({
      name,
      base,
      disabled,
      id: info.id || `file:${base.toLowerCase()}`,
      version: info.version,
      minecraft: info.minecraft,
      wrong,
      essential,
      ghostCursor,
      protected: isProtectedJar(base),
    });
  }

  const groups = new Map();
  for (const row of rows) {
    const list = groups.get(row.id) || [];
    list.push(row);
    groups.set(row.id, list);
  }

  let disabled = 0;
  let enabled = 0;

  for (const group of groups.values()) {
    let keepable = group.filter((r) => !r.wrong || r.protected);
    // A *.jar.disabled copy must never win over an enabled one: it stays disabled, so
    // the enabled copies would be disabled as its duplicates and the mod vanishes
    // (OneConfig 1.6.1 disabled + 1.6.0 enabled left none, crashing DamageTint).
    const enabledKeepable = keepable.filter((r) => !r.disabled);
    if (enabledKeepable.length) keepable = enabledKeepable;
    let winner = null;
    if (keepable.length) {
      winner = keepable.slice().sort((a, b) => {
        const a26 = mentions26(a.minecraft) || mentions26(a.base) ? 1 : 0;
        const b26 = mentions26(b.minecraft) || mentions26(b.base) ? 1 : 0;
        if (b26 !== a26) return b26 - a26;
        const ver = versionScore(b.version) - versionScore(a.version);
        if (ver) return ver;
        return a.base.localeCompare(b.base);
      })[0];
    }

    for (const row of group) {
      if (row.protected) continue;
      const isWinner = winner && row.base.toLowerCase() === winner.base.toLowerCase();
      if (isWinner) {
        // Never resurrect *.jar.disabled: profile disable / uninstall must stick.
        // Launch enforce + sync decide what gets re-enabled.
        continue;
      }
      if (!row.disabled) {
        const reason = row.wrong
          ? row.ghostCursor
            ? 'Shift-click leaves the item on the cursor after it already moved'
            : row.essential
              ? `Essential build is for the wrong Minecraft version (${mcVersion})`
              : `wrong Minecraft version for ${mcVersion}`
          : `duplicate of ${winner ? winner.base : row.id}`;
        if (disableFile(modsDir, row.base, onLog, reason)) disabled += 1;
      }
    }
  }

  return { disabled, enabled };
}

module.exports = {
  sanitizeModsForVersion,
  isProtectedJar,
  readFabricMod,
  versionScore,
  jarWrongForMcVersion,
  minecraftDepWrongFor,
  rangeWrongFor,
  filenameWrongFor,
};
