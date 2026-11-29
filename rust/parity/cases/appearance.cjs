/**
 * appearance.cjs vs xclient_core::appearance: appearance.json in every shape, patches with
 * odd values and unknown keys, and the accent palette (the Node side reads the CSS variables
 * out of the renderer snippet).
 */
const { fakeApp } = require('../lib/fakeTime.cjs');

const COLORS = ['#a855f7', '#F43F5E', '#abc', '#ABC', ' #123456 ', '#12345', '#1234567', 'red', '', null, 5, '#zzzzzz', '#000', '#fff', '#7f7f7f', '#ffff00', '#00ff00', '#0000ff', '#808080', '#a0a0a0'];
const SCALES = [100, 75, 125, 74.5, 74.4, 124.5, 125.5, 99.5, -3, 1e300, '110', null, true, 0, 0.5];

function rand(rng) {
  const o = {};
  if (rng.chance(0.6)) o.uiScale = rng.pick(SCALES);
  if (rng.chance(0.6)) o.accentColor = rng.pick(COLORS);
  if (rng.chance(0.5)) o.accentMode = rng.pick(['rainbow', 'solid', 'Rainbow', '', null]);
  if (rng.chance(0.5)) o.militaryTime = rng.pick([true, false, 1, 0, 'yes', '', null]);
  if (rng.chance(0.15)) o.extra = rng.pick(['kept', 3, { a: 1 }]);
  if (rng.chance(0.05)) o['7'] = 'integer key';
  return o;
}

function randomHex(rng) {
  return `#${Array.from({ length: 6 }, () => '0123456789abcdef'[rng.int(16)]).join('')}`;
}

function paletteFromSnippet(js) {
  if (js.includes("classList.add('accent-rainbow')")) return { mode: 'rainbow' };
  const v = (name) => JSON.parse(js.split("setProperty('" + name + "', ")[1].split(");")[0]);
  return {
    mode: 'solid', accent: v('--accent'), bright: v('--accent-bright'), deep: v('--accent-deep'), soft: v('--accent-soft'),
    rgb: v('--accent-rgb'), lineAccent: v('--line-accent'), onAccent: v('--on-accent'), onAccentDeep: v('--on-accent-deep'),
  };
}

module.exports = {
  name: 'appearance',
  module: 'appearance.cjs',
  node: {
    loadAppearance: (mod, [dir]) => mod.loadAppearance(fakeApp(dir)),
    saveAppearance: (mod, args) => (args.length < 2 ? mod.saveAppearance(fakeApp(args[0])) : mod.saveAppearance(fakeApp(args[0]), args[1])),
    palette: (mod, [prefs]) => paletteFromSnippet(mod.accentCssSnippet(prefs)),
  },
  cases(rng, count) {
    const out = [];
    for (let i = 0; i < Math.max(80, count / 4); i++) {
      const fixture = { '.keep': '' };
      const r = rng.int(8);
      if (r < 5) fixture['.xclient/appearance.json'] = JSON.stringify(rand(rng));
      else if (r === 5) fixture['.xclient/appearance.json'] = rng.pick(['null', 'nope', '[]', '"x"', '{"accentColor":["#abc"]}']);
      const k = rng.int(3);
      if (k === 0) out.push({ fn: 'loadAppearance', args: ['$DIR'], fixture });
      else if (k === 1) {
        const args = ['$DIR'];
        if (rng.chance(0.9)) args.push(rng.pick([rand(rng), rand(rng), null, 5, [1, 2]]));
        out.push({ fn: 'saveAppearance', args, fixture });
      } else {
        // Every colour, so the light/dark ink switch is crossed many times.
        const prefs = rng.chance(0.1) ? rng.pick([null, 5]) : { ...rand(rng), accentColor: rng.chance(0.7) ? randomHex(rng) : rng.pick(COLORS) };
        out.push({ fn: 'palette', args: [prefs] });
      }
    }
    return out;
  },
};
