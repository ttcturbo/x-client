/**
 * Pending disable/delete for jars locked by a running Minecraft process.
 * Applied on the next launch after the game is closed.
 */
const fs = require('fs');
const path = require('path');

function pendingPath(gameDir) {
  return path.join(gameDir, 'pending-mod-ops.json');
}

function loadPending(gameDir) {
  const file = pendingPath(gameDir);
  if (!fs.existsSync(file)) return [];
  try {
    const raw = JSON.parse(fs.readFileSync(file, 'utf8'));
    return Array.isArray(raw) ? raw.filter((op) => op && op.fileName && op.op) : [];
  } catch {
    return [];
  }
}

function savePending(gameDir, ops) {
  const file = pendingPath(gameDir);
  const list = Array.isArray(ops) ? ops : [];
  if (!list.length) {
    try {
      if (fs.existsSync(file)) fs.unlinkSync(file);
    } catch {
      /* ignore */
    }
    return;
  }
  fs.writeFileSync(file, JSON.stringify(list, null, 2), 'utf8');
}

function opKey(op) {
  return `${op.op}:${String(op.kind || 'mod')}:${String(op.fileName || '').toLowerCase()}`;
}

function enqueuePending(gameDir, op) {
  if (!op?.fileName || !op.op) return;
  const next = loadPending(gameDir);
  const key = opKey(op);
  if (next.some((row) => opKey(row) === key)) return;
  next.push({
    op: op.op,
    fileName: path.basename(String(op.fileName)),
    kind: op.kind === 'resourcepack' ? 'resourcepack' : 'mod',
  });
  savePending(gameDir, next);
}

function isPendingDelete(gameDir, fileName) {
  const base = path.basename(String(fileName || '')).replace(/\.disabled$/i, '').toLowerCase();
  if (!base) return false;
  return loadPending(gameDir).some(
    (op) => op.op === 'delete' && String(op.fileName || '').replace(/\.disabled$/i, '').toLowerCase() === base,
  );
}

function tryUnlink(filePath) {
  try {
    if (!fs.existsSync(filePath)) return true;
    fs.unlinkSync(filePath);
    return !fs.existsSync(filePath);
  } catch {
    return false;
  }
}

function tryRename(src, dest) {
  try {
    if (!fs.existsSync(src)) return true;
    if (fs.existsSync(dest)) {
      try {
        fs.unlinkSync(dest);
      } catch {
        /* dest locked: rename may still fail */
      }
    }
    fs.renameSync(src, dest);
    return true;
  } catch {
    return false;
  }
}

function destDirFor(gameDir, kind) {
  return path.join(gameDir, kind === 'resourcepack' ? 'resourcepacks' : 'mods');
}

function applyOne(gameDir, op) {
  const dir = destDirFor(gameDir, op.kind);
  const base = path.basename(String(op.fileName || '')).replace(/\.disabled$/i, '');
  if (!base) return true;
  const active = path.join(dir, base);
  const disabled = `${active}.disabled`;

  if (op.op === 'delete') {
    const gone = tryUnlink(active) && tryUnlink(disabled);
    return gone;
  }

  if (op.op === 'disable') {
    if (!fs.existsSync(active)) return true;
    return tryRename(active, disabled);
  }

  return true;
}

/**
 * @param {string} gameDir
 * @param {{ onLog?: (msg: string) => void }} [opts]
 */
function applyPendingModOps(gameDir, opts = {}) {
  const onLog = typeof opts.onLog === 'function' ? opts.onLog : () => {};
  const pending = loadPending(gameDir);
  if (!pending.length) return { applied: 0, remaining: 0 };

  const leftover = [];
  let applied = 0;
  for (const op of pending) {
    if (applyOne(gameDir, op)) {
      applied += 1;
      onLog(
        `[X Client] ${op.op === 'delete' ? 'Removed' : 'Disabled'} pending ${op.kind} · ${op.fileName}`,
      );
    } else {
      leftover.push(op);
    }
  }
  savePending(gameDir, leftover);
  return { applied, remaining: leftover.length };
}

function collectFileNames(raw) {
  const names = new Set();
  const add = (value) => {
    const base = path.basename(String(value || '')).replace(/\.disabled$/i, '');
    if (base && /\.(jar|zip)$/i.test(base)) names.add(base);
  };
  add(raw?.fileName);
  add(raw?.filePath);
  if (Array.isArray(raw?.fileNames)) {
    for (const n of raw.fileNames) add(n);
  }
  return [...names];
}

function blocklistPath(gameDir) {
  return path.join(gameDir, 'removed-mods.json');
}

// isBlocked runs once per mod on every library sync; re-reading and parsing the file each time
// was 95% of a launcher stall in launcher-stalls.log. Parsed once, then re-read only when the
// file's mtime or size changes (saveBlocklist also drops the entry).
const blocklistCache = new Map(); // file -> { stamp, files, ids }

