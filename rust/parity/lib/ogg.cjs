/**
 * ffmpeg's Ogg muxer picks a random stream serial number on every run, so two conversions of
 * the same sound differ in those 4 bytes per page (and the page checksums). Compare Ogg files
 * by their bytes with the serial and checksum fields zeroed; the audio must match exactly.
 */
const crypto = require('crypto');

function isOgg(buf) {
  return buf.length >= 27 && buf.toString('latin1', 0, 4) === 'OggS';
}

function oggSummary(buf) {
  const copy = Buffer.from(buf);
  let off = 0;
  let pages = 0;
  while (off + 27 <= copy.length && copy.toString('latin1', off, off + 4) === 'OggS') {
    copy.fill(0, off + 14, off + 18); // serial number
    copy.fill(0, off + 22, off + 26); // CRC
    const segments = copy[off + 26];
    if (off + 27 + segments > copy.length) break;
    let body = 0;
    for (let i = 0; i < segments; i++) body += copy[off + 27 + i];
    off += 27 + segments + body;
    pages += 1;
  }
  return { ogg: `${copy.length} bytes, ${pages} pages`, hash: crypto.createHash('sha1').update(copy).digest('hex') };
}

/** Replace `data:audio/ogg;base64,…` in a JSON text with the Ogg summary. */
function oggDataUrls(text) {
  return text.replace(/data:audio\/ogg;base64,([A-Za-z0-9+/=]+)/g, (all, b64) => {
    const buf = Buffer.from(b64, 'base64');
    return isOgg(buf) ? `ogg:${JSON.stringify(oggSummary(buf)).replace(/"/g, "'")}` : all;
  });
}

module.exports = { isOgg, oggSummary, oggDataUrls };
