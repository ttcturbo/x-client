const fs = require('fs');
const path = require('path');

const OUT_DIR = __dirname;
const KEEP = new Set(['generate.cjs', 'oof.ogg']);

function main() {
  for (const name of fs.readdirSync(OUT_DIR)) {
    if (name.endsWith('.ogg') && !KEEP.has(name)) {
      fs.unlinkSync(path.join(OUT_DIR, name));
      console.log('removed', name);
    }
  }
  const oof = path.join(OUT_DIR, 'oof.ogg');
  if (!fs.existsSync(oof)) {
    console.error('oof.ogg is missing. Convert the Minecraft damage MP3 into this folder.');
    process.exit(1);
  }
  console.log('kept', path.basename(oof), fs.statSync(oof).size, 'bytes');
}

main();
