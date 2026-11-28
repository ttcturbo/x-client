const { contextBridge, ipcRenderer } = require('electron');

contextBridge.exposeInMainWorld('xclientOverlay', {
  requestState: () => ipcRenderer.invoke('mod-menu-request-state'),
  hide: () => ipcRenderer.invoke('mod-menu-hide'),
  toggleLive: (id, enabled) => ipcRenderer.invoke('mod-menu-toggle-live', { id, enabled }),
  toggleMod: (id, enabled) => ipcRenderer.invoke('mod-menu-toggle-mod', { id, enabled }),
  addAddon: (id) => ipcRenderer.invoke('mod-menu-add-addon', { id }),
  beginRebind: () => ipcRenderer.invoke('mod-menu-begin-rebind'),
  cancelRebind: () => ipcRenderer.invoke('mod-menu-cancel-rebind'),
  applyRebind: (payload) => ipcRenderer.invoke('mod-menu-apply-rebind', payload || {}),
  armorAdjust: () => ipcRenderer.invoke('mod-menu-armor-adjust'),
  hudAdjust: (target) => ipcRenderer.invoke('mod-menu-hud-adjust', { target }),
  setFont: (id) => ipcRenderer.invoke('mod-menu-set-font', { id }),
  listShaders: () => ipcRenderer.invoke('mod-menu-shaders'),
  setShader: (name) => ipcRenderer.invoke('mod-menu-set-shader', { name }),
  openShaderOptions: () => ipcRenderer.invoke('mod-menu-shader-options'),
  saveHudProfile: () => ipcRenderer.invoke('mod-menu-save-hud-profile'),
  loadHudProfile: (id) => ipcRenderer.invoke('mod-menu-load-hud-profile', { id }),
  toggleRecording: () => ipcRenderer.invoke('recording-write-command', { action: 'toggle', source: 'overlay' }),
  getRecordingState: () => ipcRenderer.invoke('recording-get-state'),
  onState: (callback) => {
    const listener = (_event, state) => callback(state);
    ipcRenderer.on('mod-menu-state', listener);
    return () => ipcRenderer.removeListener('mod-menu-state', listener);
  },
});

contextBridge.exposeInMainWorld('xclientHud', {
  requestHud: () => ipcRenderer.invoke('mod-menu-request-hud'),
  setArmorPos: (x, y) => ipcRenderer.invoke('mod-menu-set-armor-pos', { x, y }),
  setKeystrokesPos: (x, y) => ipcRenderer.invoke('mod-menu-set-keystrokes-pos', { x, y }),
  setFpsPos: (x, y) => ipcRenderer.invoke('mod-menu-set-fps-pos', { x, y }),
  setTipPos: (id, x, y) => ipcRenderer.invoke('mod-menu-set-tip-pos', { id, x, y }),
  setHudScale: (target, scale) => ipcRenderer.invoke('mod-menu-set-hud-scale', { target, scale }),
  setGlobalHudScale: (scale) => ipcRenderer.invoke('mod-menu-set-global-hud-scale', { scale }),
  setHudOpacity: (target, opacity) =>
    ipcRenderer.invoke('mod-menu-set-hud-opacity', { target, opacity }),
  setCrosshairPrefs: (prefs) => ipcRenderer.invoke('mod-menu-set-crosshair', { prefs }),
  finishArmorAdjust: () => ipcRenderer.invoke('mod-menu-armor-adjust-done'),
  finishAdjust: () => ipcRenderer.invoke('mod-menu-armor-adjust-done'),
  selectAdjustTarget: (target) => ipcRenderer.invoke('mod-menu-hud-select', { target }),
  onHud: (callback) => {
    const listener = (_event, state) => callback(state);
    ipcRenderer.on('mod-menu-hud', listener);
    return () => ipcRenderer.removeListener('mod-menu-hud', listener);
  },
});
