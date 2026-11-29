const fs = require('fs');
const os = require('os');
const path = require('path');
const { spawn, spawnSync } = require('child_process');

const PACK_FOLDER = 'X-Client-Discs';
const PACK_ENTRY = `file/${PACK_FOLDER}`;
// The parity harness (rust/parity) sends fixed hosts to a local fake server.
const via = (url) => (process.env.XCLIENT_HOST_PROXY ? url.replace(/^https:\/\//, `${process.env.XCLIENT_HOST_PROXY}/`) : url);

const DISCS = [
  { id: '13', name: '13', artist: 'C418', color: '#c9b037' },
  { id: 'cat', name: 'Cat', artist: 'C418', color: '#3d9a4a' },
  { id: 'blocks', name: 'Blocks', artist: 'C418', color: '#d97706' },
  { id: 'chirp', name: 'Chirp', artist: 'C418', color: '#c0392b' },
  { id: 'far', name: 'Far', artist: 'C418', color: '#7cb342' },
  { id: 'mall', name: 'Mall', artist: 'C418', color: '#8e44ad' },
  { id: 'mellohi', name: 'Mellohi', artist: 'C418', color: '#d48bb8' },
  { id: 'stal', name: 'Stal', artist: 'C418', color: '#3a3a3a' },
  { id: 'strad', name: 'Strad', artist: 'C418', color: '#ece6d8' },
  { id: 'ward', name: 'Ward', artist: 'C418', color: '#2e7d32' },
  { id: '11', name: '11', artist: 'C418', color: '#1a1a1a' },
  { id: 'wait', name: 'Wait', artist: 'C418', color: '#3d6bb3' },
  { id: 'otherside', name: 'Otherside', artist: 'Lena Raine', color: '#1abc9c' },
  { id: '5', name: '5', artist: 'Samuel Åberg', color: '#c8c0b0' },
  { id: 'pigstep', name: 'Pigstep', artist: 'Lena Raine', color: '#d4a017' },
  { id: 'relic', name: 'Relic', artist: 'Aaron Cherof', color: '#b87333' },
  { id: 'creator', name: 'Creator', artist: 'Lena Raine', color: '#e8d5a3' },
  { id: 'creator_music_box', name: 'Creator (Music Box)', artist: 'Lena Raine', color: '#f0e6c8' },
  { id: 'precipice', name: 'Precipice', artist: 'Aaron Cherof', color: '#c45c26' },
  { id: 'tears', name: 'Tears', artist: 'Aaron Cherof', color: '#5dade2' },
  { id: 'lava_chicken', name: 'Lava Chicken', artist: 'Hyper Potions', color: '#e74c3c' },
  { id: 'bounce', name: 'Bounce', artist: 'Amos Roddy', color: '#e91e8c' },
];

const AUDIO_EXTS = new Set(['.mp3', '.ogg', '.wav', '.m4a', '.flac', '.aac', '.opus', '.webm']);
const ENCODE_REV = 2;
const DEFAULT_VOLUME = 100;
const MAX_VOLUME = 200;
const PACK_MAX_FORMAT = 200;
const FALLBACK_SONG_SECONDS = 3600;

const LANG_CODES = [
  'en_us',
  'en_gb',
  'en_ca',
  'en_au',
  'de_de',
  'es_es',
  'es_mx',
  'fr_fr',
  'fr_ca',
  'it_it',
  'ja_jp',
  'ko_kr',
  'pt_br',
  'pt_pt',
  'ru_ru',
  'zh_cn',
  'zh_tw',
  'nl_nl',
  'pl_pl',
  'sv_se',
  'tr_tr',
  'uk_ua',
  'cs_cz',
  'hu_hu',
  'fi_fi',
  'da_dk',
  'nb_no',
];

let jukeboxMetaCache = null;
let iconCache = null;

function discSpec(id) {
  return DISCS.find((d) => d.id === id) || null;
}

function xclientDir(app) {
  return path.join(app.getPath('appData'), '.xclient');
}

function discsRoot(app) {
  return path.join(xclientDir(app), 'discs');
}

function tracksDir(app) {
  return path.join(discsRoot(app), 'tracks');
}

function packDir(app) {
  return path.join(xclientDir(app), 'resourcepacks', PACK_FOLDER);
}

function statePath(app) {
  return path.join(discsRoot(app), 'discs.json');
}

function toolsDir(app) {
  return path.join(xclientDir(app), 'tools');
}

function trackFile(app, id) {
  return path.join(tracksDir(app), `${id}.ogg`);
}

function defaultState() {
  return { replacements: {}, playback: {}, volume: {}, encodeRev: 0 };
}

function loadState(app) {
  try {
    const raw = JSON.parse(fs.readFileSync(statePath(app), 'utf8'));
    const replacements = raw?.replacements && typeof raw.replacements === 'object' ? raw.replacements : {};
    const playback = raw?.playback && typeof raw.playback === 'object' ? raw.playback : {};
    const volume = raw?.volume && typeof raw.volume === 'object' ? raw.volume : {};
    return { replacements, playback, volume, encodeRev: Number(raw?.encodeRev) || 0 };
  } catch {
    return defaultState();
  }
}

function playbackOf(state, id) {
  return state?.playback?.[id] === 'ears' ? 'ears' : 'jukebox';
}

function volumeOf(state, id) {
  const n = Number(state?.volume?.[id]);
  if (!Number.isFinite(n)) return DEFAULT_VOLUME;
  return Math.min(MAX_VOLUME, Math.max(0, Math.round(n)));
}

function sourceDir(app) {
  return path.join(discsRoot(app), 'sources');
}

function earsFile(app, id) {
  return path.join(tracksDir(app), `${id}.ears.ogg`);
}

function findSource(app, id) {
  const dir = sourceDir(app);
  if (!fs.existsSync(dir)) return null;
  try {
    const found = fs.readdirSync(dir).find((name) => name === id || name.startsWith(`${id}.`));
    if (!found) return null;
    const file = path.join(dir, found);
    return fs.existsSync(file) ? file : null;
  } catch {
    return null;
  }
}

function saveSource(app, id, srcPath) {
  fs.mkdirSync(sourceDir(app), { recursive: true });
  try {
    for (const name of fs.readdirSync(sourceDir(app))) {
      if (name === id || name.startsWith(`${id}.`)) rmQuiet(path.join(sourceDir(app), name));
    }
  } catch {
    /* ignore */
  }
  const ext = path.extname(srcPath) || '.bin';
  const dest = path.join(sourceDir(app), `${id}${ext}`);
  fs.copyFileSync(srcPath, dest);
  return dest;
}

function clearSource(app, id) {
  const dir = sourceDir(app);
  if (!fs.existsSync(dir)) return;
  try {
    for (const name of fs.readdirSync(dir)) {
      if (name === id || name.startsWith(`${id}.`)) rmQuiet(path.join(dir, name));
    }
  } catch {
    /* ignore */
  }
}

function saveState(app, state) {
  fs.mkdirSync(discsRoot(app), { recursive: true });
  fs.writeFileSync(statePath(app), JSON.stringify(state, null, 2), 'utf8');
}

function toDataUrl(file, mime) {
  const buf = fs.readFileSync(file);
  return `data:${mime};base64,${buf.toString('base64')}`;
}

function rmQuiet(file) {
  try {
    if (fs.existsSync(file)) fs.unlinkSync(file);
  } catch {
    /* ignore */
  }
}

function ffmpegStaticPath() {
  try {
    let bin = require('ffmpeg-static');
    if (!bin || typeof bin !== 'string') return null;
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

function runCmd(cmd, args, { timeoutMs = 180000 } = {}) {
  return new Promise((resolve) => {
    let settled = false;
    let child;
    try {
      child = spawn(cmd, args, { windowsHide: true });
    } catch (err) {
      // spawn throws (rather than emitting 'error') for a file that isn't a program, e.g. a
      // corrupt yt-dlp.exe; report it like any other failed run.
      resolve({ ok: false, status: -1, stdout: '', stderr: err instanceof Error ? err.message : String(err) });
      return;
    }
    let stdout = '';
    let stderr = '';
    const finish = (result) => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      resolve(result);
    };
    const timer = setTimeout(() => {
      try {
        child.kill();
      } catch {
        /* ignore */
      }
      finish({ ok: false, status: -1, stdout, stderr: `${stderr}\nTimed out`.trim() });
    }, timeoutMs);
    child.stdout?.on('data', (d) => {
      stdout += d.toString();
      if (stdout.length > 80000) stdout = stdout.slice(-40000);
    });
    child.stderr?.on('data', (d) => {
      stderr += d.toString();
      if (stderr.length > 80000) stderr = stderr.slice(-40000);
    });
    child.on('error', (err) => {
      finish({ ok: false, status: -1, stdout, stderr: err.message });
    });
    child.on('close', (code) => {
      finish({ ok: code === 0, status: code, stdout, stderr });
    });
  });
}

function cleanDisplayName(raw) {
  let s = String(raw || '').replace(/\.[a-z0-9]{2,5}$/i, '');
  s = s.replace(/[<>:"/\\|?*\u0000-\u001f]+/g, ' ').replace(/\s+/g, ' ').trim();
  if (s.length > 80) s = `${s.slice(0, 77).trim()}...`;
  return s;
}

function fileDisplayName(filePath, fallback) {
  const base = path.basename(String(filePath || fallback || 'Custom'));
  return cleanDisplayName(base) || 'Custom';
}

function channelsFor(playback) {
  return playback === 'ears' ? 2 : 1;
}

function clockToSeconds(h, m, s) {
  const sec = Number(h) * 3600 + Number(m) * 60 + Number(s);
  return Number.isFinite(sec) && sec > 0.25 ? sec : null;
}

function parseFfmpegDuration(text) {
  const raw = String(text || '');
  const header = [...raw.matchAll(/Duration:\s*(\d+):(\d+):(\d+(?:\.\d+)?)/g)];
  for (const m of header) {
    const sec = clockToSeconds(m[1], m[2], m[3]);
    if (sec) return sec;
  }
  const times = [...raw.matchAll(/\btime=\s*(\d+):(\d+):(\d+(?:\.\d+)?)/g)];
  const last = times[times.length - 1];
  return last ? clockToSeconds(last[1], last[2], last[3]) : null;
}

function estimateDuration(srcPath) {
  try {
    const size = fs.statSync(srcPath).size;
    if (size < 64) return null;
    // q8 vorbis / typical imported mp3 ~ 80 kbps after convert
    const sec = (size * 8) / 80000;
    return Number.isFinite(sec) && sec > 1 ? sec : null;
  } catch {
    return null;
  }
}

function probeDuration(srcPath) {
  const ffmpeg = findFfmpeg();
  if (!srcPath || !fs.existsSync(srcPath)) return null;
  if (ffmpeg) {
    try {
      const info = spawnSync(ffmpeg, ['-i', srcPath], {
        windowsHide: true,
        timeout: 20000,
        encoding: 'utf8',
      });
      const fromHeader = parseFfmpegDuration(`${info.stderr || ''}\n${info.stdout || ''}`);
      if (fromHeader) return fromHeader;
      const nullOut = process.platform === 'win32' ? 'NUL' : '/dev/null';
      const decoded = spawnSync(ffmpeg, ['-i', srcPath, '-vn', '-f', 'null', nullOut], {
        windowsHide: true,
        timeout: 180000,
        encoding: 'utf8',
      });
      const fromDecode = parseFfmpegDuration(`${decoded.stderr || ''}\n${decoded.stdout || ''}`);
      if (fromDecode) return fromDecode;
    } catch {
      /* fall through */
    }
  }
  return estimateDuration(srcPath);
}

function songDurationOf(app, state, id, file) {
  const stored = Number(state?.replacements?.[id]?.duration);
  if (Number.isFinite(stored) && stored > 1) return stored;
  return probeDuration(file) || probeDuration(findSource(app, id)) || FALLBACK_SONG_SECONDS;
}

function probeChannels(srcPath) {
  const ffmpeg = findFfmpeg();
  if (!ffmpeg || !srcPath || !fs.existsSync(srcPath)) return null;
  try {
    const r = spawnSync(ffmpeg, ['-i', srcPath], {
      windowsHide: true,
      timeout: 20000,
      encoding: 'utf8',
    });
    const text = `${r.stderr || ''}\n${r.stdout || ''}`;
    if (/\bmono\b/i.test(text)) return 1;
    if (/\bstereo\b/i.test(text) || /\b2\s*channels?\b/i.test(text)) return 2;
    return null;
  } catch {
    return null;
  }
}

function audioFilter(playback) {
  const limit = 'alimiter=limit=0.89:attack=5:release=50:level=0';
  if (playback === 'ears') {
    return `aformat=sample_fmts=fltp,${limit}`;
  }
  return `aformat=sample_fmts=fltp:channel_layouts=stereo,pan=mono|c0=0.5*FL+0.5*FR,${limit}`;
}

async function convertToOgg(srcPath, destPath, { playback = 'jukebox' } = {}) {
  const ffmpeg = findFfmpeg();
  if (!ffmpeg) return { ok: false, message: 'Could not convert that sound because ffmpeg is missing.' };
  try {
    fs.mkdirSync(path.dirname(destPath), { recursive: true });
    const tmp = `${destPath}.converting.ogg`;
    rmQuiet(tmp);
    const result = await runCmd(
      ffmpeg,
      [
        '-y',
        '-i',
        srcPath,
        '-vn',
        '-filter:a',
        audioFilter(playback),
        '-ar',
        '48000',
        '-c:a',
        'libvorbis',
        '-q:a',
        '8',
        tmp,
      ],
      { timeoutMs: 180000 },
    );
    if (!result.ok || !fs.existsSync(tmp) || fs.statSync(tmp).size < 64) {
      rmQuiet(tmp);
      return { ok: false, message: 'Could not convert that audio to OGG.' };
    }
    rmQuiet(destPath);
    fs.renameSync(tmp, destPath);
    const duration =
      parseFfmpegDuration(result.stderr) || probeDuration(destPath) || probeDuration(srcPath) || null;
    return { ok: true, duration };
  } catch (err) {
    return { ok: false, message: err instanceof Error ? err.message : 'Sound conversion failed' };
  }
}

function writePackMcmeta(dir) {
  const meta = {
    pack: {
      pack_format: 64,
      min_format: 15,
      max_format: PACK_MAX_FORMAT,
      supported_formats: { min_inclusive: 15, max_inclusive: PACK_MAX_FORMAT },
      description: 'X Client custom music discs',
    },
  };
  fs.writeFileSync(path.join(dir, 'pack.mcmeta'), JSON.stringify(meta, null, 2), 'utf8');
}

function writeSoundsJson(assetsRoot, items) {
  const soundsDir = path.join(assetsRoot, 'minecraft');
  fs.mkdirSync(soundsDir, { recursive: true });
  const soundsFile = path.join(soundsDir, 'sounds.json');
  if (!items.length) {
    rmQuiet(soundsFile);
    return;
  }
  const json = {};
  for (const item of items) {
    const sound = { name: `records/${item.id}`, stream: true, volume: item.volume ?? 1 };
    if (item.playback !== 'ears') sound.attenuation_distance = 64;
    json[`music_disc.${item.id}`] = {
      replace: true,
      sounds: [sound],
    };
  }
  fs.writeFileSync(soundsFile, JSON.stringify(json, null, 2), 'utf8');
}

function writeLangFiles(assetsRoot, items) {
  const langDir = path.join(assetsRoot, 'minecraft', 'lang');
  const named = items.filter((item) => item.displayName);
  if (!named.length) {
    try {
      if (fs.existsSync(langDir)) fs.rmSync(langDir, { recursive: true, force: true });
    } catch {
      /* ignore */
    }
    return;
  }
  fs.mkdirSync(langDir, { recursive: true });
  const json = {};
  for (const item of named) {
    const name = item.displayName;
    json[`item.minecraft.music_disc_${item.id}`] = name;
    json[`item.minecraft.music_disc_${item.id}.desc`] = name;
    json[`jukebox_song.minecraft.${item.id}`] = name;
  }
  const text = JSON.stringify(json, null, 2);
  for (const code of LANG_CODES) {
    fs.writeFileSync(path.join(langDir, `${code}.json`), text, 'utf8');
  }
}

function jukeboxMeta(app, id) {
  if (!jukeboxMetaCache) {
    jukeboxMetaCache = {};
    const jar = findClientJar(app);
    if (jar) {
      try {
        const Zip = require('adm-zip');
        const zip = new Zip(jar);
        for (const spec of DISCS) {
          const entry = zip.getEntry(`data/minecraft/jukebox_song/${spec.id}.json`);
          if (!entry) continue;
          const raw = zip.readAsText(entry);
          const parsed = JSON.parse(raw);
          jukeboxMetaCache[spec.id] = {
            comparator_output: Number(parsed.comparator_output) || 1,
            length_in_seconds: Number(parsed.length_in_seconds) || 180,
          };
        }
      } catch {
        /* defaults below */
      }
    }
  }
  return jukeboxMetaCache[id] || { comparator_output: 1, length_in_seconds: 180 };
}

function datapackDir(app) {
  return path.join(discsRoot(app), 'datapack');
}

function writeDatapack(app, items) {
  const dir = datapackDir(app);
  const custom = items.filter((item) => item.custom && item.file);
  try {
    if (fs.existsSync(dir)) fs.rmSync(dir, { recursive: true, force: true });
  } catch {
    /* ignore */
  }
  if (!custom.length) return null;
  const songDir = path.join(dir, 'data', 'minecraft', 'jukebox_song');
  fs.mkdirSync(songDir, { recursive: true });
  const meta = {
    pack: {
      pack_format: 48,
      min_format: 15,
      max_format: PACK_MAX_FORMAT,
      supported_formats: { min_inclusive: 15, max_inclusive: PACK_MAX_FORMAT },
      description: 'X Client custom disc names and lengths',
    },
  };
  fs.writeFileSync(path.join(dir, 'pack.mcmeta'), JSON.stringify(meta, null, 2), 'utf8');
  for (const item of custom) {
    const vanilla = jukeboxMeta(app, item.id);
    const duration = Math.max(1, Number(item.duration) || FALLBACK_SONG_SECONDS);
    const song = {
      comparator_output: vanilla.comparator_output,
      description: item.displayName
        ? { text: item.displayName }
        : { translate: `jukebox_song.minecraft.${item.id}` },
      length_in_seconds: Math.round((duration + 0.6) * 10) / 10,
      sound_event: `minecraft:music_disc.${item.id}`,
    };
    fs.writeFileSync(path.join(songDir, `${item.id}.json`), JSON.stringify(song, null, 2), 'utf8');
  }
  return dir;
}

function installWorldDatapacks(app, srcDir) {
  const saves = path.join(xclientDir(app), 'saves');
  const folder = 'X-Client-Discs';
  let worlds = [];
  try {
    worlds = fs.readdirSync(saves, { withFileTypes: true }).filter((e) => e.isDirectory()).map((e) => e.name);
  } catch {
    worlds = [];
  }
  for (const world of worlds) {
    const dest = path.join(saves, world, 'datapacks', folder);
    try {
      if (fs.existsSync(dest)) fs.rmSync(dest, { recursive: true, force: true });
    } catch {
      /* ignore */
    }
    if (!srcDir) continue;
    try {
      fs.mkdirSync(path.dirname(dest), { recursive: true });
      fs.cpSync(srcDir, dest, { recursive: true });
    } catch {
      /* ignore */
    }
  }
}

function touchReloadFlag(app) {
  try {
    fs.writeFileSync(
      path.join(xclientDir(app), 'totem-reload.json'),
      JSON.stringify({ updatedAt: Date.now(), reason: 'discs' }),
      'utf8',
    );
  } catch {
    /* ignore */
  }
}

function upsertResourcePacksLine(text, enable) {
  return require('./resourcePacks.cjs').setPackSelected(text, PACK_ENTRY, enable);
}

function stripIncompatible(text) {
  const re = /^incompatibleResourcePacks:(.*)$/m;
  const m = text.match(re);
  if (!m) return text;
  try {
    const parsed = JSON.parse(m[1]);
    if (!Array.isArray(parsed)) return text;
    const next = parsed.filter((x) => String(x) !== PACK_ENTRY);
    // A function, so `$&` or `$1` in a pack name is not read as a replacement pattern.
    return text.replace(re, () => `incompatibleResourcePacks:${JSON.stringify(next)}`);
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

function activeReplacements(app, state) {
  const out = [];
  for (const spec of DISCS) {
    const entry = state.replacements?.[spec.id];
    if (!entry) continue;
    const file = trackFile(app, spec.id);
    if (!fs.existsSync(file) || fs.statSync(file).size < 64) continue;
    out.push({
      id: spec.id,
      name: entry.name || 'Custom',
      source: entry.source === 'youtube' ? 'youtube' : 'file',
      url: entry.url || null,
      playback: playbackOf(state, spec.id),
      file,
    });
  }
  return out;
}

function packItems(app, state) {
  const items = [];
  for (const spec of DISCS) {
    const playback = playbackOf(state, spec.id);
    const volume = volumeOf(state, spec.id) / 100;
    const custom = trackFile(app, spec.id);
    if (state.replacements?.[spec.id] && fs.existsSync(custom) && fs.statSync(custom).size >= 64) {
      const label = cleanDisplayName(state.replacements[spec.id].name || '');
      items.push({
        id: spec.id,
        file: custom,
        playback,
        volume,
        custom: true,
        duration: songDurationOf(app, state, spec.id, custom),
        displayName: label && label !== 'YouTube' && label !== 'Custom' ? label : null,
      });
      continue;
    }
    if (playback === 'ears') {
      const ears = earsFile(app, spec.id);
      if (fs.existsSync(ears) && fs.statSync(ears).size >= 64) {
        items.push({ id: spec.id, file: ears, playback: 'ears', volume });
        continue;
      }
    }
    if (volumeOf(state, spec.id) !== DEFAULT_VOLUME) {
      items.push({ id: spec.id, file: null, playback, volume });
    }
  }
  return items;
}

function rebuildPack(app) {
  const state = loadState(app);
  const items = packItems(app, state);
  const dir = packDir(app);
  if (!items.length) {
    try {
      if (fs.existsSync(dir)) fs.rmSync(dir, { recursive: true, force: true });
    } catch {
      /* ignore */
    }
    writeDatapack(app, []);
    installWorldDatapacks(app, null);
    touchReloadFlag(app);
    return { enabled: false, count: 0 };
  }
  const recordsDir = path.join(dir, 'assets', 'minecraft', 'sounds', 'records');
  fs.mkdirSync(recordsDir, { recursive: true });
  writePackMcmeta(dir);
  const keep = new Set(items.filter((a) => a.file).map((a) => `${a.id}.ogg`));
  try {
    for (const name of fs.readdirSync(recordsDir)) {
      if (!keep.has(name)) rmQuiet(path.join(recordsDir, name));
    }
  } catch {
    /* ignore */
  }
  for (const item of items) {
    if (!item.file) continue;
    fs.copyFileSync(item.file, path.join(recordsDir, `${item.id}.ogg`));
  }
  writeSoundsJson(path.join(dir, 'assets'), items);
  writeLangFiles(path.join(dir, 'assets'), items);
  persistSongDurations(app, items);
  installWorldDatapacks(app, writeDatapack(app, items));
  touchReloadFlag(app);
  return { enabled: true, count: items.length };
}

function persistSongDurations(app, items) {
  const state = loadState(app);
  let changed = false;
  for (const item of items) {
    if (!item.custom || !(item.duration > 1)) continue;
    const entry = state.replacements?.[item.id];
    if (!entry) continue;
    if (Number(entry.duration) !== item.duration) {
      state.replacements[item.id] = { ...entry, duration: item.duration };
      changed = true;
    }
  }
  if (changed) saveState(app, state);
}

function findVanillaRecord(app, id) {
  const assets = path.join(xclientDir(app), 'assets');
  const indexes = path.join(assets, 'indexes');
  const key = `minecraft/sounds/records/${id}.ogg`;
  if (!fs.existsSync(indexes)) return null;
  let names;
  try {
    names = fs.readdirSync(indexes).filter((n) => n.toLowerCase().endsWith('.json'));
  } catch {
    return null;
  }
  names.sort((a, b) => (a.includes('26.2') ? -1 : b.includes('26.2') ? 1 : 0));
  for (const name of names) {
    try {
      const idx = JSON.parse(fs.readFileSync(path.join(indexes, name), 'utf8'));
      const obj = idx?.objects?.[key];
      if (!obj?.hash) continue;
      const file = path.join(assets, 'objects', String(obj.hash).slice(0, 2), obj.hash);
      if (fs.existsSync(file) && fs.statSync(file).size > 64) return file;
    } catch {
      /* try next index */
    }
  }
  return null;
}

function findClientJar(app) {
  const preferred = [
    path.join(xclientDir(app), 'versions', '26.2', '26.2.jar'),
    path.join(os.homedir(), '.gradle', 'caches', 'fabric-loom', '26.2', 'minecraft-client.jar'),
  ];
  for (const file of preferred) {
    if (fs.existsSync(file)) return file;
  }
  const versions = path.join(xclientDir(app), 'versions');
  const found = [];
  const walk = (dir, depth) => {
    if (depth < 0 || found.length > 40) return;
    let ents;
    try {
      ents = fs.readdirSync(dir, { withFileTypes: true });
    } catch {
      return;
    }
    for (const ent of ents) {
      const next = path.join(dir, ent.name);
      if (ent.isDirectory()) walk(next, depth - 1);
      else if (ent.isFile() && ent.name.toLowerCase().endsWith('.jar')) found.push(next);
    }
  };
  walk(versions, 3);
  found.sort((a, b) => {
    const score = (p) => (p.includes('26.2') ? 2 : p.includes('minecraft') ? 1 : 0);
    return score(b) - score(a);
  });
  return found[0] || null;
}

function discIcons(app) {
  if (iconCache) return iconCache;
  iconCache = {};
  const jar = findClientJar(app);
  if (!jar) return iconCache;
  try {
    const Zip = require('adm-zip');
    const zip = new Zip(jar);
    for (const spec of DISCS) {
      const entry = zip.getEntry(`assets/minecraft/textures/item/music_disc_${spec.id}.png`);
      if (!entry) continue;
      const buf = zip.readFile(entry);
      if (buf && buf.length > 32) {
        iconCache[spec.id] = `data:image/png;base64,${buf.toString('base64')}`;
      }
    }
  } catch {
    /* vinyl fallback */
  }
  return iconCache;
}

function publicState(app, extra = {}) {
  const state = loadState(app);
  const active = new Map(activeReplacements(app, state).map((a) => [a.id, a]));
  const icons = discIcons(app);
  return {
    ok: true,
    discs: DISCS.map((spec) => {
      const custom = active.get(spec.id);
      const playback = playbackOf(state, spec.id);
      return {
        id: spec.id,
        name: spec.name,
        artist: spec.artist,
        color: spec.color,
        icon: icons[spec.id] || null,
        custom: Boolean(custom),
        sourceName: custom?.name || null,
        source: custom?.source || null,
        playback,
        volume: volumeOf(state, spec.id),
      };
    }),
    customCount: active.size,
    packFolder: PACK_FOLDER,
    ...extra,
  };
}

function isYoutubeUrl(raw) {
  try {
    const u = new URL(String(raw || '').trim());
    const host = u.hostname.replace(/^www\./i, '').toLowerCase();
    return (
      host === 'youtube.com' ||
      host === 'youtu.be' ||
      host === 'm.youtube.com' ||
      host === 'music.youtube.com' ||
      host === 'youtube-nocookie.com'
    );
  } catch {
    return false;
  }
}

function findYtDlp(app) {
  const extra = [
    path.join(toolsDir(app), process.platform === 'win32' ? 'yt-dlp.exe' : 'yt-dlp'),
    path.join(process.env.LOCALAPPDATA || '', 'Microsoft', 'WinGet', 'Links', 'yt-dlp.exe'),
    'C:\\ProgramData\\chocolatey\\bin\\yt-dlp.exe',
  ];
  const names = process.platform === 'win32' ? ['yt-dlp.exe', 'yt-dlp'] : ['yt-dlp'];
  for (const cmd of [...extra, ...names]) {
    if (!cmd) continue;
    try {
      if ((cmd.includes('\\') || cmd.includes('/')) && !fs.existsSync(cmd)) continue;
      const r = spawnSync(cmd, ['--version'], {
        windowsHide: true,
        timeout: 6000,
        stdio: 'ignore',
      });
      if (r.status === 0) return cmd;
    } catch {
      /* try next */
    }
  }
  return null;
}

async function downloadYtDlp(app) {
  const dest = path.join(toolsDir(app), process.platform === 'win32' ? 'yt-dlp.exe' : 'yt-dlp');
  const url =
    process.platform === 'win32'
      ? 'https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe'
      : 'https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp';
  const res = await fetch(via(url), {
    redirect: 'follow',
    headers: { 'User-Agent': 'X-Client/1.0' },
  });
  if (!res.ok) throw new Error(`Could not download yt-dlp (${res.status}).`);
  const buf = Buffer.from(await res.arrayBuffer());
  if (buf.length < 10000) throw new Error('yt-dlp download was empty.');
  fs.mkdirSync(path.dirname(dest), { recursive: true });
  fs.writeFileSync(dest, buf);
  return dest;
}

async function ensureYtDlp(app) {
  const found = findYtDlp(app);
  if (found) return found;
  try {
    const dest = await downloadYtDlp(app);
    const again = findYtDlp(app);
    return again || dest;
  } catch {
    return null;
  }
}

function youtubeFailMessage(stderr) {
  const text = String(stderr || '');
  if (/private video|login required|sign in/i.test(text)) return 'That YouTube video is private or needs a sign-in.';
  if (/video unavailable|removed|not available/i.test(text)) return 'That YouTube video is unavailable.';
  if (/age.?restrict/i.test(text)) return 'That YouTube video is age-restricted.';
  return 'Could not download that YouTube audio. Check the link and try again.';
}

async function downloadYoutubeAudio(app, url) {
  const yt = await ensureYtDlp(app);
  if (!yt) {
    return {
      ok: false,
      message: 'Need yt-dlp to pull YouTube audio. X Client could not download it automatically.',
    };
  }
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'xclient-disc-'));
  const out = path.join(tmp, 'audio.%(ext)s');
  const titleFile = path.join(tmp, 'title.txt');
  const ffmpeg = findFfmpeg();
  const args = [
    '--no-playlist',
    '--no-warnings',
    '--no-progress',
    '--restrict-filenames',
    '-f',
    'bestaudio/best',
    '--print-to-file',
    '%(title)s',
    titleFile,
    '-o',
    out,
    url,
  ];
  if (ffmpeg) args.splice(args.length - 1, 0, '--ffmpeg-location', ffmpeg);
  const result = await runCmd(yt, args, { timeoutMs: 240000 });
  let file = null;
  try {
    const names = fs.readdirSync(tmp);
    file =
      names
        .map((n) => path.join(tmp, n))
        .find((p) => path.basename(p) !== 'title.txt' && fs.statSync(p).isFile() && fs.statSync(p).size > 64) || null;
  } catch {
    file = null;
  }
  if (!result.ok || !file) {
    try {
      fs.rmSync(tmp, { recursive: true, force: true });
    } catch {
      /* ignore */
    }
    return { ok: false, message: youtubeFailMessage(result.stderr) };
  }
  let title = '';
  try {
    if (fs.existsSync(titleFile)) title = cleanDisplayName(fs.readFileSync(titleFile, 'utf8'));
  } catch {
    title = '';
  }
  return { ok: true, file, tmp, title: title || 'YouTube' };
}

function setReplacement(app, id, name, source, url, extra = {}) {
  const state = loadState(app);
  const duration = Number(extra.duration);
  state.replacements[id] = {
    name: name || 'Custom',
    source,
    url: url || null,
    encodeRev: ENCODE_REV,
    duration: Number.isFinite(duration) && duration > 1 ? duration : null,
  };
  saveState(app, state);
}

async function encodeCustom(app, id, srcPath, playback) {
  fs.mkdirSync(tracksDir(app), { recursive: true });
  try {
    saveSource(app, id, srcPath);
  } catch {
    /* keep going with the original path */
  }
  return convertToOgg(findSource(app, id) || srcPath, trackFile(app, id), { playback });
}

async function fetchYoutubeTitle(app, url) {
  const yt = findYtDlp(app) || (await ensureYtDlp(app));
  if (!yt) return '';
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'xclient-disc-title-'));
  const titleFile = path.join(tmp, 'title.txt');
  try {
    await runCmd(
      yt,
      ['--skip-download', '--no-playlist', '--no-warnings', '--no-progress', '--print-to-file', '%(title)s', titleFile, url],
      { timeoutMs: 60000 },
    );
    if (!fs.existsSync(titleFile)) return '';
    return cleanDisplayName(fs.readFileSync(titleFile, 'utf8'));
  } catch {
    return '';
  } finally {
    try {
      fs.rmSync(tmp, { recursive: true, force: true });
    } catch {
      /* ignore */
    }
  }
}

async function migratePlaybackFiles(app) {
  const state = loadState(app);
  const stale = state.encodeRev !== ENCODE_REV;
  let changed = stale;
  for (const spec of DISCS) {
    const playback = playbackOf(state, spec.id);
    const entry = state.replacements?.[spec.id];
    const custom = entry ? trackFile(app, spec.id) : null;
    if (entry && (entry.name === 'YouTube' || !entry.name) && entry.source === 'youtube' && entry.url) {
      const title = await fetchYoutubeTitle(app, entry.url);
      if (title) {
        state.replacements[spec.id] = { ...entry, name: title };
        changed = true;
      }
    }
    if (custom && fs.existsSync(custom)) {
      const want = channelsFor(playback);
      const have = probeChannels(custom);
      const needsQuality = stale || state.replacements[spec.id]?.encodeRev !== ENCODE_REV;
      if (needsQuality || (have != null && have !== want)) {
        const src = findSource(app, spec.id) || custom;
        const converted = await convertToOgg(src, custom, { playback });
        if (converted.ok) {
          state.replacements[spec.id] = {
            ...state.replacements[spec.id],
            encodeRev: ENCODE_REV,
            duration: converted.duration || state.replacements[spec.id].duration || null,
          };
          changed = true;
        }
      } else {
        const dur = Number(state.replacements[spec.id]?.duration);
        if (!(Number.isFinite(dur) && dur > 1)) {
          const probed = probeDuration(custom) || probeDuration(findSource(app, spec.id));
          if (probed) {
            state.replacements[spec.id] = { ...state.replacements[spec.id], duration: probed };
            changed = true;
          }
        }
      }
    } else if (stale && playback === 'ears') {
      const ears = earsFile(app, spec.id);
      const vanilla = findVanillaRecord(app, spec.id);
      if (vanilla && fs.existsSync(ears)) {
        await convertToOgg(vanilla, ears, { playback: 'ears' });
        changed = true;
      }
    }
  }
  if (changed) {
    state.encodeRev = ENCODE_REV;
    saveState(app, state);
  }
}

async function applyFile(app, { discId, filePath, title, playback } = {}) {
  const spec = discSpec(discId);
  if (!spec) return { ok: false, message: 'Pick a music disc first.' };
  if (!filePath || !fs.existsSync(filePath)) {
    return { ok: false, message: 'Pick an MP3 or other audio file.' };
  }
  const ext = path.extname(filePath).toLowerCase();
  if (!AUDIO_EXTS.has(ext)) {
    return { ok: false, message: 'Use an MP3, OGG, WAV, or M4A file.' };
  }
  const state = loadState(app);
  const mode = playback === 'ears' || playback === 'jukebox' ? playback : playbackOf(state, spec.id);
  state.playback = state.playback || {};
  state.playback[spec.id] = mode;
  saveState(app, state);
  const converted = await encodeCustom(app, spec.id, filePath, mode);
  if (!converted.ok) return { ok: false, message: converted.message };
  rmQuiet(earsFile(app, spec.id));
  setReplacement(app, spec.id, fileDisplayName(filePath, title), 'file', null, {
    duration: converted.duration,
  });
  const pack = rebuildPack(app);
  enablePackInOptions(xclientDir(app), pack.enabled);
  return {
    ...publicState(app),
    message: pack.enabled
      ? `Replaced ${spec.name} as ${fileDisplayName(filePath, title)} · plays from the ${mode === 'ears' ? 'headphones' : 'jukebox'}. Press F3+T (and /reload if a world is open) so the in-game name updates.`
      : `Saved ${spec.name}, but the disc pack is empty.`,
  };
}

async function applyYoutube(app, { discId, url, playback } = {}) {
  const spec = discSpec(discId);
  if (!spec) return { ok: false, message: 'Pick a music disc first.' };
  let link = String(url || '').trim();
  if (link && !/^https?:\/\//i.test(link)) link = `https://${link}`;
  if (!isYoutubeUrl(link)) {
    return { ok: false, message: 'Paste a YouTube URL.' };
  }
  const downloaded = await downloadYoutubeAudio(app, link);
  if (!downloaded.ok) return { ok: false, message: downloaded.message };
  try {
    const state = loadState(app);
    const mode = playback === 'ears' || playback === 'jukebox' ? playback : playbackOf(state, spec.id);
    state.playback = state.playback || {};
    state.playback[spec.id] = mode;
    saveState(app, state);
    const converted = await encodeCustom(app, spec.id, downloaded.file, mode);
    if (!converted.ok) return { ok: false, message: converted.message };
    rmQuiet(earsFile(app, spec.id));
    setReplacement(app, spec.id, downloaded.title || 'YouTube', 'youtube', link, {
      duration: converted.duration,
    });
    const pack = rebuildPack(app);
    enablePackInOptions(xclientDir(app), pack.enabled);
    return {
      ...publicState(app),
      message: `Replaced ${spec.name} as ${downloaded.title || 'YouTube'} · plays from the ${mode === 'ears' ? 'headphones' : 'jukebox'}. Press F3+T (and /reload if a world is open) so the in-game name updates.`,
    };
  } finally {
    try {
      if (downloaded.tmp) fs.rmSync(downloaded.tmp, { recursive: true, force: true });
    } catch {
      /* ignore */
    }
  }
}

async function setPlayback(app, { discId, playback } = {}) {
  const spec = discSpec(discId);
  if (!spec) return { ok: false, message: 'Pick a music disc first.' };
  const mode = playback === 'ears' ? 'ears' : 'jukebox';
  const state = loadState(app);
  state.playback = state.playback || {};
  state.playback[spec.id] = mode;
  saveState(app, state);

  const custom = state.replacements?.[spec.id] ? trackFile(app, spec.id) : null;
  if (custom && fs.existsSync(custom)) {
    const src = findSource(app, spec.id) || custom;
    const converted = await convertToOgg(src, custom, { playback: mode });
    if (!converted.ok) return { ok: false, message: converted.message };
    rmQuiet(earsFile(app, spec.id));
    if (converted.duration) {
      const next = loadState(app);
      if (next.replacements?.[spec.id]) {
        next.replacements[spec.id] = { ...next.replacements[spec.id], duration: converted.duration };
        saveState(app, next);
      }
    }
  } else if (mode === 'ears') {
    const vanilla = findVanillaRecord(app, spec.id);
    if (!vanilla) {
      return {
        ok: false,
        message: 'Launch Minecraft once so X Client can copy the vanilla disc, or import a song first.',
      };
    }
    fs.mkdirSync(tracksDir(app), { recursive: true });
    const converted = await convertToOgg(vanilla, earsFile(app, spec.id), { playback: 'ears' });
    if (!converted.ok) return { ok: false, message: converted.message };
  } else {
    rmQuiet(earsFile(app, spec.id));
  }

  const pack = rebuildPack(app);
  enablePackInOptions(xclientDir(app), pack.enabled);
  return {
    ...publicState(app),
    message:
      mode === 'ears'
        ? `${spec.name} plays in your ears. Press F3+T in-game if Minecraft is already open.`
        : `${spec.name} plays from the jukebox. Press F3+T in-game if Minecraft is already open.`,
  };
}

function setVolume(app, { discId, volume } = {}) {
  const spec = discSpec(discId);
  if (!spec) return { ok: false, message: 'Pick a music disc first.' };
  const n = Math.round(Number(volume));
  const next = Math.min(MAX_VOLUME, Math.max(0, Number.isFinite(n) ? n : DEFAULT_VOLUME));
  const state = loadState(app);
  state.volume = state.volume || {};
  state.volume[spec.id] = next;
  saveState(app, state);
  const pack = rebuildPack(app);
  enablePackInOptions(xclientDir(app), pack.enabled);
  return publicState(app);
}

function previewDisc(app, { discId } = {}) {
  const spec = discSpec(discId);
  if (!spec) return { ok: false, message: 'Pick a music disc first.' };
  const state = loadState(app);
  const custom = trackFile(app, spec.id);
  const ears = earsFile(app, spec.id);
  const file =
    state.replacements?.[spec.id] && fs.existsSync(custom)
      ? custom
      : fs.existsSync(ears)
        ? ears
        : null;
  if (!file) return { ok: false, message: 'That disc still uses the vanilla song.' };
  return { ok: true, preview: toDataUrl(file, 'audio/ogg') };
}

function clearDisc(app, { discId } = {}) {
  const spec = discSpec(discId);
  if (!spec) return { ok: false, message: 'Pick a music disc first.' };
  const state = loadState(app);
  delete state.replacements[spec.id];
  saveState(app, state);
  rmQuiet(trackFile(app, spec.id));
  clearSource(app, spec.id);
  const pack = rebuildPack(app);
  enablePackInOptions(xclientDir(app), pack.enabled);
  return {
    ...publicState(app),
    message: `${spec.name} is back to the vanilla song. Press F3+T in-game if Minecraft is already open.`,
  };
}

function clearAll(app) {
  const state = defaultState();
  saveState(app, state);
  try {
    const dir = tracksDir(app);
    if (fs.existsSync(dir)) fs.rmSync(dir, { recursive: true, force: true });
  } catch {
    /* ignore */
  }
  try {
    const dir = sourceDir(app);
    if (fs.existsSync(dir)) fs.rmSync(dir, { recursive: true, force: true });
  } catch {
    /* ignore */
  }
  const pack = rebuildPack(app);
  enablePackInOptions(xclientDir(app), pack.enabled);
  return {
    ...publicState(app),
    message: 'All discs restored to vanilla. Press F3+T in-game if Minecraft is already open.',
  };
}

async function getDiscs(app) {
  await migratePlaybackFiles(app);
  const pack = rebuildPack(app);
  enablePackInOptions(xclientDir(app), pack.enabled);
  return publicState(app);
}

async function ensureDiscPack(app, gameDir) {
  await migratePlaybackFiles(app);
  const pack = rebuildPack(app);
  enablePackInOptions(gameDir || xclientDir(app), pack.enabled);
  return { ok: true, enabled: pack.enabled, count: pack.count };
}

module.exports = {
  PACK_FOLDER,
  DISCS,
  getDiscs,
  applyFile,
  applyYoutube,
  setPlayback,
  setVolume,
  previewDisc,
  clearDisc,
  clearAll,
  ensureDiscPack,
};