function loadBlocklist(gameDir) {
  const file = blocklistPath(gameDir);
  let stamp;
  try {
    const st = fs.statSync(file);
    stamp = `${st.mtimeMs}:${st.size}`;
  } catch {
    blocklistCache.delete(file);
    return { files: [], ids: [] };
  }
  let hit = blocklistCache.get(file);
  if (!hit || hit.stamp !== stamp) {
    try {
      const raw = JSON.parse(fs.readFileSync(file, 'utf8'));
      hit = {
        stamp,
        files: Array.isArray(raw.files) ? raw.files.map((n) => String(n).toLowerCase()) : [],
        ids: Array.isArray(raw.ids) ? raw.ids.map((n) => String(n).toLowerCase()) : [],
      };
    } catch {
      hit = { stamp, files: [], ids: [] };
    }
    blocklistCache.set(file, hit);
  }
  // Callers push into these arrays, so hand out copies.
  return { files: [...hit.files], ids: [...hit.ids] };
}

function saveBlocklist(gameDir, list) {
  const files = [...new Set((list.files || []).map((n) => String(n).toLowerCase()))].filter(Boolean);
  const ids = [...new Set((list.ids || []).map((n) => String(n).toLowerCase()))].filter(Boolean);
  const dest = blocklistPath(gameDir);
  blocklistCache.delete(dest);
  if (!files.length && !ids.length) {
    try {
      if (fs.existsSync(dest)) fs.unlinkSync(dest);
    } catch {
      /* ignore */
    }
    return;
  }
  fs.writeFileSync(dest, JSON.stringify({ files, ids }, null, 2), 'utf8');
}

function normalizeHint(value) {
  return String(value || '')
    .toLowerCase()
    .replace(/\.disabled$/i, '')
    .replace(/\.jar$/i, '')
    .replace(/^mr(rp)?-/, '')
    .replace(/^cf-/, '')
    .trim();
}

function rememberRemoved(gameDir, hints = {}) {
  const list = loadBlocklist(gameDir);
  for (const name of collectFileNames(hints)) {
    const base = path.basename(name).toLowerCase();
    list.files.push(name.toLowerCase());
    list.files.push(base);
    // Stem so a later build of the same jar name can still be recognized as removed
    // until the user explicitly re-adds / re-enables it (forgetRemoved clears this).
    const stem = normalizeHint(base);
    if (stem && stem.length >= 3) list.ids.push(stem);
  }
  for (const key of [hints.id, hints.title, hints.modId, hints.projectId]) {
    const n = normalizeHint(key);
    if (n && n.length >= 3) list.ids.push(n);
  }
  saveBlocklist(gameDir, list);
}

function forgetRemoved(gameDir, hints = {}) {
  const list = loadBlocklist(gameDir);
  const dropFiles = new Set(collectFileNames(hints).map((n) => n.toLowerCase()));
  for (const name of [...dropFiles]) {
    dropFiles.add(path.basename(name).toLowerCase());
  }
  const dropIds = new Set(
    [hints.id, hints.title, hints.modId, hints.projectId, hints.fileName]
      .map(normalizeHint)
      .filter(Boolean),
  );
  for (const name of dropFiles) {
    const stem = normalizeHint(name);
    if (stem) dropIds.add(stem);
  }
  saveBlocklist(gameDir, {
    files: list.files.filter(
      (n) => !dropFiles.has(n) && !dropFiles.has(path.basename(n).toLowerCase()) && !dropIds.has(normalizeHint(n)),
    ),
    ids: list.ids.filter((n) => !dropIds.has(n) && !dropIds.has(normalizeHint(n))),
  });
}

function isBlocked(gameDir, hints = {}) {
  const list = loadBlocklist(gameDir);
  const files = collectFileNames(hints).map((n) => n.toLowerCase());
  if (files.some((n) => list.files.includes(n) || list.files.includes(path.basename(n).toLowerCase()))) {
    return true;
  }
  // Match library identity (id / title / project), not fileName, fileName stems in
  // ids are cleared by forgetRemoved when the profile re-enables the mod. Checking
  // fileName here permanently blocked re-added jars (e.g. OneConfig after uninstall).
  const ids = [hints.id, hints.title, hints.modId, hints.projectId].map(normalizeHint);
  return ids.some((n) => n && list.ids.includes(n));
}

module.exports = {
  loadPending,
  enqueuePending,
  isPendingDelete,
  applyPendingModOps,
  collectFileNames,
  tryUnlink,
  tryRename,
  rememberRemoved,
  forgetRemoved,
  isBlocked,
  loadBlocklist,
};
