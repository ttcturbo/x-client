const fs = require('fs');
const path = require('path');
const { spawnSync } = require('child_process');
const { toTotemItemPng, needsTotemFix, templatePath } = require('./totemTexture.cjs');
const { generateXTotem, X_TOTEM_FRAMES, X_TOTEM_VERSION } = require('./xTotem.cjs');
const { loadAppearance } = require('./appearance.cjs');
const { readPngRgba } = require('./elytraBake.cjs');

const X_TOTEM_NAME = 'X Client totem';

const PACK_FOLDER = 'X-Client-Totem';
const PACK_ENTRY = `file/${PACK_FOLDER}`;
const ACTIVE_SOUND = 'totem_pop.ogg';
const CUSTOM_SOUND = 'custom_pop.ogg';
const CLIP_SEC = 3.42;
const BUILTIN_SOUNDS = [{ id: 'oof', name: 'Oof' }];

function builtinDir() {
  return path.join(__dirname, 'assets', 'totem-sounds');
}

function builtinFile(id) {
  const spec = BUILTIN_SOUNDS.find((s) => s.id === id);
  if (!spec) return null;
  const file = path.join(builtinDir(), `${spec.id}.ogg`);
  return fs.existsSync(file) ? { ...spec, file } : null;
}

function listBuiltinSounds() {
  return BUILTIN_SOUNDS.map((s) => {
    const found = builtinFile(s.id);
    if (!found) return null;
    return {
      id: found.id,
      name: found.name,
      custom: false,
      preview: toDataUrl(found.file, 'audio/ogg'),
    };
  }).filter(Boolean);
}

function xclientDir(app) {
  return path.join(app.getPath('appData'), '.xclient');
}

function totemRoot(app) {
  return path.join(xclientDir(app), 'totem');
}

function customsDir(app) {
  return path.join(totemRoot(app), 'customs');
}

function packDir(app) {
  return path.join(xclientDir(app), 'resourcepacks', PACK_FOLDER);
}

function statePath(app) {
  return path.join(totemRoot(app), 'totem.json');
}

function reloadFlagPath(app) {
  return path.join(xclientDir(app), 'totem-reload.json');
}

function customAbs(app) {
  return path.join(totemRoot(app), CUSTOM_SOUND);
}

function defaultState() {
  return {
    enabled: false,
    textureName: null,
    soundName: null,
    soundId: null,
    textureStored: null,
    soundStored: null,
    customStored: null,
    customName: null,
    customSounds: [],
    /** Generated X Client totem: an animated strip that follows the accent colour. */
    xTotem: false,
    xTotemAccent: null,
    xTotemVersion: null,
    /** .mcmeta from an imported resource pack (animated totems). */
    textureMeta: null,
    textureFrames: 1,
  };
}

function hasTexture(app, state) {
  return Boolean(state.textureStored && fs.existsSync(path.join(totemRoot(app), state.textureStored)));
}

function hasSound(app, state) {
  return Boolean(state.soundStored && fs.existsSync(path.join(totemRoot(app), state.soundStored)));
}

function packActive(app, state) {
  return hasTexture(app, state) || hasSound(app, state);
}

function loadState(app) {
  try {
    const file = statePath(app);
    if (!fs.existsSync(file)) return defaultState();
    const state = { ...defaultState(), ...JSON.parse(fs.readFileSync(file, 'utf8')) };
    if (!Array.isArray(state.customSounds)) state.customSounds = [];
    migrateCustomFile(app, state);
    return state;
  } catch {
    return defaultState();
  }
}

function migrateCustomFile(app, state) {
  const legacy = customAbs(app);
  if (!fs.existsSync(legacy)) return;
  if (state.customSounds.some((s) => s && s.stored === CUSTOM_SOUND)) return;
  const id = 'c_legacy';
  state.customSounds.push({
    id,
    name: state.customName || 'Custom',
    stored: CUSTOM_SOUND,
  });
  if (!state.customStored) state.customStored = CUSTOM_SOUND;
  try {
    saveState(app, state);
  } catch {
    /* ignore */
  }
}

function saveState(app, state) {
  fs.mkdirSync(totemRoot(app), { recursive: true });
  fs.writeFileSync(statePath(app), JSON.stringify(state, null, 2), 'utf8');
}

function toDataUrl(filePath, mime) {
  if (!filePath || !fs.existsSync(filePath)) return null;
  const buf = fs.readFileSync(filePath);
  return `data:${mime};base64,${buf.toString('base64')}`;
}

