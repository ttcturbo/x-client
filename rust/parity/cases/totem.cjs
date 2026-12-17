/**
 * totem.cjs vs xclient_core::totem: the Totems page state, totem textures from PNGs (skins are
 * baked onto the totem), resource packs (zip, folder, .zip.disabled, animated strips) and URLs,
 * the generated X totem following the accent colour, clearing, pop sounds (built-in, saved
 * customs, legacy custom_pop.ogg, clip requests), and the launch step.
 *
 * Sounds go through the bundled ffmpeg (node_modules/ffmpeg-static) on both sides: built-in and
 * saved sounds re-encoded, a 6 s WAV that needs a clip picked, clips at several starts. Without
 * ffmpeg both sides take the copy-as-is / "Could not convert" paths instead.
 */
const fs = require('fs');
const path = require('path');
const { loadAt, ELECTRON } = require('../lib/loadAt.cjs');
const { install, uninstall, setNow, fakeApp } = require('../lib/fakeTime.cjs');
const { zipBuffer } = require('../lib/fixtures.cjs');
const { writePngRgba } = require('../../../electron/elytraBake.cjs');

const NOW = 1_760_000_000_000;
const b64 = (b) => Buffer.from(b).toString('base64');
const TEMPLATE = fs.readFileSync(path.join(ELECTRON, 'assets', 'totem-item.png'));
const OOF = fs.readFileSync(path.join(ELECTRON, 'assets', 'totem-sounds', 'oof.ogg'));
const img = (w, h, f) => {
  const rgba = Buffer.alloc(w * h * 4);
  for (let i = 0; i < rgba.length; i += 4) {
    rgba[i] = (i * 7 + f) & 255;
    rgba[i + 1] = (i * 3) & 255;
    rgba[i + 2] = f;
    rgba[i + 3] = i % 12 === 0 ? 0 : 255;
  }
  return writePngRgba(w, h, rgba);
};
/** 6 s of a 440 Hz tone, 22.05 kHz mono 16-bit PCM: long enough to need a clip picked. */
function wav() {
  const rate = 22050;
  const n = rate * 6;
  const data = Buffer.alloc(n * 2);
  for (let i = 0; i < n; i++) data.writeInt16LE(Math.round(Math.sin((2 * Math.PI * 440 * i) / rate) * 12000), i * 2);
  const h = Buffer.alloc(44);
  h.write('RIFF', 0);
  h.writeUInt32LE(36 + data.length, 4);
  h.write('WAVEfmt ', 8);
  h.writeUInt32LE(16, 16);
  h.writeUInt16LE(1, 20);
  h.writeUInt16LE(1, 22);
  h.writeUInt32LE(rate, 24);
  h.writeUInt32LE(rate * 2, 28);
  h.writeUInt16LE(2, 32);
  h.writeUInt16LE(16, 34);
  h.write('data', 36);
  h.writeUInt32LE(data.length, 40);
  return Buffer.concat([h, data]);
}
const WAV = wav();
const SKIN = img(64, 64, 1);
const ITEM = img(16, 16, 2);
const STRIP = img(16, 64, 3);
const BIGPIC = img(40, 30, 4);
const pack = (extra = {}) => zipBuffer({ 'pack.mcmeta': '{"pack":{"pack_format":15}}', ...extra });

const MOCK = { __blobs: { 'skin.png': b64(SKIN), 'tiny.png': b64(Buffer.from([0x89, 0x50, 1, 2])), 'text.txt': b64('not a png at all, just some text that is long enough to pass the size check here') } };

