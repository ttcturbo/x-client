/**
 * In-game Minecraft font via a resource pack in %APPDATA%\.xclient\resourcepacks.
 */
const fs = require('fs');
const path = require('path');

const PACK_FOLDER = 'X-Client-Font';
const PACK_ENTRY = `file/${PACK_FOLDER}`;
const DEFAULT_FONT_ID = 'minecraft';

const FONT_CATALOG = [
  { id: 'minecraft', title: 'Minecraft', description: 'Vanilla default font', kind: 'vanilla' },
  { id: 'unicode', title: 'Unicode', description: 'Force Unicode font', kind: 'unicode' },
  { id: 'puffy', title: 'Puffy Pixel', description: 'Soft chunky pixel font', file: 'puffy_pixel.ttf', kind: 'bundled' },
  { id: 'segoe', title: 'Segoe UI', description: 'Clean Windows UI font', file: 'segoeui.ttf' },
  { id: 'arial', title: 'Arial', description: 'Classic sans-serif', file: 'arial.ttf' },
  { id: 'verdana', title: 'Verdana', description: 'Wide readable sans', file: 'verdana.ttf' },
  { id: 'tahoma', title: 'Tahoma', description: 'Compact UI sans', file: 'tahoma.ttf' },
  { id: 'georgia', title: 'Georgia', description: 'Serif, book-like', file: 'georgia.ttf' },
  { id: 'consolas', title: 'Consolas', description: 'Monospace HUD look', file: 'consola.ttf' },
  { id: 'comic', title: 'Comic', description: 'Casual rounded', file: 'comic.ttf' },
  { id: 'impact', title: 'Impact', description: 'Heavy display', file: 'impact.ttf' },
];

function xClientDir(app) {
  return path.join(app.getPath('appData'), '.xclient');
}

function prefsPath(app) {
  return path.join(xClientDir(app), 'game-font.json');
}

function packDir(app) {
  return path.join(xClientDir(app), 'resourcepacks', PACK_FOLDER);
}

function windowsFontPath(fileName) {
  const windir = process.env.WINDIR || 'C:\\Windows';
  return path.join(windir, 'Fonts', fileName);
}

function bundledFontPath(fileName) {
  return path.join(__dirname, 'assets', 'fonts', fileName);
}

function fontSourcePath(font) {
  if (font.kind === 'bundled') return bundledFontPath(font.file);
  return windowsFontPath(font.file);
}

function loadFontId(app) {
  try {
    const raw = JSON.parse(fs.readFileSync(prefsPath(app), 'utf8'));
    const id = String(raw?.id || DEFAULT_FONT_ID);
    if (FONT_CATALOG.some((f) => f.id === id)) return id;
  } catch {
    /* ignore */
  }
  return DEFAULT_FONT_ID;
}

function saveFontId(app, id) {
  fs.mkdirSync(xClientDir(app), { recursive: true });
  fs.writeFileSync(prefsPath(app), JSON.stringify({ id, updatedAt: Date.now() }, null, 2), 'utf8');
}

