const { contextBridge, ipcRenderer } = require('electron');

/** In-game (mod) mode: where the page sits inside the game window. Null in window mode. */
let origin = null;
ipcRenderer.on('video-ov-origin', (_event, o) => {
  origin = o && Number.isFinite(o.x) && Number.isFinite(o.y) ? { x: o.x, y: o.y } : null;
});

contextBridge.exposeInMainWorld('xvideo', {
  /** The player's top-left "on screen" (same space as pointer screenX/screenY). */
  origin: () => origin || { x: window.screenX, y: window.screenY },
  /** Let the cursor interact with the player (true) or click straight through it (false). */
  setInteractive: (on) => ipcRenderer.send('video-ov-interactive', Boolean(on)),
  /** Move / resize the window; main clamps it to the screen. */
  setBounds: (bounds) => ipcRenderer.send('video-ov-bounds', bounds),
  /** Typing a new URL needs keyboard focus, which the overlay normally never takes. */
  setTyping: (on) => ipcRenderer.send('video-ov-typing', Boolean(on)),
  /** Slide off the nearest screen edge, then close. */
  dismiss: () => ipcRenderer.send('video-ov-dismiss'),
  onLoad: (callback) => {
    const listener = (_event, payload) => callback(payload);
    ipcRenderer.on('video-ov-load', listener);
    return () => ipcRenderer.removeListener('video-ov-load', listener);
  },
  /** The cursor left the player (or the game grabbed it) without a mouseleave reaching us. */
  onLeave: (callback) => {
    const listener = () => callback();
    ipcRenderer.on('video-ov-leave', listener);
    return () => ipcRenderer.removeListener('video-ov-leave', listener);
  },
  onSliding: (callback) => {
    const listener = () => callback();
    ipcRenderer.on('video-ov-sliding', listener);
    return () => ipcRenderer.removeListener('video-ov-sliding', listener);
  },
});
