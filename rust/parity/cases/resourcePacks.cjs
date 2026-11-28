/**
 * resourcePacks.cjs vs xclient_core::resource_packs.
 * Hand-picked edge cases plus seeded random ones: odd line endings, a BOM, broken JSON,
 * non-string entries, names with $ & " \ and emoji, and pack.mcmeta files of every shape.
 */
const ENTRIES = [
  'file/a.zip', 'file/b.zip', 'file/c.zip', 'vanilla', 'fabric', 'file/Faithful 32x.zip',
  'file/$&.zip', 'file/x$1y.zip', 'file/$$.zip', 'file/q"uote.zip', 'file/back\\slash.zip',
  'file/ünï©ødé.zip', 'file/😀.zip', 'file/ctl\u0001.zip', '', 'file/line\u2028sep.zip',
];

const OTHER_LINES = [
  'version:4325', 'gamma:1.0', 'lang:en_us', '', 'fov:0.0', '  resourcePacks:["file/indented.zip"]',
  'xresourcePacks:["file/nope.zip"]', 'resourcePacksX:["file/nope2.zip"]', 'key_key.jump:key.keyboard.space',
];

const TERMINATORS = ['\n', '\n', '\n', '\r\n', '\r\n', '\r', '\u2028'];

function packsValue(rng) {
  if (rng.chance(0.75)) {
    const arr = Array.from({ length: rng.int(6) }, () => rng.pick(ENTRIES));
    return rng.chance(0.15) ? ` ${JSON.stringify(arr)} ` : JSON.stringify(arr);
  }
  return rng.pick([
    '["a",', 'null', '{}', '"str"', '', '[1,2.50,null,true,[1,[2,null]],{"a":1}]', '[1e21,0.0000001,-0]',
    '[ "vanilla" , "file/a.zip" ]', 'not json', '[]', '["vanilla","vanilla"]',
  ]);
}

function optionsText(rng) {
  const lines = Array.from({ length: rng.int(5) }, () => rng.pick(OTHER_LINES));
  const packLines = rng.pick([0, 1, 1, 1, 2]);
  for (let i = 0; i < packLines; i++) lines.splice(rng.int(lines.length + 1), 0, `resourcePacks:${packsValue(rng)}`);
  if (rng.chance(0.4)) lines.splice(rng.int(lines.length + 1), 0, `incompatibleResourcePacks:${packsValue(rng)}`);
  let text = '';
  lines.forEach((l, i) => {
    text += (i ? rng.pick(TERMINATORS) : '') + l;
  });
  if (rng.chance(0.5)) text += rng.pick(TERMINATORS);
  if (rng.chance(0.1)) text += '  \t\u00a0';
  if (rng.chance(0.1)) text = `\ufeff${text}`;
  return text;
}

const NUMS = [1, 34, 0, -1, 64, 65, 70, '70', ' 80 ', 'abc', '', null, true, false, 1.5, [], [70], {}, 1e21, '0x50'];

function mcmetaText(rng) {
  const roll = rng.int(20);
  if (roll === 0) return 'not json {';
  if (roll === 1) return '{"pack":{"pack_format":1,"pack_format":80,"description":"dup"}}';
  if (roll === 2) return '{"pack":{"pack_format":34.0,"min_format":1E1,"max_format":-0,"description":"floats"}}';
  if (roll === 3) return JSON.stringify(rng.pick([{ pack: [] }, { pack: null }, { pack: 'x' }, [], 'str', { other: 1 }]));
  const pack = {};
  const keys = ['description', 'pack_format', 'min_format', 'max_format', 'supported_formats', 'extra'];
  for (const k of keys.sort(() => rng.next() - 0.5)) {
    if (!rng.chance(0.6)) continue;
    if (k === 'description') pack[k] = rng.pick(['A pack', 'ünï 😀 "q"', '', { text: 'x' }]);
    else if (k === 'extra') pack[k] = { nested: [1, 2, { deep: true }], s: 'v' };
    else if (k === 'supported_formats') {
      pack[k] = rng.pick([
        [15, 99], [15, 30], [70], [], null, 'x', 5, {},
        { min_inclusive: rng.pick(NUMS), max_inclusive: rng.pick(NUMS) },
        { max_inclusive: 90 },
      ]);
    } else pack[k] = rng.pick(NUMS);
  }
  const root = rng.chance(0.2) ? { filter: { block: [] }, pack, language: {} } : { pack };
  const text = rng.chance(0.5) ? JSON.stringify(root, null, rng.pick([2, 4])) : JSON.stringify(root);
  return rng.chance(0.1) ? `\ufeff${text}` : text;
}

