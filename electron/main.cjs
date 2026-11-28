const { app, BrowserWindow, shell, ipcMain, dialog } = require('electron');
// Log "Not responding" freezes with the call that caused them (before any ipcMain.handle is registered).
require('./stallWatch.cjs').install(ipcMain);
const path = require('path');
const fs = require('fs');
const libraryExport = require('./libraryExport.cjs');
const { loadLauncherState, saveLauncherState } = require('./launcherStore.cjs');

function dirNonEmpty(dir) {
  try {
    return fs.existsSync(dir) && fs.readdirSync(dir).length > 0;
  } catch {
    return false;
  }
}

function launcherStateHasLibrary(appData) {
  try {
    const file = path.join(appData, '.xclient', 'launcher-state.json');
    if (!fs.existsSync(file)) return false;
    const raw = JSON.parse(fs.readFileSync(file, 'utf8'));
    return Boolean(raw?.library?.length || raw?.profiles?.length);
  } catch {
    return false;
  }
}

/**
 * Keep one Chromium profile under %APPDATA%\.xclient\launcher, but copy the
 * previous Electron profile once so library/localStorage is not wiped.
 */
function relocateLauncherUserData() {
  const appData = app.getPath('appData');
  const dest = path.join(appData, '.xclient', 'launcher');
  const previous = app.getPath('userData');
  fs.mkdirSync(dest, { recursive: true });

  const marker = path.join(dest, '.migrated-from-electron-profile');
  const sameDest = path.resolve(previous) === path.resolve(dest);
  if (!fs.existsSync(marker) && !sameDest && !launcherStateHasLibrary(appData)) {
    const sources = [previous, path.join(appData, 'X Client'), path.join(appData, 'x-client')];
    const seen = new Set();
    for (const src of sources) {
      const key = path.resolve(src).toLowerCase();
      if (seen.has(key) || key === path.resolve(dest).toLowerCase()) continue;
      seen.add(key);
      const buckets = ['Local Storage', 'Session Storage', 'IndexedDB'];
      const hasOld = buckets.some((name) => dirNonEmpty(path.join(src, name)));
      if (!hasOld) continue;
      for (const name of buckets) {
        const from = path.join(src, name);
        if (!dirNonEmpty(from)) continue;
        try {
          fs.cpSync(from, path.join(dest, name), { recursive: true, force: true });
        } catch {
          /* keep going */
        }
      }
      break;
    }
  }

  try {
    fs.writeFileSync(marker, `${Date.now()}\n`);
  } catch {
    /* ignore */
  }
  app.setPath('userData', dest);
}

try {
  relocateLauncherUserData();
} catch {
  /* ignore: Electron default userData */
}

const isDev = !app.isPackaged;
// Custom schemes must be registered before app ready.
require('./screenshots.cjs').registerScreenshotScheme();
let mainWindow = null;
let shuttingDown = false;
/** @type {ReturnType<typeof setInterval> | null} */
let skinWatchTimer = null;
let lastSkinFingerprint = '';
let lastSkinPollAt = 0;

/** Lazy-load heavy modules so the window can open before MLC/auth/RPC init. */
let _launchGame;
let _servers;
let _auth;
let _java;
let _skins;
let _cosmetics;
let _discord;
let _skindex;
let _capeGallery;
let _capeSync;
let _totem;
let _discs;
let _performance;
let _privacy;
function launchGame() {
  if (!_launchGame) _launchGame = require('./launchGame.cjs');
  return _launchGame;
}
function serversMod() {
  if (!_servers) _servers = require('./servers.cjs');
  return _servers;
}
function authMod() {
  if (!_auth) _auth = require('./auth.cjs');
  return _auth;
}
function javaMod() {
  if (!_java) _java = require('./javaRuntime.cjs');
  return _java;
}
function skinsMod() {
  if (!_skins) _skins = require('./skins.cjs');
  return _skins;
}
function cosmeticsMod() {
  if (!_cosmetics) _cosmetics = require('./cosmetics.cjs');
  return _cosmetics;
}
function discordPresence() {
  if (!_discord) _discord = require('./discordPresence.cjs');
  return _discord;
}
function skindexMod() {
  if (!_skindex) _skindex = require('./skindex.cjs');
  return _skindex;
}
function capeGalleryMod() {
  if (!_capeGallery) _capeGallery = require('./capeGallery.cjs');
  return _capeGallery;
}
function capeSyncMod() {
  if (!_capeSync) _capeSync = require('./capeSync.cjs');
  return _capeSync;
}
function totemMod() {
  if (!_totem) _totem = require('./totem.cjs');
  return _totem;
}
function discsMod() {
  if (!_discs) _discs = require('./discs.cjs');
  return _discs;
}
function performanceMod() {
  if (!_performance) _performance = require('./performance.cjs');
  return _performance;
}
function privacyMod() {
  if (!_privacy) _privacy = require('./privacy.cjs');
  return _privacy;
}

function isAppUrl(url) {
  if (!url) return false;
  if (url.startsWith('file://')) return true;
  if (isDev && /^https?:\/\/(localhost|127\.0\.0\.1):5173(\/|$|\?)/i.test(url)) return true;
  return false;
}

function isAuthUrl(url) {
  try {
    const host = new URL(url).hostname.toLowerCase();
    return (
      host === 'login.live.com' ||
      host.endsWith('.live.com') ||
      host.endsWith('.microsoft.com') ||
      host.endsWith('.microsoftonline.com') ||
      host.endsWith('.xbox.com') ||
      host.endsWith('.xboxlive.com') ||
      host.endsWith('.minecraft.net') ||
      host.endsWith('.mojang.com')
    );
  } catch {
    return false;
  }
}

