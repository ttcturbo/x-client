/**
 * Shader packs: lists %APPDATA%\.xclient\shaderpacks, picks the active pack through
 * Iris's own config (config/iris.properties), downloads packs from Modrinth, and makes
 * sure Iris + Sodium are in the mods folder at launch whenever a pack is turned on.
 */
const { dialog, shell, BrowserWindow } = require('electron');
const fs = require('fs');
const path = require('path');
const { requestJson, downloadFile } = require('./httpGet.cjs');

const UA = 'X-Client/1.0 (shaders)';
// The parity harness points this at a local fake Modrinth.
const API = process.env.XCLIENT_MODRINTH_API || 'https://api.modrinth.com';
const PACK_RE = /\.zip$/i;
const LOADER_CACHE = 'shader-loader-cache';
const LOADER_NAMES = { iris: 'Iris', sodium: 'Sodium' };
/** Cheap filename filter before opening a jar to read its real mod id. */
const LOADER_NAME_HINT = /^(sodium|iris)/i;

function gameRoot(app) {
  const { ensureGameDirs, xClientDir } = require('./launchGame.cjs');
  return ensureGameDirs(xClientDir(app));
}

function packsDir(root) {
  const dir = path.join(root, 'shaderpacks');
  fs.mkdirSync(dir, { recursive: true });
  return dir;
}

function irisPropsPath(root) {
  return path.join(root, 'config', 'iris.properties');
}

