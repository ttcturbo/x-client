const fs = require('fs');
const zlib = require('zlib');

const PNG_SIG = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);

function crc32(buf) {
  let c = ~0;
  for (let i = 0; i < buf.length; i++) {
    c ^= buf[i];
    for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1));
  }
  return ~c >>> 0;
}

function paeth(a, b, c) {
  const p = a + b - c;
  const pa = Math.abs(p - a);
  const pb = Math.abs(p - b);
  const pc = Math.abs(p - c);
  if (pa <= pb && pa <= pc) return a;
  if (pb <= pc) return b;
  return c;
}

function readPngRgba(buf) {
  if (!buf || buf.length < 33 || !buf.subarray(0, 8).equals(PNG_SIG)) {
    throw new Error('Not a PNG');
  }
  let offset = 8;
  let width = 0;
  let height = 0;
  let bitDepth = 8;
  let colorType = 6;
  const idat = [];
  let plte = null;
  let trns = null;

  while (offset + 12 <= buf.length) {
    const len = buf.readUInt32BE(offset);
    const type = buf.toString('ascii', offset + 4, offset + 8);
    const data = buf.subarray(offset + 8, offset + 8 + len);
    offset += 12 + len;
    if (type === 'IHDR') {
      width = data.readUInt32BE(0);
      height = data.readUInt32BE(4);
      bitDepth = data[8];
      colorType = data[9];
    } else if (type === 'PLTE') {
      plte = data;
    } else if (type === 'tRNS') {
      trns = data;
    } else if (type === 'IDAT') {
      idat.push(data);
    } else if (type === 'IEND') {
      break;
    }
  }

  if (!width || !height || bitDepth !== 8) {
    throw new Error('Unsupported PNG (need 8-bit)');
  }

  const raw = zlib.inflateSync(Buffer.concat(idat));
  const bpp = colorType === 2 ? 3 : colorType === 6 ? 4 : colorType === 3 ? 1 : colorType === 0 ? 1 : 4;
  const stride = width * bpp;
  const rows = [];
  let p = 0;
  for (let y = 0; y < height; y++) {
    const filter = raw[p++];
    const row = Buffer.alloc(stride);
    raw.copy(row, 0, p, p + stride);
    p += stride;
    const prev = y ? rows[y - 1] : Buffer.alloc(stride);
    for (let i = 0; i < stride; i++) {
      const left = i >= bpp ? row[i - bpp] : 0;
      const up = prev[i];
      const upLeft = i >= bpp ? prev[i - bpp] : 0;
      let recon = row[i];
      if (filter === 1) recon = (recon + left) & 255;
      else if (filter === 2) recon = (recon + up) & 255;
      else if (filter === 3) recon = (recon + ((left + up) >> 1)) & 255;
      else if (filter === 4) recon = (recon + paeth(left, up, upLeft)) & 255;
      row[i] = recon;
    }
    rows.push(row);
  }

  const rgba = Buffer.alloc(width * height * 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const o = (y * width + x) * 4;
      if (colorType === 6) {
        rows[y].copy(rgba, o, x * 4, x * 4 + 4);
      } else if (colorType === 2) {
        rgba[o] = rows[y][x * 3];
        rgba[o + 1] = rows[y][x * 3 + 1];
        rgba[o + 2] = rows[y][x * 3 + 2];
        rgba[o + 3] = 255;
      } else if (colorType === 3) {
        const idx = rows[y][x];
        rgba[o] = plte[idx * 3];
        rgba[o + 1] = plte[idx * 3 + 1];
        rgba[o + 2] = plte[idx * 3 + 2];
        rgba[o + 3] = trns && idx < trns.length ? trns[idx] : 255;
      } else {
        const g = rows[y][x];
        rgba[o] = rgba[o + 1] = rgba[o + 2] = g;
        rgba[o + 3] = 255;
      }
    }
  }
  return { width, height, rgba };
}

