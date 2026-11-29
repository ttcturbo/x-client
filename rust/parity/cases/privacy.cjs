/**
 * privacy.cjs vs xclient_core::privacy: privacy.json in every shape, patches of every type,
 * and the no-Electron-app case (null app: defaults, nothing written).
 */
const { fakeApp } = require('../lib/fakeTime.cjs');

const FILES = [
  '{"localOnly":false}', '{"localOnly":true}', '{"localOnly":"false"}', '{"localOnly":0}', '{}', 'null', '[]',
  '"x"', '5', 'not json', '﻿{"localOnly":false}', '{"localOnly":false,"extra":1}', '',
];
const PATCHES = [{}, { localOnly: false }, { localOnly: true }, { localOnly: 'no' }, { localOnly: null }, null, 5, 'x', [false], { other: 1 }];

module.exports = {
  name: 'privacy',
  module: 'privacy.cjs',
  node: {
    loadPrivacy: (mod, [dir]) => mod.loadPrivacy(dir == null ? null : fakeApp(dir)),
    isLocalOnly: (mod, [dir]) => mod.isLocalOnly(dir == null ? null : fakeApp(dir)),
    savePrivacy: (mod, args) => {
      const app = args[0] == null ? null : fakeApp(args[0]);
      if (args.length < 2) return mod.savePrivacy(app);
      try {
        return mod.savePrivacy(app, args[1]);
      } catch {
        throw new Error('TypeError');
      }
    },
  },
  cases(rng, count) {
    const out = [];
    for (let i = 0; i < Math.max(60, count / 10); i++) {
      const fixture = { '.keep': '' };
      const r = rng.int(10);
      if (r < 7) fixture['.xclient/privacy.json'] = rng.pick(FILES);
      else if (r === 7) fixture['.xclient/privacy.json/'] = { dir: true };
      const dir = rng.chance(0.1) ? null : '$DIR';
      const fn = rng.pick(['loadPrivacy', 'isLocalOnly', 'savePrivacy', 'savePrivacy']);
      const args = [dir];
      if (fn === 'savePrivacy' && rng.chance(0.85)) args.push(rng.pick(PATCHES));
      out.push({ fn, args, fixture });
    }
    return out;
  },
};
