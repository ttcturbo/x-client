/**
 * PNG helpers for the parity cases: build test images (valid, odd, broken), and reduce a PNG
 * to { width, height, pixels hash } after checking every chunk's CRC, so two encoders that
 * compress differently still compare equal while a broken file does not.
 */
const crypto = require('crypto');
const zlib = require('zlib');
const path = require('path');
const { readPngRgba, writePngRgba } = require(path.join(__dirname, '..', '..', '..', 'electron', 'elytraBake.cjs'));

const SIG = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]);

function crc32(buf) {
  let c = ~0;
  for (let i = 0; i < buf.length; i++) {
    c ^= buf[i];
    for (let k = 0; k < 8; k++) c = (c >>> 1) ^ (0xedb88320 & -(c & 1));
  }
  return ~c >>> 0;
}

function chunk(type, data) {
  const body = Buffer.concat([Buffer.from(type, 'latin1'), data]);
  const out = Buffer.alloc(12 + data.length);
  out.writeUInt32BE(data.length, 0);
  body.copy(out, 4);
  out.writeUInt32BE(crc32(body), 8 + data.length);
  return out;
}

/** A PNG that every decoder reads the same way: chunk structure and CRCs are checked. */
function summarize(buf) {
  if (!Buffer.isBuffer(buf)) buf = Buffer.from(buf, 'base64');
  if (!buf.subarray(0, 8).equals(SIG)) return { notPng: buf.toString('base64').slice(0, 80) };
  let off = 8;
  let sawEnd = false;
  while (off + 12 <= buf.length) {
    const len = buf.readUInt32BE(off);
    if (off + 12 + len > buf.length) return { badStructure: true };
    const body = buf.subarray(off + 4, off + 8 + len);
    if (buf.readUInt32BE(off + 8 + len) !== crc32(body)) return { badCrc: true };
    if (body.toString('latin1', 0, 4) === 'IEND') sawEnd = true;
    off += 12 + len;
  }
  if (!sawEnd || off !== buf.length) return { badStructure: true };
  let img;
  try {
    img = readPngRgba(buf);
  } catch (err) {
    return { undecodable: errorClass(err) };
  }
  return { png: `${img.width}x${img.height}`, pixels: crypto.createHash('sha1').update(img.rgba).digest('hex') };
}

/** Random image content in a valid RGBA PNG, with shapes that matter to the callers. */
function rgbaImage(rng, w, h) {
  const rgba = Buffer.alloc(w * h * 4);
  const style = rng.int(4);
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const o = (y * w + x) * 4;
      const edge = x < 2 || y < 2 || x >= w - 2 || y >= h - 2;
      if (style === 0 && edge) continue; // transparent border
      if (style === 1 && edge) {
        rgba[o + 3] = 255; // black border to punch out
        continue;
      }
      rgba[o] = rng.int(256);
      rgba[o + 1] = rng.int(256);
      rgba[o + 2] = rng.int(256);
      rgba[o + 3] = rng.pick([0, 7, 8, 11, 12, 63, 64, 200, 255, 255, 255]);
      if (style === 2 && rng.chance(0.3)) rgba.fill(rng.int(25), o, o + 3);
    }
  }
  return rgba;
}

function validPng(rng, w, h) {
  return writePngRgba(w, h, rgbaImage(rng, w, h));
}

/** Decoder stress: colour types, filters, palettes, short data, odd chunks. */
function oddPng(rng) {
  const w = rng.int(6) + 1;
  const h = rng.int(6) + 1;
  const colorType = rng.pick([0, 2, 3, 4, 6, 6, 9]);
  const bitDepth = rng.pick([8, 8, 8, 8, 16, 1]);
  const bpp = colorType === 2 ? 3 : colorType === 6 ? 4 : colorType === 3 || colorType === 0 ? 1 : 4;
  const rows = [];
  for (let y = 0; y < h; y++) {
    const row = Buffer.alloc(1 + w * bpp);
    row[0] = rng.pick([0, 1, 2, 3, 4, 5]);
    for (let i = 1; i < row.length; i++) row[i] = rng.int(256);
    rows.push(row);
  }
  let raw = Buffer.concat(rows);
  if (rng.chance(0.15)) raw = raw.subarray(0, rng.int(raw.length + 1)); // too little image data
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = bitDepth;
  ihdr[9] = colorType;
  const parts = [SIG];
  const ihdrData = rng.chance(0.08) ? ihdr.subarray(0, rng.pick([3, 8, 9])) : ihdr;
  parts.push(rng.chance(0.05) ? chunk('IHDR'.replace('I', 'É'), ihdrData) : chunk('IHDR', ihdrData));
  if (colorType === 3 && rng.chance(0.85)) {
    const n = rng.int(80);
    parts.push(chunk('PLTE', Buffer.from(Array.from({ length: n }, () => rng.int(256)))));
    if (rng.chance(0.5)) parts.push(chunk('tRNS', Buffer.from(Array.from({ length: rng.int(10) }, () => rng.int(256)))));
  }
  if (rng.chance(0.2)) parts.push(chunk('tEXt', Buffer.from('Comment\0hi')));
  let z = zlib.deflateSync(raw, { level: rng.pick([0, 6, 9]) });
  const zr = rng.int(12);
  if (zr === 0) z = z.subarray(0, Math.max(0, z.length - rng.int(6) - 1)); // truncated stream
  else if (zr === 1) z = Buffer.concat([z, Buffer.from('trailing junk')]);
  else if (zr === 2) z[z.length - 1] ^= 1; // bad checksum
  else if (zr === 3) z = Buffer.from('not zlib at all');
  if (rng.chance(0.3) && z.length > 4) {
    const cut = rng.int(z.length);
    parts.push(chunk('IDAT', z.subarray(0, cut)), chunk('IDAT', z.subarray(cut)));
  } else parts.push(chunk('IDAT', z));
  if (rng.chance(0.9)) parts.push(chunk('IEND', Buffer.alloc(0)));
  let out = Buffer.concat(parts);
  if (rng.chance(0.05)) out = out.subarray(0, rng.int(40));
  if (rng.chance(0.03)) out = Buffer.from('GIF89a not a png at all, but long enough to pass the size check');
  return out;
}

function errorClass(err) {
  const m = String(err?.message || err);
  return m === 'Not a PNG' || m === 'Unsupported PNG (need 8-bit)' ? m : 'corrupt';
}

module.exports = { summarize, validPng, oddPng, rgbaImage, errorClass, SIG };