function listFonts() {
  return FONT_CATALOG.map((f) => {
    if (f.kind === 'vanilla' || f.kind === 'unicode') {
      return { ...f, available: true };
    }
    if (f.kind === 'bundled') {
      return { ...f, available: Boolean(f.file && fs.existsSync(bundledFontPath(f.file))) };
    }
    return { ...f, available: Boolean(f.file && fs.existsSync(windowsFontPath(f.file))) };
  });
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

function setForceUnicode(text, on) {
  const re = /^forceUnicodeFont:.*$/m;
  const line = `forceUnicodeFont:${on ? 'true' : 'false'}`;
  if (re.test(text)) return text.replace(re, line);
  return `${text.trimEnd()}\n${line}\n`;
}

function writeOptions(gameDir, { enablePack, unicode }) {
  const file = path.join(gameDir, 'options.txt');
  let text = '';
  try {
    if (fs.existsSync(file)) text = fs.readFileSync(file, 'utf8');
  } catch {
    text = '';
  }
  text = upsertResourcePacksLine(text || '', enablePack);
  text = stripIncompatible(text);
  text = setForceUnicode(text, unicode);
  fs.mkdirSync(gameDir, { recursive: true });
  fs.writeFileSync(file, text.endsWith('\n') ? text : `${text}\n`, 'utf8');
}

function bundledBitmapPath(fileName) {
  return path.join(__dirname, 'assets', 'fonts', String(fileName).replace(/\.ttf$/i, '.png'));
}

function ensureBundledBitmap(font) {
  const { bakePixelFont } = require('./assets/fonts/bakePixelFont.cjs');
  const ttf = bundledFontPath(font.file);
  const png = bundledBitmapPath(font.file);
  if (!fs.existsSync(ttf)) {
    throw new Error(`Missing bundled font: ${font.file}`);
  }
  const regen =
    !fs.existsSync(png) ||
    fs.statSync(png).mtimeMs < fs.statSync(ttf).mtimeMs;
  if (regen) {
    bakePixelFont(ttf, png);
  }
  return png;
}

function writePack(app, font) {
  const dir = packDir(app);
  const fontDir = path.join(dir, 'assets', 'xclientfont', 'font');
  const mcFontDir = path.join(dir, 'assets', 'minecraft', 'font');
  fs.mkdirSync(fontDir, { recursive: true });
  fs.mkdirSync(mcFontDir, { recursive: true });
  fs.writeFileSync(
    path.join(dir, 'pack.mcmeta'),
    JSON.stringify(
      {
        pack: {
          pack_format: 64,
          min_format: 15,
          max_format: 99,
          supported_formats: { min_inclusive: 15, max_inclusive: 99 },
          description: `X Client font · ${font.title}`,
        },
      },
      null,
      2,
    ),
    'utf8',
  );
  const pixel = font.kind === 'bundled';
  let defaultProviders;
  if (pixel) {
    const { pixelFontDefaultJson } = require('./assets/fonts/bakePixelFont.cjs');
    const pngSrc = ensureBundledBitmap(font);
    const pngName = path.basename(pngSrc);
    fs.copyFileSync(pngSrc, path.join(fontDir, pngName));
    defaultProviders = pixelFontDefaultJson(pngName);
  } else {
    const src = fontSourcePath(font);
    fs.copyFileSync(src, path.join(fontDir, 'game.ttf'));
    defaultProviders = {
      providers: [
        {
          type: 'bitmap',
          file: 'xclienthud:font/x_mark.png',
          ascent: 8,
          height: 8,
          chars: ['\uE000'],
        },
        { type: 'reference', id: 'minecraft:include/space' },
        {
          type: 'ttf',
          file: 'xclientfont:game.ttf',
          shift: [0, 0.5],
          size: 11.0,
          oversample: 4.0,
          skip: '',
        },
        { type: 'reference', id: 'minecraft:include/unifont' },
      ],
    };
  }
  fs.writeFileSync(
    path.join(mcFontDir, 'default.json'),
    JSON.stringify(defaultProviders, null, 2),
    'utf8',
  );
}

function removePack(app) {
  const dir = packDir(app);
  try {
    fs.rmSync(dir, { recursive: true, force: true });
  } catch {
    /* ignore */
  }
}

function requestReload(app) {
  try {
    fs.writeFileSync(
      path.join(xClientDir(app), 'totem-reload.json'),
      JSON.stringify({ updatedAt: Date.now(), reason: 'font' }),
      'utf8',
    );
  } catch {
    /* ignore */
  }
}

function applyFont(app, fontId) {
  const id = FONT_CATALOG.some((f) => f.id === fontId) ? fontId : DEFAULT_FONT_ID;
  const font = FONT_CATALOG.find((f) => f.id === id);
  const gameDir = xClientDir(app);
  if (font.kind === 'vanilla') {
    removePack(app);
    writeOptions(gameDir, { enablePack: false, unicode: false });
  } else if (font.kind === 'unicode') {
    removePack(app);
    writeOptions(gameDir, { enablePack: false, unicode: true });
  } else {
    const src = fontSourcePath(font);
    if (!font.file || !src || !fs.existsSync(src)) {
      return { ok: false, id: loadFontId(app), message: `${font.title} is not installed on this PC.` };
    }
    writePack(app, font);
    writeOptions(gameDir, { enablePack: true, unicode: false });
  }
  saveFontId(app, id);
  requestReload(app);
  return {
    ok: true,
    id,
    fonts: listFonts(),
    message:
      font.kind === 'unicode'
        ? 'Unicode font applied. Rejoin or press F3+T if it does not refresh.'
        : 'In-game font updated. Press F3+T if chat does not refresh.',
  };
}

function getFontState(app) {
  return {
    id: loadFontId(app),
    fonts: listFonts(),
  };
}

module.exports = {
  applyFont,
  getFontState,
  listFonts,
  DEFAULT_FONT_ID,
};
