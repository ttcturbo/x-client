/**
 * gameFont.cjs vs xclient_core::game_font: switching fonts over random options.txt files
 * (resourcePacks / incompatibleResourcePacks / forceUnicodeFont lines, CRLF, BOM, `$` in pack
 * names), existing or broken pack folders, saved choices of every shape, and Windows fonts that
 * are or aren't installed (a temporary WINDIR).
 *
 * The bundled pixel font is always shipped pre-baked here (bitmap newer than the .ttf): Node's
 * canvas re-bake is a build step the Rust port doesn't have.
 */
const fs = require('fs');
const os = require('os');
const path = require('path');
const { loadAt } = require('../lib/loadAt.cjs');
const { install, uninstall, setNow } = require('../lib/fakeTime.cjs');

const NOW = 1_760_000_000_000;
const IDS = ['minecraft', 'unicode', 'puffy', 'segoe', 'arial', 'verdana', 'tahoma', 'georgia', 'consolas', 'comic', 'impact', 'nope', '', null, 5, undefined];
let savedWindir;

function optionsText(rng) {
  const lines = [];
  if (rng.chance(0.6)) lines.push('version:4189');
  if (rng.chance(0.7)) {
    lines.push(`resourcePacks:${rng.pick([
      '["vanilla"]',
      '["vanilla","file/X-Client-Font"]',
      '["file/X-Client-Font","vanilla","file/Faithful.zip"]',
      '["file/a$&b.zip"]',
      '[]',
      'not json',
      '["vanilla",5,null]',
    ])}`);
  }
  if (rng.chance(0.5)) {
    lines.push(`incompatibleResourcePacks:${rng.pick([
      '["file/X-Client-Font"]',
      '["file/X-Client-Font","file/old$&pack$1.zip"]',
      '["file/other.zip",7,null,{"a":1}]',
      '[]',
      '{"not":"array"}',
      'broken',
      ' [ "file/X-Client-Font" ] ',
    ])}`);
  }
  if (rng.chance(0.5)) lines.push(`forceUnicodeFont:${rng.pick(['true', 'false', '', 'maybe'])}`);
  if (rng.chance(0.3)) lines.push('forceUnicodeFont:true');
  if (rng.chance(0.5)) lines.push('lang:en_us');
  let text = lines.join(rng.pick(['\n', '\r\n', '\n', '\r']));
  if (rng.chance(0.5)) text += rng.pick(['\n', '\r\n', '\n\n  ', '']);
  if (rng.chance(0.05)) text = `﻿${text}`;
  return text;
}

function fixture(rng) {
  const fx = { '.keep': '' };
  const fonts = 'electron/assets/fonts';
  const r = rng.int(10);
  if (r < 8) {
    fx[`${fonts}/puffy_pixel.ttf`] = { text: 'ttf bytes', mtime: 1_700_000_000 };
    fx[`${fonts}/puffy_pixel.png`] = { text: 'baked png bytes', mtime: 1_700_000_100 };
  } else if (r === 8) fx[`${fonts}/puffy_pixel.png`] = 'png without its ttf';
  const x = 'appdata/.xclient';
  const o = rng.int(10);
  if (o < 7) fx[`${x}/options.txt`] = optionsText(rng);
  else if (o === 7) fx[`${x}/options.txt/`] = { dir: true };
  const p = rng.int(6);
  if (p === 0) fx[`${x}/resourcepacks/X-Client-Font/assets/xclientfont/font/old.png`] = 'stale';
  else if (p === 1) fx[`${x}/resourcepacks/X-Client-Font`] = 'a file where the pack folder goes';
  else if (p === 2) fx[`${x}/resourcepacks/X-Client-Font/pack.mcmeta`] = '{}';
  const s = rng.int(8);
  if (s === 0) fx[`${x}/game-font.json`] = JSON.stringify({ id: rng.pick(['puffy', 'arial', 'bogus', '', null]), updatedAt: 1 });
  else if (s === 1) fx[`${x}/game-font.json`] = rng.pick(['not json', 'null', '[]', '﻿{"id":"arial"}', '{"id":5}']);
  if (rng.chance(0.05)) fx[`${x}/totem-reload.json/`] = { dir: true };
  return fx;
}

module.exports = {
  name: 'gameFont',
  module: 'gameFont.cjs',
  before() {
    // Rust inherits this: some Windows fonts present, some missing, one a folder.
    savedWindir = process.env.WINDIR;
    const windir = fs.mkdtempSync(path.join(os.tmpdir(), 'xclient-parity-windir-'));
    fs.mkdirSync(path.join(windir, 'Fonts', 'verdana.ttf'), { recursive: true });
    for (const f of ['segoeui.ttf', 'arial.ttf', 'consola.ttf', 'impact.ttf']) fs.writeFileSync(path.join(windir, 'Fonts', f), `font ${f}`);
    process.env.WINDIR = windir;
    install();
    setNow(NOW);
  },
  after() {
    uninstall();
    process.env.WINDIR = savedWindir;
  },
  node: {
    apply: (_, [dir, id]) => loadAt('gameFont.cjs', path.join(dir, 'electron')).applyFont({ getPath: () => path.join(dir, 'appdata') }, id),
    state: (_, [dir]) => loadAt('gameFont.cjs', path.join(dir, 'electron')).getFontState({ getPath: () => path.join(dir, 'appdata') }),
  },
  errorClass: () => 'threw',
  cases(rng, count) {
    const out = [];
    for (let i = 0; i < Math.max(150, Math.floor(count / 5)); i++) {
      const fx = fixture(rng);
      if (rng.chance(0.2)) out.push({ fn: 'state', args: ['$DIR'], fixture: fx });
      else {
        const id = rng.pick(IDS);
        out.push({ fn: 'apply', args: id === undefined ? ['$DIR'] : ['$DIR', id], fixture: fx });
      }
    }
    return out;
  },
};