function writePackMcmeta(dir) {
  const meta = {
    pack: {
      pack_format: 64,
      min_format: 15,
      max_format: 99,
      supported_formats: { min_inclusive: 15, max_inclusive: 99 },
      description: 'X Client custom totem',
    },
  };
  fs.writeFileSync(path.join(dir, 'pack.mcmeta'), JSON.stringify(meta, null, 2), 'utf8');
}

function writeSoundsJson(assetsRoot, hasCustomSound) {
  const soundsDir = path.join(assetsRoot, 'minecraft');
  fs.mkdirSync(soundsDir, { recursive: true });
  const soundsFile = path.join(soundsDir, 'sounds.json');
  if (!hasCustomSound) {
    try {
      if (fs.existsSync(soundsFile)) fs.unlinkSync(soundsFile);
    } catch {
      /* ignore */
    }
    return;
  }
  const json = {
    'item.totem.use': {
      subtitle: 'subtitles.item.totem.use',
      replace: true,
      sounds: [{ name: 'item/totem/use_totem', volume: 1, pitch: 1, stream: false, preload: true }],
    },
  };
  fs.writeFileSync(soundsFile, JSON.stringify(json, null, 2), 'utf8');
}

function touchReloadFlag(app) {
  try {
    fs.writeFileSync(
      reloadFlagPath(app),
      JSON.stringify({ updatedAt: Date.now(), reason: 'totem' }),
      'utf8',
    );
  } catch {
    /* ignore */
  }
}

function upsertResourcePacksLine(text, enable) {
  const re = /^resourcePacks:(.*)$/m;
  const m = text.match(re);
  let arr = [];
  if (m) {
    try {
      const parsed = JSON.parse(m[1]);
      if (Array.isArray(parsed)) arr = parsed.map(String);
    } catch {
      arr = [];
    }
  }
  arr = arr.filter((x) => x !== PACK_ENTRY && x !== `"${PACK_ENTRY}"`);
  if (enable) arr.push(PACK_ENTRY);
  if (!arr.includes('vanilla')) arr.unshift('vanilla');
  const line = `resourcePacks:${JSON.stringify(arr)}`;
  if (m) return text.replace(re, line);
  return `${text.trimEnd()}\n${line}\n`;
}

function stripIncompatible(text) {
  const re = /^incompatibleResourcePacks:(.*)$/m;
  const m = text.match(re);
  if (!m) return text;
  try {
    const parsed = JSON.parse(m[1]);
    if (!Array.isArray(parsed)) return text;
    const next = parsed.filter((x) => String(x) !== PACK_ENTRY);
    return text.replace(re, `incompatibleResourcePacks:${JSON.stringify(next)}`);
  } catch {
    return text;
  }
}

function enablePackInOptions(gameDir, enable) {
  if (!gameDir) return;
  const file = path.join(gameDir, 'options.txt');
  let text = '';
  try {
    if (fs.existsSync(file)) text = fs.readFileSync(file, 'utf8');
  } catch {
    text = '';
  }
  text = upsertResourcePacksLine(text || '', enable);
  text = stripIncompatible(text);
  try {
    fs.mkdirSync(gameDir, { recursive: true });
    fs.writeFileSync(file, text.endsWith('\n') ? text : `${text}\n`, 'utf8');
  } catch {
    /* ignore */
  }
}

function ffmpegStaticPath() {
  try {
    let bin = require('ffmpeg-static');
    if (!bin) return null;
    if (typeof bin !== 'string') return null;
    if (bin.includes('app.asar')) bin = bin.replace('app.asar', 'app.asar.unpacked');
    return fs.existsSync(bin) ? bin : null;
  } catch {
    return null;
  }
}

function findFfmpeg() {
  const extra = [ffmpegStaticPath()].filter(Boolean);
  extra.push(
    path.join(process.resourcesPath || '', 'ffmpeg.exe'),
    path.join(process.resourcesPath || '', 'ffmpeg'),
    'C:\\ffmpeg\\bin\\ffmpeg.exe',
    path.join(process.env.LOCALAPPDATA || '', 'Microsoft', 'WinGet', 'Links', 'ffmpeg.exe'),
    'C:\\ProgramData\\chocolatey\\bin\\ffmpeg.exe',
  );
  for (const cmd of [...extra, 'ffmpeg', 'ffmpeg.exe']) {
    if (!cmd) continue;
    try {
      if ((cmd.includes('\\') || cmd.includes('/')) && !fs.existsSync(cmd)) continue;
      const r = spawnSync(cmd, ['-version'], {
        windowsHide: true,
        timeout: 4000,
        stdio: 'ignore',
      });
      if (r.status === 0) return cmd;
    } catch {
      /* try next */
    }
  }
  return null;
}

