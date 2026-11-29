/**
 * capeProviderInject.cjs vs xclient_core::cape_provider: Cape Provider's config.json over
 * existing configs of every shape (other providers, an old X Client entry, active ids with
 * duplicates and junk, FROZEN animation, broken files), and installing Cape Provider + Fabric
 * API against a fake Modrinth (existing/disabled jars, 1.21.x fallbacks, missing builds).
 */
const path = require('path');
const { fakeApp } = require('../lib/fakeTime.cjs');

const ver = (version_number, filename, size) => ({ version_number, version_type: 'release', files: [{ filename, url: `$HOST/dl/file/${size}/3`, primary: true }] });
const MOCK = {
  'cape-provider': {
    '26.3': [ver('2.4.0', 'cape-provider-2.4.0.jar', 3000)],
    '1.21.1': [ver('2.1.0+1.21.1', 'cape-provider-2.1.0+1.21.1.jar', 3100)],
  },
  'fabric-api': {
    '26.3': [ver('0.130.0+26.3', 'fabric-api-0.130.0+26.3.jar', 3200)],
    '1.21': [ver('0.100+1.21', 'fabric-api-0.100+1.21.jar', 3300)],
  },
};

function config(rng) {
  const r = rng.int(10);
  if (r === 0) return rng.pick(['broken', 'null', '[1,2]', '"str"', '{"activeProviderIds":"abc"}']);
  const c = {};
  if (rng.chance(0.7)) {
    c.remoteCustomProviders = [
      { id: 'xclient', name: 'Old', uriTemplate: 'https://old/$id.png' },
      { id: 'other', name: 'Other', uriTemplate: 'https://other/$id' },
      null,
    ].filter(() => rng.chance(0.6));
  }
  if (rng.chance(0.7)) c.activeProviderIds = ['minecraft-capes', 'xclient', 'other', '', null, 'optifine', 'other', 5].filter(() => rng.chance(0.6));
  if (rng.chance(0.3)) c.animatedCapesHandling = rng.pick(['FROZEN', 'ON', '']);
  if (rng.chance(0.3)) c.someUserSetting = { keep: true };
  if (rng.chance(0.2)) c.onlyLoadForSelf = true;
  return JSON.stringify(c, null, 2);
}

function fixture(rng) {
  const fx = { '.keep': '' };
  if (rng.chance(0.6)) fx['game/config/cape-provider/config.json'] = config(rng);
  const mods = 'game/mods';
  if (rng.chance(0.4)) fx[`${mods}/fabric-api-0.120.0+26.2.jar`] = 'jar';
  if (rng.chance(0.3)) fx[`${mods}/cape-provider-1.0.jar`] = 'old cape';
  if (rng.chance(0.2)) fx[`${mods}/cape-provider-0.9.jar.disabled`] = 'disabled cape';
  if (rng.chance(0.2)) fx[`${mods}/Cape-Provider-old.JAR`] = 'old cape upper';
  if (rng.chance(0.1)) fx['appdata/.xclient/cape-provider-cache/cape-provider/cape-provider-cached.jar'] = { text: 'c'.repeat(2000), mtime: 1_700_000_000 };
  return fx;
}

module.exports = {
  name: 'capeProviderInject',
  module: 'capeProviderInject.cjs',
  mock: MOCK,
  errorClass: () => 'threw',
  before() {
    process.env.XCLIENT_CAPE_API = 'https://cdn.test/xclient';
  },
  after() {
    delete process.env.XCLIENT_CAPE_API;
  },
  node: {
    reset: () => require('../../../electron/httpGet.cjs').resetNetState(),
    writeConfig: (mod, [game]) => mod.writeCapeProviderConfig(game),
    async ensure(mod, [appData, game, mc]) {
      const logs = [];
      try {
        return { result: await mod.ensureCapeProvider(fakeApp(appData), game, mc, { onLog: (l) => logs.push(l) }), logs };
      } catch (err) {
        return { error: err?.code === 'LAUNCH_CANCELLED' ? 'cancelled' : 'threw', logs };
      }
    },
  },
  cases(rng, count) {
    const out = [{ fn: 'reset', args: [] }];
    for (let i = 0; i < Math.max(150, Math.floor(count / 6)); i++) {
      const k = rng.int(10);
      if (k === 0) out.push({ fn: 'reset', args: [] });
      else if (k < 4) out.push({ fn: 'writeConfig', args: ['$DIR\\game'], fixture: fixture(rng) });
      else {
        const args = ['$DIR\\appdata', '$DIR\\game'];
        const mc = rng.pick(['26.3', '26.3.1', '1.21.4', '1.21.1', '1.21', '9.9', '', null, undefined]);
        if (mc !== undefined) args.push(mc);
        out.push({ fn: 'ensure', args, fixture: fixture(rng) });
      }
    }
    return out;
  },
};
