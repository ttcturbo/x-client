const fs = require('fs');
const path = require('path');

/** @type {{ profiles: Record<string, { totalMs: number, sessions: number, lastPlayedAt: number | null }>, active?: { profileId: string, startedAt: number, accumulatedMs: number } | null }} */
let cache = { profiles: {}, active: null };
let storePath = null;
let sessionStartedAt = null;
let sessionProfileId = 'default';
let sessionAccumulatedMs = 0;
let checkpointTimer = null;

function ensureStore(app) {
  const root =
    typeof app?.getPath === 'function'
      ? path.join(app.getPath('appData'), '.xclient')
      : path.join(process.env.APPDATA || process.cwd(), '.xclient');
  try {
    fs.mkdirSync(root, { recursive: true });
  } catch {
    /* ignore */
  }
  const nextPath = path.join(root, 'playtime.json');
  if (storePath !== nextPath) {
    storePath = nextPath;
    load();
  } else if (!storePath) {
    storePath = nextPath;
    load();
  }
  return storePath;
}

function load() {
  if (!storePath || !fs.existsSync(storePath)) {
    cache = { profiles: {}, active: null };
    return;
  }
  try {
    const raw = JSON.parse(fs.readFileSync(storePath, 'utf8'));
    cache = {
      profiles:
        raw && typeof raw.profiles === 'object' && raw.profiles ? raw.profiles : {},
      active: raw?.active && typeof raw.active === 'object' ? raw.active : null,
    };
  } catch {
    cache = { profiles: {}, active: null };
  }

  // Recover a session left open after a launcher crash / force-quit
  if (cache.active?.profileId && cache.active?.startedAt) {
    const orphan =
      Math.max(0, Number(cache.active.accumulatedMs) || 0) +
      Math.max(0, Date.now() - Number(cache.active.startedAt));
    if (orphan >= 1000) {
      const row = entry(cache.active.profileId);
      row.totalMs += orphan;
      row.sessions += 1;
      row.lastPlayedAt = Date.now();
    }
    cache.active = null;
    writeDisk();
  }
}

function writeDisk() {
  if (!storePath) return false;
  try {
    const dir = path.dirname(storePath);
    fs.mkdirSync(dir, { recursive: true });
    const tmp = `${storePath}.tmp`;
    fs.writeFileSync(tmp, JSON.stringify(cache, null, 2), 'utf8');
    fs.renameSync(tmp, storePath);
    return true;
  } catch {
    try {
      fs.writeFileSync(storePath, JSON.stringify(cache, null, 2), 'utf8');
      return true;
    } catch {
      return false;
    }
  }
}

function entry(profileId) {
  const id = profileId || 'default';
  if (!cache.profiles[id]) {
    cache.profiles[id] = { totalMs: 0, sessions: 0, lastPlayedAt: null };
  }
  const row = cache.profiles[id];
  row.totalMs = Math.max(0, Number(row.totalMs) || 0);
  row.sessions = Math.max(0, Number(row.sessions) || 0);
  return row;
}

function liveElapsedMs() {
  if (!sessionStartedAt) return 0;
  return sessionAccumulatedMs + Math.max(0, Date.now() - sessionStartedAt);
}

function persistActiveSnapshot() {
  if (!sessionStartedAt) {
    cache.active = null;
  } else {
    cache.active = {
      profileId: sessionProfileId,
      startedAt: sessionStartedAt,
      accumulatedMs: sessionAccumulatedMs,
    };
  }
  writeDisk();
}

function stopCheckpointTimer() {
  if (!checkpointTimer) return;
  clearInterval(checkpointTimer);
  checkpointTimer = null;
}

function startCheckpointTimer(app) {
  stopCheckpointTimer();
  checkpointTimer = setInterval(() => {
    if (!sessionStartedAt) return;
    // Fold elapsed into accumulated and refresh start so a crash loses at most ~10s
    sessionAccumulatedMs = liveElapsedMs();
    sessionStartedAt = Date.now();
    ensureStore(app);
    persistActiveSnapshot();
  }, 10_000);
  checkpointTimer.unref?.();
}

function setLaunchProfile(app, profileId) {
  ensureStore(app);
  sessionProfileId = profileId || 'default';
}

function hasActiveSession() {
  return Boolean(sessionStartedAt);
}

function startSession(app, profileId) {
  ensureStore(app);
  if (sessionStartedAt) endSession(app);
  sessionProfileId = profileId || sessionProfileId || 'default';
  sessionStartedAt = Date.now();
  sessionAccumulatedMs = 0;
  persistActiveSnapshot();
  startCheckpointTimer(app);
}

function endSession(app) {
  if (!sessionStartedAt) return 0;
  ensureStore(app);
  stopCheckpointTimer();
  const elapsed = liveElapsedMs();
  sessionStartedAt = null;
  sessionAccumulatedMs = 0;
  cache.active = null;

  if (elapsed < 1000) {
    writeDisk();
    return 0;
  }

  const row = entry(sessionProfileId);
  row.totalMs += elapsed;
  row.sessions += 1;
  row.lastPlayedAt = Date.now();
  writeDisk();
  return elapsed;
}

function getPlaytime(app, profileId) {
  ensureStore(app);
  const id = profileId || sessionProfileId || 'default';
  const row = entry(id);
  const sessionMs =
    sessionStartedAt && id === sessionProfileId ? liveElapsedMs() : 0;
  return {
    profileId: id,
    totalMs: row.totalMs + sessionMs,
    storedMs: row.totalMs,
    sessionMs,
    sessions: row.sessions + (sessionMs > 0 ? 1 : 0),
    lastPlayedAt: sessionMs > 0 ? Date.now() : row.lastPlayedAt,
    running: Boolean(sessionStartedAt && id === sessionProfileId),
    path: storePath,
  };
}

function flush(app) {
  if (!sessionStartedAt) {
    ensureStore(app);
    return writeDisk();
  }
  // Checkpoint without ending the session
  ensureStore(app);
  sessionAccumulatedMs = liveElapsedMs();
  sessionStartedAt = Date.now();
  persistActiveSnapshot();
  return true;
}

module.exports = {
  ensureStore,
  setLaunchProfile,
  startSession,
  endSession,
  getPlaytime,
  hasActiveSession,
  flush,
};