function readIrisProps(root) {
  const props = {};
  try {
    for (const line of fs.readFileSync(irisPropsPath(root), 'utf8').split(/\r?\n/)) {
      const m = /^\s*([^#=\s][^=]*?)\s*=\s*(.*)$/.exec(line);
      // .properties escapes ':' '=' and spaces with a backslash
      if (m) props[m[1]] = m[2].replace(/\\(.)/g, '$1');
    }
  } catch {
    /* no file yet */
  }
  return props;
}

function escapeProp(value) {
  return String(value).replace(/([\\:=#! ])/g, '\\$1');
}

/** Rewrites only the keys we own; everything else Iris wrote stays as it was. */
function writeIrisProps(root, updates) {
  const file = irisPropsPath(root);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  let lines = [];
  try {
    lines = fs.readFileSync(file, 'utf8').split(/\r?\n/);
  } catch {
    /* new file */
  }
  const pending = new Map(Object.entries(updates));
  lines = lines.map((line) => {
    const m = /^\s*([^#=\s][^=]*?)\s*=/.exec(line);
    if (!m || !pending.has(m[1])) return line;
    const next = `${m[1]}=${escapeProp(pending.get(m[1]))}`;
    pending.delete(m[1]);
    return next;
  });
  while (lines.length && lines[lines.length - 1] === '') lines.pop();
  for (const [k, v] of pending) lines.push(`${k}=${escapeProp(v)}`);
  fs.writeFileSync(file, `${lines.join('\n')}\n`, 'utf8');
}

function activePack(root) {
  const props = readIrisProps(root);
  if (props.enableShaders !== 'true' || !props.shaderPack) return null;
  return fs.existsSync(path.join(packsDir(root), props.shaderPack)) ? props.shaderPack : null;
}

function shadersEnabled(root) {
  return Boolean(activePack(root));
}

/** Any pack Iris could load (zip, or a folder holding shaders/). */
function hasPacks(root) {
  try {
    const dir = packsDir(root);
    return fs.readdirSync(dir).some((name) => {
      const full = path.join(dir, name);
      return PACK_RE.test(name) || fs.existsSync(path.join(full, 'shaders'));
    });
  } catch {
    return false;
  }
}

/** Resolve a bare pack name inside shaderpacks; null for anything else. */
function resolvePack(root, name) {
  const base = path.basename(String(name || ''));
  if (!base || base !== name) return null;
  const full = path.join(packsDir(root), base);
  return fs.existsSync(full) ? full : null;
}

function listModJars(modsDir) {
  try {
    return fs.readdirSync(modsDir).filter((n) => /\.jar(\.disabled)?$/i.test(n));
  } catch {
    return [];
  }
}

function readModJson(jarPath) {
  try {
    const AdmZip = require('adm-zip');
    const entry = new AdmZip(jarPath).getEntry('fabric.mod.json');
    if (!entry) return null;
    return JSON.parse(entry.getData().toString('utf8').replace(/^﻿/, ''));
  } catch {
    // truncated or not a jar
    return null;
  }
}

function modId(json) {
  return String(json?.id || '').toLowerCase();
}

/**
 * Jars in mods whose fabric.mod.json id is `id`, so add-ons named like the mod
 * (sodium-extra, iris-flywheel-compat…) are never mistaken for it.
 */
function loaderJars(modsDir, id) {
  const out = [];
  for (const name of listModJars(modsDir)) {
    if (!LOADER_NAME_HINT.test(name)) continue;
    const json = readModJson(path.join(modsDir, name));
    if (modId(json) !== id) continue;
    out.push({
      name,
      live: name.replace(/\.disabled$/i, ''),
      disabled: /\.disabled$/i.test(name),
      version: String(json.version || ''),
      json,
    });
  }
  return out;
}

function parseVersion(v) {
  const core = String(v || '').split('+')[0];
  const dash = core.indexOf('-');
  const main = dash < 0 ? core : core.slice(0, dash);
  return { nums: main.split('.').map((n) => parseInt(n, 10) || 0), pre: dash < 0 ? '' : core.slice(dash + 1) };
}

function compareVersions(a, b) {
  const x = parseVersion(a);
  const y = parseVersion(b);
  for (let i = 0; i < Math.max(x.nums.length, y.nums.length); i++) {
    const d = (x.nums[i] || 0) - (y.nums[i] || 0);
    if (d) return d < 0 ? -1 : 1;
  }
  if (x.pre === y.pre) return 0;
  if (!x.pre) return 1;
  if (!y.pre) return -1;
  return x.pre < y.pre ? -1 : 1;
}

/** One Fabric version predicate: >=, <=, >, <, =, ~, ^, bare, or x/* wildcards. */
function matchPredicate(version, pred) {
  if (pred === '*') return true;
  const m = /^(>=|<=|>|<|=|~|\^)?(.+)$/.exec(pred);
  if (!m) return true;
  const [, op = '', target] = m;
  if (/(^|\.)[xX*](\.|$)/.test(target)) {
    const want = [];
    for (const part of target.split('.')) {
      if (/^[xX*]$/.test(part)) break;
      want.push(parseInt(part, 10) || 0);
    }
    const have = parseVersion(version).nums;
    return want.every((n, i) => (have[i] || 0) === n);
  }
  const c = compareVersions(version, target);
  const t = parseVersion(target).nums;
  switch (op) {
    case '>=':
      return c >= 0;
    case '<=':
      return c <= 0;
    case '>':
      return c > 0;
    case '<':
      return c < 0;
    case '~':
      return c >= 0 && compareVersions(version, `${t[0]}.${(t[1] || 0) + 1}`) < 0;
    case '^':
      return c >= 0 && compareVersions(version, `${t[0] + 1}`) < 0;
    default:
      return c === 0;
  }
}

/** Fabric dependency range: a string of space-separated predicates, or an array of alternatives. */
function satisfies(version, range) {
  if (range == null || range === '') return true;
  const alts = Array.isArray(range) ? range : [range];
  return alts.some((alt) =>
    String(alt)
      .trim()
      .split(/\s+/)
      .filter(Boolean)
      .every((p) => matchPredicate(version, p)),
  );
}

function loaderStatus(root) {
  const modsDir = path.join(root, 'mods');
  const live = (id) => loaderJars(modsDir, id).find((j) => !j.disabled)?.name || null;
  return { iris: live('iris'), sodium: live('sodium') };
}

function loaderProblemPath(root) {
  return path.join(root, LOADER_CACHE, 'status.json');
}

/** Remembers why the last launch couldn't load shaders, so the Shaders tab can say so. */
function writeLoaderProblem(root, mcVersion, message) {
  try {
    const file = loaderProblemPath(root);
    if (!message) {
      fs.rmSync(file, { force: true });
      return;
    }
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, JSON.stringify({ mcVersion: String(mcVersion || ''), message }));
  } catch {
    /* status only */
  }
}

function readLoaderProblem(root) {
  try {
    const data = JSON.parse(fs.readFileSync(loaderProblemPath(root), 'utf8'));
    return data?.message ? { mcVersion: String(data.mcVersion || ''), message: String(data.message) } : null;
  } catch {
    return null;
  }
}

function listShaders(app) {
  const root = gameRoot(app);
  const dir = packsDir(root);
  const packs = [];
  for (const name of fs.readdirSync(dir)) {
    try {
      const st = fs.statSync(path.join(dir, name));
      // Iris loads both zips and unzipped folders that hold a shaders/ directory
      const isFolder = st.isDirectory() && fs.existsSync(path.join(dir, name, 'shaders'));
      if (!isFolder && !(st.isFile() && PACK_RE.test(name))) continue;
      packs.push({ name, size: isFolder ? 0 : st.size, folder: isFolder, addedAt: st.mtimeMs });
    } catch {
      /* vanished mid-scan */
    }
  }
  packs.sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' }));
  return {
    dir,
    packs,
    active: activePack(root),
    loader: loaderStatus(root),
    loaderProblem: readLoaderProblem(root),
  };
}

function setActiveShader(app, name) {
  const root = gameRoot(app);
  if (!name) {
    writeIrisProps(root, { enableShaders: 'false' });
    return { ok: true, message: 'Shaders off' };
  }
  if (!resolvePack(root, name)) return { ok: false, message: 'Shader pack not found' };
  writeIrisProps(root, { shaderPack: name, enableShaders: 'true' });
  return { ok: true, message: `${name} will load next time you launch` };
}

/** Copies .zip packs into shaderpacks. Returns the names that were added. */
function addShaderFiles(app, filePaths) {
  const dir = packsDir(gameRoot(app));
  const added = [];
  for (const src of filePaths || []) {
    const base = path.basename(String(src || ''));
    if (!PACK_RE.test(base) || !fs.existsSync(src)) continue;
    const dest = path.join(dir, base);
    if (path.resolve(src) !== path.resolve(dest)) fs.copyFileSync(src, dest);
    added.push(base);
  }
  return added;
}

/** Latest Iris-compatible zip of a Modrinth shader project, saved into shaderpacks. */
async function downloadShader(app, projectId) {
  const params = new URLSearchParams({ loaders: JSON.stringify(['iris']) });
  const versions = await requestJson(
    `${API}/v2/project/${encodeURIComponent(projectId)}/version?${params}`,
    { headers: { 'User-Agent': UA } },
  );
  for (const ver of Array.isArray(versions) ? versions : []) {
    const file = (ver.files || []).find((f) => f.primary) || (ver.files || [])[0];
    if (!file?.url || !PACK_RE.test(file.filename || '')) continue;
    const name = path.basename(file.filename);
    const dest = path.join(packsDir(gameRoot(app)), name);
    if (!fs.existsSync(dest)) await downloadVia(file.url, dest);
    return { ok: true, name, message: `Downloaded ${name}` };
  }
  return { ok: false, message: 'No Iris version of this shader pack on Modrinth' };
}

/** Downloads through a .part file so an interrupted download never looks finished. */
async function downloadVia(url, dest) {
  const tmp = `${dest}.part`;
  try {
    await downloadFile(url, tmp, { headers: { 'User-Agent': UA } });
    fs.renameSync(tmp, dest);
  } catch (err) {
    fs.rmSync(tmp, { force: true });
    throw err;
  }
}

function versionCandidates(mcVersion) {
  const v = String(mcVersion || '').trim();
  const parts = v.split('.');
  return [...new Set([v, parts.length >= 3 ? parts.slice(0, 2).join('.') : ''].filter(Boolean))];
}

/**
 * Newest Fabric build of `slug` for this MC version whose mod version passes `accept`,
 * cached in cacheDir. Cached jars are only reused when they open and carry the right id.
 */
async function fetchLoaderJar(slug, mcVersion, cacheDir, accept) {
  const games = versionCandidates(mcVersion);
  for (const game of games) {
    const params = new URLSearchParams({
      loaders: JSON.stringify(['fabric']),
      game_versions: JSON.stringify([game]),
    });
    const versions = await requestJson(
      `${API}/v2/project/${slug}/version?${params}`,
      { headers: { 'User-Agent': UA } },
    );
    // Stable releases before betas/alphas (a Sodium beta broke Iris); newest first within each.
    const ordered = (Array.isArray(versions) ? versions.slice(0, 15) : []).sort(
      (x, y) => Number(x.version_type !== 'release') - Number(y.version_type !== 'release'),
    );
    for (const ver of ordered) {
      if (accept) {
        // version_number is like "mc26.2-0.8.1-fabric": skip builds that clearly don't fit before downloading
        const tokens = (String(ver.version_number || '').match(/\d+\.\d+(?:\.\d+)?/g) || []).filter(
          (t) => !games.includes(t),
        );
        if (tokens.length && !tokens.some(accept)) continue;
      }
      const file = (ver.files || []).find((f) => f.primary) || ver.files?.[0];
      if (!file?.url || !/\.jar$/i.test(file.filename || '')) continue;
      const dest = path.join(cacheDir, path.basename(file.filename));
      let json = readModJson(dest);
      if (modId(json) !== slug) {
        fs.mkdirSync(cacheDir, { recursive: true });
        await downloadVia(file.url, dest);
        json = readModJson(dest);
        if (modId(json) !== slug) {
          fs.rmSync(dest, { force: true });
          continue;
        }
      }
      if (accept && !accept(String(json.version || ''), json)) continue;
      return { path: dest, json };
    }
  }
  return null;
}

/**
 * Launch step: with a pack turned on, make sure a matching Iris and Sodium are loaded.
 * Iris goes first so Sodium can be picked to satisfy the range that Iris build asks for.
 * Other jars of the same mod are parked as .disabled rather than deleted so other profiles keep them.
 */
async function ensureShaderLoader(app, gameDir, { mcVersion, loader, onLog, force = false } = {}) {
  const log = typeof onLog === 'function' ? onLog : () => {};
  // Load Iris whenever there are packs, not only when one is on: the in-game menu
  // switches packs live, which needs Iris already running.
  if (!force && !shadersEnabled(gameDir) && !hasPacks(gameDir)) {
    writeLoaderProblem(gameDir, mcVersion, null);
    return { ok: true, skipped: true, installed: [] };
  }
  // Nothing is kept on failure: Iris without a matching Sodium stops the game from starting.
  const fail = (message) => {
    writeLoaderProblem(gameDir, mcVersion, message);
    return { ok: false, installed: [], message };
  };
  const l = String(loader || '').toLowerCase();
  if (l !== 'fabric' && l !== 'quilt') {
    return fail(`Shaders need a Fabric profile. ${loader || 'this loader'} can't load Iris`);
  }

  const { jarWrongForMcVersion } = require('./modSanitize.cjs');
  const { forgetRemoved } = require('./modOps.cjs');
  const modsDir = path.join(gameDir, 'mods');
  fs.mkdirSync(modsDir, { recursive: true });
  const cacheDir = path.join(gameDir, LOADER_CACHE);
  const installed = [];
  let sodiumRange = null;
  let irisVersion = null;

  for (const id of ['iris', 'sodium']) {
    const label = LOADER_NAMES[id];
    // Sodium must be in the range Iris asks for AND must not list this Iris in its own breaks (Sodium
    // 0.9.3 betas break Iris <=1.12.0 while Iris 1.11.7 still asks for 0.9.x, so range alone let a crash through).
    const accept =
      id === 'sodium'
        ? (v, json) => satisfies(v, sodiumRange) && !(json && irisVersion && json.breaks?.iris && satisfies(irisVersion, json.breaks.iris))
        : null;
    const best = loaderJars(modsDir, id)
      .filter((j) => !jarWrongForMcVersion(path.join(modsDir, j.name), mcVersion, j.live))
      .filter((j) => !accept || accept(j.version, j.json))
      // already-enabled first, then newest
      .sort((a, b) => Number(a.disabled) - Number(b.disabled) || compareVersions(b.version, a.version))[0];

    let keep = best?.live || null;
    let json = best?.json || null;
    // Iris ships version-specific render fixes (1.11.7 fixed 26.3 packs drawing huge stretched
    // triangles), so a jar already in mods/ is upgraded when Modrinth has a newer build.
    // Offline or on any error the jar already there is used.
    if (id === 'iris' && best) {
      try {
        const newer = await fetchLoaderJar(id, mcVersion, cacheDir, null);
        if (newer && compareVersions(String(newer.json?.version || ''), best.version) > 0) {
          log(`[X Client] Shaders · updating ${label} ${best.version} → ${newer.json.version}`);
          keep = path.basename(newer.path);
          json = newer.json;
          fs.copyFileSync(newer.path, path.join(modsDir, keep));
        }
      } catch (err) {
        if (err?.code === 'LAUNCH_CANCELLED') throw err;
      }
    }
    if (best?.disabled && keep === best.live) fs.renameSync(path.join(modsDir, best.name), path.join(modsDir, best.live));
    if (!keep) {
      log(`[X Client] Shaders · downloading ${label} for ${mcVersion}`);
      let got = null;
      try {
        got = await fetchLoaderJar(id, mcVersion, cacheDir, accept);
      } catch (err) {
        if (err?.code === 'LAUNCH_CANCELLED') throw err;
        return fail(`Couldn't download ${label} (${err instanceof Error ? err.message : err}), so shaders are off this launch`);
      }
      if (!got) return fail(`${label} isn't out for ${mcVersion} yet, so shaders can't load on this version`);
      keep = path.basename(got.path);
      json = got.json;
      fs.copyFileSync(got.path, path.join(modsDir, keep));
    }
    for (const j of loaderJars(modsDir, id)) {
      if (!j.disabled && j.name !== keep) fs.renameSync(path.join(modsDir, j.name), path.join(modsDir, `${j.name}.disabled`));
    }
    forgetRemoved(gameDir, { fileName: keep });
    installed.push(keep);
    if (id === 'iris') {
      sodiumRange = json?.depends?.sodium ?? null;
      irisVersion = String(json?.version || '') || null;
    }
  }
  writeLoaderProblem(gameDir, mcVersion, null);
  const pack = activePack(gameDir);
  log(`[X Client] Shaders ${pack ? `on · ${pack}` : 'ready (pick a pack in-game)'} (${installed.join(', ')})`);
  return { ok: true, installed };
}

/** Iris keybinds as saved in options.txt, with Iris's defaults. */
const IRIS_KEYS = {
  reload: { option: 'key_iris.keybind.reload', fallback: 'key.keyboard.r' },
  packs: { option: 'key_iris.keybind.shaderPackSelection', fallback: 'key.keyboard.o' },
};

/** Minecraft key name → Win32 virtual-key code (letters, digits, F-keys only). */
function keyNameToVk(name) {
  const m = /^key\.keyboard\.(.+)$/.exec(String(name || ''));
  if (!m) return 0;
  const k = m[1];
  if (/^[a-z]$/.test(k)) return k.toUpperCase().charCodeAt(0);
  if (/^[0-9]$/.test(k)) return k.charCodeAt(0);
  const f = /^f(\d{1,2})$/.exec(k);
  if (f && +f[1] >= 1 && +f[1] <= 24) return 0x6f + Number(f[1]);
  return 0;
}

/** { vk, label } for an Iris keybind, or vk 0 when it is unbound or not a key we can press. */
function irisKey(app, which) {
  const spec = IRIS_KEYS[which];
  let name = spec.fallback;
  try {
    const opts = fs.readFileSync(path.join(gameRoot(app), 'options.txt'), 'utf8');
    const line = opts.split(/\r?\n/).find((l) => l.startsWith(`${spec.option}:`));
    if (line) name = line.slice(spec.option.length + 1).trim();
  } catch {
    /* no options.txt yet: defaults */
  }
  const label = name.replace(/^key\.keyboard\./, '').toUpperCase();
  return { vk: keyNameToVk(name), label };
}

/** What the in-game mod menu shows: packs, the active one, and whether Iris is in mods. */
function shaderMenuState(app) {
  const list = listShaders(app);
  return {
    packs: list.packs.map((p) => ({ name: p.name, folder: p.folder, size: p.size })),
    active: list.active,
    irisInstalled: Boolean(list.loader.iris && list.loader.sodium),
    problem: list.loaderProblem?.message || '',
    reloadKey: irisKey(app, 'reload').label,
  };
}

function registerShaders(app, ipcMain) {
  const fail = (err) => ({ ok: false, message: err instanceof Error ? err.message : String(err) });

  ipcMain.handle('shaders-list', async () => {
    try {
      return { ok: true, ...listShaders(app) };
    } catch (err) {
      return { ...fail(err), dir: '', packs: [], active: null, loader: { iris: null, sodium: null } };
    }
  });

  ipcMain.handle('shaders-set-active', async (_event, name) => {
    try {
      return setActiveShader(app, name ? String(name) : null);
    } catch (err) {
      return fail(err);
    }
  });

  ipcMain.handle('shaders-import', async (event) => {
    const win = BrowserWindow.fromWebContents(event.sender);
    const res = await dialog.showOpenDialog(win, {
      title: 'Add shader packs',
      filters: [{ name: 'Shader packs', extensions: ['zip'] }],
      properties: ['openFile', 'multiSelections'],
    });
    if (res.canceled) return { ok: false, added: [], message: '' };
    try {
      const added = addShaderFiles(app, res.filePaths);
      return { ok: added.length > 0, added, message: `Added ${added.length} shader pack${added.length === 1 ? '' : 's'}` };
    } catch (err) {
      return { ...fail(err), added: [] };
    }
  });

  ipcMain.handle('shaders-add-files', async (_event, filePaths) => {
    try {
      const added = addShaderFiles(app, Array.isArray(filePaths) ? filePaths : []);
      return { ok: added.length > 0, added, message: added.length ? `Added ${added.join(', ')}` : 'Only .zip shader packs can be added' };
    } catch (err) {
      return { ...fail(err), added: [] };
    }
  });

  ipcMain.handle('shaders-download', async (_event, projectId) => {
    try {
      return await downloadShader(app, String(projectId || ''));
    } catch (err) {
      return fail(err);
    }
  });

  ipcMain.handle('shaders-remove', async (_event, name) => {
    const root = gameRoot(app);
    const full = resolvePack(root, name);
    if (!full) return { ok: false, message: 'Shader pack not found' };
    try {
      const wasActive = activePack(root) === name;
      await shell.trashItem(full);
      if (wasActive) writeIrisProps(root, { enableShaders: 'false' });
      return { ok: true, message: `Moved ${name} to the Recycle Bin` };
    } catch (err) {
      return fail(err);
    }
  });

  // The Shaders tab's "Install Iris" button: same download the launch step does, run now.
  ipcMain.handle('shaders-install-iris', async (_event, payload = {}) => {
    try {
      const res = await ensureShaderLoader(app, gameRoot(app), {
        mcVersion: String(payload.mcVersion || ''),
        loader: String(payload.loader || ''),
        force: true,
      });
      if (!res.ok) return { ok: false, message: res.message || "Couldn't install Iris" };
      return { ok: true, message: `Iris and Sodium are ready for ${payload.mcVersion}. Every shader pack will work.` };
    } catch (err) {
      return fail(err);
    }
  });

  ipcMain.handle('shaders-open-folder', async () => {
    const error = await shell.openPath(packsDir(gameRoot(app)));
    return { ok: !error, message: error || 'Opened shaderpacks folder' };
  });
}

/**
 * Iris and Sodium belong to the shader system while you have shader packs. The mod-library sync
 * and the unlisted-jar sweep must leave them alone, or a library row saved as disabled turns Iris
 * off again after ensureShaderLoader turned it on (the game then starts with "Iris: N/F").
 */
function keepsShaderLoader(gameDir, fileName) {
  if (!/^(iris|sodium)[-_]/i.test(String(fileName || ''))) return false;
  try {
    return shadersEnabled(gameDir) || hasPacks(gameDir);
  } catch {
    return false;
  }
}

module.exports = { registerShaders, ensureShaderLoader, shaderMenuState, setActiveShader, irisKey, keepsShaderLoader };