function probeDuration(srcPath) {
  const ffmpeg = findFfmpeg();
  if (!ffmpeg) return null;
  try {
    const r = spawnSync(ffmpeg, ['-i', srcPath], {
      windowsHide: true,
      timeout: 20000,
      encoding: 'utf8',
    });
    const text = `${r.stderr || ''}\n${r.stdout || ''}`;
    const m = text.match(/Duration:\s*(\d+):(\d+):(\d+(?:\.\d+)?)/);
    if (!m) return null;
    return Number(m[1]) * 3600 + Number(m[2]) * 60 + Number(m[3]);
  } catch {
    return null;
  }
}

function convertToOgg(srcPath, destPath, { start, duration } = {}) {
  const ffmpeg = findFfmpeg();
  if (!ffmpeg) return { ok: false, message: 'Could not convert that sound.' };
  try {
    fs.mkdirSync(path.dirname(destPath), { recursive: true });
    const clipStart = Math.max(0, Number(start) || 0);
    const clipLen = duration == null ? CLIP_SEC : Number(duration);
    const args = [
      '-y',
      '-i',
      srcPath,
      '-ss',
      String(clipStart),
      '-t',
      String(clipLen),
      '-vn',
      '-ac',
      '1',
      '-ar',
      '48000',
      '-c:a',
      'libvorbis',
      '-q:a',
      '5',
      '-af',
      'silenceremove=start_periods=1:start_duration=0.01:start_threshold=-35dB',
      destPath,
    ];
    const r = spawnSync(ffmpeg, args, {
      windowsHide: true,
      timeout: 60000,
      encoding: 'utf8',
    });
    if (r.status !== 0 || !fs.existsSync(destPath) || fs.statSync(destPath).size < 64) {
      return { ok: false, message: 'Could not convert that sound to OGG.' };
    }
    return { ok: true };
  } catch (err) {
    return { ok: false, message: err instanceof Error ? err.message : 'Sound conversion failed' };
  }
}

function atomicCopy(srcPath, destPath) {
  fs.mkdirSync(path.dirname(destPath), { recursive: true });
  const tmp = `${destPath}.tmp`;
  fs.copyFileSync(srcPath, tmp);
  fs.renameSync(tmp, destPath);
}

function listCustomSounds(app, state) {
  return (state.customSounds || [])
    .map((entry) => {
      if (!entry?.id || !entry.stored) return null;
      const file = path.join(totemRoot(app), entry.stored);
      if (!fs.existsSync(file)) return null;
      return {
        id: entry.id,
        name: entry.name || 'Custom',
        custom: true,
        preview: toDataUrl(file, 'audio/ogg'),
      };
    })
    .filter(Boolean);
}

function rmQuiet(file) {
  try {
    if (fs.existsSync(file)) fs.unlinkSync(file);
  } catch {
    /* ignore */
  }
}

function rebuildPack(app) {
  const state = loadState(app);
  const dir = packDir(app);
  const assets = path.join(dir, 'assets');
  const itemTexDir = path.join(assets, 'minecraft', 'textures', 'item');
  const soundDir = path.join(assets, 'minecraft', 'sounds', 'item', 'totem');
  fs.mkdirSync(itemTexDir, { recursive: true });
  fs.mkdirSync(soundDir, { recursive: true });
  writePackMcmeta(dir);

  const texSrc = state.textureStored && path.join(totemRoot(app), state.textureStored);
  const destTex = path.join(itemTexDir, 'totem_of_undying.png');
  const fallbackTex = templatePath();
  const destMeta = `${destTex}.mcmeta`;
  if (hasTexture(app, state) && state.xTotem) {
    fs.copyFileSync(texSrc, destTex);
    fs.writeFileSync(destMeta, generateXTotem(state.xTotemAccent).mcmeta);
  } else if (hasTexture(app, state)) {
    fs.copyFileSync(texSrc, destTex);
    if (state.textureMeta) fs.writeFileSync(destMeta, state.textureMeta);
  } else if (hasSound(app, state) && fs.existsSync(fallbackTex)) {
    fs.copyFileSync(fallbackTex, destTex);
  } else {
    rmQuiet(destTex);
  }
  if (!(hasTexture(app, state) && (state.xTotem || state.textureMeta))) rmQuiet(destMeta);

  const sndSrc = state.soundStored && path.join(totemRoot(app), state.soundStored);
  const destSnd = path.join(soundDir, 'use_totem.ogg');
  const customSound = hasSound(app, state);
  if (customSound) {
    fs.copyFileSync(sndSrc, destSnd);
  } else {
    rmQuiet(destSnd);
  }
  rmQuiet(path.join(assets, 'minecraft', 'sounds', 'xclient', 'totem_pop.ogg'));
  writeSoundsJson(assets, customSound);
  touchReloadFlag(app);
  return state;
}

