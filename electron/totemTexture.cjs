const fs = require('fs');
const path = require('path');
const { readPngRgba, writePngRgba } = require('./elytraBake.cjs');

const SIZE = 16;

function templatePath() {
  return path.join(__dirname, 'assets', 'totem-item.png');
}

function pixel(rgba, w, x, y) {
  const o = (y * w + x) * 4;
  return [rgba[o], rgba[o + 1], rgba[o + 2], rgba[o + 3]];
}

function setPixel(rgba, w, x, y, r, g, b, a) {
  const h = (rgba.length / 4 / w) | 0;
  if (x < 0 || y < 0 || x >= w || y >= h) return;
  const o = (y * w + x) * 4;
  rgba[o] = r;
  rgba[o + 1] = g;
  rgba[o + 2] = b;
  rgba[o + 3] = a;
}

function isSkinLayout(width, height) {
  return width === 64 && (height === 64 || height === 32);
}

function isNearBlack(r, g, b, a) {
  if (a < 8) return true;
  return r <= 24 && g <= 24 && b <= 24;
}

function punchEdgeBackground(rgba, w, h) {
  const seen = new Uint8Array(w * h);
  const stack = [];
  const push = (x, y) => {
    if (x < 0 || y < 0 || x >= w || y >= h) return;
    const i = y * w + x;
    if (seen[i]) return;
    seen[i] = 1;
    stack.push(i);
  };
  for (let x = 0; x < w; x++) {
    push(x, 0);
    push(x, h - 1);
  }
  for (let y = 0; y < h; y++) {
    push(0, y);
    push(w - 1, y);
  }
  while (stack.length) {
    const i = stack.pop();
    const o = i * 4;
    const r = rgba[o];
    const g = rgba[o + 1];
    const b = rgba[o + 2];
    const a = rgba[o + 3];
    if (!isNearBlack(r, g, b, a)) continue;
    rgba[o + 3] = 0;
    const x = i % w;
    const y = (i / w) | 0;
    push(x + 1, y);
    push(x - 1, y);
    push(x, y + 1);
    push(x, y - 1);
  }
}

function bounds(rgba, w, h) {
  let minX = w;
  let minY = h;
  let maxX = -1;
  let maxY = -1;
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      if (rgba[(y * w + x) * 4 + 3] < 12) continue;
      if (x < minX) minX = x;
      if (y < minY) minY = y;
      if (x > maxX) maxX = x;
      if (y > maxY) maxY = y;
    }
  }
  if (maxX < minX) return { x: 0, y: 0, w, h };
  return { x: minX, y: minY, w: maxX - minX + 1, h: maxY - minY + 1 };
}

function scaleToSquare(src, sw, sh, box, size) {
  const out = Buffer.alloc(size * size * 4);
  const fit = Math.min(size / box.w, size / box.h);
  const dw = Math.max(1, Math.round(box.w * fit));
  const dh = Math.max(1, Math.round(box.h * fit));
  const ox = Math.floor((size - dw) / 2);
  const oy = Math.floor((size - dh) / 2);
  for (let y = 0; y < dh; y++) {
    for (let x = 0; x < dw; x++) {
      const sx = box.x + Math.min(box.w - 1, Math.floor((x * box.w) / dw));
      const sy = box.y + Math.min(box.h - 1, Math.floor((y * box.h) / dh));
      const [r, g, b, a] = pixel(src, sw, sx, sy);
      if (a < 8) continue;
      setPixel(out, size, ox + x, oy + y, r, g, b, a);
    }
  }
  return out;
}

function loadTemplateRgba() {
  const file = templatePath();
  if (!fs.existsSync(file)) {
    const blank = Buffer.alloc(SIZE * SIZE * 4);
    return { width: SIZE, height: SIZE, rgba: blank };
  }
  const img = readPngRgba(fs.readFileSync(file));
  if (img.width === SIZE && img.height === SIZE) return img;
  punchEdgeBackground(img.rgba, img.width, img.height);
  return {
    width: SIZE,
    height: SIZE,
    rgba: scaleToSquare(img.rgba, img.width, img.height, bounds(img.rgba, img.width, img.height), SIZE),
  };
}

function mixPx(base, over) {
  if (!over || over[3] < 12) return base;
  const t = over[3] / 255;
  return [
    Math.round(over[0] * t + base[0] * (1 - t)),
    Math.round(over[1] * t + base[1] * (1 - t)),
    Math.round(over[2] * t + base[2] * (1 - t)),
    Math.max(base[3], over[3]),
  ];
}

function sampleBox(skin, box, u, v) {
  if (!box) return [0, 0, 0, 0];
  const uu = Math.min(0.999, Math.max(0, u));
  const vv = Math.min(0.999, Math.max(0, v));
  const sx = box.x + Math.min(box.w - 1, Math.floor(uu * box.w));
  const sy = box.y + Math.min(box.h - 1, Math.floor(vv * box.h));
  return pixel(skin.rgba, skin.width, sx, sy);
}

function isSlimSkin(skin) {
  if (skin.width !== 64 || skin.height < 64) return false;
  const [, , , a] = pixel(skin.rgba, skin.width, 50, 16);
  return a < 64;
}

function sampleLimb(skin, box, over, u, v, mirror) {
  const uu = mirror ? 1 - u : u;
  return mixPx(sampleBox(skin, box, uu, v), sampleBox(skin, over, uu, v));
}

function unit(i, n) {
  if (n <= 1) return 0.5;
  return Math.min(1, Math.max(0, i / (n - 1)));
}

