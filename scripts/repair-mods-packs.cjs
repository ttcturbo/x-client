/**
 * One-shot repair: restore packs/mods into %APPDATA%\.xclient and fix pack.mcmeta.
 * Run: node scripts/repair-mods-packs.cjs
 */
const fs = require('fs');
const path = require('path');
const {
  ensurePackMetaCompatible,
  ensureResourcePacksReady,
} = require('../electron/resourcePacks.cjs');
const { forgetRemoved } = require('../electron/modOps.cjs');

const gameDir = path.join(process.env.APPDATA, '.xclient');
const packsDir = path.join(gameDir, 'resourcepacks');
const modsDir = path.join(gameDir, 'mods');
const libDir = path.join(gameDir, 'library-files');
const custom = path.join(process.env.USERPROFILE || '', 'custom-minecraft-pack');

fs.mkdirSync(packsDir, { recursive: true });
fs.mkdirSync(modsDir, { recursive: true });

const unblock = [
  { fileName: 'TransparentBlackUI.zip', title: 'transparentblackui', id: 'transparentblackui' },
  { fileName: 'RetroItems.zip', title: 'retroitems', id: 'retroitems' },
  { fileName: 'LowFire2px.zip', title: 'lowfire2px', id: 'lowfire2px' },
  { fileName: 'FpsBoost.zip', title: 'fpsboost', id: 'fpsboost' },
  { fileName: 'Donut Smp Essentials 1.0.zip' },
  { fileName: 'DonutSMP_AntiLeak_1.0.1.zip' },
  { fileName: 'balm-fabric-26.2-26.2.0.9.jar', title: 'balm' },
  { fileName: 'zoomify-2.16.3+26.2.jar', title: 'zoomify', id: 'w7ThoJFB' },
  { fileName: 'xaeroworldmap-fabric-26.2-1.46.1.jar', id: 'NcUtCpym' },
  { fileName: 'multi-key-bindings-1.3.5+26.2.jar', id: '2VF6JEnL' },
  { fileName: 'AnchorOptimizer-26.3.jar', id: 'Lpf6Rujk' },
  { fileName: 'shulkerboxtooltip-fabric-5.4.1+26.2.jar', id: '2M01OLQq' },
  { fileName: 'maptip-fabric-1.3.1-26.2.jar', id: '8BO6SrjN' },
  { fileName: 'fullbrightnesstoggle-26.2.0-4.6.jar' },
];
for (const hint of unblock) forgetRemoved(gameDir, hint);

const customPacks = [
  'TransparentBlackUI.zip',
  'RetroItems.zip',
  'LowFire2px.zip',
  'FpsBoost.zip',
];
for (const name of customPacks) {
  const src = path.join(custom, name);
  if (!fs.existsSync(src)) {
    console.log('missing custom', name);
    continue;
  }
  const dest = path.join(packsDir, name);
  fs.copyFileSync(src, dest);
  ensurePackMetaCompatible(dest);
  console.log('installed pack', name);
}

for (const name of fs.readdirSync(packsDir).filter((n) => /\.zip$/i.test(n))) {
  const full = path.join(packsDir, name);
  if (ensurePackMetaCompatible(full)) console.log('fixed meta', name);
}

const prefer = [
  'zoomify-2.16.3+26.2.jar',
  'xaeroworldmap-fabric-26.2-1.46.1.jar',
  'multi-key-bindings-1.3.5+26.2.jar',
  'shulkerboxtooltip-fabric-5.4.1+26.2.jar',
  'maptip-fabric-1.3.1-26.2.jar',
  'fullbrightnesstoggle-26.2.0-4.6.jar',
  'balm-fabric-26.2-26.2.0.9.jar',
  'collective-26.2.0-8.40.jar',
  'CreativeCore_FABRIC_v2.14.16_mc26.2.jar',
  'fabric-language-kotlin-1.14.1+kotlin.2.4.20.jar',
  'yet_another_config_lib_v3-3.9.7+26.2-fabric.jar',
  'cloth-config-26.2.155.jar',
  'ukulib-fabric-2.1.1+26.2.jar',
  'placeholder-api-3.1.0-beta.1+26.2.jar',
  'modmenu-20.0.3.jar',
  'fabric-api-0.161.0+26.2.jar',
  'voicechat-fabric-2.6.24+26.2.jar',
  'Marlow Crystal Optimizer.jar',
  'smallhands-26.+.jar',
];
for (const name of prefer) {
  const src = path.join(libDir, name);
  if (!fs.existsSync(src)) continue;
  const dest = path.join(modsDir, name);
  const disabled = `${dest}.disabled`;
  if (fs.existsSync(disabled) && !fs.existsSync(dest)) {
    try {
      fs.renameSync(disabled, dest);
    } catch {
      /* ignore */
    }
  }
  if (!fs.existsSync(dest) || fs.statSync(dest).size !== fs.statSync(src).size) {
    fs.copyFileSync(src, dest);
    console.log('restored mod', name);
  }
  if (fs.existsSync(disabled)) {
    try {
      fs.unlinkSync(disabled);
    } catch {
      /* ignore */
    }
  }
}

const packNames = fs
  .readdirSync(packsDir)
  .filter((n) => /\.zip$/i.test(n) && !/\.disabled$/i.test(n));
ensureResourcePacksReady(gameDir, packNames, { onLog: console.log });
console.log('packs enabled:', packNames.join(', '));

const active = fs
  .readdirSync(modsDir)
  .filter((n) => /\.jar$/i.test(n) && !/\.disabled$/i.test(n))
  .sort();
console.log('active mods:', active.length);
for (const n of active) console.log(' -', n);