function repairStoredTexture(app) {
  const state = loadState(app);
  if (!hasTexture(app, state) || state.xTotem || state.textureMeta) return false;
  const file = path.join(totemRoot(app), state.textureStored);
  try {
    const buf = fs.readFileSync(file);
    if (!needsTotemFix(buf)) return false;
    fs.writeFileSync(file, toTotemItemPng(buf));
    return true;
  } catch {
    return false;
  }
}

function publicState(app) {
  if (repairStoredTexture(app)) rebuildPack(app);
  refreshXTotem(app);
  const state = loadState(app);
  const texAbs = state.textureStored && path.join(totemRoot(app), state.textureStored);
  const sndAbs = state.soundStored && path.join(totemRoot(app), state.soundStored);
  const customs = listCustomSounds(app, state);
  const active = packActive(app, state);
  return {
    ok: true,
    enabled: active,
    textureName: state.textureName || null,
    soundName: state.soundName || null,
    soundId: state.soundId || (sndAbs && fs.existsSync(sndAbs) ? 'custom' : null),
    texturePreview: texAbs && fs.existsSync(texAbs) ? toDataUrl(texAbs, 'image/png') : null,
    textureFrames: state.xTotem ? X_TOTEM_FRAMES : state.textureMeta ? state.textureFrames || 1 : 1,
    xTotem: Boolean(state.xTotem && hasTexture(app, state)),
    soundPreview: sndAbs && fs.existsSync(sndAbs) ? toDataUrl(sndAbs, 'audio/ogg') : null,
    customSaved: customs.length > 0,
    customName: customs[0]?.name || state.customName || null,
    sounds: [...listBuiltinSounds(), ...customs],
    packFolder: PACK_FOLDER,
    message: 'Custom totem',
  };
}

/** Where resource packs keep the totem texture (1.13+ name first, then pre-flattening). */
const PACK_TOTEM_PATHS = [
  /^(?:.*\/)?assets\/minecraft\/textures\/item\/totem_of_undying\.png$/i,
  /^(?:.*\/)?assets\/minecraft\/textures\/items\/totem\.png$/i,
  /^(?:.*\/)?assets\/minecraft\/textures\/items?\/totem[^/]*\.png$/i,
];

/** Pull the totem texture (and its animation .mcmeta) out of a resource pack .zip. */
function readPackTotem(zipPath) {
  if (fs.statSync(zipPath).isDirectory()) return readFolderPackTotem(zipPath);
  const AdmZip = require('adm-zip');
  const entries = new AdmZip(zipPath).getEntries().filter((e) => !e.isDirectory);
  for (const re of PACK_TOTEM_PATHS) {
    const png = entries.find((e) => re.test(e.entryName.replace(/\\/g, '/')));
    if (!png) continue;
    const metaEntry = entries.find((e) => e.entryName === `${png.entryName}.mcmeta`);
    return { png: png.getData(), meta: metaEntry ? metaEntry.getData().toString('utf8') : null };
  }
  return null;
}

/** Unzipped pack folder in resourcepacks/: same lookup as a .zip. */
function readFolderPackTotem(dir) {
  const candidates = [
    'assets/minecraft/textures/item/totem_of_undying.png',
    'assets/minecraft/textures/items/totem.png',
  ];
  for (const rel of candidates) {
    const file = path.join(dir, ...rel.split('/'));
    if (!fs.existsSync(file)) continue;
    const metaFile = `${file}.mcmeta`;
    return {
      png: fs.readFileSync(file),
      meta: fs.existsSync(metaFile) ? fs.readFileSync(metaFile, 'utf8') : null,
    };
  }
  return null;
}

/**
 * Every installed resource pack (game resourcepacks folder + launcher library) that carries a totem texture,
 * so the Totems page can offer them directly.
 */
