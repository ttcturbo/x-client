/**
 * discs.cjs vs xclient_core::discs: the Music Discs page. Songs from files and from YouTube
 * (a fake yt-dlp, built as rust/crates/xclient-parity/src/bin/fake_ytdlp.rs, whose behaviour
 * the URL picks), jukebox vs ears playback (mono vs stereo re-encodes), volumes, previews,
 * clearing, the resource pack + per-world datapack, and the launch step.
 *
 * Every conversion goes through the bundled ffmpeg (node_modules/ffmpeg-static) on both
 * sides; Ogg output is compared without its random stream serial (lib/ogg.cjs).
 *
 * Fixtures hold hand-edited discs.json files (arrays where objects belong, strings as entries,
 * "2" as encodeRev), tracks that are real Ogg, stereo WAV, junk or folders, saved sources,
 * the launcher's asset store (several indexes, a 26.2 one sorted first), client jars with
 * jukebox_song files and disc icons (in versions/ or under the home folder's .gradle), worlds
 * to get the datapack, and yt-dlp in tools/ or downloaded from a fake github.
 */
const fs = require('fs');
const path = require('path');
const { loadAt, ELECTRON } = require('../lib/loadAt.cjs');
const { install, uninstall, setNow, fakeApp } = require('../lib/fakeTime.cjs');
const { zipBuffer } = require('../lib/fixtures.cjs');
const { summarize } = require('../lib/pngTools.cjs');
const { oggDataUrls } = require('../lib/ogg.cjs');
const { writePngRgba } = require('../../../electron/elytraBake.cjs');

const NOW = 1_760_000_000_000;
const b64 = (b) => Buffer.from(b).toString('base64');
const OOF = fs.readFileSync(path.join(ELECTRON, 'assets', 'totem-sounds', 'oof.ogg'));

/** 16-bit PCM at 11.025 kHz: `seconds` long, one or two channels. */
function wav(seconds, channels) {
  const rate = 11025;
  const n = rate * seconds;
  const data = Buffer.alloc(n * 2 * channels);
  for (let i = 0; i < n; i++) {
    for (let c = 0; c < channels; c++) data.writeInt16LE(Math.round(Math.sin((2 * Math.PI * (330 + 110 * c) * i) / rate) * 9000), (i * channels + c) * 2);
  }
  const h = Buffer.alloc(44);
  h.write('RIFF', 0);
  h.writeUInt32LE(36 + data.length, 4);
  h.write('WAVEfmt ', 8);
  h.writeUInt32LE(16, 16);
  h.writeUInt16LE(1, 20);
  h.writeUInt16LE(channels, 22);
  h.writeUInt32LE(rate, 24);
  h.writeUInt32LE(rate * 2 * channels, 28);
  h.writeUInt16LE(2 * channels, 32);
  h.writeUInt16LE(16, 34);
  h.write('data', 36);
  h.writeUInt32LE(data.length, 40);
  return Buffer.concat([h, data]);
}
const MONO = wav(2, 1);
const STEREO = wav(2, 2);
/** Not audio, but big enough that the size-based length guess (80 kbps) says 2 s. */
const JUNK = Buffer.alloc(20000, 0x5a);

const icon = (f) => {
  const rgba = Buffer.alloc(16 * 16 * 4);
  for (let i = 0; i < rgba.length; i++) rgba[i] = (i * 13 + f * 29) & 255;
  return writePngRgba(16, 16, rgba);
};

