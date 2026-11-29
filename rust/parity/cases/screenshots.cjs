/**
 * screenshots.cjs vs xclient_core::screenshots: the gallery list (Minecraft-named shots dated by
 * name in local time, including DST gaps/overlaps and fields that roll over; other images by
 * their mtime; folders and non-images skipped) and resolving a picked name.
 */
const { loadAt, ELECTRON } = require('../lib/loadAt.cjs');
const { fakeApp } = require('../lib/fakeTime.cjs');

const fresh = () => loadAt('screenshots.cjs', ELECTRON, '\nmodule.exports.__test = { listScreenshots, resolveShot };\n');

const NAMES = [
  '2026-10-19_14.32.10.png', '2026-10-19_14.32.10_2.png', '2026-03-08_02.30.00.png', '2026-11-01_01.30.00.png',
  '2026-13-40_25.61.61.png', '2026-00-00_00.00.00.jpg', '1969-12-31_23.59.59.png', '2026-10-19_14.32.png',
  'holiday.JPEG', 'cool.webp', 'notes.txt', 'shot.gif', 'Ünï 😀.png', 'a%20b.png', 'x#y&z.png',
];

function fixture(rng) {
  const fx = { '.keep': '' };
  for (const n of NAMES) if (rng.chance(0.5)) fx[`appdata/.xclient/screenshots/${n}`] = { text: `img ${n}`, mtime: rng.pick([1_700_000_000, 1_750_000_000.5, 1_760_000_000]) };
  if (rng.chance(0.2)) fx['appdata/.xclient/screenshots/folder.png/'] = { dir: true };
  if (rng.chance(0.05)) fx['appdata/.xclient/screenshots'] = 'a file';
  return fx;
}

module.exports = {
  name: 'screenshots',
  module: 'screenshots.cjs',
  errorClass: () => 'threw',
  node: {
    list: (_, [dir]) => fresh().__test.listScreenshots(fakeApp(dir)),
    resolve: (_, [dir, name]) => fresh().__test.resolveShot(fakeApp(dir), name),
  },
  cases(rng, count) {
    const out = [];
    for (let i = 0; i < Math.max(150, Math.floor(count / 6)); i++) {
      const fx = fixture(rng);
      if (fx['appdata/.xclient/screenshots']) for (const k of Object.keys(fx)) if (k.startsWith('appdata/.xclient/screenshots/')) delete fx[k];
      if (rng.chance(0.7)) out.push({ fn: 'list', args: ['$DIR\\appdata'], fixture: fx });
      else out.push({ fn: 'resolve', args: ['$DIR\\appdata', rng.pick([...NAMES, 'folder.png', '..\\x.png', 'sub\\a.png', '', null, 5])], fixture: fx });
    }
    return out;
  },
};