function listPackTotems(app) {
  const dirs = [path.join(xclientDir(app), 'resourcepacks'), path.join(xclientDir(app), 'library-files')];
  const seen = new Set();
  const out = [];
  for (const dir of dirs) {
    let names = [];
    try {
      names = fs.readdirSync(dir);
    } catch {
      continue;
    }
    for (const name of names) {
      if (name === PACK_FOLDER) continue;
      const full = path.join(dir, name);
      let isDir = false;
      try {
        isDir = fs.statSync(full).isDirectory();
      } catch {
        continue;
      }
      // Turned-off packs are saved as .zip.disabled; their totems still count.
      if (!isDir && !/\.zip(\.disabled)?$/i.test(name)) continue;
      const key = name.replace(/\.disabled$/i, '').toLowerCase();
      if (seen.has(key)) continue;
      let found = null;
      try {
        found = readPackTotem(full);
      } catch {
        found = null;
      }
      if (!found) continue;
      seen.add(key);
      let frames = 1;
      try {
        const img = readPngRgba(found.png);
        if (found.meta && img.height > img.width && img.height % img.width === 0) frames = img.height / img.width;
      } catch {
        continue;
      }
      out.push({
        filePath: full,
        fileName: name,
        title: name.replace(/\.zip(\.disabled)?$/i, ''),
        preview: `data:image/png;base64,${found.png.toString('base64')}`,
        frames,
      });
    }
  }
  return { ok: true, packs: out.sort((a, b) => a.title.localeCompare(b.title)) };
}

function applyPackTexture(app, { filePath, title }) {
  let found;
  try {
    found = readPackTotem(filePath);
  } catch {
    return { ok: false, message: 'Could not open that resource pack.' };
  }
  if (!found) return { ok: false, message: 'That resource pack has no totem texture in it.' };
  const name = title ? title.replace(/.(zip|jar)$/i, '') : path.basename(filePath, path.extname(filePath));
  let png = found.png;
  let meta = null;
  let frames = 1;
  const img = readPngRgba(png);
  if (found.meta && img.height > img.width && img.height % img.width === 0) {
    // Animated strip: keep it as-is so the frames line up.
    meta = found.meta;
    frames = img.height / img.width;
  } else {
    png = toTotemItemPng(png);
  }
  fs.mkdirSync(totemRoot(app), { recursive: true });
  const stored = 'totem.png';
  fs.writeFileSync(path.join(totemRoot(app), stored), png);
  const state = loadState(app);
  state.enabled = true;
  state.textureStored = stored;
  state.textureName = name;
  state.xTotem = false;
  state.textureMeta = meta;
  state.textureFrames = frames;
  saveState(app, state);
  rebuildPack(app);
  enablePackInOptions(xclientDir(app), true);
  return {
    ...publicState(app),
    message: `Totem from pack · ${name}. Press F3+T in-game if Minecraft is already open.`,
  };
}

function applyTexture(app, { filePath, title } = {}) {
  if (!filePath || !fs.existsSync(filePath)) {
    return { ok: false, message: 'Pick a PNG or resource pack for the totem.' };
  }
  const ext = path.extname(filePath).toLowerCase();
  if (
    ext === '.zip' ||
    ext === '.jar' ||
    /\.zip\.disabled$/i.test(filePath) ||
    fs.statSync(filePath).isDirectory()
  ) {
    return applyPackTexture(app, { filePath, title });
  }
  if (ext !== '.png') {
    return { ok: false, message: 'Totem texture must be a PNG or a resource pack .zip.' };
  }
  fs.mkdirSync(totemRoot(app), { recursive: true });
  const stored = 'totem.png';
  let png;
  try {
    png = toTotemItemPng(fs.readFileSync(filePath));
  } catch (err) {
    return { ok: false, message: err instanceof Error ? err.message : 'Could not read that PNG as a totem.' };
  }
  fs.writeFileSync(path.join(totemRoot(app), stored), png);
  const state = loadState(app);
  state.enabled = true;
  state.textureStored = stored;
  state.textureName = title || path.basename(filePath);
  state.xTotem = false;
  state.textureMeta = null;
  state.textureFrames = 1;
  saveState(app, state);
  rebuildPack(app);
  enablePackInOptions(xclientDir(app), true);
  return {
    ...publicState(app),
    message: `Totem texture set · ${state.textureName}. Press F3+T in-game if Minecraft is already open.`,
  };
}

async function applyTextureFromUrl(app, { url, title } = {}) {
  const src = String(url || '').trim();
  if (!src) return { ok: false, message: 'No skin URL to copy.' };
  try {
    const res = await fetch(src);
    if (!res.ok) return { ok: false, message: `Could not download texture (${res.status}).` };
    const buf = Buffer.from(await res.arrayBuffer());
    if (buf.length < 64 || buf[0] !== 0x89 || buf[1] !== 0x50) {
      return { ok: false, message: 'That file is not a PNG.' };
    }
    fs.mkdirSync(totemRoot(app), { recursive: true });
    const stored = 'totem.png';
    let png;
    try {
      png = toTotemItemPng(buf);
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not turn that skin into a totem.' };
    }
    fs.writeFileSync(path.join(totemRoot(app), stored), png);
    const state = loadState(app);
    state.enabled = true;
    state.textureStored = stored;
    state.textureName = title || 'My skin';
    state.xTotem = false;
    state.textureMeta = null;
    state.textureFrames = 1;
    saveState(app, state);
    rebuildPack(app);
    enablePackInOptions(xclientDir(app), true);
    return {
      ...publicState(app),
      message: `Totem uses ${state.textureName}. Press F3+T in-game if Minecraft is already open.`,
    };
  } catch (err) {
    return { ok: false, message: err instanceof Error ? err.message : 'Could not copy skin to totem' };
  }
}