function writePngRgba(width, height, rgba) {
  const stride = width * 4;
  const raw = Buffer.alloc((stride + 1) * height);
  for (let y = 0; y < height; y++) {
    raw[(stride + 1) * y] = 0;
    rgba.copy(raw, (stride + 1) * y + 1, y * stride, (y + 1) * stride);
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  const chunks = [PNG_SIG];
  const push = (type, data) => {
    const body = Buffer.concat([Buffer.from(type), data]);
    const chunk = Buffer.alloc(12 + data.length);
    chunk.writeUInt32BE(data.length, 0);
    body.copy(chunk, 4);
    chunk.writeUInt32BE(crc32(body), 8 + data.length);
    chunks.push(chunk);
  };
  push('IHDR', ihdr);
  push('IDAT', zlib.deflateSync(raw, { level: 9 }));
  push('IEND', Buffer.alloc(0));
  return Buffer.concat(chunks);
}

function pixel(rgba, w, x, y) {
  const o = (y * w + x) * 4;
  return [rgba[o], rgba[o + 1], rgba[o + 2], rgba[o + 3]];
}

function setPixel(rgba, w, x, y, r, g, b, a) {
  if (x < 0 || y < 0 || x >= w) return;
  const o = (y * w + x) * 4;
  rgba[o] = r;
  rgba[o + 1] = g;
  rgba[o + 2] = b;
  rgba[o + 3] = a;
}

function sample(rgba, w, h, x, y) {
  const sx = Math.max(0, Math.min(w - 1, x));
  const sy = Math.max(0, Math.min(h - 1, y));
  return pixel(rgba, w, sx, sy);
}

function shade([r, g, b, a], mul) {
  return [
    Math.max(0, Math.min(255, Math.round(r * mul))),
    Math.max(0, Math.min(255, Math.round(g * mul))),
    Math.max(0, Math.min(255, Math.round(b * mul))),
    a,
  ];
}

function copyScaled(src, sw, sh, sx, sy, sW, sH, dest, dw, dx, dy, dW, dH, tint = 1) {
  for (let y = 0; y < dH; y++) {
    for (let x = 0; x < dW; x++) {
      const u = sx + Math.floor((x * sW) / dW);
      const v = sy + Math.floor((y * sH) / dH);
      const [r, g, b, a] = shade(sample(src, sw, sh, u, v), tint);
      setPixel(dest, dw, dx + x, dy + y, r, g, b, a);
    }
  }
}

// Unused corner pixel stamped by scripts/make-xclient-elytra.cjs on capes
// that ship a hand-designed elytra, baking would overwrite it.
const ELYTRA_MARKER = { x: 63, y: 31, color: [88, 0, 88, 1] };

function hasDesignedElytra(rgba, width, height) {
  if (width < 64 || height < 32) return false;
  const [r, g, b, a] = pixel(rgba, width, ELYTRA_MARKER.x, ELYTRA_MARKER.y);
  const [mr, mg, mb, ma] = ELYTRA_MARKER.color;
  return r === mr && g === mg && b === mb && a === ma;
}

/**
 * Paint vanilla elytra UVs (texOffs 22,0, 10×20×2 box) from the cape faces
 * so X Client / custom capes look designed when flying.
 */
function bakeElytraRgba(rgba, width, height) {
  if (width < 64 || height < 32) return rgba;
  if (hasDesignedElytra(rgba, width, height)) return rgba;
  const out = Buffer.from(rgba);

  // Clear the elytra half so leftover duplicate cape panels don't bleed
  for (let y = 0; y < 32; y++) {
    for (let x = 22; x < 64; x++) {
      setPixel(out, width, x, y, 0, 0, 0, 0);
    }
  }

  // Cape faces: front (1,1) 10x16, back (12,1) 10x16
  // Elytra box W=10 H=20 D=2 at UV 22,0
  copyScaled(rgba, width, height, 1, 1, 10, 16, out, width, 24, 2, 10, 20, 1);
  copyScaled(rgba, width, height, 12, 1, 10, 16, out, width, 36, 2, 10, 20, 0.82);
  copyScaled(rgba, width, height, 1, 0, 10, 1, out, width, 24, 0, 10, 2, 0.9);
  copyScaled(rgba, width, height, 11, 0, 10, 1, out, width, 34, 0, 10, 2, 0.7);
  copyScaled(rgba, width, height, 0, 1, 1, 16, out, width, 22, 2, 2, 20, 0.75);
  copyScaled(rgba, width, height, 11, 1, 1, 16, out, width, 34, 2, 2, 20, 0.65);

  // Leading-edge highlight + trailing shadow so wings read as elytra, not a flat cape
  for (let y = 2; y < 22; y++) {
    const [r, g, b, a] = pixel(out, width, 24, y);
    if (a < 8) continue;
    setPixel(out, width, 24, y, ...shade([r, g, b, a], 1.18));
    const inner = pixel(out, width, 33, y);
    if (inner[3] >= 8) setPixel(out, width, 33, y, ...shade(inner, 0.72));
  }

  return out;
}

function bakeElytraPng(pngBuffer) {
  const { width, height, rgba } = readPngRgba(pngBuffer);
  const baked = bakeElytraRgba(rgba, width, height);
  return writePngRgba(width, height, baked);
}

function bakeElytraFile(filePath, destPath = filePath) {
  const baked = bakeElytraPng(fs.readFileSync(filePath));
  fs.writeFileSync(destPath, baked);
  return destPath;
}

module.exports = {
  bakeElytraPng,
  bakeElytraFile,
  readPngRgba,
  writePngRgba,
  ELYTRA_MARKER,
};
