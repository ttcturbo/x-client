/**
 * xTotem.cjs vs xclient_core::x_totem: the animated X totem for many accent colours; frames
 * compared pixel by pixel (sin/cos/atan2/pow must round identically).
 */
const { summarize } = require('../lib/pngTools.cjs');

module.exports = {
  name: 'xTotem',
  module: 'xTotem.cjs',
  node: {
    generateXTotem(mod, [accent]) {
      const r = mod.generateXTotem(accent);
      return { png: r.png.toString('base64'), mcmeta: r.mcmeta, frames: r.frames };
    },
  },
  normalize(r) {
    return r.ok ? { ok: { ...r.ok, png: summarize(r.ok.png) } } : r;
  },
  cases(rng, count) {
    const out = [];
    for (let i = 0; i < Math.max(60, count / 20); i++) {
      const accent = rng.chance(0.8)
        ? `${rng.pick(['#', '', '##'])}${Array.from({ length: 6 }, () => '0123456789abcdefABCDEF'[rng.int(22)]).join('')}`
        : rng.pick([null, '', 'red', '#abc', 5, '#a855f7', ' #a855f7']);
      out.push({ fn: 'generateXTotem', args: [accent] });
    }
    return out;
  },
};
