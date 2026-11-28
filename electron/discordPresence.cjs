const fs = require('fs');
const path = require('path');

/**
 * Discord Application ID for "X Client" (discord.com/developers/applications).
 * The name shown as "Playing X Client" comes from that application's name.
 * Override with XCLIENT_DISCORD_CLIENT_ID for local testing if needed.
 */
const BUILT_IN_CLIENT_ID = String(
  process.env.XCLIENT_DISCORD_CLIENT_ID || '1533672189042364478',
).trim();

const RETRY_MS = 5000;
const HEARTBEAT_MS = 15_000;

/** @type {import('discord-rpc').Client | null} */
let rpc = null;
let startedAt = Date.now();
let connecting = false;
/** @type {{ enabled: boolean }} */
let settings = { enabled: true };
/** @type {{ inGame: boolean, profileName: string, mcVersion: string, loader: string }} */
let activity = {
  inGame: false,
  profileName: 'X Client',
  mcVersion: '',
  loader: '',
};
let storePath = null;
/** @type {ReturnType<typeof setTimeout> | null} */
let retryTimer = null;
/** @type {ReturnType<typeof setInterval> | null} */
let heartbeatTimer = null;
let lastError = '';
/** @type {import('electron').App | null} */
let appRef = null;

function clientId() {
  return BUILT_IN_CLIENT_ID;
}

function settingsFile(app) {
  if (storePath) return storePath;
  const root =
    typeof app?.getPath === 'function'
      ? path.join(app.getPath('appData'), '.xclient')
      : path.join(process.env.APPDATA || process.cwd(), '.xclient');
  try {
    fs.mkdirSync(root, { recursive: true });
  } catch {
    /* ignore */
  }
  storePath = path.join(root, 'discord.json');
  return storePath;
}

function loadSettings(app) {
  const file = settingsFile(app);
  let fromFile = {};
  try {
    if (fs.existsSync(file)) {
      fromFile = JSON.parse(fs.readFileSync(file, 'utf8')) || {};
    }
  } catch {
    fromFile = {};
  }
  settings = {
    enabled: fromFile.enabled === true,
  };
  return { ...settings, clientId: clientId() };
}

function saveSettings(app, patch = {}) {
  loadSettings(app);
  if (typeof patch.enabled === 'boolean') settings.enabled = patch.enabled;
  try {
    fs.writeFileSync(
      settingsFile(app),
      JSON.stringify(
        {
          enabled: settings.enabled,
        },
        null,
        2,
      ),
      'utf8',
    );
  } catch {
    /* ignore */
  }
  return { ...settings, clientId: clientId() };
}

function clearRetry() {
  if (retryTimer) {
    clearTimeout(retryTimer);
    retryTimer = null;
  }
}

function clearHeartbeat() {
  if (heartbeatTimer) {
    clearInterval(heartbeatTimer);
    heartbeatTimer = null;
  }
}

function scheduleRetry(app) {
  clearRetry();
  if (!settings.enabled || !clientId()) return;
  retryTimer = setTimeout(() => {
    retryTimer = null;
    void connect(app || appRef);
  }, RETRY_MS);
}

function ensureHeartbeat() {
  if (heartbeatTimer) return;
  heartbeatTimer = setInterval(() => {
    if (rpc && settings.enabled) pushActivity();
  }, HEARTBEAT_MS);
}

function clearActivity() {
  if (!rpc) return;
  try {
    rpc.clearActivity().catch(() => {});
  } catch {
    /* ignore */
  }
}

function pushActivity() {
  if (!rpc || !settings.enabled || !clientId()) return;
  const stateParts = [];
  if (activity.profileName) stateParts.push(activity.profileName);
  if (activity.mcVersion) {
    stateParts.push(
      activity.loader
        ? `${activity.mcVersion} · ${activity.loader}`
        : activity.mcVersion,
    );
  }

  const payload = {
    details: activity.inGame ? 'Playing Minecraft' : 'In the launcher',
    state: stateParts.join(' · ') || 'X Client',
    startTimestamp: startedAt,
    instance: false,
  };

  try {
    rpc
      .setActivity(payload)
      .then(() => {
        lastError = '';
      })
      .catch((err) => {
        lastError = err instanceof Error ? err.message : 'setActivity failed';
      });
  } catch (err) {
    lastError = err instanceof Error ? err.message : 'setActivity failed';
  }
}