function stateJson(rng) {
  const s = {};
  const pick = (k, vals) => rng.chance(0.5) && (s[k] = rng.pick(vals));
  pick('enabled', [true, false]);
  pick('textureStored', ['totem.png', 'missing.png', null]);
  pick('textureName', ['My totem', null]);
  pick('xTotem', [true, false]);
  pick('xTotemAccent', ['#a855f7', '#22c55e', null]);
  pick('xTotemVersion', [1, 2, 3, null]);
  pick('textureMeta', ['{"animation":{"frametime":2}}', null]);
  pick('textureFrames', [4, 0, null]);
  pick('soundStored', ['totem_pop.ogg', 'gone.ogg', null]);
  pick('soundId', ['oof', 'c_abc', null]);
  pick('soundName', ['Oof', 'Mine']);
  pick('customName', ['Old custom', null]);
  pick('customStored', ['customs\\c_abc.ogg', null]);
  if (rng.chance(0.5)) s.customSounds = rng.pick([[{ id: 'c_abc', name: 'Mine', stored: 'customs\\c_abc.ogg' }, null, { id: 'c_gone', stored: 'customs\\gone.ogg' }], [], 'bad', [{ id: 'c_legacy', stored: 'custom_pop.ogg' }]]);
  const r = rng.int(12);
  if (r === 0) return rng.pick(['broken', 'null', '[1,2]', '5']);
  return JSON.stringify(s, null, 2);
}

function fixture(rng) {
  const fx = { '.keep': '' };
  fx['electron/assets/totem-item.png'] = { bytes: b64(TEMPLATE) };
  if (rng.chance(0.8)) fx['electron/assets/totem-sounds/oof.ogg'] = { bytes: b64(OOF) };
  const x = 'appdata/.xclient';
  if (rng.chance(0.7)) fx[`${x}/totem/totem.json`] = stateJson(rng);
  if (rng.chance(0.6)) fx[`${x}/totem/totem.png`] = { bytes: b64(rng.pick([ITEM, SKIN, STRIP, BIGPIC])) };
  if (rng.chance(0.4)) fx[`${x}/totem/totem_pop.ogg`] = { bytes: b64(OOF) };
  if (rng.chance(0.3)) fx[`${x}/totem/customs/c_abc.ogg`] = { bytes: b64(OOF) };
  if (rng.chance(0.15)) fx[`${x}/totem/custom_pop.ogg`] = { bytes: b64(OOF) };
  if (rng.chance(0.5)) fx[`${x}/appearance.json`] = JSON.stringify({ accentColor: rng.pick(['#22c55e', '#a855f7', 'red', '#123']) });
  if (rng.chance(0.4)) fx[`${x}/options.txt`] = rng.pick(['resourcePacks:["vanilla"]', 'resourcePacks:["vanilla","file/X-Client-Totem"]\nincompatibleResourcePacks:["file/X-Client-Totem","a$&b"]', 'lang:en_us']);
  // Resource packs with totems.
  const packs = [
    ['resourcepacks/Faithful.zip', pack({ 'assets/minecraft/textures/item/totem_of_undying.png': { bytes: b64(ITEM) } })],
    ['resourcepacks/Animated.zip', pack({ 'assets/minecraft/textures/item/totem_of_undying.png': { bytes: b64(STRIP) }, 'assets/minecraft/textures/item/totem_of_undying.png.mcmeta': '{"animation":{}}' })],
    ['resourcepacks/Old.zip.disabled', pack({ 'assets/minecraft/textures/items/totem.png': { bytes: b64(ITEM) } })],
    ['resourcepacks/Nested.zip', pack({ 'Inner/assets/minecraft/textures/items/totem_gold.png': { bytes: b64(BIGPIC) } })],
    ['resourcepacks/NoTotem.zip', pack()],
    ['resourcepacks/Broken.zip', 'not a zip'],
    ['library-files/faithful.ZIP', pack({ 'assets/minecraft/textures/item/totem_of_undying.png': { bytes: b64(SKIN) } })],
    ['library-files/Badpng.zip', pack({ 'assets/minecraft/textures/item/totem_of_undying.png': 'not a png' })],
  ];
  for (const [rel, content] of packs) if (rng.chance(0.4)) fx[`${x}/${rel}`] = typeof content === 'string' ? content : { bytes: b64(content) };
  if (rng.chance(0.3)) fx[`${x}/resourcepacks/FolderPack/assets/minecraft/textures/item/totem_of_undying.png`] = { bytes: b64(ITEM) };
  if (rng.chance(0.5)) {
    fx['picked/skin.png'] = { bytes: b64(SKIN) };
    fx['picked/item.PNG'] = { bytes: b64(ITEM) };
    fx['picked/pack.zip'] = { bytes: b64(pack({ 'assets/minecraft/textures/item/totem_of_undying.png': { bytes: b64(ITEM) } })) };
    fx['picked/notes.txt'] = 'x';
    fx['picked/broken.png'] = 'not really a png';
    fx['picked/song.mp3'] = 'ID3 fake mp3';
    fx['picked/clip.ogg'] = { bytes: b64(OOF) };
    fx['picked/long.wav'] = { bytes: b64(WAV) };
  }
  return fx;
}

