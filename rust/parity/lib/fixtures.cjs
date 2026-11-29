/**
 * Build a folder from a fixture description, and read a folder back into a comparable form.
 *
 * Fixture: { "options.txt": "text", "resourcepacks/a.zip": { zip: { "pack.mcmeta": "..." } },
 *            "raw.bin": { bytes: "base64" } }
 * Zips are compared by their entries (name + content), not their bytes: two correct writers
 * can compress differently.
 */
const fs = require('fs');
const path = require('path');
const { summarize: pngSummary, SIG } = require('./pngTools.cjs');
const AdmZip = require(path.resolve(__dirname, '..', '..', '..', 'node_modules', 'adm-zip'));

/** Zip entries: a string (UTF-8), { bytes: base64 }, or { zip: {...} } for a jar inside a jar. */
function zipBuffer(entries) {
  const zip = new AdmZip();
  for (const [name, content] of Object.entries(entries)) {
    let data;
    if (typeof content === 'string') data = Buffer.from(content, 'utf8');
    else if (content.bytes != null) data = Buffer.from(content.bytes, 'base64');
    else data = zipBuffer(content.zip);
    zip.addFile(name, data);
  }
  return zip.toBuffer();
}

/**
 * { nbt: <prismarine-nbt value>, format?: 'big' | 'little', gzip?: true, cut?: n, patch?: [[at, byte]] }
 * written with prismarine-nbt itself; cut keeps the first n bytes, patch overwrites bytes.
 */
function nbtBuffer(spec) {
  const nbt = require(path.resolve(__dirname, '..', '..', '..', 'node_modules', 'prismarine-nbt'));
  // JSON can't hold BigInt: long values are given as strings.
  const big = (node) => {
    if (!node || typeof node !== 'object') return node;
    if (node.type === 'long') return { ...node, value: BigInt(node.value) };
    if (node.type === 'longArray') return { ...node, value: node.value.map((x) => BigInt(x)) };
    if (node.type === 'compound') return { ...node, value: Object.fromEntries(Object.entries(node.value).map(([k, v]) => [k, big(v)])) };
    if (node.type === 'list' && node.value?.type === 'compound') {
      return { ...node, value: { ...node.value, value: node.value.value.map((c) => big({ type: 'compound', value: c }).value) } };
    }
    if (node.type === 'list' && node.value?.type === 'long') return { ...node, value: { ...node.value, value: node.value.value.map((x) => BigInt(x)) } };
    return node;
  };
  let buf = nbt.writeUncompressed(big(spec.nbt), spec.format || 'big');
  for (const [at, byte] of spec.patch || []) if (at < buf.length) buf[at] = byte;
  if (spec.gzip) buf = require('zlib').gzipSync(buf);
  if (spec.cut != null) buf = buf.subarray(0, spec.cut);
  return buf;
}

function buildFixture(dir, fixture) {
  fs.mkdirSync(dir, { recursive: true });
  for (const [rel, spec] of Object.entries(fixture)) {
    const file = path.join(dir, rel);
    fs.mkdirSync(path.dirname(file), { recursive: true });
    if (typeof spec === 'string') fs.writeFileSync(file, spec, 'utf8');
    else if (spec.text != null) {
      fs.writeFileSync(file, spec.text, 'utf8');
      // Fixed modification time (seconds), for code that picks the newest file.
      if (spec.mtime != null) fs.utimesSync(file, spec.mtime, spec.mtime);
    }
    else if (spec.bytes != null) fs.writeFileSync(file, Buffer.from(spec.bytes, 'base64'));
    else if (spec.nbt) fs.writeFileSync(file, nbtBuffer(spec));
    else if (spec.zip) {
      const zip = new AdmZip();
      fs.writeFileSync(file, zipBuffer(spec.zip));
    } else if (spec.dir) fs.mkdirSync(file, { recursive: true });
    // Read-only (Windows' attribute; copied to the Rust side with the file).
    if (spec.readonly) fs.chmodSync(file, 0o444);
  }
}

function readZip(file) {
  try {
    const zip = new AdmZip(file);
    const out = {};
    for (const e of zip.getEntries()) out[e.entryName] = e.isDirectory ? null : e.getData().toString('base64');
    return { zip: out };
  } catch {
    return { bytes: fs.readFileSync(file).toString('base64') };
  }
}

function snapshot(dir) {
  const out = {};
  const walk = (d) => {
    if (!fs.existsSync(d)) return;
    for (const name of fs.readdirSync(d).sort()) {
      const full = path.join(d, name);
      const rel = path.relative(dir, full).replace(/\\/g, '/');
      if (fs.statSync(full).isDirectory()) {
        out[`${rel}/`] = 'dir';
        walk(full);
      } else if (/\.zip$/i.test(name)) out[rel] = readZip(full);
      else {
        const buf = fs.readFileSync(full);
        // PNGs: compared by pixels (after a chunk/CRC check), not by compressed bytes.
        // Ogg (ffmpeg output): compared without the random stream serial (lib/ogg.cjs).
        const { isOgg, oggSummary } = require('./ogg.cjs');
        out[rel] = buf.subarray(0, 8).equals(SIG) ? pngSummary(buf) : isOgg(buf) ? oggSummary(buf) : buf.toString('utf8');
      }
    }
  };
  walk(dir);
  return out;
}

module.exports = { buildFixture, snapshot, zipBuffer };
