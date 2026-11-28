/**
 * Bake a pixel TTF into an opaque 128×128 Minecraft bitmap font (8×8 cells).
 * Fixes washed-out / transparent look from TTF anti-aliasing in-game.
 */
const fs = require('fs');
const path = require('path');
const { createCanvas, GlobalFonts } = require('@napi-rs/canvas');

const CELL = 8;
const COLS = 16;
const ROWS = 16;
const ALPHA_CUT = 96;

/** Same row layout as vanilla default.png (256 glyphs). */
const CHAR_ROWS = [
  '\u0000\u0001\u0002\u0003\u0004\u0005\u0006\u0007\u0008\u0009\u000a\u000b\u000c\u000d\u000e\u000f',
  ' !"#$%&\'()*+,-./',
  '0123456789:;<=>?',
  '@ABCDEFGHIJKLMNO',
  ' PQRSTUVWXYZ[\\]^_',
  '`abcdefghijklmno',
  ' pqrstuvwxyz{|}~',
  '¦ÇüéâäàåçêëèïîìÄÅ',
  'ÉæÆôöòûùÿÖÜø£Ø×ƒ',
  'áíóúñÑªº¿®¬½¼¡«»',
  '░▒▓│┤╡╢╖╕╣║╗╝╜╛┐',
  '└┴┬├─┼╞╟╚╔╝╣╦╩╬╠',
  '═╬╧╨╤╥╙╘╒╓╫╪┘┌',
  '█▄▌▐▀αßΓπΣσµτΦΘΩ',
  'δ∞φε∩≡±≥≤⌠⌡÷≈°∙·',
  '√ⁿ²■ ',
];

function bakePixelFont(ttfPath, outPngPath, { fontSize = 8, family = 'PuffyBake' } = {}) {
  if (!fs.existsSync(ttfPath)) {
    throw new Error(`Font not found: ${ttfPath}`);
  }
  GlobalFonts.registerFromPath(ttfPath, family);

  const width = COLS * CELL;
  const height = ROWS * CELL;
  const canvas = createCanvas(width, height);
  const ctx = canvas.getContext('2d');
  ctx.clearRect(0, 0, width, height);
  ctx.imageSmoothingEnabled = false;
  ctx.font = `${fontSize}px "${family}"`;
  ctx.textBaseline = 'top';
  ctx.fillStyle = '#ffffff';

  for (let row = 0; row < ROWS; row++) {
    const line = CHAR_ROWS[row] || '';
    for (let col = 0; col < COLS; col++) {
      const ch = line[col] || ' ';
      const x = col * CELL;
      const y = row * CELL;
      ctx.clearRect(x, y, CELL, CELL);
      if (ch.charCodeAt(0) < 32) continue;
      try {
        ctx.fillText(ch, x, y + 1);
      } catch {
        /* skip glyphs the canvas backend cannot encode */
      }
    }
  }

  // Binarize alpha so Minecraft never multiplies text color by gray fringe pixels.
  const img = ctx.getImageData(0, 0, width, height);
  const d = img.data;
  for (let i = 0; i < d.length; i += 4) {
    if (d[i + 3] >= ALPHA_CUT) {
      d[i] = 255;
      d[i + 1] = 255;
      d[i + 2] = 255;
      d[i + 3] = 255;
    } else {
      d[i + 3] = 0;
    }
  }
  ctx.putImageData(img, 0, 0);

  fs.mkdirSync(path.dirname(outPngPath), { recursive: true });
  fs.writeFileSync(outPngPath, canvas.toBuffer('image/png'));
  return outPngPath;
}

function pixelFontDefaultJson(pngFile) {
  return {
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
        type: 'bitmap',
        file: `xclientfont:${pngFile}`,
        ascent: 7,
        height: 8,
        chars: CHAR_ROWS,
      },
      { type: 'reference', id: 'minecraft:include/unifont' },
    ],
  };
}

if (require.main === module) {
  const dir = __dirname;
  const ttf = path.join(dir, 'puffy_pixel.ttf');
  const png = path.join(dir, 'puffy_pixel.png');
  bakePixelFont(ttf, png);
  console.log(`Wrote ${png}`);
}

module.exports = { bakePixelFont, pixelFontDefaultJson, CHAR_ROWS };
