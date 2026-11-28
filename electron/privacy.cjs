/**
 * Local-only privacy lock.
 * When on (default), Discord activity and online presence stay off this PC.
 * Profile share codes still publish when you copy one, and custom capes still publish
 * so other X Client players can see them.
 * Microsoft/Mojang login and Modrinth downloads stay available.
 */

const fs = require('fs');
const path = require('path');

const DEFAULTS = {
  localOnly: true,
};

function resolveApp(app) {
  if (app && typeof app.getPath === 'function') return app;
  try {
    const { app: electronApp } = require('electron');
    if (electronApp && typeof electronApp.getPath === 'function') return electronApp;
  } catch {
    /* ignore */
  }
  return null;
}

function privacyPath(app) {
  const resolved = resolveApp(app);
  if (!resolved) return null;
  return path.join(resolved.getPath('appData'), '.xclient', 'privacy.json');
}

function loadPrivacy(app) {
  try {
    const file = privacyPath(app);
    if (!file || !fs.existsSync(file)) return { ...DEFAULTS };
    const raw = JSON.parse(fs.readFileSync(file, 'utf8'));
    return {
      localOnly: raw.localOnly !== false,
    };
  } catch {
    return { ...DEFAULTS };
  }
}

function isLocalOnly(app) {
  return loadPrivacy(app).localOnly !== false;
}

function savePrivacy(app, patch = {}) {
  const next = { ...loadPrivacy(app) };
  if (typeof patch.localOnly === 'boolean') next.localOnly = patch.localOnly;
  const file = privacyPath(app);
  if (file) {
    try {
      fs.mkdirSync(path.dirname(file), { recursive: true });
      fs.writeFileSync(file, JSON.stringify(next, null, 2), 'utf8');
    } catch {
      /* ignore */
    }
  }
  return next;
}

module.exports = {
  DEFAULTS,
  loadPrivacy,
  savePrivacy,
  isLocalOnly,
};
