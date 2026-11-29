/**
 * hudBridgeInject.cjs vs xclient_core::hud_bridge: scripts of HUD-mod installs against a fake
 * install (bundled jars, 26.3 builds, dev build folders) and a game folder holding older,
 * newer, sources and leftover view-model jars, across Minecraft versions and loaders; plus the
 * JSON bridges the HUD mods write, on a fake clock.
 */
const path = require('path');
const { loadAt } = require('../lib/loadAt.cjs');
const { install, uninstall, setNow, fakeApp } = require('../lib/fakeTime.cjs');

const BASE = 1_760_000_000_000;
const ELECTRON = 'repo/app/electron';
const MODS = ['xclient-hud', 'xclient-title', 'armor-hud', 'fps-hud', 'xclient-video'];
const VERSIONS = ['1.0', '1.2.0', '1.10', '2.0.1', '0.9', '1.2', 'x'];
const MC = ['26.2', '26.2', '26.3', '26.3', '26.3.1', ' 26.2 ', '26.2-rc1', '26.4', '1.21.11', '1.21.11-pre', '1.21.1', '26.20', null, 5];
const LOADERS = ['fabric', 'fabric', 'Fabric', 'quilt', 'forge', '', null];

function jar(rng, id) {
  const v = rng.pick(VERSIONS);
  const suffix = rng.chance(0.08) ? rng.pick(['-sources', '-dev', '-JAVADOC']) : '';
  return `${id}-${v}${suffix}.${rng.chance(0.9) ? 'jar' : 'JAR'}`;
}

function put(fx, rng, dir, n) {
  for (let i = 0; i < n; i++) {
    const id = rng.pick(MODS);
    const name = jar(rng, id);
    fx[`${dir}/${name}`] = { text: `jar ${dir} ${name} ${rng.int(3)}`, mtime: 1_700_000_000 + rng.int(4) * 100 };
  }
}

function fixture(rng, now) {
  const fx = { '.keep': '' };
  if (rng.chance(0.9)) put(fx, rng, `${ELECTRON}/assets/mods`, rng.int(7));
  if (rng.chance(0.5)) put(fx, rng, `${ELECTRON}/assets/mods/26.3`, rng.int(5));
  if (rng.chance(0.3)) put(fx, rng, 'repo/custom minecraft pack/xclient-hud/build/libs', rng.int(3));
  if (rng.chance(0.2)) put(fx, rng, 'repo/app/custom minecraft pack/fps-hud/build/libs', rng.int(3));
  if (rng.chance(0.2)) put(fx, rng, 'repo/electron/assets/mods', rng.int(3));
  if (rng.chance(0.15)) put(fx, rng, 'custom minecraft pack/armor-hud/build/libs', rng.int(3));
  if (rng.chance(0.8)) put(fx, rng, 'game/mods', rng.int(6));
  if (rng.chance(0.4)) put(fx, rng, 'appdata/.xclient/mods', rng.int(4));
  if (rng.chance(0.3)) fx[`game/mods/${rng.pick(['xclient-viewmodel-1.0.jar', 'xclient-viewmodel-2.jar.disabled', 'XCLIENT-VIEWMODEL-1xjar'])}`] = 'old';
  if (rng.chance(0.3)) fx['game/mods/.xclient-mods-built-for'] = rng.pick(['26.2', '26.3', ' 26.3\n', '', '1.21']);
  if (rng.chance(0.05)) fx[`game/mods/${rng.pick(['fps-hud-0.1.jar', 'xclient-video-0.1.jar'])}/`] = { dir: true };
  if (rng.chance(0.4)) fx['appdata/.xclient/hud-armor.json'] = { text: rng.pick(['{"helmet":1}', 'bad', 'null']), mtime: (now - rng.pick([0, 1000, 3999, 4000, 4001, 9000])) / 1000 };
  if (rng.chance(0.4)) fx['appdata/.xclient/hud-fps.json'] = { text: rng.pick(['{"fps":144}', '[1]']), mtime: (now - rng.pick([0, 2499.5, 2500, 2500.5, 5000])) / 1000 };
  if (rng.chance(0.3)) fx['appdata/.xclient/hud-armor-overlay.lock'] = '';
  if (rng.chance(0.2)) fx['appdata/.xclient/hud-fps-overlay.lock/'] = { dir: true };
  return fx;
}

function op(rng) {
  switch (rng.int(9)) {
    case 0: return ['syncOverlayLocks'];
    case 1: return ['writeSessionBridge', rng.pick([BASE - 5000, '123', 0, null, 'x'])];
    case 2: return ['readArmorBridge'];
    case 3: return ['readFpsBridge'];
    case 4: return ['isHudBridgeMod', rng.pick(['xclient-hud-1.jar', 'Armor-HUD-2.JAR', 'keystrokes-hud-.jar', 'crosshair-hud.jar', 'sodium.jar', null, 5])];
    case 5: return ['fabricHudSupported', rng.pick(MC), rng.pick(LOADERS)];
    default: {
      const o = {};
      if (rng.chance(0.95)) o.mcVersion = rng.pick(MC);
      if (rng.chance(0.95)) o.loader = rng.pick(LOADERS);
      return ['ensure', o];
    }
  }
}

module.exports = {
  name: 'hudBridgeInject',
  module: 'hudBridgeInject.cjs',
  before: install,
  after: uninstall,
  node: {
    script(_, [electronDir, appData, gameDir, ops]) {
      const mod = loadAt('hudBridgeInject.cjs', electronDir);
      const app = fakeApp(appData);
      return ops.map(([name, ...a]) => {
        switch (name) {
          case 'setNow': return setNow(a[0]) ?? null;
          case 'ensure': {
            const logs = [];
            try {
              return { result: mod.ensureHudBridgeMods(app, gameDir, { ...a[0], onLog: (m) => logs.push(m) }), logs };
            } catch {
              return { error: 'threw', logs };
            }
          }
          case 'syncOverlayLocks': return mod.syncOverlayLocks(app) ?? null;
          case 'writeSessionBridge': return mod.writeSessionBridge(app, a[0]) ?? null;
          case 'readArmorBridge': return mod.readArmorBridge(app);
          case 'readFpsBridge': return mod.readFpsBridge(app);
          case 'isHudBridgeMod': return mod.isHudBridgeMod(a[0]);
          case 'fabricHudSupported': return mod.fabricHudSupported(a[0], a[1]);
          default: throw new Error(name);
        }
      });
    },
  },
  normalize(r) {
    // Where a caught error's text is logged, only the fact that it failed has to match.
    return JSON.parse(JSON.stringify(r).replace(/Video mod skipped: [^"]*/g, 'Video mod skipped: <error>'));
  },
  cases(rng, count) {
    const out = [];
    for (let i = 0; i < Math.max(100, count / 6); i++) {
      const now = BASE + rng.int(5) * 1000;
      const ops = [['setNow', now], ...Array.from({ length: rng.int(4) + 1 }, () => op(rng))];
      const game = rng.chance(0.1) ? '$DIR\\appdata\\.xclient' : '$DIR\\game';
      const electron = `$DIR\\${ELECTRON.split('/').join('\\')}`;
      out.push({ fn: 'script', args: [electron, '$DIR\\appdata', game, ops], fixture: fixture(rng, now) });
    }
    return out;
  },
};