function packZip(rng) {
  const entries = {};
  if (rng.chance(0.9)) entries['pack.mcmeta'] = mcmetaText(rng);
  if (rng.chance(0.5)) entries['assets/minecraft/textures/block/stone.txt'] = 'texture';
  if (rng.chance(0.2)) entries['sub/pack.mcmeta'] = '{"pack":{"pack_format":99}}';
  return { zip: entries };
}

const NAMES = ['a.zip', 'C:\\x\\y.zip', 'file/x.zip', 'a/b/', '', 'C:', 'C:\\', '\\\\server\\share\\p.zip', 'x\\', '..', 'Pack.ZIP', 'file/', 'file\\a.zip'];

module.exports = {
  name: 'resourcePacks',
  module: 'resourcePacks.cjs',
  node: {
    ensureResourcePacksReady(mod, [dir, wanted]) {
      const logs = [];
      const result = mod.ensureResourcePacksReady(dir, wanted, { onLog: (m) => logs.push(m) });
      return { result, logs };
    },
  },
  cases(rng, count) {
    const out = [];
    const n = Math.max(20, Math.floor(count / 6));
    for (const name of NAMES) out.push({ fn: 'packEntryName', args: [name] });
    for (let i = 0; i < n; i++) {
      const arr = Array.from({ length: rng.int(6) }, () => (rng.chance(0.1) ? rng.pick([1, null, true, 2.5]) : rng.pick(ENTRIES)));
      out.push({ fn: 'setPackInList', args: [arr, rng.pick(ENTRIES), rng.pick([true, false, true, false, 1, 0, '', null])] });
    }
    for (let i = 0; i < n * 2; i++) {
      out.push({ fn: 'setPackSelected', args: [optionsText(rng), rng.pick(ENTRIES), rng.chance(0.6)] });
    }
    for (let i = 0; i < n; i++) {
      const fixture = rng.chance(0.85) ? { 'options.txt': optionsText(rng) } : {};
      const names = Array.from({ length: rng.int(5) }, () => rng.pick([...NAMES, 'Faithful.zip', 'Faithful.zip', 'x$&.zip']));
      const dir = rng.pick(['$DIR', '$DIR', '$DIR\\new\\sub', '']);
      out.push({ fn: 'enableResourcePacksInOptions', args: [dir, names], fixture: { ...fixture, '.keep': '' } });
    }
    for (let i = 0; i < n; i++) {
      const kind = rng.int(12);
      if (kind === 0) out.push({ fn: 'ensurePackMetaCompatible', args: ['$DIR\\missing.zip'], fixture: { '.keep': '' } });
      else if (kind === 1) out.push({ fn: 'ensurePackMetaCompatible', args: ['$DIR\\p.txt'], fixture: { 'p.txt': 'x' } });
      else if (kind === 2) out.push({ fn: 'ensurePackMetaCompatible', args: ['$DIR\\bad.zip'], fixture: { 'bad.zip': { bytes: Buffer.from('PK\u0003\u0004 not really').toString('base64') } } });
      else out.push({ fn: 'ensurePackMetaCompatible', args: [`$DIR\\${rng.pick(['p.zip', 'P.ZIP'])}`], fixture: { [rng.pick(['p.zip', 'P.ZIP'])]: packZip(rng) } });
    }
    for (let i = 0; i < Math.max(10, n / 4); i++) {
      const fixture = { '.keep': '' };
      const names = ['A.zip', 'b.zip', 'C.ZIP', 'd.zip.disabled', 'notes.txt'];
      if (rng.chance(0.9)) for (const name of names) if (rng.chance(0.7)) fixture[`resourcepacks/${name}`] = name.endsWith('.txt') ? 'x' : packZip(rng);
      const wanted = rng.chance(0.5) ? [] : Array.from({ length: rng.int(3) + 1 }, () => rng.pick([...names, 'C:\\other\\b.zip', '']));
      out.push({ fn: 'ensureResourcePacksReady', args: ['$DIR', wanted], fixture });
    }
    return out;
  },
};