function bakeSkinOntoTotem(skin) {
  const tpl = loadTemplateRgba();
  const out = Buffer.alloc(SIZE * SIZE * 4);
  const slim = isSlimSkin(skin);
  const aw = slim ? 3 : 4;
  const tall = skin.height >= 64;
  const mirrorLeft = !tall;
  const head = { x: 8, y: 8, w: 8, h: 8 };
  const hat = { x: 40, y: 8, w: 8, h: 8 };
  const body = { x: 20, y: 20, w: 8, h: 12 };
  const bodyOver = tall ? { x: 20, y: 36, w: 8, h: 12 } : null;
  const armR = { x: 44, y: 20, w: aw, h: 12 };
  const armROver = tall ? { x: 44, y: 36, w: aw, h: 12 } : null;
  const armL = tall ? { x: 36, y: 52, w: aw, h: 12 } : armR;
  const armLOver = tall ? { x: 52, y: 52, w: aw, h: 12 } : null;
  const legR = { x: 4, y: 20, w: 4, h: 12 };
  const legROver = tall ? { x: 4, y: 36, w: 4, h: 12 } : null;
  const legL = tall ? { x: 20, y: 52, w: 4, h: 12 } : legR;
  const legLOver = tall ? { x: 4, y: 52, w: 4, h: 12 } : null;
  const shirtFallback = sampleBox(skin, body, 0.5, 0.25);

  for (let y = 0; y < SIZE; y++) {
    for (let x = 0; x < SIZE; x++) {
      if (pixel(tpl.rgba, SIZE, x, y)[3] < 8) continue;
      let c;
      if (y <= 7) {
        const u = unit(x - 4, 8);
        const v = unit(y, 8);
        c = mixPx(sampleBox(skin, head, u, v), sampleBox(skin, hat, u, v));
      } else if (y <= 10 && x <= 3) {
        c = sampleLimb(skin, armR, armROver, unit(x, 4), unit(y - 8, 3), false);
      } else if (y <= 10 && x >= 12) {
        c = sampleLimb(skin, armL, armLOver, unit(x - 12, 3), unit(y - 8, 3), mirrorLeft);
      } else if (y >= 13) {
        if (x <= 7) c = sampleLimb(skin, legR, legROver, unit(x - 5, 3), unit(y - 13, 3), false);
        else c = sampleLimb(skin, legL, legLOver, unit(x - 8, 3), unit(y - 13, 3), mirrorLeft);
      } else {
        const u = unit(x - 4, 8);
        const v = 0.2 + unit(y - 8, 5) * 0.55;
        c = mixPx(sampleBox(skin, body, u, v), sampleBox(skin, bodyOver, u, v));
      }
      if (!c || c[3] < 12) c = shirtFallback;
      setPixel(out, SIZE, x, y, c[0], c[1], c[2], 255);
    }
  }
  return writePngRgba(SIZE, SIZE, out);
}

function spriteFromImage(img) {
  const rgba = Buffer.from(img.rgba);
  punchEdgeBackground(rgba, img.width, img.height);
  const box = bounds(rgba, img.width, img.height);
  return writePngRgba(SIZE, SIZE, scaleToSquare(rgba, img.width, img.height, box, SIZE));
}

function toTotemItemPng(pngBuffer) {
  const img = readPngRgba(pngBuffer);
  if (img.width === SIZE && img.height === SIZE) {
    const rgba = Buffer.from(img.rgba);
    punchEdgeBackground(rgba, img.width, img.height);
    return writePngRgba(SIZE, SIZE, rgba);
  }
  if (isSkinLayout(img.width, img.height)) return bakeSkinOntoTotem(img);
  return spriteFromImage(img);
}

function hasOpaqueBlackCorner(pngBuffer) {
  try {
    const img = readPngRgba(pngBuffer);
    const a = img.rgba[3];
    return a > 8 && isNearBlack(img.rgba[0], img.rgba[1], img.rgba[2], a);
  } catch {
    return false;
  }
}

function needsTotemFix(pngBuffer) {
  try {
    const img = readPngRgba(pngBuffer);
    if (isSkinLayout(img.width, img.height) || img.width > 32 || img.height > 32) return true;
    return hasOpaqueBlackCorner(pngBuffer);
  } catch {
    return false;
  }
}

function punchTransparentPng(pngBuffer) {
  const img = readPngRgba(pngBuffer);
  const rgba = Buffer.from(img.rgba);
  punchEdgeBackground(rgba, img.width, img.height);
  return writePngRgba(img.width, img.height, rgba);
}

function previewTargets() {
  return [
    path.join(__dirname, 'assets', 'totem-preview.png'),
    path.join(__dirname, '..', 'public', 'totem-preview.png'),
    path.join(__dirname, '..', 'src', 'assets', 'totem-preview.png'),
  ];
}

function makePreviewTransparent() {
  const src = previewTargets().find((file) => fs.existsSync(file));
  if (!src) throw new Error('totem-preview.png missing');
  const png = punchTransparentPng(fs.readFileSync(src));
  for (const dest of previewTargets()) {
    fs.mkdirSync(path.dirname(dest), { recursive: true });
    fs.writeFileSync(dest, png);
  }
  const item = spriteFromImage(readPngRgba(png));
  fs.writeFileSync(templatePath(), item);
  return { preview: src, item: templatePath() };
}

function buildTemplateFromPreview() {
  return makePreviewTransparent().item;
}

module.exports = {
  SIZE,
  toTotemItemPng,
  needsTotemFix,
  bakeSkinOntoTotem,
  templatePath,
  punchTransparentPng,
  makePreviewTransparent,
  buildTemplateFromPreview,
};
