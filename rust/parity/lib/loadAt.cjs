/**
 * Load an electron/*.cjs module as if it lived in another folder, so code that finds its
 * assets through __dirname (cape gallery, bundled HUD mods, the totem template) reads a
 * fixture instead. Relative requires still resolve to the real electron/ folder.
 */
const fs = require('fs');
const path = require('path');
const vm = require('vm');

const ELECTRON = path.resolve(__dirname, '..', '..', '..', 'electron');

function loadAt(file, dirname) {
  const src = fs.readFileSync(path.join(ELECTRON, file), 'utf8');
  const fn = vm.compileFunction(src, ['exports', 'require', 'module', '__filename', '__dirname'], { filename: file });
  const mod = { exports: {} };
  const req = (p) => require(p.startsWith('.') ? path.join(ELECTRON, p) : require.resolve(p, { paths: [ELECTRON] }));
  fn(mod.exports, req, mod, path.join(dirname, file), dirname);
  return mod.exports;
}

module.exports = { loadAt, ELECTRON };