function clientJar(rng) {
  const e = {};
  const song = (id, v) => (e[`data/minecraft/jukebox_song/${id}.json`] = v);
  if (rng.chance(0.8)) song('13', JSON.stringify({ comparator_output: 1, length_in_seconds: 178 }));
  if (rng.chance(0.8)) song('cat', JSON.stringify({ comparator_output: 2, length_in_seconds: 185 }));
  // A broken file part-way stops the reading: later discs keep comparator 1.
  if (rng.chance(0.3)) song('chirp', rng.pick(['{broken', 'null', '[]', '"x"', '{"comparator_output":"7"}', '{"comparator_output":0}']));
  if (rng.chance(0.8)) song('wait', JSON.stringify({ comparator_output: 12 }));
  if (rng.chance(0.8)) song('5', JSON.stringify({ comparator_output: 15, length_in_seconds: 'x' }));
  if (rng.chance(0.6)) song('pigstep', JSON.stringify({ comparator_output: 13 }));
  const pic = (id, v) => (e[`assets/minecraft/textures/item/music_disc_${id}.png`] = v);
  if (rng.chance(0.7)) pic('13', { bytes: b64(icon(1)) });
  if (rng.chance(0.7)) pic('cat', { bytes: b64(icon(2)) });
  if (rng.chance(0.3)) pic('blocks', 'tiny');
  if (rng.chance(0.3)) pic('far', 'not a png, but longer than thirty-two bytes of text');
  if (rng.chance(0.5)) pic('5', { bytes: b64(icon(5)) });
  return zipBuffer(e);
}

const IDS = ['13', 'cat', '5', '11', 'pigstep', 'wait', 'blocks'];

function entry(rng) {
  return rng.pick([
    { name: 'Night Drive', source: 'file', url: null, encodeRev: 2, duration: 2 },
    { name: 'Night Drive', source: 'file', url: null, encodeRev: 2, duration: null },
    { name: 'Old Encode', source: 'file', encodeRev: 1, duration: 61.5 },
    { name: 'YouTube', source: 'youtube', url: 'https://youtu.be/abc?t=Real%20Title%20%28Live%29', encodeRev: 2 },
    { name: '', source: 'youtube', url: 'https://www.youtube.com/watch?v=private', encodeRev: 2, duration: 3 },
    { source: 'youtube', url: 123, encodeRev: 2 },
    { name: 'Custom', encodeRev: '2', duration: '3.5' },
    { name: 'A: B / C?', encodeRev: 2, duration: 0.5 },
    { name: 42, source: 'other', url: 'x' },
    'a string entry',
    5,
    true,
  ]);
}

function stateJson(rng) {
  const r = rng.int(16);
  if (r === 0) return rng.pick(['broken', 'null', '[]', '5', '"x"', '﻿{"replacements":{}}']);
  if (r === 1) {
    // Arrays where objects belong: ids "5" and "13" index into them.
    return JSON.stringify({ replacements: [null, null, null, null, null, { name: 'Five', encodeRev: 2 }], playback: ['ears'], volume: [1, 2, 3, 4, 5, 150], encodeRev: 2 });
  }
  const s = {};
  if (rng.chance(0.85)) {
    s.replacements = {};
    for (const id of IDS) if (rng.chance(0.35)) s.replacements[id] = entry(rng);
    if (rng.chance(0.1)) s.replacements.notadisc = { name: 'kept' };
  }
  if (rng.chance(0.6)) {
    s.playback = {};
    for (const id of IDS) if (rng.chance(0.3)) s.playback[id] = rng.pick(['ears', 'jukebox', 'EARS', 1]);
  }
  if (rng.chance(0.6)) {
    s.volume = {};
    for (const id of IDS) if (rng.chance(0.3)) s.volume[id] = rng.pick([150, '50', 'x', -20, 250.6, null, 100, 99.5, [70]]);
  }
  if (rng.chance(0.7)) s.encodeRev = rng.pick([2, 2, 0, 1, '2']);
  return JSON.stringify(s, null, 2);
}

function index(objects) {
  return JSON.stringify({ objects });
}

