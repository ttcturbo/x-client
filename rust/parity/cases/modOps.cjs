/**
 * modOps.cjs vs xclient_core::mod_ops: random scripts of queue/blocklist calls against
 * mods/ and resourcepacks/ folders, so the pending queue and the blocklist cache carry over
 * between calls like they do during a library sync.
 */
const NAMES = [
  'sodium.jar', 'Sodium.JAR', 'lithium.jar.disabled', 'pack.zip', 'C:\\mods\\iris.jar', 'mr-modmenu.jar',
  'cf-JEI.jar', 'ab.jar', 'notes.txt', 'é😀x.jar', '', 'folder.jar', 'x.jar.DISABLED',
];
const HINT_VALUES = ['sodium', 'Sodium', 'mr-sodium', 'mrrp-faithful', 'cf-jei', 'ab', 'é😀', '  spaced  ', 'Sodium.jar.disabled', 5, 0, null, 'iris'];

function hints(rng) {
  const h = {};
  if (rng.chance(0.5)) h.fileName = rng.pick(NAMES);
  if (rng.chance(0.2)) h.filePath = `C:\\game\\mods\\${rng.pick(NAMES)}`;
  if (rng.chance(0.2)) h.fileNames = [rng.pick(NAMES), rng.pick(NAMES)];
  for (const k of ['id', 'title', 'modId', 'projectId']) if (rng.chance(0.3)) h[k] = rng.pick(HINT_VALUES);
  return h;
}

function op(rng) {
  const o = {};
  if (rng.chance(0.9)) o.op = rng.pick(['delete', 'disable', 'disable', 'other', '']);
  if (rng.chance(0.9)) o.fileName = rng.pick(NAMES);
  if (rng.chance(0.6)) o.kind = rng.pick(['resourcepack', 'mod', 'weird']);
  return o;
}

function fixture(rng) {
  const fx = { '.keep': '' };
  for (const n of ['sodium.jar', 'lithium.jar', 'lithium.jar.disabled', 'mr-modmenu.jar', 'é😀x.jar', 'x.jar']) {
    if (rng.chance(0.5)) fx[`mods/${n}`] = `jar ${n}`;
  }
  if (rng.chance(0.2)) fx['mods/folder.jar/'] = { dir: true };
  if (rng.chance(0.5)) fx['resourcepacks/pack.zip'] = 'zip';
  const r = rng.int(6);
  if (r === 0) fx['pending-mod-ops.json'] = 'not json';
  else if (r === 1) fx['pending-mod-ops.json'] = JSON.stringify([op(rng), null, { op: 'delete' }, op(rng), { fileName: 5, op: 'delete', extra: 1 }], null, 2);
  else if (r === 2) fx['pending-mod-ops.json'] = '{"not":"array"}';
  else if (r === 3) {
    // Ops that keep failing (a folder can't be deleted like a jar) must stay queued.
    fx['mods/folder.jar/'] = { dir: true };
    fx['pending-mod-ops.json'] = JSON.stringify([{ op: 'delete', fileName: 'folder.jar', kind: 'mod' }, { op: 'disable', fileName: 'sodium.jar' }]);
  }
  const b = rng.int(6);
  if (b === 0) fx['removed-mods.json'] = 'null';
  else if (b === 1) fx['removed-mods.json'] = JSON.stringify({ files: ['sodium.jar', 'IRIS.JAR', 5], ids: ['sodium', 'jei', null] });
  else if (b === 2) fx['removed-mods.json'] = '"string"';
  return fx;
}

function step(rng) {
  switch (rng.int(13)) {
    case 11:
    case 12: return ['applyPendingModOps', '$DIR'];
    case 0: return ['enqueuePending', '$DIR', op(rng)];
    case 1: return ['isPendingDelete', '$DIR', rng.pick(NAMES)];
    case 2: return ['applyPendingModOps', '$DIR'];
    case 3: return ['loadPending', '$DIR'];
    case 4: return ['collectFileNames', hints(rng)];
    case 5: return ['rememberRemoved', '$DIR', hints(rng)];
    case 6: return ['forgetRemoved', '$DIR', hints(rng)];
    case 7: return ['isBlocked', '$DIR', hints(rng)];
    case 8: return ['loadBlocklist', '$DIR'];
    case 9: return ['tryUnlink', `$DIR\\mods\\${rng.pick(['sodium.jar', 'missing.jar', 'folder.jar'])}`];
    default: return ['tryRename', `$DIR\\mods\\${rng.pick(['sodium.jar', 'lithium.jar', 'missing.jar'])}`, `$DIR\\mods\\${rng.pick(['lithium.jar.disabled', 'new.jar', 'folder.jar'])}`];
  }
}

module.exports = {
  name: 'modOps',
  module: 'modOps.cjs',
  node: {
    script(mod, [, ops]) {
      return ops.map(([fn, ...args]) => {
        try {
          if (fn === 'applyPendingModOps') {
            const logs = [];
            const result = mod.applyPendingModOps(args[0], { onLog: (m) => logs.push(m) });
            return { ok: { result, logs } };
          }
          const v = mod[fn](...args);
          return { ok: v === undefined ? null : JSON.parse(JSON.stringify(v)) };
        } catch (err) {
          return { error: err?.code ? 'IO' : String(err?.message || err) };
        }
      });
    },
  },
  cases(rng, count) {
    const out = [];
    const n = Math.max(80, Math.floor(count / 8));
    for (let i = 0; i < n; i++) {
      const ops = Array.from({ length: rng.int(7) + 1 }, () => step(rng));
      out.push({ fn: 'script', args: ['$DIR', ops], fixture: fixture(rng) });
    }
    return out;
  },
};
