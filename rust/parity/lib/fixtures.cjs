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
    else if (spec.zip) {
      const zip = new AdmZip();
      fs.writeFileSync(file, zipBuffer(spec.zip));
    } else if (spec.dir) fs.mkdirSync(file, { recursive: true });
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
        out[rel] = buf.subarray(0, 8).equals(SIG) ? pngSummary(buf) : buf.toString('utf8');
      }
    }
  };
  walk(dir);
  return out;
}

module.exports = { buildFixture, snapshot, zipBuffer };