function fixture(rng, ytdlp) {
  const fx = { '.keep': '' };
  const x = 'appdata/.xclient';
  if (rng.chance(0.75)) fx[`${x}/discs/discs.json`] = stateJson(rng);
  for (const id of IDS) {
    if (rng.chance(0.3)) fx[`${x}/discs/tracks/${id}.ogg`] = { bytes: b64(rng.pick([OOF, OOF, STEREO, MONO, JUNK, Buffer.from('tiny')])) };
    if (rng.chance(0.12)) fx[`${x}/discs/tracks/${id}.ears.ogg`] = { bytes: b64(rng.pick([STEREO, OOF, Buffer.from('x')])) };
    if (rng.chance(0.2)) fx[`${x}/discs/sources/${id}${rng.pick(['.wav', '.mp3', '', '.WAV'])}`] = { bytes: b64(rng.pick([MONO, STEREO, JUNK])) };
  }
  // A track that is a folder: conversions onto it fail at the rename.
  if (rng.chance(0.08)) {
    delete fx[`${x}/discs/tracks/13.ogg`];
    fx[`${x}/discs/tracks/13.ogg/keep.txt`] = 'x';
  }
  if (rng.chance(0.08)) fx[`${x}/discs/tracks/13.ogg.converting.ogg/keep.txt`] = 'x';
  // The launcher's asset store, for "ears" on a vanilla disc.
  if (rng.chance(0.5)) {
    const idx = `${x}/assets/indexes`;
    const obj = (hash, data) => (fx[`${x}/assets/objects/${hash.slice(0, 2)}/${hash}`] = { bytes: b64(data) });
    obj('ab0001', STEREO);
    obj('cd0002', MONO);
    obj('ef0003', 'small');
    if (rng.chance(0.7)) fx[`${idx}/26.2.json`] = index({ 'minecraft/sounds/records/cat.ogg': { hash: 'ab0001' }, 'minecraft/sounds/records/wait.ogg': { hash: 1234 } });
    if (rng.chance(0.5)) fx[`${idx}/fabric-loader-0.19.5-26.2.json`] = index({ 'minecraft/sounds/records/cat.ogg': { hash: 'cd0002' }, 'minecraft/sounds/records/13.ogg': { hash: 'ef0003' } });
    if (rng.chance(0.6)) fx[`${idx}/1.21.JSON`] = index({ 'minecraft/sounds/records/13.ogg': { hash: 'cd0002' }, 'minecraft/sounds/records/pigstep.ogg': { hash: 'zz9999' } });
    if (rng.chance(0.3)) fx[`${idx}/broken.json`] = '{nope';
    if (rng.chance(0.3)) fx[`${idx}/arr.json`] = JSON.stringify({ objects: ['x'] });
    if (rng.chance(0.2)) fx[`${idx}/notes.txt`] = 'x';
  }
  // The game jar: 26.2's, the Fabric dev one under the home folder, or any jar in versions/.
  const j = rng.int(6);
  if (j === 0) fx[`${x}/versions/26.2/26.2.jar`] = { bytes: b64(clientJar(rng)) };
  else if (j === 1) fx['home/.gradle/caches/fabric-loom/26.2/minecraft-client.jar'] = { bytes: b64(clientJar(rng)) };
  else if (j === 2) {
    fx[`${x}/versions/fabric-x/fabric-x.jar`] = { bytes: b64(zipBuffer({ 'a.txt': 'x' })) };
    fx[`${x}/versions/minecraft-1/client.JAR`] = { bytes: b64(clientJar(rng)) };
  } else if (j === 3) fx[`${x}/versions/26.2/26.2.jar`] = 'not a zip';
  // Worlds: the datapack goes into each folder, a stale copy is replaced.
  if (rng.chance(0.6)) {
    fx[`${x}/saves/World One/level.dat`] = 'x';
    if (rng.chance(0.5)) fx[`${x}/saves/Second/datapacks/X-Client-Discs/stale.json`] = '{}';
    if (rng.chance(0.3)) fx[`${x}/saves/notes.txt`] = 'x';
  }
  // Leftovers from an earlier build.
  if (rng.chance(0.3)) {
    fx[`${x}/resourcepacks/X-Client-Discs/assets/minecraft/sounds/records/old.ogg`] = 'old';
    fx[`${x}/resourcepacks/X-Client-Discs/assets/minecraft/lang/en_us.json`] = '{}';
  }
  if (rng.chance(0.2)) fx[`${x}/discs/datapack/data/minecraft/jukebox_song/old.json`] = '{}';
  if (rng.chance(0.4)) {
    fx[`${x}/options.txt`] = rng.pick([
      'resourcePacks:["vanilla"]',
      'resourcePacks:["vanilla","file/X-Client-Discs"]\nincompatibleResourcePacks:["file/X-Client-Discs","a$&b"]',
      'lang:en_us',
    ]);
  }
  if (ytdlp && rng.chance(0.5)) fx[`${x}/tools/yt-dlp.exe`] = { bytes: b64(ytdlp) };
  // Files to pick. Content decides what ffmpeg reads, not the extension.
  fx['picked/song.wav'] = { bytes: b64(STEREO) };
  fx['picked/My Song (Official Video) [HD].mp3'] = { bytes: b64(MONO) };
  fx['picked/notes.txt'] = 'x';
  fx['picked/bad.ogg'] = { bytes: b64(JUNK) };
  fx['picked/.mp3'] = { bytes: b64(MONO) };
  fx[`picked/${'Very Long Title '.repeat(7)}end.FLAC`] = { bytes: b64(STEREO) };
  return fx;
}

