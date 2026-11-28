/** launcherStore.cjs vs xclient_core::launcher_store. */
const { install, uninstall, withNow, fakeApp } = require('../lib/fakeTime.cjs');

const NOW = 1_750_000_000_000;
const ITEMS = [
  { id: 'sodium', title: 'Sodium', enabled: true, version: 1.0 },
  { id: 'ü😀', nested: { deep: [1, 2.5, null, 1e21] } },
  'plain string', 42, null, [], { '10': 'a', '2': 'b', z: 'c' },
];

function stateFile(rng) {
  const r = rng.int(8);
  if (r === 0) return 'not json';
  if (r === 1) return '"a string"';
  if (r === 2) return '[1,2]';
  if (r === 3) return 'null';
  return JSON.stringify({ savedAt: 1, library: [rng.pick(ITEMS)], profiles: [], activeProfileId: 'p1', extra: { x: 1.0 } }, null, 2);
}

module.exports = {
  name: 'launcherStore',
  module: 'launcherStore.cjs',
  before: install,
  after: uninstall,
  node: {
    loadLauncherState: (mod, [dir]) => mod.loadLauncherState(fakeApp(dir)),
    saveLauncherState: (mod, [dir, state]) => withNow(NOW, () => mod.saveLauncherState(fakeApp(dir), state)),
  },
  cases(rng, count) {
    const out = [];
    const n = Math.max(30, Math.floor(count / 10));
    for (let i = 0; i < n; i++) {
      const fx = rng.chance(0.8) ? { '.xclient/launcher-state.json': stateFile(rng) } : { '.keep': '' };
      out.push({ fn: 'loadLauncherState', args: ['$DIR'], fixture: fx });
    }
    for (let i = 0; i < n; i++) {
      const state = {};
      if (rng.chance(0.8)) state.library = rng.chance(0.8) ? Array.from({ length: rng.int(4) }, () => rng.pick(ITEMS)) : 'nope';
      if (rng.chance(0.8)) state.profiles = rng.chance(0.8) ? [{ id: 'p1', mods: ['a'] }] : { not: 'array' };
      if (rng.chance(0.8)) state.activeProfileId = rng.pick(['p1', '', 0, 7, true, null, { o: 1 }, 'ü']);
      if (rng.chance(0.2)) state.junk = 'ignored';
      out.push({ fn: 'saveLauncherState', args: ['$DIR', rng.chance(0.1) ? 'a string' : state], fixture: { '.keep': '' } });
    }
    return out;
  },
};