function applyAppCsp(ses) {
  const connect = [
    "'self'",
    'https://api.modrinth.com',
    'https://cdn.modrinth.com',
    'https://piston-meta.mojang.com',
    'https://launchermeta.mojang.com',
    'https://mc-heads.net',
    'https://textures.minecraft.net',
    'https://sessionserver.mojang.com',
    'https://api.mojang.com',
    'https://api.minecraftservices.com',
    'https://raw.githubusercontent.com',
    'https://github.com',
    'https://paste.rs',
    'https://api.pastes.dev',
    'https://www.minecraftskins.com',
    'https://skinmc.net',
  ];
  if (isDev) {
    connect.push(
      'http://localhost:5173',
      'ws://localhost:5173',
      'http://127.0.0.1:5173',
      'ws://127.0.0.1:5173',
    );
  }
  const script = isDev
    ? "'self' 'unsafe-inline' 'unsafe-eval' http://localhost:5173 http://127.0.0.1:5173"
    : "'self'";
  const csp = [
    "default-src 'self'",
    `script-src ${script}`,
    "style-src 'self' 'unsafe-inline'",
    // Mojang still serves skin/cape textures over plain http.
    "img-src 'self' data: blob: https: xcshot: http://textures.minecraft.net",
    "font-src 'self' data:",
    "media-src 'self' blob: data:",
    `connect-src ${connect.join(' ')}`,
    "object-src 'none'",
    "base-uri 'self'",
    "form-action 'none'",
    "frame-src 'none'",
    "worker-src 'self' blob:",
  ].join('; ');

  ses.webRequest.onHeadersReceived((details, callback) => {
    const url = details.url || '';
    const launcherDoc =
      (isDev && /^https?:\/\/(localhost|127\.0\.0\.1):5173(\/|$|\?|#)/i.test(url)) ||
      (url.startsWith('file://') && /\/dist\/index\.html(?:$|\?|#)/i.test(url.replace(/\\/g, '/')));
    if (!launcherDoc) {
      callback({ responseHeaders: details.responseHeaders });
      return;
    }
    callback({
      responseHeaders: {
        ...details.responseHeaders,
        'Content-Security-Policy': [csp],
      },
    });
  });
}

async function applyPrivacyLockdown() {
  try {
    discordPresence().setEnabled(app, false);
  } catch {
    /* ignore */
  }
  try {
    const account = authMod().getAccountInfo(app);
    const uuid = account?.profile?.uuid;
    const playerName = account?.profile?.name;
    const { ensureGameDirs, xClientDir } = launchGame();
    const gameDir = ensureGameDirs(xClientDir(app));
    const cape = capeSyncMod();
    if (uuid) cape.stopPresenceHeartbeat(app, uuid);
    require('./capeProviderInject.cjs').writeCapeProviderConfig(gameDir, app);
    if (uuid && typeof cape.republishActiveCape === 'function') {
      await cape.republishActiveCape(app, uuid, gameDir, playerName);
    }
  } catch {
    /* ignore */
  }
}

function resolveIcon() {
  if (isDev) {
    return path.join(__dirname, '../public/x-client-logo.png');
  }
  return path.join(__dirname, '../dist/x-client-logo.png');
}

function showLauncher() {
  if (!mainWindow || mainWindow.isDestroyed()) return;
  if (mainWindow.isMinimized()) mainWindow.restore();
  mainWindow.show();
}

/**
 * Keep Chromium page zoom at 1.0 always.
 * UI scale is applied in the renderer via compensated CSS transform on #app-scale.
 * setZoomFactor reflows the layout viewport and causes chrome to jump.
 */
function lockMainWindowZoom() {
  if (!mainWindow || mainWindow.isDestroyed()) return;
  try {
    mainWindow.webContents.setZoomFactor(1);
  } catch {
    /* ignore */
  }
}

function createWindow() {
  mainWindow = new BrowserWindow({
    width: 1280,
    height: 800,
    minWidth: 960,
    minHeight: 640,
    // Match renderer --bg-void so the first frame never flashes white/grey
    backgroundColor: '#0b0b0d',
    title: 'X Client',
    icon: resolveIcon(),
    frame: false,
    show: false,
    autoHideMenuBar: true,
    paintWhenInitiallyHidden: true,
    webPreferences: {
      preload: path.join(__dirname, 'preload.cjs'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      webSecurity: true,
      webviewTag: false,
      allowRunningInsecureContent: false,
      spellcheck: false,
      backgroundThrottling: true,
      v8CacheOptions: 'bypassHeatCheck',
    },
  });

  try {
    const ses = mainWindow.webContents.session;
    ses.setPermissionRequestHandler((_wc, permission, callback) => {
      if (permission === 'media' || permission === 'display-capture' || permission === 'mediaKeySystem') {
        callback(true);
        return;
      }
      callback(false);
    });
    ses.setPermissionCheckHandler((_wc, permission) => {
      return permission === 'media' || permission === 'display-capture' || permission === 'mediaKeySystem';
    });
    applyAppCsp(ses);
  } catch {
    /* ignore */
  }

  if (isDev) {
    mainWindow.loadURL(process.env.VITE_DEV_SERVER_URL || 'http://localhost:5173');
  } else {
    mainWindow.loadFile(path.join(__dirname, '../dist/index.html'));
  }

  mainWindow.once('ready-to-show', () => {
    if (!mainWindow || mainWindow.isDestroyed()) return;
    lockMainWindowZoom();
    mainWindow.show();
    // Heavy work only after the first paintable frame
    scheduleDeferredStartup();
  });

  // Keep page zoom at 1 after navigations; block pinch/Ctrl+/- fighting CSS scale.
  mainWindow.webContents.on('did-finish-load', () => {
    lockMainWindowZoom();
  });
  try {
    mainWindow.webContents.setVisualZoomLevelLimits(1, 1);
  } catch {
    /* ignore */
  }
  mainWindow.webContents.on('before-input-event', (event, input) => {
    if (!(input.control || input.meta)) return;
    const key = String(input.key || '');
    if (key === '+' || key === '-' || key === '=' || key === '_' || key === '0') {
      event.preventDefault();
    }
  });

  const sendWindowState = () => {
    if (!mainWindow || mainWindow.isDestroyed()) return;
    try {
      mainWindow.webContents.send('window-state', {
        maximized: mainWindow.isMaximized(),
      });
    } catch {
      /* ignore */
    }
  };
  mainWindow.on('maximize', sendWindowState);
  mainWindow.on('focus', () => {
    if (skinWatchTimer && Date.now() - lastSkinPollAt > 20000) void pollAccountCosmetics();
  });
  mainWindow.on('unmaximize', sendWindowState);

  mainWindow.webContents.setWindowOpenHandler(({ url }) => {
    if (isAuthUrl(url)) return { action: 'allow' };
    if (/^https?:/i.test(url)) shell.openExternal(url);
    return { action: 'deny' };
  });
  mainWindow.webContents.on('will-navigate', (event, url) => {
    if (!isAppUrl(url) && !isAuthUrl(url)) event.preventDefault();
  });

  mainWindow.on('close', () => {
    shutdownBackgroundServices();
  });

  mainWindow.on('closed', () => {
    mainWindow = null;
    if (process.platform !== 'darwin' && !shuttingDown) {
      forceQuitLauncher();
    }
  });
}

let deferredStartupScheduled = false;

function stopSkinWatch() {
  if (skinWatchTimer) {
    clearInterval(skinWatchTimer);
    skinWatchTimer = null;
  }
}

function skinFingerprint(profile) {
  if (!profile || !profile.ok) return '';
  const capes = Array.isArray(profile.capes) ? profile.capes : [];
  const capeIds = capes.map((c) => String(c.id || '')).sort().join(',');
  return `${profile.activeSkin?.url || ''}|${profile.activeCape?.id || ''}|${capeIds}`;
}

function broadcastSkinProfile(result) {
  if (!mainWindow || mainWindow.isDestroyed()) return;
  try {
    mainWindow.webContents.send('skin-profile-updated', result);
  } catch {
    /* ignore */
  }
}

async function pollAccountCosmetics() {
  lastSkinPollAt = Date.now();
  try {
    const result = await skinsMod().getSkinProfile(app, { allowCached: true });
    if (!result?.ok) return;
    const next = skinFingerprint(result);
    const prev = lastSkinFingerprint;
    lastSkinFingerprint = next;
    if (!prev) {
      broadcastSkinProfile({ ...result, silent: true });
      return;
    }
    if (prev === next) return;
    const prevCapePart = prev.split('|')[2] || '';
    const nextCapePart = next.split('|')[2] || '';
    const prevSkin = prev.split('|')[0] || '';
    const nextSkin = next.split('|')[0] || '';
    const addedCapeIds = nextCapePart
      .split(',')
      .filter((id) => id && !prevCapePart.split(',').includes(id));
    const addedCapes = (result.capes || []).filter((c) => addedCapeIds.includes(String(c.id)));
    const notices = [];
    if (prevSkin && nextSkin && prevSkin !== nextSkin) {
      notices.push('Your Minecraft skin was updated and synced into X Client.');
    }
    if (addedCapes.length) {
      notices.push(
        addedCapes.length === 1
          ? `New cape on your account: ${addedCapes[0].alias || 'Cape'}`
          : `New capes on your account: ${addedCapes.map((c) => c.alias || 'Cape').join(', ')}`,
      );
    }
    broadcastSkinProfile({
      ...result,
      silent: notices.length === 0,
      notices,
      addedCapes,
      skinChanged: Boolean(prevSkin && nextSkin && prevSkin !== nextSkin),
    });
  } catch {
    /* ignore poll errors */
  }
}

/**
 * Each poll is two HTTPS calls (profile + session server) and a disk write. Nobody sees
 * the result while the launcher is hidden/minimized or Minecraft is running, so skip
 * those ticks; the focus handler in createWindow catches up when the user comes back.
 */
function skinWatchPaused() {
  if (!mainWindow || mainWindow.isDestroyed()) return true;
  if (!mainWindow.isVisible() || mainWindow.isMinimized()) return true;
  try {
    if (_launchGame?.getGamePid?.()) return true;
  } catch {
    /* ignore */
  }
  return false;
}

function startSkinWatch() {
  if (skinWatchTimer) return;
  skinWatchTimer = setInterval(() => {
    if (!skinWatchPaused()) void pollAccountCosmetics();
  }, 20000);
  if (typeof skinWatchTimer.unref === 'function') skinWatchTimer.unref();
  setTimeout(() => void pollAccountCosmetics(), 800);
}

function shutdownBackgroundServices() {
  stopSkinWatch();
  try {
    require('./modMenu.cjs').dispose();
  } catch {
    /* ignore */
  }
  try {
    require('./recording.cjs').disposeRecording();
  } catch {
    /* ignore */
  }
  try {
    require('./screenshots.cjs').disposeScreenshots();
  } catch {
    /* ignore */
  }
  try {
    require('./fpsProbe.cjs').stopFpsProbe();
  } catch {
    /* ignore */
  }
  try {
    discordPresence().stop();
  } catch {
    /* ignore */
  }
}

/** Force every Electron helper to die, uiohook can otherwise leave ghosts in Task Manager. */
function forceQuitLauncher() {
  shuttingDown = true;
  shutdownBackgroundServices();
  try {
    app.exit(0);
  } catch {
    /* ignore */
  }
  setTimeout(() => {
    try {
      process.exit(0);
    } catch {
      /* ignore */
    }
  }, 300);
}

function scheduleDeferredStartup() {
  if (deferredStartupScheduled) return;
  deferredStartupScheduled = true;

  // Yield so Chromium can paint the first frame before disk/RPC work
  setImmediate(() => {
    try {
      const { ensureGameDirs, xClientDir, flushPlaytime } = launchGame();
      ensureGameDirs(xClientDir(app));
      flushPlaytime(app);
    } catch {
      /* ignore */
    }

    try {
      if (privacyMod().isLocalOnly(app)) {
        privacyMod().savePrivacy(app, { localOnly: true });
        void applyPrivacyLockdown();
      }
    } catch {
      /* ignore */
    }

    try {
      if (process.env.XCLIENT_CAPE_UPLOAD_KEY) {
        capeSyncMod().ensureUploadKey(app, process.env.XCLIENT_CAPE_UPLOAD_KEY);
      }
    } catch {
      /* ignore */
    }

    // IPC bind is cheap; hotkey/bridge are deferred inside modMenu.init
    try {
      require('./modMenu.cjs').init(app);
    } catch (err) {
      console.warn('[X Client] Mod menu init failed', err);
    }

    setTimeout(() => {
      try {
        discordPresence().start(app);
      } catch {
        /* ignore */
      }
      startSkinWatch();
      void launchGame().adoptRunningGames(app);
    }, 500);

    // Shortcuts follow this exe if it was moved, renamed or a new copy is running.
    setTimeout(() => {
      try {
        require('./shortcuts.cjs').refreshShortcuts(app);
      } catch (err) {
        console.warn('[X Client] Shortcut refresh failed', err);
      }
    }, 1500);
  });
}

function registerIpcHandlers() {
  // Handlers call lazy getters on demand so MLC/auth/skins stay off the first-paint path.
  try {
    require('./recording.cjs').registerRecordingIpc();
  } catch (err) {
    console.warn('[X Client] Recording IPC failed', err);
  }
  try {
    require('./screenshots.cjs').registerScreenshots(app, ipcMain);
    require('./shaders.cjs').registerShaders(app, ipcMain);
  } catch (err) {
    console.warn('[X Client] Screenshots IPC failed', err);
  }
  try {
    require('./videoOverlay.cjs').register(app, ipcMain);
  } catch (err) {
    console.warn('[X Client] Video HUD IPC failed', err);
  }
  try {
    require('./appUpdate.cjs').register(app, ipcMain, {
      send: (s) => {
        if (mainWindow && !mainWindow.isDestroyed()) mainWindow.webContents.send('app-update', s);
      },
    });
  } catch (err) {
    console.warn('[X Client] Updater failed', err);
  }

  // The last main-game launch, so "Restart Minecraft" in the Esc menu can repeat it.
  let lastLaunchPayload = null;

  const launchMain = async (payload) => {
    try {
      const lg = launchGame();
      lastLaunchPayload = { ...(payload || {}) };
      const normalized = lg.normalizeLaunchPayload
        ? lg.normalizeLaunchPayload(app, payload || {})
        : payload || {};
      const result = await lg.launchXClientGame(app, normalized);
      if (result?.ok && result?.running) {
        discordPresence().updateActivity({
          inGame: true,
          mcVersion: normalized?.mcVersion,
          loader: normalized?.loader,
        });
      }
      if (!(result?.ok && result?.running && performanceMod().shouldMinimizeLauncher(app))) {
        showLauncher();
      }
      return result;
    } catch (err) {
      showLauncher();
      return {
        ok: false,
        running: false,
        message: err instanceof Error ? err.message : 'Launch failed',
      };
    }
  };

  ipcMain.handle('launch-minecraft', async (_event, payload) => {
    const lg = launchGame();
    // A game started by a pinned launcher would inherit its one-core, lowest-priority limit.
    try {
      await require('./performance.cjs').unpinLauncher(app);
    } catch (err) {
      console.warn('[X Client] unpin before launch failed:', err);
    }
    // Each account gets its own game: an open one is never closed to start another.
    const accountId = payload?.accountId || authMod().getAccountInfo(app).profile?.uuid || '';
    const route = lg.routeLaunch(accountId);
    if (route === 'running') {
      return { ok: false, running: true, secondInstance: true, message: 'That account is already playing.' };
    }
    if (route === 'second') {
      try {
        return await lg.launchSecondInstance(app, { ...payload, accountId });
      } catch (err) {
        return { ok: false, running: false, secondInstance: true, message: err instanceof Error ? err.message : 'Launch failed' };
      }
    }
    return launchMain({ ...payload, accountId });
  });

  try {
    require('./gameCommands.cjs').register(app, {
      getLastLaunch: () => lastLaunchPayload,
      relaunch: (payload) => launchMain(payload),
      relaunchSecond: (payload) => {
        const lg = launchGame();
        return lg.routeLaunch(payload.accountId) === 'main' ? launchMain(payload) : lg.launchSecondInstance(app, payload);
      },
      log: (line, level) => launchGame().appendLog(line, level || 'info'),
    });
  } catch (err) {
    console.warn('[X Client] Game command bridge failed', err);
  }

  ipcMain.handle('close-minecraft', async (_event, uuid) => {
    const result = launchGame().closeAccountGame(uuid);
    if (!launchGame().isGameRunning()) discordPresence().updateActivity({ inGame: false });
    return result;
  });
  ipcMain.handle('cancel-launch', async () => launchGame().cancelLaunch());
  ipcMain.handle('discord-get', async () => discordPresence().getStatus(app));
  ipcMain.handle('discord-set', async (_event, patch = {}) => {
    const discord = discordPresence();
    if (typeof patch.enabled === 'boolean') {
      discord.setEnabled(app, patch.enabled);
    }
    if (
      patch.profileName != null ||
      patch.mcVersion != null ||
      patch.loader != null ||
      typeof patch.inGame === 'boolean'
    ) {
      discord.updateActivity(patch);
    }
    return discord.getStatus(app);
  });
  ipcMain.handle('discord-update', async (_event, partial = {}) => {
    const discord = discordPresence();
    discord.updateActivity(partial || {});
    return discord.getStatus(app);
  });
  ipcMain.handle('performance-get', async () => performanceMod().loadSettings(app));
  ipcMain.handle('performance-set', async (_event, patch = {}) =>
    performanceMod().saveSettings(app, patch || {}),
  );
  ipcMain.handle('sync-game-library', async (_event, payload) => {
    try {
      return await launchGame().syncGameLibrary(app, payload || {});
    } catch (err) {
      return {
        ok: false,
        message: err instanceof Error ? err.message : 'Could not sync library to game folder',
      };
    }
  });
  ipcMain.handle('scan-game-library', async () => {
    try {
      return launchGame().scanGameLibraryFiles(app);
    } catch (err) {
      return {
        ok: false,
        items: [],
        message: err instanceof Error ? err.message : 'Could not scan game library folders',
      };
    }
  });
  ipcMain.handle('remove-game-library-files', async (_event, payload) => {
    try {
      return launchGame().removeGameLibraryFiles(app, payload || {});
    } catch (err) {
      return {
        ok: false,
        removed: 0,
        message: err instanceof Error ? err.message : 'Could not remove files from the game folder',
      };
    }
  });
  ipcMain.handle('forget-removed-mods', async (_event, payload) => {
    try {
      return launchGame().forgetRemovedMods(app, payload || {});
    } catch (err) {
      return {
        ok: false,
        message: err instanceof Error ? err.message : 'Could not clear removed-mod blocklist',
      };
    }
  });
  ipcMain.handle('list-games', async () => {
    launchGame().isGameRunning();
    launchGame().listSecondGames();
    return launchGame().listGames();
  });
  ipcMain.handle('is-game-running', async () => ({ running: launchGame().isGameRunning() }));
  ipcMain.handle('list-servers', async () => {
    try {
      return await serversMod().listServers(app);
    } catch (err) {
      return {
        ok: false,
        servers: [],
        message: err instanceof Error ? err.message : 'Could not read server list',
      };
    }
  });
  ipcMain.handle('add-server', async (_event, payload) => {
    try {
      return await serversMod().addServer(app, payload || {});
    } catch (err) {
      return {
        ok: false,
        servers: [],
        message: err instanceof Error ? err.message : 'Could not add server',
      };
    }
  });
  ipcMain.handle('get-playtime', async (_event, profileId) => {
    try {
      return { ok: true, ...launchGame().getPlaytime(app, profileId) };
    } catch (err) {
      return {
        ok: false,
        profileId: profileId || 'default',
        totalMs: 0,
        storedMs: 0,
        sessionMs: 0,
        sessions: 0,
        lastPlayedAt: null,
        running: false,
        message: err instanceof Error ? err.message : 'Could not read playtime',
      };
    }
  });
  ipcMain.handle('get-logs', async () => launchGame().getLogs());
  ipcMain.handle('clear-logs', async () => {
    launchGame().clearLogs();
    return { ok: true };
  });
  ipcMain.handle('copy-logs', async (_e, payload = {}) => launchGame().copyLogs(payload || {}));

  const appearanceMod = () => require('./appearance.cjs');
  const shareHost = () => require('./profileShareHost.cjs');
  ipcMain.handle('share-publish', async (_e, payload = {}) => shareHost().publishShare(payload));
  ipcMain.handle('share-fetch', async (_e, payload = {}) => shareHost().fetchShare(payload));

  ipcMain.handle('privacy-get', async () => privacyMod().loadPrivacy(app));
  ipcMain.handle('privacy-set', async (_e, patch = {}) => {
    const next = privacyMod().savePrivacy(app, patch || {});
    if (next.localOnly) {
      await applyPrivacyLockdown();
    }
    return next;
  });
  // Start with Windows. The portable build runs from a temp unpack folder, so the
  // login item must point at the real X-Client.exe (PORTABLE_EXECUTABLE_FILE).
  const startupExe = () =>
    app.isPackaged ? process.env.PORTABLE_EXECUTABLE_FILE || process.execPath : '';
  const startupState = () => {
    const exe = startupExe();
    if (!exe) return { supported: false, openAtLogin: false };
    return { supported: true, openAtLogin: Boolean(app.getLoginItemSettings({ path: exe }).openAtLogin) };
  };
  ipcMain.handle('startup-get', async () => startupState());
  ipcMain.handle('startup-set', async (_e, payload = {}) => {
    const exe = startupExe();
    if (!exe) return startupState();
    app.setLoginItemSettings({ openAtLogin: Boolean(payload?.openAtLogin), path: exe });
    return startupState();
  });
  // Desktop / Start menu shortcuts (kept pointing at this exe; see scheduleDeferredStartup).
  require('./shortcuts.cjs').register(app, ipcMain);

  ipcMain.handle('appearance-get', async () => appearanceMod().loadAppearance(app));
  ipcMain.handle('appearance-set', async (_e, patch = {}) => {
    const next = appearanceMod().saveAppearance(app, patch);
    lockMainWindowZoom();
    try {
      require('./modMenu.cjs').refreshOverlayAppearance?.();
    } catch {
      /* ignore: overlay module may not be ready */
    }
    try {
      // The X Client totem is drawn in the accent colour; re-bake it when that changes.
      totemMod().refreshXTotem(app);
    } catch {
      /* ignore */
    }
    return next;
  });

  ipcMain.handle('launcher-state-get', async () => {
    const state = loadLauncherState(app);
    return { ok: true, state };
  });
  ipcMain.handle('launcher-state-set', async (_e, payload = {}) => {
    const saved = saveLauncherState(app, payload);
    return { ok: true, savedAt: saved.savedAt };
  });

  ipcMain.handle('ms-login', async () => {
    try {
      return await authMod().loginWithMicrosoft(app);
    } catch (err) {
      return {
        ok: false,
        message: err instanceof Error ? err.message : 'Microsoft sign-in failed',
      };
    }
  });

  ipcMain.handle('ms-logout', async () => authMod().logoutMicrosoft(app));
  ipcMain.handle('ms-account', async () => authMod().getAccountInfo(app));
  ipcMain.handle('ms-switch-account', async (_event, uuid) => authMod().switchAccount(app, uuid));
  ipcMain.handle('ms-remove-account', async (_event, uuid) => authMod().removeAccount(app, uuid));

  ipcMain.handle('pick-files', async (_event, opts = {}) => {
    const result = await dialog.showOpenDialog({
      title: opts.title || 'Add files to X Client',
      properties: ['openFile', 'multiSelections'],
      filters: opts.filters || [{ name: 'All', extensions: ['*'] }],
    });
    if (result.canceled) return [];
    return result.filePaths.map((filePath) => ({
      path: filePath,
      name: path.basename(filePath),
      size: fs.statSync(filePath).size,
    }));
  });

  ipcMain.handle('export-library-zip', async (_event, payload = {}) => {
    try {
      return await libraryExport.exportLibraryZip(app, payload || {});
    } catch (err) {
      return {
        ok: false,
        message: err instanceof Error ? err.message : 'Could not export zip',
      };
    }
  });

  ipcMain.handle('get-game-dir', async () => {
    const { ensureGameDirs, xClientDir } = launchGame();
    return ensureGameDirs(xClientDir(app));
  });

  /** Short TTL so reopening Settings does not rescan Program Files / spawn java. */
  const javaStatusCache = new Map();
  const JAVA_STATUS_TTL_MS = 60_000;
  const clearJavaStatusCache = () => javaStatusCache.clear();

  ipcMain.handle('java-status', async (_event, mcVersion) => {
    const key = String(mcVersion || '1.21.1');
    const hit = javaStatusCache.get(key);
    if (hit && Date.now() - hit.at < JAVA_STATUS_TTL_MS) return hit.value;

    // Yield so the Settings first paint / other IPC can finish before the scan.
    await new Promise((resolve) => setImmediate(resolve));

    try {
      const value = javaMod().getJavaRequirement(app, key, launchGame().findJava);
      javaStatusCache.set(key, { at: Date.now(), value });
      return value;
    } catch (err) {
      const value = {
        ready: false,
        needsDownload: true,
        major: 21,
        label: 'Java 21',
        component: 'java-runtime-delta',
        javaPath: null,
        installed: javaMod().listInstalledRuntimes(app),
        message: err instanceof Error ? err.message : 'Could not check Java',
      };
      return value;
    }
  });

  ipcMain.handle('java-list', async () => ({
    installed: javaMod().listInstalledRuntimes(app),
  }));

  ipcMain.handle('java-install', async (_event, payload = {}) => {
    try {
      const major = Number(payload.major) || 21;
      const result = await javaMod().installJavaRuntime(app, {
        major,
        onLog: (line) => launchGame().appendLog(line, 'info'),
      });
      clearJavaStatusCache();
      return result;
    } catch (err) {
      return {
        ok: false,
        message: err instanceof Error ? err.message : 'Java download failed',
      };
    }
  });

  ipcMain.handle('skin-profile', async () => {
    try {
      const result = await skinsMod().getSkinProfile(app);
      if (result?.ok) lastSkinFingerprint = skinFingerprint(result);
      return result;
    } catch (err) {
      return {
        ok: false,
        message: err instanceof Error ? err.message : 'Could not load skins',
        skins: [],
        capes: [],
      };
    }
  });

  ipcMain.handle('skin-upload', async (_event, payload = {}) => {
    try {
      return await skinsMod().uploadSkin(app, payload || {});
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Skin upload failed' };
    }
  });

  ipcMain.handle('skin-from-url', async (_event, payload = {}) => {
    try {
      return await skinsMod().setSkinFromUrl(app, payload || {});
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not apply skin URL' };
    }
  });

  ipcMain.handle('skin-fetch-player', async (_event, payload = {}) => {
    try {
      return await skinsMod().fetchSkinByUsername(app, payload || {});
    } catch (err) {
      return {
        ok: false,
        message: err instanceof Error ? err.message : 'Could not fetch player skin',
      };
    }
  });

  ipcMain.handle('skin-reset', async () => {
    try {
      return await skinsMod().resetSkin(app);
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not reset skin' };
    }
  });

  ipcMain.handle('cape-activate', async (_event, capeId) => {
    try {
      return await skinsMod().activateCape(app, capeId);
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not equip cape' };
    }
  });

  ipcMain.handle('cape-hide', async () => {
    try {
      return await skinsMod().hideCape(app);
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not hide cape' };
    }
  });

  ipcMain.handle('cosmetics-list', async () => {
    try {
      return cosmeticsMod().listCosmetics(app);
    } catch (err) {
      return {
        ok: false,
        skins: [],
        capes: [],
        message: err instanceof Error ? err.message : 'Could not load cosmetics library',
      };
    }
  });

  ipcMain.handle('cosmetics-import-file', async (_event, payload = {}) => {
    try {
      return cosmeticsMod().importCosmeticFile(app, payload || {});
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Import failed' };
    }
  });

  ipcMain.handle('cosmetics-update', async (_event, payload = {}) => {
    try {
      return cosmeticsMod().updateCosmetic(app, payload || {});
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not update' };
    }
  });

  ipcMain.handle('cosmetics-remove', async (_event, payload = {}) => {
    try {
      return cosmeticsMod().removeCosmetic(app, payload || {});
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Remove failed' };
    }
  });

  ipcMain.handle('cosmetics-import-modrinth', async (_event, payload = {}) => {
    try {
      return await cosmeticsMod().importFromModrinth(app, payload || {});
    } catch (err) {
      return {
        ok: false,
        message: err instanceof Error ? err.message : 'Modrinth import failed',
      };
    }
  });

  ipcMain.handle('skins-browse-skindex', async (_event, payload = {}) => {
    try {
      const kind = payload?.kind === 'cape' ? 'cape' : 'skin';
      if (kind === 'cape') {
        return capeGalleryMod().searchCapeGallery(payload || {});
      }
      return await skindexMod().searchSkindex(payload || {});
    } catch (err) {
      return {
        ok: false,
        items: [],
        total: 0,
        message: err instanceof Error ? err.message : 'Browse failed',
      };
    }
  });

  ipcMain.handle('cosmetics-import-url', async (_event, payload = {}) => {
    try {
      return await cosmeticsMod().importFromUrl(app, payload || {});
    } catch (err) {
      return {
        ok: false,
        message: err instanceof Error ? err.message : 'Texture import failed',
      };
    }
  });

  ipcMain.handle('cape-wear-shared', async (_event, payload = {}) => {
    try {
      const account = authMod().getAccountInfo(app);
      const uuid = payload?.uuid || account?.profile?.uuid;
      const playerName = payload?.playerName || account?.profile?.name;
      const { ensureGameDirs, xClientDir } = launchGame();
      const gameDir = ensureGameDirs(xClientDir(app));
      const result = await capeSyncMod().wearCustomCape(app, {
        ...(payload || {}),
        uuid,
        playerName,
        gameDir,
      });
      if (result?.ok) {
        try {
          const { writeCapeProviderConfig } = require('./capeProviderInject.cjs');
          writeCapeProviderConfig(gameDir, app);
        } catch {
          /* config refresh is best-effort */
        }
      }
      return result;
    } catch (err) {
      return {
        ok: false,
        message: err instanceof Error ? err.message : 'Could not wear shared cape',
      };
    }
  });

  ipcMain.handle('cape-clear-shared', async (_event, payload = {}) => {
    try {
      const account = authMod().getAccountInfo(app);
      const uuid = payload?.uuid || account?.profile?.uuid;
      const { ensureGameDirs, xClientDir } = launchGame();
      const gameDir = ensureGameDirs(xClientDir(app));
      return await capeSyncMod().clearCustomCape(app, { uuid, gameDir });
    } catch (err) {
      return {
        ok: false,
        message: err instanceof Error ? err.message : 'Could not clear shared cape',
      };
    }
  });

  ipcMain.handle('cape-active-image', async () => {
    try {
      const file = capeSyncMod().activeCapePath(app);
      if (!fs.existsSync(file)) return { ok: true, dataUrl: null };
      return { ok: true, dataUrl: `data:image/png;base64,${fs.readFileSync(file).toString('base64')}` };
    } catch (err) {
      return { ok: false, dataUrl: null, message: err instanceof Error ? err.message : 'Could not read the worn cape' };
    }
  });

  ipcMain.handle('cape-review-status', async () => {
    try {
      return await require('./capeReview.cjs').refreshStatus(app);
    } catch (err) {
      return { ok: false, status: null, reason: null, message: err instanceof Error ? err.message : 'Cape review status failed' };
    }
  });

  ipcMain.handle('cape-sync-state', async () => {
    try {
      return capeSyncMod().getCapeSyncState(app);
    } catch (err) {
      return {
        ok: false,
        message: err instanceof Error ? err.message : 'Cape sync state failed',
      };
    }
  });

  ipcMain.handle('totem-get', async () => {
    try {
      return totemMod().getTotem(app);
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not load totem' };
    }
  });
  ipcMain.handle('totem-x', async () => {
    try {
      return totemMod().applyXTotem(app);
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not make the X Client totem' };
    }
  });
  ipcMain.handle('totem-set-texture', async (_event, payload = {}) => {
    try {
      return totemMod().applyTexture(app, payload || {});
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not set totem texture' };
    }
  });
  ipcMain.handle('totem-list-packs', async () => {
    try {
      return totemMod().listPackTotems(app);
    } catch (err) {
      return { ok: false, packs: [], message: err instanceof Error ? err.message : 'Could not scan resource packs' };
    }
  });
  ipcMain.handle('totem-export-texture', async () => {
    try {
      return await totemMod().exportTexture(app);
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not export totem skin' };
    }
  });
  ipcMain.handle('totem-from-skin', async (_event, payload = {}) => {
    try {
      return await totemMod().applyTextureFromUrl(app, payload || {});
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not copy skin to totem' };
    }
  });
  ipcMain.handle('totem-set-sound', async (_event, payload = {}) => {
    try {
      return totemMod().applySound(app, payload || {});
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not set totem sound' };
    }
  });
  ipcMain.handle('totem-preview-clip', async (_event, payload = {}) => {
    try {
      return totemMod().previewClip(app, payload || {});
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not preview clip' };
    }
  });
  ipcMain.handle('totem-load-audio', async (_event, payload = {}) => {
    try {
      return totemMod().loadAudioFile(app, payload || {});
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not load sound' };
    }
  });
  ipcMain.handle('totem-clear-sound', async (_event, payload = {}) => {
    try {
      return totemMod().clearSound(app, payload || {});
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not clear totem sound' };
    }
  });
  ipcMain.handle('totem-clear', async () => {
    try {
      return totemMod().clearTotem(app);
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not clear totem' };
    }
  });

  ipcMain.handle('discs-get', async () => {
    try {
      return await discsMod().getDiscs(app);
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not load discs' };
    }
  });
  ipcMain.handle('discs-set-file', async (_event, payload = {}) => {
    try {
      return await discsMod().applyFile(app, payload || {});
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not replace disc' };
    }
  });
  ipcMain.handle('discs-set-youtube', async (_event, payload = {}) => {
    try {
      return await discsMod().applyYoutube(app, payload || {});
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not download YouTube audio' };
    }
  });
  ipcMain.handle('discs-set-volume', async (_event, payload = {}) => {
    try {
      return discsMod().setVolume(app, payload || {});
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not change disc volume' };
    }
  });
  ipcMain.handle('discs-set-playback', async (_event, payload = {}) => {
    try {
      return await discsMod().setPlayback(app, payload || {});
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not change disc playback' };
    }
  });
  ipcMain.handle('discs-preview', async (_event, payload = {}) => {
    try {
      return discsMod().previewDisc(app, payload || {});
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not preview disc' };
    }
  });
  ipcMain.handle('discs-clear', async (_event, payload = {}) => {
    try {
      return discsMod().clearDisc(app, payload || {});
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not restore disc' };
    }
  });
  ipcMain.handle('discs-clear-all', async () => {
    try {
      return discsMod().clearAll(app);
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not restore discs' };
    }
  });

  ipcMain.handle('mods-check-version', async (_event, payload = {}) => {
    try {
      return await require('./modMigrate.cjs').checkModsForVersion(app, payload || {});
    } catch (err) {
      return { ok: false, message: err instanceof Error ? err.message : 'Could not check mods', mods: [] };
    }
  });
  ipcMain.handle('mods-migrate-version', async (_event, payload = {}) => {
    try {
      const { appendLog } = launchGame();
      return await require('./modMigrate.cjs').migrateModsToVersion(app, {
        ...(payload || {}),
        onLog: (line) => appendLog(line, 'info'),
      });
    } catch (err) {
      return { ok: false, updated: [], failed: [], message: err instanceof Error ? err.message : 'Could not update mods' };
    }
  });
  ipcMain.handle('library-download-mod', async (_event, payload = {}) => {
    try {
      const { downloadModrinthWithDeps, placeFilesInModsDir, projectIdFromLibraryId } = require('./modDownload.cjs');
      const { installResourcePackToGame, xClientDir, appendLog } = launchGame();
      const projectId =
        payload.projectId ||
        projectIdFromLibraryId(payload.id) ||
        String(payload.id || '').replace(/^mr(rp)?-/, '');
      const kind = payload.kind === 'resourcepack' ? 'resourcepack' : 'mod';
      const result = await downloadModrinthWithDeps(app, {
        projectId,
        mcVersion: payload.mcVersion,
        loader: payload.loader || 'fabric',
        kind,
        onLog: (line) => appendLog(line, 'info'),
      });
      if (result?.ok && kind === 'resourcepack' && result.filePath) {
        const placed = installResourcePackToGame(
          xClientDir(app),
          result.filePath,
          result.fileName,
          { enabled: true },
        );
        return {
          ...result,
          gamePath: placed.filePath,
          message: placed.message || result.message,
        };
      }
      if (result?.ok && kind === 'mod') {
        const files = Array.isArray(result.files) && result.files.length
          ? result.files
          : [{ filePath: result.filePath, fileName: result.fileName, isDependency: false }];
        const modsDir = path.join(xClientDir(app), 'mods');
        placeFilesInModsDir(modsDir, files);
        const depFiles = files.filter((f) => f.isDependency);
        const depNames = depFiles.map((f) => f.title || f.fileName).filter(Boolean);
        const missingDeps = Array.isArray(result.missingDeps) ? result.missingDeps : [];
        const title = result.title || result.fileName || 'mod';
        let message = depNames.length
          ? `Downloaded ${title} + ${depNames.length} ${depNames.length === 1 ? 'dependency' : 'dependencies'} (${depNames.join(', ')})`
          : `Downloaded ${title}`;
        if (missingDeps.length) {
          const names = missingDeps.map((d) => d.title || d.projectId).filter(Boolean);
          message = `Downloaded ${title}, but missing ${names.join(', ') || `${missingDeps.length} dependency(ies)`}`;
        }
        return {
          ...result,
          files,
          missingDeps,
          message,
        };
      }
      return result;
    } catch (err) {
      return {
        ok: false,
        message: err instanceof Error ? err.message : 'Mod download failed',
      };
    }
  });

  ipcMain.handle('library-install-missing-mods', async (_event, payload = {}) => {
    try {
      const { installMissingModsByIds } = require('./modDownload.cjs');
      const { xClientDir, appendLog } = launchGame();
      const modsDir = path.join(xClientDir(app), 'mods');
      const fixes = Array.isArray(payload.fixes)
        ? payload.fixes
        : Array.isArray(payload.modIds)
          ? payload.modIds.map((modId) => ({ modId }))
          : [];
      return await installMissingModsByIds(app, {
        fixes,
        mcVersion: payload.mcVersion,
        loader: payload.loader || 'fabric',
        modsDir,
        onLog: (line) => appendLog(line, 'info'),
      });
    } catch (err) {
      return {
        ok: false,
        message: err instanceof Error ? err.message : 'Could not install missing mods',
        installed: [],
        failed: [],
      };
    }
  });

  ipcMain.handle('install-resource-pack', async (_event, payload = {}) => {
    try {
      const { installResourcePackToGame, xClientDir } = launchGame();
      return installResourcePackToGame(
        xClientDir(app),
        payload.filePath,
        payload.fileName,
        { enabled: payload.enabled !== false },
      );
    } catch (err) {
      return {
        ok: false,
        message: err instanceof Error ? err.message : 'Could not install resource pack',
      };
    }
  });

  ipcMain.handle('install-modpack', async (_event, payload = {}) => {
    try {
      const { xClientDir, ensureGameDirs } = launchGame();
      const { installModpack, persistModpackArchive } = require('./modpacks.cjs');
      const gameDir = ensureGameDirs(xClientDir(app));
      const persisted = persistModpackArchive(app, payload.filePath, payload.fileName);
      if (!persisted?.ok) {
        return { ok: false, message: persisted?.message || 'Mod pack file not found' };
      }
      const logs = [];
      const result = await installModpack(persisted.filePath, gameDir, (line) => logs.push(line));
      return {
        ok: true,
        message: result.warning || `Installed ${result.name || 'mod pack'}${result.failed ? ` (${result.failed} file(s) couldn't download)` : ''}`,
        warning: result.warning || null,
        filePath: persisted.filePath,
        fileName: persisted.fileName,
        minecraft: result.minecraft || result.mcVersion || null,
        loader: result.loader || null,
        downloaded: result.downloaded || 0,
        overrides: result.overrides || 0,
        failed: result.failed || 0,
        kind: result.kind,
        logs,
      };
    } catch (err) {
      return {
        ok: false,
        message: err instanceof Error ? err.message : 'Could not install mod pack',
      };
    }
  });

  ipcMain.handle('window-set-icon', (_event, dataUrl) => {
    if (typeof dataUrl !== 'string' || !dataUrl.startsWith('data:image/png;base64,') || dataUrl.length > 2_000_000) {
      return { ok: false };
    }
    if (!mainWindow || mainWindow.isDestroyed()) return { ok: false };
    const { nativeImage } = require('electron');
    const img = nativeImage.createFromDataURL(dataUrl);
    if (img.isEmpty()) return { ok: false };
    mainWindow.setIcon(img);
    return { ok: true };
  });
  ipcMain.handle('window-minimize', () => {
    if (mainWindow && !mainWindow.isDestroyed()) mainWindow.minimize();
    return { ok: true };
  });
  ipcMain.handle('window-maximize-toggle', () => {
    if (!mainWindow || mainWindow.isDestroyed()) return { ok: false, maximized: false };
    if (mainWindow.isMaximized()) mainWindow.unmaximize();
    else mainWindow.maximize();
    return { ok: true, maximized: mainWindow.isMaximized() };
  });
  ipcMain.handle('window-close', () => {
    shuttingDown = true;
    shutdownBackgroundServices();
    try {
      const { flushPlaytime, finalizePlaytime } = launchGame();
      flushPlaytime(app);
      finalizePlaytime();
    } catch {
      /* ignore */
    }
    if (mainWindow && !mainWindow.isDestroyed()) {
      try {
        mainWindow.destroy();
      } catch {
        /* ignore */
      }
    }
    forceQuitLauncher();
    return { ok: true };
  });
  ipcMain.handle('window-is-maximized', () => ({
    maximized: Boolean(mainWindow && !mainWindow.isDestroyed() && mainWindow.isMaximized()),
  }));
}

app.on('web-contents-created', (_event, contents) => {
  contents.on('will-attach-webview', (event) => {
    event.preventDefault();
  });
});

app.whenReady().then(() => {
  // Register lightweight IPC stubs first (handlers lazy-load on call), then open UI.
  registerIpcHandlers();
  createWindow();

  // Failsafe if ready-to-show never fires (rare GPU/driver glitches)
  setTimeout(() => {
    if (!mainWindow || mainWindow.isDestroyed()) return;
    if (!mainWindow.isVisible()) mainWindow.show();
    scheduleDeferredStartup();
  }, 2500);

  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) createWindow();
    else showLauncher();
  });
});

app.on('before-quit', () => {
  shuttingDown = true;
  try {
    launchGame().closeGame();
  } catch {
    /* ignore */
  }
  shutdownBackgroundServices();
  try {
    const { flushPlaytime, finalizePlaytime } = launchGame();
    flushPlaytime(app);
    finalizePlaytime();
  } catch {
    /* ignore */
  }
});

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') {
    forceQuitLauncher();
  }
});