const { summarize } = require('../lib/pngTools.cjs');
const { oggDataUrls } = require('../lib/ogg.cjs');

function normalize(v) {
  // PNG previews: the two encoders compress differently, so compare decoded pixels.
  let text = JSON.stringify(v).replace(/data:image\/png;base64,([A-Za-z0-9+/=]+)/g, (all, data) => `png:${JSON.stringify(summarize(data)).replace(/"/g, "'")}`)
    .replace(/connect ECONNREFUSED [\d.:]+|error sending request for url \([^)]*\)|\baborted\b|socket hang up|fetch failed|Failed to parse URL from [^"]*/g, 'FETCH_ERROR');
  return JSON.parse(oggDataUrls(text));
}

const fresh = (dir) => loadAt('totem.cjs', path.join(dir, 'electron'));
const app = (dir) => fakeApp(path.join(dir, 'appdata'));

module.exports = {
  name: 'totem',
  module: 'totem.cjs',
  mock: MOCK,
  normalize,
  errorClass: () => 'threw',
  before() {
    install();
    setNow(NOW);
  },
  after: uninstall,
  node: {
    getTotem: (_, [dir]) => fresh(dir).getTotem(app(dir)),
    listPackTotems: (_, [dir]) => fresh(dir).listPackTotems(app(dir)),
    applyTexture: (_, [dir, o]) => fresh(dir).applyTexture(app(dir), o),
    applyTextureFromUrl: (_, [dir, o]) => fresh(dir).applyTextureFromUrl(app(dir), o),
    applyXTotem: (_, [dir]) => fresh(dir).applyXTotem(app(dir)),
    clearTotem: (_, [dir]) => fresh(dir).clearTotem(app(dir)),
    applySound: (_, [dir, o]) => fresh(dir).applySound(app(dir), o),
    probeSound: (_, [dir, o]) => fresh(dir).probeSound(app(dir), o),
    previewClip: (_, [dir, o]) => fresh(dir).previewClip(app(dir), o),
    loadAudioFile: (_, [dir, o]) => fresh(dir).loadAudioFile(app(dir), o),
    clearSound: (_, [dir, o]) => fresh(dir).clearSound(app(dir), o),
    ensureTotemPack: (_, [dir, game]) => fresh(dir).ensureTotemPack(app(dir), game),
  },
  cases(rng, count) {
    // Removing the active saved pop sound (forget): a combination random fixtures rarely make.
    const forgetFx = {
      'electron/assets/totem-item.png': { bytes: b64(TEMPLATE) },
      'appdata/.xclient/totem/totem.json': JSON.stringify({ soundStored: 'totem_pop.ogg', soundId: 'c_abc', soundName: 'Mine', customName: 'Mine', customStored: 'customs\\c_abc.ogg', customSounds: [{ id: 'c_abc', name: 'Mine', stored: 'customs\\c_abc.ogg' }, { id: 'c_other', name: 'Other', stored: 'customs\\c_other.ogg' }] }),
      'appdata/.xclient/totem/totem_pop.ogg': { bytes: b64(OOF) },
      'appdata/.xclient/totem/customs/c_abc.ogg': { bytes: b64(OOF) },
      'appdata/.xclient/totem/customs/c_other.ogg': { bytes: b64(OOF) },
    };
    const out = [{ fn: 'clearSound', args: ['$DIR', { forget: true }], fixture: forgetFx }];
    // The real 6 s WAV through each ffmpeg path every run, so a seed can't skip conversion.
    const wavFx = { ...fixture(rng), 'picked/long.wav': { bytes: b64(WAV) } };
    for (const fn of ['probeSound', 'previewClip', 'loadAudioFile']) {
      for (const clipStart of [0, 4, undefined]) out.push({ fn, args: ['$DIR', { filePath: '$DIR\\picked\\long.wav', clipStart }], fixture: wavFx });
    }
    for (let i = 0; i < Math.max(200, Math.floor(count / 6)); i++) {
      const k = rng.int(24);
      const fx = fixture(rng);
      const picked = (n) => `$DIR\\picked\\${n}`;
      if (k < 3) out.push({ fn: 'getTotem', args: ['$DIR'], fixture: fx });
      else if (k < 5) out.push({ fn: 'listPackTotems', args: ['$DIR'], fixture: fx });
      else if (k < 9) {
        const o = { filePath: rng.pick([picked('skin.png'), picked('item.PNG'), picked('pack.zip'), picked('notes.txt'), picked('broken.png'), picked('gone.png'), '$DIR\\appdata\\.xclient\\resourcepacks\\Animated.zip', '$DIR\\appdata\\.xclient\\resourcepacks\\Old.zip.disabled', '$DIR\\appdata\\.xclient\\resourcepacks\\FolderPack', '$DIR\\appdata\\.xclient\\resourcepacks\\NoTotem.zip', '$DIR\\appdata\\.xclient\\resourcepacks\\Broken.zip', '']) };
        if (rng.chance(0.4)) o.title = rng.pick(['Named', 'Pack.zip', 'Thing.jar', 'axzip']);
        out.push({ fn: 'applyTexture', args: ['$DIR', o], fixture: fx });
      } else if (k < 10) out.push({ fn: 'applyTextureFromUrl', args: ['$DIR', { url: rng.pick(['$HOST/dl/blob/skin.png', '$HOST/dl/blob/tiny.png', '$HOST/dl/blob/text.txt', '$HOST/dl/status/404', '', 'not a url']), title: rng.pick([undefined, 'Steve']) }], fixture: fx });
      else if (k < 12) out.push({ fn: 'applyXTotem', args: ['$DIR'], fixture: fx });
      else if (k < 14) out.push({ fn: 'clearTotem', args: ['$DIR'], fixture: fx });
      else if (k < 18) {
        const o = {};
        const b = rng.int(7);
        if (b === 0) o.builtin = 'oof';
        else if (b === 1) o.builtin = rng.pick(['vanilla', '']);
        else if (b === 2) o.builtin = 'custom';
        else if (b === 3) o.builtin = rng.pick(['c_abc', 'c_legacy', 'c_gone']);
        if (rng.chance(0.5)) o.filePath = rng.pick([picked('song.mp3'), picked('clip.ogg'), picked('long.wav'), picked('long.wav'), picked('notes.txt'), picked('gone.mp3')]);
        if (rng.chance(0.5)) o.clipStart = rng.pick([0, 2.5, 5.5, '', null, 'x']);
        if (rng.chance(0.3)) o.title = 'My pop';
        out.push({ fn: 'applySound', args: ['$DIR', o], fixture: fx });
      } else if (k < 19) out.push({ fn: rng.pick(['probeSound', 'previewClip', 'loadAudioFile']), args: ['$DIR', { filePath: rng.pick([picked('song.mp3'), picked('clip.ogg'), picked('long.wav'), picked('gone.mp3'), '']), clipStart: rng.pick([0, 1, 4, undefined]) }], fixture: fx });
      else if (k < 21) out.push({ fn: 'clearSound', args: ['$DIR', rng.pick([{}, { forget: true }])], fixture: fx });
      else out.push({ fn: 'ensureTotemPack', args: ['$DIR', rng.pick(['$DIR\\game', ''])], fixture: fx });
    }
    return out;
  },
};
