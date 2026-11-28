/**
 * playtime.cjs vs xclient_core::playtime: random scripts of session calls on a fake clock,
 * including crash recovery of an orphaned session from playtime.json. The module state
 * (open session, profile) carries across cases on both sides, like in the app.
 */
const { install, uninstall, setNow, fakeApp } = require('../lib/fakeTime.cjs');

const BASE = 1_760_000_000_000;
const PROFILES = ['default', 'p1', 'p2', '', 'Ünï 😀', '12'];

function storeFile(rng, now) {
  const r = rng.int(10);
  if (r === 0) return 'not json';
  if (r === 1) return 'null';
  const profiles = {};
  for (const id of ['default', 'p1', '12']) {
    if (!rng.chance(0.5)) continue;
    profiles[id] = rng.pick([
      { totalMs: 5000, sessions: 2, lastPlayedAt: now - 1e6, extra: 'kept' },
      { totalMs: '12000', sessions: null },
      { totalMs: -50, sessions: 'x', lastPlayedAt: null },
      {},
    ]);
  }
  const active = rng.pick([
    null,
    null,
    { profileId: 'p1', startedAt: now - 5000, accumulatedMs: 3000 },
    { profileId: 'p2', startedAt: now - 400, accumulatedMs: 0 },
    { profileId: 'p1', startedAt: 'abc' },
    { startedAt: now - 9000 },
    { profileId: 'p1', startedAt: now + 100000, accumulatedMs: '2500' },
    { profileId: 7, startedAt: now - 2000 },
    [1, 2],
  ]);
  return JSON.stringify({ profiles, active }, null, rng.pick([0, 2]));
}

module.exports = {
  name: 'playtime',
  module: 'playtime.cjs',
  before: install,
  after: uninstall,
  node: {
    script(mod, [dir, ops]) {
      const app = fakeApp(dir);
      return ops.map(([op, arg]) => {
        switch (op) {
          case 'setNow': return setNow(arg) ?? null;
          case 'setLaunchProfile': return mod.setLaunchProfile(app, arg) ?? null;
          case 'startSession': return mod.startSession(app, arg) ?? null;
          case 'endSession': return mod.endSession(app);
          case 'getPlaytime': return mod.getPlaytime(app, arg);
          case 'hasActiveSession': return mod.hasActiveSession();
          case 'flush': return mod.flush(app);
          case 'checkpoint': return mod.hasActiveSession() ? (mod.flush(app), null) : null;
          default: throw new Error(op);
        }
      });
    },
  },
  cases(rng, count) {
    const out = [];
    let now = BASE;
    const n = Math.max(60, Math.floor(count / 10));
    for (let i = 0; i < n; i++) {
      now += rng.int(5000);
      const ops = [['setNow', now]];
      for (let k = rng.int(8) + 1; k > 0; k--) {
        if (rng.chance(0.4)) {
          now += rng.pick([0, 300, 999, 1000, 4000, 60000]);
          ops.push(['setNow', now]);
        }
        const r = rng.int(8);
        const p = rng.pick(PROFILES);
        ops.push(
          [['startSession', p], ['endSession'], ['getPlaytime', p], ['hasActiveSession'], ['flush'], ['checkpoint'], ['setLaunchProfile', p], ['getPlaytime', '']][r],
        );
      }
      const fx = rng.chance(0.6) ? { '.xclient/playtime.json': storeFile(rng, now) } : { '.keep': '' };
      out.push({ fn: 'script', args: ['$DIR', ops], fixture: fx });
    }
    return out;
  },
};