function commitActiveSound(app, { soundId, soundName, soundStored }) {
  const state = loadState(app);
  state.soundStored = soundStored || ACTIVE_SOUND;
  state.soundName = soundName;
  state.soundId = soundId;
  state.enabled = packActive(app, { ...state, soundStored: state.soundStored });
  saveState(app, state);
  rebuildPack(app);
  enablePackInOptions(xclientDir(app), true);
  return {
    ...publicState(app),
    message: `Totem pop sound set · ${state.soundName}. Press F3+T in-game if Minecraft is already open.`,
  };
}

function encodeActiveSound(src, dest) {
  const converted = convertToOgg(src, dest, { start: 0, duration: CLIP_SEC });
  if (converted.ok) return converted;
  try {
    atomicCopy(src, dest);
    if (fs.existsSync(dest) && fs.statSync(dest).size >= 64) return { ok: true };
  } catch {
    /* ignore */
  }
  return converted;
}

function applyLibrarySound(app, id) {
  const state = loadState(app);
  const entry = (state.customSounds || []).find((s) => s && s.id === id);
  if (!entry) return { ok: false, needsPick: true, message: 'Pick a custom sound to save.' };
  const src = path.join(totemRoot(app), entry.stored);
  if (!fs.existsSync(src)) return { ok: false, needsPick: true, message: 'That saved sound is missing. Add it again.' };
  const dest = path.join(totemRoot(app), ACTIVE_SOUND);
  const encoded = encodeActiveSound(src, dest);
  if (!encoded.ok) return encoded;
  return commitActiveSound(app, {
    soundId: entry.id,
    soundName: entry.name || 'Custom',
    soundStored: ACTIVE_SOUND,
  });
}

function probeSound(_app, { filePath } = {}) {
  if (!filePath || !fs.existsSync(filePath)) {
    return { ok: false, message: 'Pick an MP3, WAV, or OGG.' };
  }
  if (!findFfmpeg()) {
    const ext = path.extname(filePath).toLowerCase();
    if (ext !== '.ogg') return { ok: false, message: 'Could not convert that sound.' };
  }
  const duration = probeDuration(filePath);
  const needsClip = duration != null && duration > CLIP_SEC;
  return {
    ok: true,
    duration,
    needsClip,
    clipSeconds: CLIP_SEC,
    message: needsClip ? `This file is ${duration.toFixed(1)}s. Pick a ${CLIP_SEC}s clip.` : 'Ready',
  };
}

function previewClip(app, { filePath, clipStart } = {}) {
  if (!filePath || !fs.existsSync(filePath)) {
    return { ok: false, message: 'Pick a sound first.' };
  }
  fs.mkdirSync(totemRoot(app), { recursive: true });
  const tmp = path.join(totemRoot(app), 'preview-clip.ogg');
  const converted = convertToOgg(filePath, tmp, { start: Number(clipStart) || 0, duration: CLIP_SEC });
  if (!converted.ok) return converted;
  return { ok: true, preview: toDataUrl(tmp, 'audio/ogg'), message: 'Clip preview' };
}

function loadAudioFile(_app, { filePath } = {}) {
  if (!filePath || !fs.existsSync(filePath)) {
    return { ok: false, message: 'Pick a sound first.' };
  }
  try {
    const ext = path.extname(filePath).toLowerCase();
    const mime =
      ext === '.wav' ? 'audio/wav' : ext === '.ogg' ? 'audio/ogg' : ext === '.m4a' ? 'audio/mp4' : 'audio/mpeg';
    const buf = fs.readFileSync(filePath);
    if (buf.length > 48 * 1024 * 1024) {
      return { ok: false, message: 'That file is too large to preview. Try a shorter MP3.' };
    }
    return { ok: true, mime, data: buf.toString('base64') };
  } catch (err) {
    return { ok: false, message: err instanceof Error ? err.message : 'Could not read that sound' };
  }
}

