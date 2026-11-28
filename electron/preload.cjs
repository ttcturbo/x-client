const { contextBridge, ipcRenderer, webUtils } = require('electron');

contextBridge.exposeInMainWorld('xclient', {
  isDesktop: true,
  launchMinecraft: (payload) => ipcRenderer.invoke('launch-minecraft', payload),
  closeMinecraft: (uuid) => ipcRenderer.invoke('close-minecraft', uuid),
  cancelLaunch: () => ipcRenderer.invoke('cancel-launch'),
  syncGameLibrary: (payload) => ipcRenderer.invoke('sync-game-library', payload),
  scanGameLibrary: () => ipcRenderer.invoke('scan-game-library'),
  removeGameLibraryFiles: (payload) => ipcRenderer.invoke('remove-game-library-files', payload),
  forgetRemovedMods: (payload) => ipcRenderer.invoke('forget-removed-mods', payload),
  installResourcePack: (payload) => ipcRenderer.invoke('install-resource-pack', payload),
  installModpack: (payload) => ipcRenderer.invoke('install-modpack', payload),
  isGameRunning: () => ipcRenderer.invoke('is-game-running'),
  listServers: () => ipcRenderer.invoke('list-servers'),
  addServer: (payload) => ipcRenderer.invoke('add-server', payload),
  pushModMenuState: (payload) => ipcRenderer.invoke('mod-menu-push-state', payload),
  toggleLiveFeature: (id, enabled) => ipcRenderer.invoke('mod-menu-toggle-live', { id, enabled }),
  requestLiveHudState: () => ipcRenderer.invoke('mod-menu-request-hud'),
  onLiveHudState: (callback) => {
    const listener = (_event, state) => callback(state);
    ipcRenderer.on('live-hud-state', listener);
    return () => ipcRenderer.removeListener('live-hud-state', listener);
  },
  onModMenuToggleMod: (callback) => {
    const listener = (_event, payload) => callback(payload);
    ipcRenderer.on('mod-menu-toggle-mod', listener);
    return () => ipcRenderer.removeListener('mod-menu-toggle-mod', listener);
  },
  onModMenuAddAddon: (callback) => {
    const listener = (_event, payload) => callback(payload);
    ipcRenderer.on('mod-menu-add-addon', listener);
    return () => ipcRenderer.removeListener('mod-menu-add-addon', listener);
  },
  replyModMenu: (channel, result) => {
    if (typeof channel !== 'string' || !/^mod-menu-[a-z0-9-]+-reply-\d+-[a-z0-9]+$/i.test(channel)) {
      return;
    }
    ipcRenderer.send(channel, result);
  },
  getPlaytime: (profileId) => ipcRenderer.invoke('get-playtime', profileId),
  getDiscordSettings: () => ipcRenderer.invoke('discord-get'),
  setDiscordSettings: (patch) => ipcRenderer.invoke('discord-set', patch),
  updateDiscordPresence: (partial) => ipcRenderer.invoke('discord-update', partial),
  getPerformanceSettings: () => ipcRenderer.invoke('performance-get'),
  setPerformanceSettings: (patch) => ipcRenderer.invoke('performance-set', patch),
  getPrivacy: () => ipcRenderer.invoke('privacy-get'),
  setPrivacy: (patch) => ipcRenderer.invoke('privacy-set', patch || {}),
  getStartup: () => ipcRenderer.invoke('startup-get'),
  setStartup: (openAtLogin) => ipcRenderer.invoke('startup-set', { openAtLogin: Boolean(openAtLogin) }),
  getShortcuts: () => ipcRenderer.invoke('shortcuts-get'),
  setShortcut: (which, on) => ipcRenderer.invoke('shortcuts-set', { which, on: Boolean(on) }),
  getAppearance: () => ipcRenderer.invoke('appearance-get'),
  setAppearance: (patch) => ipcRenderer.invoke('appearance-set', patch),
  publishShareCode: (payload) => ipcRenderer.invoke('share-publish', payload || {}),
  fetchShareCode: (payload) => ipcRenderer.invoke('share-fetch', payload || {}),
  getLauncherState: () => ipcRenderer.invoke('launcher-state-get'),
  saveLauncherState: (payload) => ipcRenderer.invoke('launcher-state-set', payload),
  getCrosshairPrefs: () => ipcRenderer.invoke('mod-menu-get-crosshair'),
  setCrosshairPrefs: (payload) => ipcRenderer.invoke('mod-menu-set-crosshair', payload),
  getHudScale: () => ipcRenderer.invoke('mod-menu-get-hud-scale'),
  setHudScale: (payload) => ipcRenderer.invoke('mod-menu-set-global-hud-scale', payload || {}),
  getLogs: () => ipcRenderer.invoke('get-logs'),
  clearLogs: () => ipcRenderer.invoke('clear-logs'),
  copyLogs: (payload) => ipcRenderer.invoke('copy-logs', payload || {}),
  loginMicrosoft: () => ipcRenderer.invoke('ms-login'),
  logoutMicrosoft: () => ipcRenderer.invoke('ms-logout'),
  getAccount: () => ipcRenderer.invoke('ms-account'),
  switchAccount: (uuid) => ipcRenderer.invoke('ms-switch-account', uuid),
  removeAccount: (uuid) => ipcRenderer.invoke('ms-remove-account', uuid),
  pickFiles: (opts) => ipcRenderer.invoke('pick-files', opts),
  exportLibraryZip: (payload) => ipcRenderer.invoke('export-library-zip', payload),
  getGameDir: () => ipcRenderer.invoke('get-game-dir'),
  setWindowIcon: (pngDataUrl) => ipcRenderer.invoke('window-set-icon', pngDataUrl),
  listScreenshots: () => ipcRenderer.invoke('screenshots-list'),
  playVideoHud: (url) => ipcRenderer.invoke('video-overlay-play', { url }),
  stopVideoHud: () => ipcRenderer.invoke('video-overlay-stop'),
  openScreenshotsFolder: () => ipcRenderer.invoke('screenshots-open-folder'),
  openScreenshot: (name) => ipcRenderer.invoke('screenshots-open', name),
  revealScreenshot: (name) => ipcRenderer.invoke('screenshots-reveal', name),
  listShaders: () => ipcRenderer.invoke('shaders-list'),
  setActiveShader: (name) => ipcRenderer.invoke('shaders-set-active', name),
  importShaders: () => ipcRenderer.invoke('shaders-import'),
  addShaderFiles: (paths) => ipcRenderer.invoke('shaders-add-files', paths),
  downloadShader: (projectId) => ipcRenderer.invoke('shaders-download', projectId),
  removeShader: (name) => ipcRenderer.invoke('shaders-remove', name),
  openShadersFolder: () => ipcRenderer.invoke('shaders-open-folder'),
  installIris: (payload) => ipcRenderer.invoke('shaders-install-iris', payload),
  pathForFile: (file) => {
    try {
      return webUtils.getPathForFile(file) || '';
    } catch {
      return '';
    }
  },
  onScreenshotsChanged: (callback) => {
    const listener = () => callback();
    ipcRenderer.on('screenshots-changed', listener);
    return () => ipcRenderer.removeListener('screenshots-changed', listener);
  },
  getJavaStatus: (mcVersion) => ipcRenderer.invoke('java-status', mcVersion),
  listJavaRuntimes: () => ipcRenderer.invoke('java-list'),
  installJava: (payload) => ipcRenderer.invoke('java-install', payload),
  getSkinProfile: () => ipcRenderer.invoke('skin-profile'),
  uploadSkin: (payload) => ipcRenderer.invoke('skin-upload', payload),
  setSkinFromUrl: (payload) => ipcRenderer.invoke('skin-from-url', payload),
  fetchPlayerSkin: (payload) => ipcRenderer.invoke('skin-fetch-player', payload),
  resetSkin: () => ipcRenderer.invoke('skin-reset'),
  activateCape: (capeId) => ipcRenderer.invoke('cape-activate', capeId),
  hideCape: () => ipcRenderer.invoke('cape-hide'),
  listCosmetics: () => ipcRenderer.invoke('cosmetics-list'),
  importCosmeticFile: (payload) => ipcRenderer.invoke('cosmetics-import-file', payload),
  removeCosmetic: (payload) => ipcRenderer.invoke('cosmetics-remove', payload),
  updateCosmetic: (payload) => ipcRenderer.invoke('cosmetics-update', payload),
  importCosmeticFromModrinth: (payload) => ipcRenderer.invoke('cosmetics-import-modrinth', payload),
  importCosmeticFromUrl: (payload) => ipcRenderer.invoke('cosmetics-import-url', payload),
  browseSkindex: (payload) => ipcRenderer.invoke('skins-browse-skindex', payload),
  wearSharedCape: (payload) => ipcRenderer.invoke('cape-wear-shared', payload),
  clearSharedCape: (payload) => ipcRenderer.invoke('cape-clear-shared', payload),
  getCapeReviewStatus: () => ipcRenderer.invoke('cape-review-status'),
  getActiveCustomCape: () => ipcRenderer.invoke('cape-active-image'),
  getTotem: () => ipcRenderer.invoke('totem-get'),
  setTotemTexture: (payload) => ipcRenderer.invoke('totem-set-texture', payload || {}),
  setXClientTotem: () => ipcRenderer.invoke('totem-x'),
  exportTotemTexture: () => ipcRenderer.invoke('totem-export-texture'),
  listPackTotems: () => ipcRenderer.invoke('totem-list-packs'),
  setTotemFromSkin: (payload) => ipcRenderer.invoke('totem-from-skin', payload || {}),
  setTotemSound: (payload) => ipcRenderer.invoke('totem-set-sound', payload || {}),
  previewTotemClip: (payload) => ipcRenderer.invoke('totem-preview-clip', payload || {}),
  loadTotemAudio: (payload) => ipcRenderer.invoke('totem-load-audio', payload || {}),
  clearTotemSound: (payload) => ipcRenderer.invoke('totem-clear-sound', payload || {}),
  clearTotem: () => ipcRenderer.invoke('totem-clear'),
  getDiscs: () => ipcRenderer.invoke('discs-get'),
  setDiscFromFile: (payload) => ipcRenderer.invoke('discs-set-file', payload || {}),
  setDiscFromYoutube: (payload) => ipcRenderer.invoke('discs-set-youtube', payload || {}),
  setDiscPlayback: (payload) => ipcRenderer.invoke('discs-set-playback', payload || {}),
  setDiscVolume: (payload) => ipcRenderer.invoke('discs-set-volume', payload || {}),
  previewDisc: (payload) => ipcRenderer.invoke('discs-preview', payload || {}),
  clearDisc: (payload) => ipcRenderer.invoke('discs-clear', payload || {}),
  clearAllDiscs: () => ipcRenderer.invoke('discs-clear-all'),
  downloadLibraryMod: (payload) => ipcRenderer.invoke('library-download-mod', payload),
  checkModsForVersion: (payload) => ipcRenderer.invoke('mods-check-version', payload || {}),
  migrateModsToVersion: (payload) => ipcRenderer.invoke('mods-migrate-version', payload || {}),
  installMissingMods: (payload) => ipcRenderer.invoke('library-install-missing-mods', payload),
  windowMinimize: () => ipcRenderer.invoke('window-minimize'),
  windowMaximizeToggle: () => ipcRenderer.invoke('window-maximize-toggle'),
  windowClose: () => ipcRenderer.invoke('window-close'),
  windowIsMaximized: async () => {
    const r = await ipcRenderer.invoke('window-is-maximized');
    return Boolean(r?.maximized);
  },
  onWindowState: (callback) => {
    const listener = (_event, state) => callback(state);
    ipcRenderer.on('window-state', listener);
    return () => ipcRenderer.removeListener('window-state', listener);
  },
  listGames: () => ipcRenderer.invoke('list-games'),
  onGamesChanged: (callback) => {
    const listener = (_event, games) => callback(games);
    ipcRenderer.on('games-changed', listener);
    return () => ipcRenderer.removeListener('games-changed', listener);
  },
  onGameState: (callback) => {
    const listener = (_event, state) => callback(state);
    ipcRenderer.on('game-state', listener);
    return () => ipcRenderer.removeListener('game-state', listener);
  },
  getAppUpdate: () => ipcRenderer.invoke('app-update-state'),
  checkAppUpdate: () => ipcRenderer.invoke('app-update-check'),
  restartToUpdate: () => ipcRenderer.invoke('app-update-restart'),
  onAppUpdate: (callback) => {
    const listener = (_event, payload) => callback(payload);
    ipcRenderer.on('app-update', listener);
    return () => ipcRenderer.removeListener('app-update', listener);
  },
  onSkinProfileUpdated: (callback) => {
    const listener = (_event, payload) => callback(payload);
    ipcRenderer.on('skin-profile-updated', listener);
    return () => ipcRenderer.removeListener('skin-profile-updated', listener);
  },
  onGameLog: (callback) => {
    const onLine = (_event, entry) => callback(entry);
    const onClear = () => callback(null);
    ipcRenderer.on('game-log', onLine);
    ipcRenderer.on('game-log-clear', onClear);
    return () => {
      ipcRenderer.removeListener('game-log', onLine);
      ipcRenderer.removeListener('game-log-clear', onClear);
    };
  },
  onJavaInstallProgress: (callback) => {
    const listener = (_event, progress) => callback(progress);
    ipcRenderer.on('java-install-progress', listener);
    return () => ipcRenderer.removeListener('java-install-progress', listener);
  },
  onLaunchProgress: (callback) => {
    const listener = (_event, progress) => callback(progress);
    ipcRenderer.on('launch-progress', listener);
    return () => ipcRenderer.removeListener('launch-progress', listener);
  },
  listRecordingSources: () => ipcRenderer.invoke('recording-sources'),
  getRecordingsDir: () => ipcRenderer.invoke('recording-dir'),
  openRecordingsFolder: () => ipcRenderer.invoke('recording-open-folder'),
  getRecordingSavePath: (payload) => ipcRenderer.invoke('recording-save-path', payload || {}),
  writeRecordingFile: (payload) => ipcRenderer.invoke('recording-write-file', payload || {}),
  setRecordingState: (payload) => ipcRenderer.invoke('recording-set-state', payload || {}),
  onRecordingCommand: (callback) => {
    const listener = (_event, payload) => callback(payload);
    ipcRenderer.on('recording-command', listener);
    return () => ipcRenderer.removeListener('recording-command', listener);
  },
});

window.addEventListener('DOMContentLoaded', () => {
  document.title = 'X Client';
});
