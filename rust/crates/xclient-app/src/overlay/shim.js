// Stands in for electron/overlayPreload.cjs: the same window.xclientOverlay / window.xclientHud API,
// over WebView2's postMessage. Replies and pushed state come back through __xcResolve / __xcDispatch.
(function () {
  var pend = {}, n = 0, lis = {};
  function invoke(channel, payload) {
    return new Promise(function (resolve) {
      var id = ++n;
      pend[id] = resolve;
      window.ipc.postMessage(JSON.stringify({ rid: id, channel: channel, payload: payload === undefined ? null : payload }));
    });
  }
  window.__xcResolve = function (id, value) { var r = pend[id]; delete pend[id]; if (r) r(value); };
  window.__xcDispatch = function (channel, payload) { (lis[channel] || []).slice().forEach(function (f) { try { f(payload); } catch (e) {} }); };
  function on(channel, cb) {
    (lis[channel] = lis[channel] || []).push(cb);
    return function () { lis[channel] = (lis[channel] || []).filter(function (f) { return f !== cb; }); };
  }
  window.xclientOverlay = {
    requestState: function () { return invoke('mod-menu-request-state'); },
    hide: function () { return invoke('mod-menu-hide'); },
    toggleLive: function (id, enabled) { return invoke('mod-menu-toggle-live', { id: id, enabled: enabled }); },
    toggleMod: function (id, enabled) { return invoke('mod-menu-toggle-mod', { id: id, enabled: enabled }); },
    addAddon: function (id) { return invoke('mod-menu-add-addon', { id: id }); },
    beginRebind: function () { return invoke('mod-menu-begin-rebind'); },
    cancelRebind: function () { return invoke('mod-menu-cancel-rebind'); },
    applyRebind: function (payload) { return invoke('mod-menu-apply-rebind', payload || {}); },
    armorAdjust: function () { return invoke('mod-menu-armor-adjust'); },
    hudAdjust: function (target) { return invoke('mod-menu-hud-adjust', { target: target }); },
    setFont: function (id) { return invoke('mod-menu-set-font', { id: id }); },
    listShaders: function () { return invoke('mod-menu-shaders'); },
    setShader: function (name) { return invoke('mod-menu-set-shader', { name: name }); },
    openShaderOptions: function () { return invoke('mod-menu-shader-options'); },
    saveHudProfile: function () { return invoke('mod-menu-save-hud-profile'); },
    loadHudProfile: function (id) { return invoke('mod-menu-load-hud-profile', { id: id }); },
    toggleRecording: function () { return invoke('recording-write-command', { action: 'toggle', source: 'overlay' }); },
    getRecordingState: function () { return invoke('recording-get-state'); },
    onState: function (cb) { return on('mod-menu-state', cb); }
  };
  window.xclientHud = {
    requestHud: function () { return invoke('mod-menu-request-hud'); },
    setArmorPos: function (x, y) { return invoke('mod-menu-set-armor-pos', { x: x, y: y }); },
    setKeystrokesPos: function (x, y) { return invoke('mod-menu-set-keystrokes-pos', { x: x, y: y }); },
    setFpsPos: function (x, y) { return invoke('mod-menu-set-fps-pos', { x: x, y: y }); },
    setTipPos: function (id, x, y) { return invoke('mod-menu-set-tip-pos', { id: id, x: x, y: y }); },
    setHudScale: function (target, scale) { return invoke('mod-menu-set-hud-scale', { target: target, scale: scale }); },
    setGlobalHudScale: function (scale) { return invoke('mod-menu-set-global-hud-scale', { scale: scale }); },
    setHudOpacity: function (target, opacity) { return invoke('mod-menu-set-hud-opacity', { target: target, opacity: opacity }); },
    setCrosshairPrefs: function (prefs) { return invoke('mod-menu-set-crosshair', { prefs: prefs }); },
    finishArmorAdjust: function () { return invoke('mod-menu-armor-adjust-done'); },
    finishAdjust: function () { return invoke('mod-menu-armor-adjust-done'); },
    selectAdjustTarget: function (target) { return invoke('mod-menu-hud-select', { target: target }); },
    onHud: function (cb) { return on('mod-menu-hud', cb); }
  };
})();
