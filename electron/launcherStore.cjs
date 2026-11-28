const path = require('path');
const fs = require('fs');

function statePath(app) {
  return path.join(app.getPath('appData'), '.xclient', 'launcher-state.json');
}

function loadLauncherState(app) {
  try {
    const file = statePath(app);
    if (!fs.existsSync(file)) return null;
    const raw = JSON.parse(fs.readFileSync(file, 'utf8'));
    if (!raw || typeof raw !== 'object') return null;
    return raw;
  } catch {
    return null;
  }
}

function saveLauncherState(app, state = {}) {
  const file = statePath(app);
  fs.mkdirSync(path.dirname(file), { recursive: true });
  const payload = {
    savedAt: Date.now(),
    library: Array.isArray(state.library) ? state.library : [],
    profiles: Array.isArray(state.profiles) ? state.profiles : [],
    activeProfileId: String(state.activeProfileId || ''),
  };
  const tmp = `${file}.tmp`;
  fs.writeFileSync(tmp, JSON.stringify(payload, null, 2), 'utf8');
  fs.renameSync(tmp, file);
  return payload;
}

module.exports = {
  loadLauncherState,
  saveLauncherState,
  statePath,
};