function storeCustomSound(app, srcPath, { clipStart } = {}) {
  fs.mkdirSync(customsDir(app), { recursive: true });
  const id = `c_${Date.now().toString(36)}`;
  const stored = path.join('customs', `${id}.ogg`);
  const dest = path.join(totemRoot(app), stored);
  const ext = path.extname(srcPath).toLowerCase();
  if (!['.ogg', '.wav', '.mp3', '.flac', '.m4a'].includes(ext)) {
    return { ok: false, message: 'Use an MP3, WAV, or OGG sound.' };
  }
  const converted = convertToOgg(srcPath, dest, {
    start: Math.max(0, Number(clipStart) || 0),
    duration: CLIP_SEC,
  });
  if (!converted.ok) return converted;
  return { ok: true, id, stored };
}

function applySound(app, { filePath, title, builtin, clipStart } = {}) {
  fs.mkdirSync(totemRoot(app), { recursive: true });

  if (builtin === 'vanilla' || builtin === '') {
    return clearSound(app);
  }

  if (builtin && builtin !== 'custom') {
    const found = builtinFile(String(builtin));
    if (found) {
      const dest = path.join(totemRoot(app), ACTIVE_SOUND);
      const encoded = encodeActiveSound(found.file, dest);
      if (!encoded.ok) return encoded;
      return commitActiveSound(app, { soundId: found.id, soundName: found.name, soundStored: ACTIVE_SOUND });
    }
    return applyLibrarySound(app, String(builtin));
  }

  if (builtin === 'custom' && !filePath) {
    const state = loadState(app);
    const last = [...(state.customSounds || [])].reverse()[0];
    if (last) return applyLibrarySound(app, last.id);
    return { ok: false, needsPick: true, message: 'Pick a custom sound to save.' };
  }

  if (!filePath || !fs.existsSync(filePath)) {
    return { ok: false, needsPick: true, message: 'Pick an MP3, WAV, or OGG.' };
  }

  const duration = probeDuration(filePath);
  const wantsClip = duration == null || duration > CLIP_SEC + 0.05;
  if (wantsClip && (clipStart == null || clipStart === '')) {
    return {
      ok: true,
      needsClip: true,
      duration,
      clipSeconds: CLIP_SEC,
      clipFile: filePath,
      clipName: title || path.basename(filePath),
      message: `Pick a ${CLIP_SEC}s clip, then add it.`,
    };
  }

  const maxStart = duration != null ? Math.max(0, duration - CLIP_SEC) : 1e9;
  const start = Math.min(Math.max(0, Number(clipStart) || 0), maxStart);
  const storedCustom = storeCustomSound(app, filePath, { clipStart: start });
  if (!storedCustom.ok) return storedCustom;

  const state = loadState(app);
  const soundName = title || path.basename(filePath);
  state.customSounds = [...(state.customSounds || []), { id: storedCustom.id, name: soundName, stored: storedCustom.stored }];
  state.customStored = storedCustom.stored;
  state.customName = soundName;
  saveState(app, state);
  atomicCopy(path.join(totemRoot(app), storedCustom.stored), path.join(totemRoot(app), ACTIVE_SOUND));
  return commitActiveSound(app, {
    soundId: storedCustom.id,
    soundName,
    soundStored: ACTIVE_SOUND,
  });
}

function dropCustomSound(app, state, id) {
  const entry = (state.customSounds || []).find((s) => s && s.id === id);
  if (!entry) return null;
  state.customSounds = (state.customSounds || []).filter((s) => s && s.id !== id);
  try {
    const file = path.join(totemRoot(app), entry.stored);
    if (fs.existsSync(file)) fs.unlinkSync(file);
  } catch {
    /* ignore */
  }
  if (state.customStored === entry.stored) state.customStored = null;
  if (state.customName === entry.name) state.customName = null;
  return entry;
}

function clearSound(app, { forget } = {}) {
  const state = loadState(app);
  const activeId = state.soundId;
  const removed = forget && activeId ? dropCustomSound(app, state, activeId) : null;
  state.soundStored = null;
  state.soundName = null;
  state.soundId = null;
  state.enabled = packActive(app, state);
  saveState(app, state);
  rebuildPack(app);
  if (!state.enabled) enablePackInOptions(xclientDir(app), false);
  return {
    ...publicState(app),
    message: removed ? `Removed pop sound · ${removed.name || 'Custom'}.` : 'Totem pop sound reset to vanilla.',
  };
}