function normalize(v) {
  // Icons are copied bytes, but compare them as pixels like every other PNG.
  const text = JSON.stringify(v)
    .replace(/data:image\/png;base64,([A-Za-z0-9+/=]+)/g, (all, data) => `png:${JSON.stringify(summarize(data)).replace(/"/g, "'")}`)
    .replace(/connect ECONNREFUSED [\d.:]+|error sending request for url \([^)]*\)|\baborted\b|socket hang up|fetch failed/g, 'FETCH_ERROR');
  return JSON.parse(oggDataUrls(text));
}

async function setMode(url) {
  if (url) await new Promise((resolve) => require('http').get(url, (res) => res.resume().on('end', resolve)).on('error', resolve));
}

/** os.homedir() reads USERPROFILE: point it at the fixture's home for the call. */
async function call(dir, modeUrl, fn) {
  await setMode(modeUrl);
  const prev = process.env.USERPROFILE;
  process.env.USERPROFILE = path.join(dir, 'home');
  try {
    const mod = loadAt('discs.cjs', path.join(dir, 'electron'), '\nmodule.exports.__t = { cleanDisplayName, parseFfmpegDuration, isYoutubeUrl, youtubeFailMessage };');
    return await fn(mod, fakeApp(path.join(dir, 'appdata')));
  } finally {
    process.env.USERPROFILE = prev;
  }
}
const helpers = loadAt('discs.cjs', ELECTRON, '\nmodule.exports.__t = { cleanDisplayName, parseFfmpegDuration, isYoutubeUrl, youtubeFailMessage };').__t;

function fakeYtDlp() {
  const target = process.env.CARGO_TARGET_DIR || path.join(process.env.LOCALAPPDATA, 'xclient-rs', 'target');
  return fs.readFileSync(path.join(target, 'debug', 'fake_ytdlp.exe'));
}

const GITHUB = 'github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe';

