/**
 * incompatibleMods.cjs vs xclient_core::incompatible_mods: random Fabric crash logs built
 * from real message shapes, with case changes, smart quotes, CRLF, noise and emoji.
 */
const MODS = [
  ['Sodium', 'sodium', '0.6.13'], ['OneConfig', 'oneconfig', '1.8.0'], ['PolyCompose', 'polycompose', '1.0.2'],
  ['Fabric API', 'fabric-api', '0.100.0+26.2'], ['Ünï 😀 Mod', 'unimod', '2.0'], ['Iris', 'iris', '1.8.1'],
];
const Q = ["'", '‘', '’'];

function line(rng) {
  const [t, s, v] = rng.pick(MODS);
  const [t2, s2] = rng.pick(MODS);
  const q = () => rng.pick(Q);
  const shapes = [
    () => `Mod '${t}' (${s}) ${v} requires any 26.2.x version of 'Minecraft', but the version currently present is 26.3.`,
    () => `Mod '${t}' (${s}) ${v} is incompatible with any version before 1.9.0 of mod ${q()}${t2}${q()} (${s2}), yet a conflicting version is present: 1.8.0!`,
    () => `Mod '${t}' (${s}) ${v} requires version 2.1.0 or later of ${q()}${t2}${q()} (${s2}), but only the wrong version is present: 2.0.0!`,
    () => `Mod '${t}' (${s}) ${v} requires version 2.1.0 or later of compose-multiplatform, which is missing!`,
    () => `Mod '${t}' (${s}) ${v} requires any version of mod ${q()}${t2}${q()} (${s2}), which is missing!`,
    () => `\t - Replace mod ${q()}${t2}${q()} (${s2}) 1.8.0 with version 1.9.0 or later.`,
    () => `\t - Install ${s2}, version 2.1.0 or later.`,
    () => `\t - Install ${s2}, version   3.0 OR LATER ..  `,
    () => 'Incompatible mods found!',
    () => 'net.fabricmc.loader.impl.discovery.ModResolutionException: Mod resolution encountered an incompatible mod set!',
    () => `Error analyzing [C:\\Users\\x\\.xclient\\mods\\${rng.pick(['Sodium.jar', 'iris-1.8.JAR', 'ü😀.jar'])}]: The process cannot access the file because it is being used by another process`,
    () => 'Mod discovery failed!',
    () => '[12:00:01] [main/INFO]: Loading Minecraft 26.3 with Fabric Loader 0.17.2',
    () => 'random noise line with fabric api mentioned',
    () => `Some mods are incompatible with each other: ${t} and ${t2}`,
    () => `😀`.repeat(rng.int(1200)),
    () => '',
  ];
  let l = rng.pick(shapes)();
  if (rng.chance(0.1)) l = l.toUpperCase();
  if (rng.chance(0.1)) l = l.toLowerCase();
  return l;
}

function log(rng) {
  const eol = rng.pick(['\n', '\r\n', '\r']);
  const text = Array.from({ length: rng.int(40) }, () => line(rng)).join(eol);
  return rng.chance(0.3) ? `${text}${rng.pick(['\r', '\r\n', '\n\r'])}` : text;
}

module.exports = {
  name: 'incompatibleMods',
  module: 'incompatibleMods.cjs',
  cases(rng, count) {
    const out = [];
    const n = Math.max(100, Math.floor(count / 3));
    for (let i = 0; i < n; i++) {
      const chunks = Array.from({ length: rng.int(3) + 1 }, () => (rng.chance(0.15) ? rng.pick([null, '']) : log(rng)));
      out.push({ fn: 'parseIncompatibleMods', args: chunks });
    }
    return out;
  },
};