/** Generate the X Client totem in the launcher's current accent colour and enable it. */
function applyXTotem(app) {
  const accent = loadAppearance(app).accentColor;
  const { png } = generateXTotem(accent);
  fs.mkdirSync(totemRoot(app), { recursive: true });
  const stored = 'totem.png';
  fs.writeFileSync(path.join(totemRoot(app), stored), png);
  const state = loadState(app);
  state.enabled = true;
  state.textureStored = stored;
  state.textureName = X_TOTEM_NAME;
  state.xTotem = true;
  state.textureMeta = null;
  state.textureFrames = 1;
  state.xTotemAccent = accent;
  state.xTotemVersion = X_TOTEM_VERSION;
  saveState(app, state);
  rebuildPack(app);
  enablePackInOptions(xclientDir(app), true);
  return {
    ...publicState(app),
    message: 'X Client totem on. Press F3+T in-game if Minecraft is already open.',
  };
}

/**
 * Re-bake the X totem when the accent changes or its artwork was updated.
 * No-op when it isn't the active texture.
 */
function refreshXTotem(app) {
  const state = loadState(app);
  if (!state.xTotem || !hasTexture(app, state)) return false;
  const accent = loadAppearance(app).accentColor;
  if (accent === state.xTotemAccent && state.xTotemVersion === X_TOTEM_VERSION) return false;
  fs.writeFileSync(path.join(totemRoot(app), state.textureStored), generateXTotem(accent).png);
  state.xTotemAccent = accent;
  state.xTotemVersion = X_TOTEM_VERSION;
  saveState(app, state);
  rebuildPack(app);
  return true;
}

/** Remove the custom totem skin only; the pop sound (and saved sounds) stay. */
function clearTotem(app) {
  const state = loadState(app);
  try {
    const file = state.textureStored && path.join(totemRoot(app), state.textureStored);
    if (file && fs.existsSync(file)) fs.unlinkSync(file);
  } catch {
    /* ignore */
  }
  state.textureStored = null;
  state.textureName = null;
  state.xTotem = false;
  state.textureMeta = null;
  state.textureFrames = 1;
  state.xTotemAccent = null;
  state.xTotemVersion = null;
  state.enabled = packActive(app, state);
  saveState(app, state);
  rebuildPack(app);
  if (!state.enabled) enablePackInOptions(xclientDir(app), false);
  const message = hasSound(app, state) ? 'Totem skin reset to vanilla. Your pop sound is still on.' : 'Totem skin reset to vanilla.';
  return { ...publicState(app), message };
}

function ensureTotemPack(app, gameDir) {
  repairStoredTexture(app);
  refreshXTotem(app);
  const state = loadState(app);
  if (state.soundId === 'oof') {
    const found = builtinFile('oof');
    if (found) encodeActiveSound(found.file, path.join(totemRoot(app), ACTIVE_SOUND));
  }
  if (!packActive(app, state)) {
    enablePackInOptions(gameDir || xclientDir(app), false);
    return { ok: true, enabled: false };
  }
  rebuildPack(app);
  enablePackInOptions(gameDir || xclientDir(app), true);
  return { ok: true, enabled: true };
}

function safePngStem(name) {
  const stem = String(name || 'totem')
    .replace(/\.png$/i, '')
    .replace(/[<>:"/\\|?*\u0000-\u001f]+/g, ' ')
    .trim();
  return (stem.slice(0, 80) || 'totem').replace(/\s+/g, ' ');
}

async function exportTexture(app) {
  const state = loadState(app);
  if (!hasTexture(app, state)) {
    return { ok: false, message: 'Set a totem skin before exporting.' };
  }
  const src = path.join(totemRoot(app), state.textureStored);
  const { dialog, BrowserWindow } = require('electron');
  const win = BrowserWindow.getFocusedWindow();
  const result = await dialog.showSaveDialog(win || undefined, {
    title: 'Export totem skin',
    defaultPath: path.join(app.getPath('documents'), `${safePngStem(state.textureName)}.png`),
    filters: [{ name: 'PNG image', extensions: ['png'] }],
  });
  if (result.canceled || !result.filePath) {
    return { ok: true, cancelled: true, message: 'Export cancelled' };
  }
  const dest = /\.png$/i.test(result.filePath) ? result.filePath : `${result.filePath}.png`;
  fs.copyFileSync(src, dest);
  return {
    ...publicState(app),
    message: `Exported totem skin · ${path.basename(dest)}`,
  };
}

module.exports = {
  PACK_FOLDER,
  getTotem: publicState,
  listBuiltinSounds,
  applyTexture,
  listPackTotems,
  applyTextureFromUrl,
  applyXTotem,
  refreshXTotem,
  exportTexture,
  applySound,
  probeSound,
  previewClip,
  loadAudioFile,
  clearSound,
  clearTotem,
  ensureTotemPack,
};