module.exports = {
  name: 'discs',
  module: 'discs.cjs',
  get mock() {
    return {
      __blobs: { 'ytdlp.exe': b64(fakeYtDlp()), 'junk.bin': b64(Buffer.alloc(20000, 7)), 'small.bin': b64('tiny') },
      __hosts: { [GITHUB]: { default: 'ytdlp.exe', junk: 'junk.bin', small: 'small.bin', missing: 'nothing-here' } },
    };
  },
  normalize,
  errorClass: () => 'threw',
  before() {
    install();
    setNow(NOW);
  },
  after: uninstall,
  node: {
    getDiscs: (_, [dir, , mode]) => call(dir, mode, (m, app) => m.getDiscs(app)),
    ensureDiscPack: (_, [dir, game, mode]) => call(dir, mode, (m, app) => m.ensureDiscPack(app, game)),
    applyFile: (_, [dir, o]) => call(dir, null, (m, app) => m.applyFile(app, o)),
    applyYoutube: (_, [dir, o, mode]) => call(dir, mode, (m, app) => m.applyYoutube(app, o)),
    setPlayback: (_, [dir, o]) => call(dir, null, (m, app) => m.setPlayback(app, o)),
    setVolume: (_, [dir, o]) => call(dir, null, (m, app) => m.setVolume(app, o)),
    previewDisc: (_, [dir, o]) => call(dir, null, (m, app) => m.previewDisc(app, o)),
    clearDisc: (_, [dir, o]) => call(dir, null, (m, app) => m.clearDisc(app, o)),
    clearAll: (_, [dir]) => call(dir, null, (m, app) => m.clearAll(app)),
    cleanDisplayName: (_, [s]) => helpers.cleanDisplayName(s),
    parseFfmpegDuration: (_, [s]) => helpers.parseFfmpegDuration(s),
    isYoutubeUrl: (_, [s]) => helpers.isYoutubeUrl(s),
    youtubeFailMessage: (_, [s]) => helpers.youtubeFailMessage(s),
  },
  cases(rng, count) {
    const ytdlp = fakeYtDlp();
    const out = [];
    // Pure helpers.
    for (const s of ['song.mp3', 'My Song (Official Video) [HD].webm', 'a<b>c:d"e/f\\g|h?i*j.wav', 'tab\there\nnew', '  spaced   out  ', '.mp3', 'x.toolongext', 'Café ✨ — remix.flac', `${'A'.repeat(90)}.mp3`, `${'B '.repeat(45)}`, '', null, 42, 'name.MP3', 'trail. ']) {
      out.push({ fn: 'cleanDisplayName', args: [s] });
    }
    for (const s of [
      'Duration: 00:03:25.50, start: 0.000000',
      'Duration: N/A\nsize= 1kB time=00:00:12.34 bitrate\rsize= 2kB time=00:01:02.00 bitrate',
      'Duration: 00:00:00.10\ntime=00:00:05.00',
      'Duration: 00:00:00.20, Duration: 01:00:00.00',
      'xtime=00:00:09.00',
      'time= 00:00:03',
      'nothing here',
      '',
      null,
    ]) {
      out.push({ fn: 'parseFfmpegDuration', args: [s] });
    }
    for (const s of ['https://www.youtube.com/watch?v=x', 'https://WWW.YouTube.COM/x', 'https://youtu.be/x', 'https://m.youtube.com/x', 'https://music.youtube.com/x', 'https://www.youtube-nocookie.com/embed/x', 'https://youtube.com.evil.com/x', 'https://notyoutube.com', 'youtube.com/watch', '  https://youtu.be/x  ', 'https://user:pw@youtu.be:8443/x', 'ftp://youtube.com/x', 'https://www.www.youtube.com/x', '', null]) {
      out.push({ fn: 'isYoutubeUrl', args: [s] });
    }
    for (const s of ['ERROR: Private video', 'Sign in to confirm', 'login required', 'Video unavailable', 'This video has been removed', 'not available in your country', 'age-restricted', 'Age restricted', 'agerestrict', 'something else', '', null]) {
      out.push({ fn: 'youtubeFailMessage', args: [s] });
    }

    // Fixed cases, so no seed can skip them.
    const x = 'appdata/.xclient';
    const base = () => ({ '.keep': '', 'picked/song.wav': { bytes: b64(STEREO) } });
    // The track is a folder: the converted file can't be renamed onto it.
    out.push({
      fn: 'setPlayback',
      args: ['$DIR', { discId: '13', playback: 'ears' }],
      fixture: { ...base(), [`${x}/discs/discs.json`]: JSON.stringify({ replacements: { 13: { name: 'Mine', encodeRev: 2 } }, encodeRev: 2 }), [`${x}/discs/tracks/13.ogg/keep.txt`]: 'x', [`${x}/discs/sources/13.wav`]: { bytes: b64(MONO) } },
    });
    // A corrupt yt-dlp.exe (and the re-download is junk too): Node's spawn throws for it,
    // which was an unhandled rejection before runCmd caught it.
    out.push({ fn: 'applyYoutube', args: ['$DIR', { discId: 'cat', url: 'https://youtu.be/x' }, '$HOST/mode/junk'], fixture: { ...base(), [`${x}/tools/yt-dlp.exe`]: { bytes: b64(JUNK) } } });
    // A YouTube disc saved before titles were kept gets its title on the next load.
    out.push({
      fn: 'getDiscs',
      args: ['$DIR', null, '$HOST/mode/default'],
      fixture: { ...base(), [`${x}/discs/discs.json`]: JSON.stringify({ replacements: { cat: { name: 'YouTube', source: 'youtube', url: 'https://youtu.be/x?t=Saved%20Title', encodeRev: 2, duration: 2 } }, encodeRev: 2 }), [`${x}/discs/tracks/cat.ogg`]: { bytes: b64(OOF) }, [`${x}/tools/yt-dlp.exe`]: { bytes: b64(ytdlp) } },
    });
    // An old encode with an "ears" vanilla disc: re-encoded from the asset store on launch.
    out.push({
      fn: 'ensureDiscPack',
      args: ['$DIR', '$DIR\\game', '$HOST/mode/default'],
      fixture: { ...base(), [`${x}/discs/discs.json`]: JSON.stringify({ playback: { cat: 'ears' }, encodeRev: 1 }), [`${x}/discs/tracks/cat.ears.ogg`]: { bytes: b64(OOF) }, [`${x}/assets/indexes/26.2.json`]: index({ 'minecraft/sounds/records/cat.ogg': { hash: 'ab0001' } }), [`${x}/assets/objects/ab/ab0001`]: { bytes: b64(STEREO) } },
    });

    const disc = () => rng.pick([...IDS, 'nope', 13, '', undefined]);
    const picked = (n) => `$DIR\\picked\\${n}`;
    const n = Math.max(200, Math.floor(count / 6));
    for (let i = 0; i < n; i++) {
      const k = rng.int(24);
      const fx = fixture(rng, ytdlp);
      if (k < 4) out.push({ fn: 'getDiscs', args: ['$DIR', null, `$HOST/mode/${rng.pick(['default', 'default', 'junk', 'missing'])}`], fixture: fx });
      else if (k < 6) out.push({ fn: 'ensureDiscPack', args: ['$DIR', rng.pick(['$DIR\\game', '']), '$HOST/mode/default'], fixture: fx });
      else if (k < 10) {
        const o = { discId: disc(), filePath: rng.pick([picked('song.wav'), picked('My Song (Official Video) [HD].mp3'), picked('notes.txt'), picked('bad.ogg'), picked('.mp3'), picked(`${'Very Long Title '.repeat(7)}end.FLAC`), picked('gone.mp3'), '', 5]) };
        if (rng.chance(0.5)) o.playback = rng.pick(['ears', 'jukebox', 'loud']);
        if (rng.chance(0.3)) o.title = 'Picked title';
        out.push({ fn: 'applyFile', args: ['$DIR', o], fixture: fx });
      } else if (k < 13) {
        const url = rng.pick([
          'https://www.youtube.com/watch?v=abc&t=Night%20Drive',
          'youtu.be/xyz',
          'youtu.be/xyz?t=A%3A%20B%2FC%7CD%3F',
          'https://music.youtube.com/watch?v=private',
          'https://youtube.com/watch?v=gone',
          'https://youtube.com/watch?v=agegate',
          'https://youtube.com/watch?v=broken',
          'https://youtube.com/watch?v=noaudio',
          'https://youtube.com/watch?v=tiny',
          `https://youtube.com/watch?v=long&t=${'Long%20Name%20'.repeat(10)}`,
          'https://evil.com/watch?v=abc',
          '  HTTPS://m.youtube.com/x?t=Caf%C3%A9  ',
          '',
          42,
        ]);
        const o = { discId: disc(), url };
        if (rng.chance(0.5)) o.playback = rng.pick(['ears', 'jukebox']);
        out.push({ fn: 'applyYoutube', args: ['$DIR', o, `$HOST/mode/${rng.pick(['default', 'default', 'junk', 'small', 'missing'])}`], fixture: fx });
      } else if (k < 16) out.push({ fn: 'setPlayback', args: ['$DIR', { discId: disc(), playback: rng.pick(['ears', 'ears', 'jukebox', undefined]) }], fixture: fx });
      else if (k < 18) out.push({ fn: 'setVolume', args: ['$DIR', { discId: disc(), volume: rng.pick([150, '75', 0, -5, 250, 'x', null, 99.5, 100, -0.4, 'Infinity']) }], fixture: fx });
      else if (k < 20) out.push({ fn: 'previewDisc', args: ['$DIR', { discId: disc() }], fixture: fx });
      else if (k < 22) out.push({ fn: 'clearDisc', args: ['$DIR', { discId: disc() }], fixture: fx });
      else out.push({ fn: 'clearAll', args: ['$DIR'], fixture: fx });
    }
    return out;
  },
};
