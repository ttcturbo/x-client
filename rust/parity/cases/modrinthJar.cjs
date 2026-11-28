/**
 * modrinthJar.cjs vs xclient_core::modrinth_jar, against a fake Modrinth API.
 * Covers release-over-beta, missing/odd files, failed and truncated downloads, the offline
 * cache fallback, and the shared "offline after two failures" state from httpGet.
 */
const big = (h) => `$HOST/dl/file/${3000 + h}/${h}`;
const ver = (version_number, version_type, files) => ({ version_number, version_type, files });
const file = (filename, url, primary) => ({ filename, url, primary });

const MOCK = {
  sodium: {
    '26.3.1': [ver('0.7-beta', 'beta', [file('sodium-beta.jar', big(1), true)]), ver('0.6', 'release', [file('sodium-0.6.jar', big(2), true)])],
    '26.3': [ver('0.5', 'release', [file('sodium-0.5.jar', big(3), true)])],
  },
  lithium: { '26.3.1': '500', '26.3': [ver('1.0', 'release', [file('lithium.jar', big(4), true)])] },
  'ferrite-core': { '26.3': [ver('7.0', 'release', [file('ferritecore-7.0.jar', big(5), true)])] },
  nofile: { '26.3.1': [ver('1', 'release', [])], '26.3': [ver('2', 'release', null)] },
  cutjar: { '26.3.1': [ver('1', 'release', [file('cut.jar', '$HOST/dl/cut/50000', true)])] },
  notfound: { '26.3.1': [ver('1', 'release', [file('nf.jar', '$HOST/dl/status/404', true)])] },
  'weird name/é': { '26.3.1': [ver('1', 'release', [file('..\\..\\evil.jar', big(6), true)])] },
  nofilename: {
    '26.3.1': [ver('1.2', 'release', [{ url: big(7), primary: true }])],
    '26.3': [ver(null, 'release', [{ url: big(8), primary: true }])],
    '1.0': [{ version_type: 'release', files: [{ url: big(9), primary: true }] }],
  },
  small: { '26.3.1': [ver('1', 'release', [file('small.jar', '$HOST/dl/file/500', true)])] },
  upper: { '26.3.1': [ver('1', 'release', [file('Upper.jar', big(10), true)])] },
  betaonly: { '26.3.1': [ver('b1', 'beta', [file('b1.jar', big(11), true)]), ver('a1', 'alpha', [file('a1.jar', big(12), true)])] },
  noprimary: { '26.3.1': [ver('1', 'release', [file('first.jar', big(13), false), file('second.jar', big(14), 0)])] },
  urlless: { '26.3.1': [ver('1', 'release', [file('u.jar', '', true)])], '26.3': [ver('2', 'release', [file('u2.jar', big(15), true)])] },
  dead: { '26.3.1': [ver('1', 'release', [file('dead.jar', 'http://127.0.0.1:1/dead.jar', true)])] },
};

const SLUGS = [...Object.keys(MOCK), 'Upper', 'missing-project'];
const GAMES = [['26.3.1', '26.3'], ['26.3.1', '26.3'], ['26.3'], ['26.3.1'], [], ['9.9'], [''], ['1.0']];
const LOADERS = [['fabric'], ['fabric'], ['fabric', 'quilt']];

function cacheFixture(rng, slug) {
  const fx = { '.keep': '' };
  const dir = `cache/${slug.toLowerCase()}`;
  if (rng.chance(0.4)) fx[`${dir}/old-1.jar`] = { text: 'o'.repeat(2000), mtime: 1_700_000_000 };
  if (rng.chance(0.3)) fx[`${dir}/old-2.JAR`] = { text: 'n'.repeat(2500), mtime: 1_700_000_500 };
  if (rng.chance(0.3)) fx[`${dir}/tiny.jar`] = { text: 'tiny', mtime: 1_800_000_000 };
  if (rng.chance(0.2)) fx[`${dir}/notes.txt`] = { text: 'x'.repeat(5000), mtime: 1_800_000_000 };
  if (rng.chance(0.1)) fx[`${dir}/folder.jar/`] = { dir: true };
  if (rng.chance(0.2)) fx[`${dir}/small.jar`] = { text: 's'.repeat(10), mtime: 1_700_000_000 };
  return fx;
}

module.exports = {
  name: 'modrinthJar',
  module: 'modrinthJar.cjs',
  mock: MOCK,
  errorClass: (err) => err?.code || 'THROW',
  node: {
    reset: () => require('../../../electron/httpGet.cjs').resetNetState(),
  },
  cases(rng, count) {
    const out = [{ fn: 'reset', args: [] }];
    const n = Math.max(80, Math.floor(count / 6));
    for (let i = 0; i < n; i++) {
      if (rng.chance(0.25)) {
        out.push({ fn: 'reset', args: [] });
        continue;
      }
      const slug = rng.pick(SLUGS);
      if (rng.chance(0.2)) {
        out.push({ fn: 'findCachedJar', args: ['$DIR\\cache', slug], fixture: cacheFixture(rng, slug) });
        continue;
      }
      out.push({
        fn: 'resolveModrinthJar',
        args: [slug, rng.pick(GAMES), rng.pick(LOADERS), '$DIR\\cache'],
        fixture: cacheFixture(rng, slug),
      });
    }
    return out;
  },
};