function disconnect() {
  clearHeartbeat();
  const prev = rpc;
  rpc = null;
  connecting = false;
  if (!prev) return;
  try {
    clearActivity();
  } catch {
    /* ignore */
  }
  try {
    prev.destroy();
  } catch {
    /* ignore */
  }
}

function privacyBlocksDiscord(app) {
  try {
    return require('./privacy.cjs').isLocalOnly(app);
  } catch {
    return true;
  }
}

async function connect(app) {
  const electronApp = app || appRef;
  if (electronApp) appRef = electronApp;
  loadSettings(electronApp);
  if (privacyBlocksDiscord(electronApp)) {
    settings.enabled = false;
    clearRetry();
    disconnect();
    lastError = '';
    return { ok: false, connected: false, reason: 'local_only' };
  }
  const id = clientId();
  if (!settings.enabled || !id) {
    clearRetry();
    disconnect();
    lastError = id ? '' : 'missing_application_id';
    return { ok: false, connected: false, reason: 'disabled_or_missing_id' };
  }
  if (rpc) {
    pushActivity();
    ensureHeartbeat();
    return { ok: true, connected: true };
  }
  if (connecting) {
    return { ok: true, connected: false, reason: 'connecting' };
  }

  connecting = true;
  clearRetry();
  try {
    // eslint-disable-next-line global-require
    const DiscordRPC = require('discord-rpc');
    try {
      DiscordRPC.register(id);
    } catch {
      /* register is best-effort on Windows */
    }
    const client = new DiscordRPC.Client({ transport: 'ipc' });

    client.on('ready', () => {
      if (rpc !== client && rpc != null) return;
      rpc = client;
      connecting = false;
      startedAt = Date.now();
      lastError = '';
      pushActivity();
      ensureHeartbeat();
    });

    client.on('disconnected', () => {
      if (rpc === client || connecting) {
        rpc = null;
        connecting = false;
        clearHeartbeat();
        lastError = 'disconnected';
        if (settings.enabled) scheduleRetry(electronApp);
      }
    });

    client.on('error', (err) => {
      lastError = err instanceof Error ? err.message : 'rpc_error';
    });

    await client.login({ clientId: id });
    rpc = client;
    connecting = false;
    lastError = '';
    pushActivity();
    ensureHeartbeat();
    return { ok: true, connected: true };
  } catch (err) {
    disconnect();
    lastError = err instanceof Error ? err.message : 'login_failed';
    if (settings.enabled) scheduleRetry(electronApp);
    return { ok: false, connected: false, reason: 'login_failed', error: lastError };
  }
}

function start(app) {
  appRef = app || appRef;
  loadSettings(appRef);
  void connect(appRef);
}

function updateActivity(partial = {}) {
  if (typeof partial.inGame === 'boolean') activity.inGame = partial.inGame;
  if (typeof partial.profileName === 'string' && partial.profileName.trim()) {
    activity.profileName = partial.profileName.trim();
  }
  if (typeof partial.mcVersion === 'string') activity.mcVersion = partial.mcVersion;
  if (typeof partial.loader === 'string') activity.loader = partial.loader;
  if (!rpc && settings.enabled) void connect(appRef);
  else pushActivity();
}

function setEnabled(app, enabled) {
  appRef = app || appRef;
  if (enabled && privacyBlocksDiscord(appRef)) {
    saveSettings(appRef, { enabled: false });
    clearRetry();
    clearActivity();
    disconnect();
    lastError = '';
    return getStatus(appRef);
  }
  saveSettings(appRef, { enabled: Boolean(enabled) });
  if (settings.enabled) {
    lastError = '';
    void connect(appRef);
  } else {
    clearRetry();
    clearActivity();
    disconnect();
    lastError = '';
  }
  return getStatus(appRef);
}

function getStatus(app) {
  if (app) appRef = app;
  loadSettings(appRef);
  const blocked = privacyBlocksDiscord(appRef);
  return {
    ok: true,
    enabled: blocked ? false : settings.enabled,
    clientId: clientId(),
    connected: blocked ? false : Boolean(rpc),
    inGame: activity.inGame,
    localOnly: blocked,
    error: lastError || undefined,
  };
}

function stop() {
  clearRetry();
  clearActivity();
  disconnect();
}

module.exports = {
  start,
  stop,
  updateActivity,
  setEnabled,
  getStatus,
  loadSettings,
  saveSettings,
};
