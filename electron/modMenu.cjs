const path = require('path');
const fs = require('fs');
const { BrowserWindow, globalShortcut, ipcMain, screen } = require('electron');
const { getForegroundPid, queryGameFocus } = require('./winFocus.cjs');
const psHost = require('./psHost.cjs');
const { focusAndSendEscape, getMainWindowBounds } = require('./winInput.cjs');
const { startFpsProbe, stopFpsProbe, getLastFps } = require('./fpsProbe.cjs');
const {
  syncOverlayLocks,
  writeSessionBridge,
  readArmorBridge,
  readFpsBridge,
  fabricHudSupported,
} = require('./hudBridgeInject.cjs');
const { loadAppearance, accentCssSnippet } = require('./appearance.cjs');

/** Features controlled by mod menu; rendered in-game by Fabric xclient-hud (not Electron overlay). */
const OVERLAY_FEATURE_IDS = new Set([
  'fps',
  'armor',
  'coords',
  'keystrokes',
  'compass',
  'ping',
  'potions',
  'crosshair',
  'direction',
  'clock',
  'session',
  'memory',
  'waypoints',
]);
/** Tip-style chips (position prefs still stored for Fabric). Crosshair is centered separately. */
const TIP_FEATURE_IDS = ['coords', 'ping', 'potions', 'direction', 'clock', 'session', 'memory'];
/** Widgets that support Adjust (drag). */
const ADJUSTABLE_IDS = new Set(['fps', 'armor', 'keystrokes', 'compass', 'crosshair', 'waypoints', ...TIP_FEATURE_IDS]);
/** Per-module size + background opacity (Fabric reads these from mod-menu.json). */
const SCALE_OPACITY_IDS = new Set([
  'fps',
  'armor',
  'keystrokes',
  'compass',
  'coords',
  'ping',
  'potions',
  'direction',
  'clock',
  'session',
  'memory',
]);
/** Instant live toggles only: mod menu never lists restart-required jar mods. */
const LIVE_FEATURES = [
  {
    id: 'fps',
    title: 'Show FPS HUD',
    description: 'In-game Fabric FPS counter. Works instantly.',
    category: 'hud',
  },
  {
    id: 'armor',
    title: 'Show Armor HUD',
    description: 'Equipped armor + durability in-game. Works instantly.',
    category: 'hud',
  },
  {
    id: 'keystrokes',
    title: 'Show Keystrokes',
    description: 'In-game WASD + L/R CPS HUD. Works instantly.',
    category: 'hud',
  },
  {
    id: 'compass',
    title: 'Show Compass',
    description: 'Horizontal compass bar from player yaw. Works instantly.',
    category: 'hud',
  },
  {
    id: 'clock',
    title: 'Show Clock',
    description: 'Local time on the in-game HUD (and launcher strip). Works instantly.',
    category: 'hud',
  },
  {
    id: 'session',
    title: 'Show Session timer',
    description: 'Elapsed play session on the in-game HUD (and launcher strip). Works instantly.',
    category: 'hud',
  },
  {
    id: 'coords',
    title: 'Show Coords',
    description: 'Live XYZ on the in-game HUD. Works instantly.',
    category: 'hud',
  },
  {
    id: 'ping',
    title: 'Show Ping',
    description: 'Server latency on the in-game HUD. Works instantly.',
    category: 'hud',
  },
  {
    id: 'potions',
    title: 'Show Potions',
    description: 'Active effects on the in-game HUD. Works instantly.',
    category: 'hud',
  },
  {
    id: 'crosshair',
    title: 'Show Crosshair',
    description: 'Custom crosshair replacing vanilla (Fabric). Works instantly.',
    category: 'hud',
  },
  {
    id: 'direction',
    title: 'Show Direction',
    description: 'Facing / yaw on the in-game HUD. Works instantly.',
    category: 'hud',
  },
  {
    id: 'waypoints',
    title: 'Show Waypoints',
    description: 'World markers + quick-add hotkey (Fabric). Works instantly.',
    category: 'server',
  },
  {
    id: 'death_waypoints',
    title: 'Death waypoint',
    description: 'Auto-mark death locations (Fabric). Works instantly.',
    category: 'server',
    isNew: true,
  },
  {
    id: 'chat_keys',
    title: 'Chat key sounds',
    description: 'KeyEcho Creamy Thock when typing in chat. Works instantly.',
    category: 'hud',
  },
  {
    id: 'fullbright',
    title: 'Fullbright',
    description: 'Brighter + more colorful world. Adjustable strength.',
    category: 'visuals',
  },
  {
    id: 'slow_swing',
    title: 'Slow Swing',
    description: 'Slower arm / mining swing. 1 = super slow, 10 = default, 20 = faster.',
    category: 'visuals',
  },
  {
    id: 'viewmodel',
    title: 'View Model',
    description: 'Move, turn and scale your hands, and change swing and eating animations. Set it up in the in-game Right Shift menu.',
    category: 'visuals',
    isNew: true,
  },
  {
    id: 'motionBlur',
    title: 'Motion Blur',
    description: 'Smooth trail when you look or move.',
    category: 'visuals',
  },
  {
    id: 'toggle_sprint',
    title: 'Toggle Sprint',
    description: 'Tap sprint once and it stays on while you move forward.',
    category: 'visuals',
  },
  {
    id: 'hide_health',
    title: 'Hide health',
    description: 'Hide the vanilla hearts bar. Visual only.',
    category: 'visuals',
  },
  {
    id: 'hide_hunger',
    title: 'Hide hunger',
    description: 'Hide the vanilla hunger bar. Visual only.',
    category: 'visuals',
  },
  {
    id: 'always_day',
    title: 'Always day',
    description: 'Keep the sky at noon. Visual only, server time stays the same.',
    category: 'visuals',
  },
  {
    id: 'always_night',
    title: 'Always night',
    description: 'Keep the sky at midnight. Visual only, server time stays the same.',
    category: 'visuals',
  },
  {
    id: 'crystal',
    title: 'Crystal cage',
    description: 'White end-crystal cage, tint, bubble pop, and deeper respawn-anchor sounds.',
    category: 'visuals',
    isNew: true,
  },
  {
    id: 'memory',
    title: 'Show Memory',
    description: 'Used Java memory on the in-game HUD. Works instantly.',
    category: 'hud',
  },
  {
    id: 'inventory_logo',
    title: 'Inventory watermark',
    description: 'The X Client logo in the corner when your inventory is open. Works instantly.',
    category: 'visuals',
  },
  {
    id: 'media_player',
    title: 'Media Player',
    description: 'Play YouTube or video links in a HUD over the game (Right Shift → Media Player). Works instantly.',
    category: 'hud',
    isNew: true,
  },
  {
    id: 'crystal_optimizer',
    title: 'Crystal Optimizer',
    description: 'X Client\'s own crystal optimizer: crystals vanish the instant you break them (Right Shift → PvP).',
    category: 'visuals',
    isNew: true,
  },
  {
    id: 'glass_mode',
    title: 'Glass Mode',
    description: 'Frosted glass HUDs, like the new iPhone icons (Right Shift → HUD).',
    category: 'visuals',
    isNew: true,
  },
  {
    id: 'anchor_optimizer',
    title: 'Anchor Optimizer',
    description: 'X Client\'s own anchor optimizer: charged anchors clear the instant you blow them up (Right Shift → PvP).',
    category: 'visuals',
    isNew: true,
  },
];
const CROSSHAIR_STYLES = new Set(['cross', 'dot', 'circle', 'crossdot', 'box', 'arrow', 'tshape', 'xcross']);
const DEFAULT_CROSSHAIR = {
  style: 'cross',
  color: 'accent',
  size: 16,
  gap: 4,
  thickness: 2,
  outline: true,
  dot: false,
  showInF5: true,
  dynamic: true,
};

const BOOLEAN_LIVE_KEYS = [
  'fps',
  'armor',
  'keystrokes',
  'compass',
  'clock',
  'session',
  'coords',
  'ping',
  'potions',
  'crosshair',
  'direction',
  'waypoints',
  'death_waypoints',
  'chat_keys',
  'fullbright',
  'slow_swing',
  'viewmodel',
  'motionBlur',
  'toggle_sprint',
  'hide_health',
  'hide_hunger',
  'always_day',
  'always_night',
  'crystal',
  'memory',
  'inventory_logo',
  'media_player',
  'crystal_optimizer',
  'anchor_optimizer',
  'glass_mode',
];

/** Live-only quick list (kept for IPC compatibility). No jar / Modrinth restart mods. */
const QUICK_ADDONS = LIVE_FEATURES.filter((f) => OVERLAY_FEATURE_IDS.has(f.id) || f.id === 'clock' || f.id === 'session').map(
  (f) => ({
    id: `live:${f.id}`,
    live: true,
    liveId: f.id,
    title: f.title.replace(/^Show\s+/i, '').replace(/\s+HUD$/i, ''),
    description: 'Works instantly.',
  }),
);

const DEFAULT_MENU_KEYCODE = 54; // UiohookKey.ShiftRight
/** Hotkey debounce: hotkeyDown already blocks key-repeat; keep this tiny. */
const HOTKEY_DEBOUNCE_MS = 25;

let appRef = null;
let menuWin = null;
let hudWin = null;
let registered = false;
let handlersBound = false;
let uiohookStarted = false;
/** uIOhook keeps its listeners across stop/start: attach them once, or every later launch doubles each key and click. */
let uiohookListenersBound = false;
let hotkeyDown = false;
let lastToggleAt = 0;
let rebinding = false;
/** @type {null | string} */
let adjustingTarget = null;
/** True when xclient-hud is injected for this session (Minecraft 26.2 Fabric/Quilt). */
let fabricHudActive = false;
let launchMcVersion = '';
let launchLoader = '';
/**
 * Last display bounds known to host the Minecraft game window.
 * HUD must stay pinned here, never jump to the cursor/monitor the user clicks.
 * @type {{ x: number, y: number, width: number, height: number } | null}
 */
let cachedGameDisplayBounds = null;
/** @type {string} */
let cachedGameDisplayKey = '';
/**
 * True only after we successfully focused the game and sent Escape on open.
 * On close we send Escape once to resume. Limitation: Escape toggles pause:
 * if the game was already paused / in a GUI, open/close can land on the wrong
 * screen; user may need one manual Esc. We avoid stuck-wrong-state when focus fails.
 */
let pausedByModMenu = false;
let pauseInFlight = false;
/** @type {string} */
let lastHudBoundsKey = '';
let hudBoundsSyncInFlight = false;
/** @type {ReturnType<typeof setInterval> | null} */
let keystrokesTimer = null;
/** @type {ReturnType<typeof setInterval> | null} */
let bridgePollTimer = null;
const heldKeys = { w: false, a: false, s: false, d: false };
/** @type {number[]} */
let leftClicks = [];
/** @type {number[]} */
let rightClicks = [];

/** @type {{ mods: any[], gameRunning: boolean }} */
let snapshot = { mods: [], gameRunning: false };

/** @type {null | typeof import('uiohook-napi')} */
let uiohookMod = null;
try {
  uiohookMod = require('uiohook-napi');
} catch (err) {
  console.error(
    '[mod-menu] Failed to load uiohook-napi (hotkey unavailable):',
    err && err.message ? err.message : err,
  );
}

const DEFAULT_KEYSTROKES_OPACITY = 0.62;
const DEFAULT_ARMOR_OPACITY = 0.35;
const DEFAULT_FPS_OPACITY = 0.9;
const DEFAULT_COMPASS_OPACITY = 0.45;
const DEFAULT_TIP_OPACITY = 0.72;
const DEFAULT_HUD_SCALE = 1;

const DEFAULT_OPACITY_BY_ID = {
  fps: DEFAULT_FPS_OPACITY,
  armor: DEFAULT_ARMOR_OPACITY,
  keystrokes: DEFAULT_KEYSTROKES_OPACITY,
  compass: DEFAULT_COMPASS_OPACITY,
  coords: DEFAULT_TIP_OPACITY,
  ping: DEFAULT_TIP_OPACITY,
  potions: DEFAULT_TIP_OPACITY,
  direction: DEFAULT_TIP_OPACITY,
  clock: DEFAULT_TIP_OPACITY,
  session: DEFAULT_TIP_OPACITY,
};

const DEFAULT_TIP_LAYOUT = {
  coords: { x: 16, y: -1 },
  ping: { x: 16, y: -1 },
  potions: { x: -1, y: 8 },
  direction: { x: -1, y: 88 },
  clock: { x: -1, y: 16 },
  session: { x: -1, y: 52 },
  memory: { x: -1, y: 124 },
};

const liveState = {
  fps: false,
  armor: false,
  keystrokes: false,
  compass: false,
  clock: false,
  session: false,
  coords: false,
  ping: false,
  potions: false,
  crosshair: false,
  direction: false,
  waypoints: false,
  death_waypoints: false,
  // Off until the player turns them on: X Client doesn't change how the game sounds or looks.
  chat_keys: false,
  fullbright: false,
  fullbrightStrength: 10,
  slow_swing: false,
  viewmodel: false,
  slowSwingSpeed: 10,
  motionBlur: false,
  motionBlurStrength: 5,
  toggle_sprint: false,
  hide_health: false,
  hide_hunger: false,
  always_day: false,
  always_night: false,
  crystal: false,
  inventory_logo: true,
  media_player: true,
  crystalColor: '#ffffff',
  crystalSound: 'bubble',
  crystalSoundFile: '',
  memory: false,
  sessionStart: Date.now(),
  hudProfiles: [{ id: 'main', name: 'Main' }],
  activeHudProfileId: 'main',
  gameFontId: 'minecraft',
  menuKeycode: DEFAULT_MENU_KEYCODE,
  armorX: -1,
  armorY: -1,
  keystrokesX: 24,
  keystrokesY: -1,
  fpsX: 16,
  fpsY: 16,
  compassX: -1,
  compassY: 8,
  hudScale: DEFAULT_HUD_SCALE,
  hudBgOpacity: null,
  armorScale: 1,
  keystrokesScale: 1,
  fpsScale: 1,
  compassScale: 1,
  coordsScale: 1,
  pingScale: 1,
  potionsScale: 1,
  directionScale: 1,
  clockScale: 1,
  sessionScale: 1,
  memoryScale: 1,
  armorOpacity: DEFAULT_ARMOR_OPACITY,
  keystrokesOpacity: DEFAULT_KEYSTROKES_OPACITY,
  fpsOpacity: DEFAULT_FPS_OPACITY,
  compassOpacity: DEFAULT_COMPASS_OPACITY,
  coordsOpacity: DEFAULT_TIP_OPACITY,
  pingOpacity: DEFAULT_TIP_OPACITY,
  potionsOpacity: DEFAULT_TIP_OPACITY,
  directionOpacity: DEFAULT_TIP_OPACITY,
  clockOpacity: DEFAULT_TIP_OPACITY,
  sessionOpacity: DEFAULT_TIP_OPACITY,
  memoryOpacity: DEFAULT_TIP_OPACITY,
  /** @type {Record<string, { x: number, y: number }>} */
  tipPos: { ...DEFAULT_TIP_LAYOUT },
  fpsValue: null,
  armorEquipment: null,
  /** @type {number | null} */
  pingValue: null,
  crosshairPrefs: { ...DEFAULT_CROSSHAIR },
};

/** @type {string | null} */
let connectedServerAddress = null;
/** @type {ReturnType<typeof setInterval> | null} */
let pingTimer = null;
function clamp(n, lo, hi) {
  return Math.min(hi, Math.max(lo, n));
}

function clampScale(v) {
  return clamp(Number(v) || 1, 0.5, 2);
}

function clampOpacity(v, fallback = 1) {
  const n = Number(v);
  if (!Number.isFinite(n)) return fallback;
  return clamp(n, 0, 1);
}

function defaultOpacityFor(id) {
  return DEFAULT_OPACITY_BY_ID[id] ?? DEFAULT_TIP_OPACITY;
}

let lastToast = '';
let gameRunning = false;
let gameFocused = false;
/** @type {ReturnType<typeof setInterval> | null} */
let focusWatchTimer = null;
let focusCheckInFlight = false;
/** @type {number[]} */
let cachedRelatedPids = [];
let relatedPidsFetchedAt = 0;
// The game's process tree rarely changes; the CIM walk behind it is the costly part.
const RELATED_PIDS_TTL_MS = 10000;

function overlayDir() {
  return path.join(__dirname, 'overlay');
}

function settingsPath() {
  return path.join(appRef.getPath('appData'), '.xclient', 'mod-menu.json');
}

/** A number, keeping a real 0 (`Number(v) || d` turned 0 back into the default). */
function num(v, d) {
  const n = Number(v);
  return v === null || v === undefined || v === '' || !Number.isFinite(n) ? d : n;
}

function clampCrosshairSize(v) {
  return clamp(Math.round(num(v, DEFAULT_CROSSHAIR.size)), 0, 48);
}

function clampCrosshairGap(v) {
  return clamp(Math.round(num(v, DEFAULT_CROSSHAIR.gap)), 0, 24);
}

function clampCrosshairThickness(v) {
  return clamp(Math.round(num(v, DEFAULT_CROSSHAIR.thickness)), 0, 8);
}

function normalizeCrosshairPrefs(raw = {}) {
  const style = CROSSHAIR_STYLES.has(String(raw.style || ''))
    ? String(raw.style)
    : DEFAULT_CROSSHAIR.style;
  let color = DEFAULT_CROSSHAIR.color;
  if (typeof raw.color === 'string') {
    const c = raw.color.trim().toLowerCase();
    if (c === 'accent') color = 'accent';
    else if (/^#[0-9a-f]{6}$/.test(c)) color = c;
    else if (/^#[0-9a-f]{3}$/.test(c)) {
      color = `#${c[1]}${c[1]}${c[2]}${c[2]}${c[3]}${c[3]}`;
    }
  }
  return {
    style,
    color,
    size: clampCrosshairSize(raw.size),
    gap: clampCrosshairGap(raw.gap),
    thickness: clampCrosshairThickness(raw.thickness),
    outline: raw.outline !== false,
    dot: raw.dot === true,
    showInF5: raw.showInF5 !== false,
    dynamic: raw.dynamic !== false,
  };
}

function normalizeCrystalColor(raw) {
  const c = String(raw || '').trim().toLowerCase();
  if (/^#[0-9a-f]{6}$/.test(c)) return c;
  if (/^#[0-9a-f]{3}$/.test(c)) return `#${c[1]}${c[1]}${c[2]}${c[2]}${c[3]}${c[3]}`;
  return '#ffffff';
}

function applyCrystalPrefsFrom(raw) {
  if (!raw || typeof raw !== 'object') return false;
  let changed = false;
  if (typeof raw.crystalColor === 'string') {
    const next = normalizeCrystalColor(raw.crystalColor);
    if (liveState.crystalColor !== next) {
      liveState.crystalColor = next;
      changed = true;
    }
  }
  if (typeof raw.crystalSound === 'string') {
    const m = raw.crystalSound.trim().toLowerCase();
    const next = m === 'vanilla' || m === 'custom' || m === 'bubble' ? m : 'bubble';
    if (liveState.crystalSound !== next) {
      liveState.crystalSound = next;
      changed = true;
    }
  }
  if (typeof raw.crystalSoundFile === 'string' && liveState.crystalSoundFile !== raw.crystalSoundFile) {
    liveState.crystalSoundFile = raw.crystalSoundFile;
    changed = true;
  }
  return changed;
}

/** @type {{ key: string, raw: any } | null} */
let settingsCache = null;

/**
 * mod-menu.json parsed, re-read only when its mtime/size change. The 300ms bridge
 * poll used to read + parse it up to three times per tick. Callers must not mutate it.
 */
function readSettingsCached() {
  const file = settingsPath();
  const st = fs.statSync(file);
  const key = `${st.mtimeMs}:${st.size}`;
  if (!settingsCache || settingsCache.key !== key) {
    settingsCache = { key, raw: JSON.parse(fs.readFileSync(file, 'utf8')) };
  }
  return settingsCache.raw;
}

function loadLivePrefs() {
  try {
    const file = settingsPath();
    if (!fs.existsSync(file)) return;
    const raw = JSON.parse(fs.readFileSync(file, 'utf8'));
    // One time: older builds turned chat key sounds and the crystal cage on for everyone.
    // Switch them off so the game plays like vanilla until the player picks them.
    if (raw.vanillaDefaults !== 1) {
      raw.chat_keys = false;
      raw.crystal = false;
      raw.vanillaDefaults = 1;
      try {
        fs.writeFileSync(file, JSON.stringify(raw, null, 2), 'utf8');
      } catch {
        /* ignore */
      }
    }
    for (const key of BOOLEAN_LIVE_KEYS) {
      if (typeof raw[key] === 'boolean') liveState[key] = raw[key];
    }
    if (typeof raw.menuKeycode === 'number' && raw.menuKeycode > 0) {
      liveState.menuKeycode = raw.menuKeycode;
    }
    if (typeof raw.armorX === 'number') liveState.armorX = raw.armorX;
    if (typeof raw.armorY === 'number') liveState.armorY = raw.armorY;
    if (typeof raw.keystrokesX === 'number') liveState.keystrokesX = raw.keystrokesX;
    if (typeof raw.keystrokesY === 'number') liveState.keystrokesY = raw.keystrokesY;
    if (typeof raw.fpsX === 'number') liveState.fpsX = raw.fpsX;
    if (typeof raw.fpsY === 'number') liveState.fpsY = raw.fpsY;
    if (typeof raw.compassX === 'number') liveState.compassX = raw.compassX;
    if (typeof raw.compassY === 'number') liveState.compassY = raw.compassY;
    if (typeof raw.hudScale === 'number') liveState.hudScale = clampScale(raw.hudScale);
    if (typeof raw.hudBgOpacity === 'number') {
      liveState.hudBgOpacity = clampOpacity(raw.hudBgOpacity, DEFAULT_TIP_OPACITY);
    }
    for (const id of SCALE_OPACITY_IDS) {
      const sk = `${id}Scale`;
      const ok = `${id}Opacity`;
      if (typeof raw[sk] === 'number') liveState[sk] = clampScale(raw[sk]);
      if (typeof raw[ok] === 'number') liveState[ok] = clampOpacity(raw[ok], defaultOpacityFor(id));
    }
    if (raw.tipPos && typeof raw.tipPos === 'object') {
      for (const id of TIP_FEATURE_IDS) {
        const p = raw.tipPos[id];
        if (p && typeof p.x === 'number' && typeof p.y === 'number') {
          liveState.tipPos[id] = { x: Math.round(p.x), y: Math.round(p.y) };
        }
      }
    }
    // Legacy single coords coordsX/Y if present
    if (typeof raw.coordsX === 'number' && typeof raw.coordsY === 'number') {
      liveState.tipPos.coords = { x: Math.round(raw.coordsX), y: Math.round(raw.coordsY) };
    }
    // Legacy tipPos.crosshair ignored: crosshair is centered
    if (raw.crosshairPrefs && typeof raw.crosshairPrefs === 'object') {
      liveState.crosshairPrefs = normalizeCrosshairPrefs(raw.crosshairPrefs);
    } else if (raw.crosshair && typeof raw.crosshair === 'object') {
      liveState.crosshairPrefs = normalizeCrosshairPrefs(raw.crosshair);
    }
    if (Array.isArray(raw.hudProfiles) && raw.hudProfiles.length) {
      liveState.hudProfiles = raw.hudProfiles
        .filter((p) => p && typeof p.id === 'string' && typeof p.name === 'string')
        .map((p) => ({
          id: p.id,
          name: String(p.name).slice(0, 32),
          toggles: p.toggles && typeof p.toggles === 'object' ? p.toggles : null,
        }));
      if (!liveState.hudProfiles.length) liveState.hudProfiles = [{ id: 'main', name: 'Main' }];
    }
    if (typeof raw.activeHudProfileId === 'string') {
      liveState.activeHudProfileId = raw.activeHudProfileId;
    }
    if (typeof raw.gameFontId === 'string') liveState.gameFontId = raw.gameFontId;
    if (typeof raw.motionBlur === 'boolean') liveState.motionBlur = raw.motionBlur;
    if (typeof raw.motionBlurStrength === 'number') {
      liveState.motionBlurStrength = clamp(Math.round(raw.motionBlurStrength), 1, 10);
    }
    if (typeof raw.slowSwingSpeed === 'number') {
      liveState.slowSwingSpeed = clamp(Math.round(raw.slowSwingSpeed), 1, 20);
    }
    if (typeof raw.fullbrightStrength === 'number') {
      liveState.fullbrightStrength = clamp(Math.round(raw.fullbrightStrength), 1, 20);
    }
    applyCrystalPrefsFrom(raw);
  } catch {
    /* ignore */
  }
}

function mergeFabricLayoutFromDisk(fromRaw) {
  try {
    const raw = fromRaw || readSettingsCached();
    if (!raw || typeof raw !== 'object') return;
    if (typeof raw.armorX === 'number') liveState.armorX = raw.armorX;
    if (typeof raw.armorY === 'number') liveState.armorY = raw.armorY;
    if (typeof raw.fpsX === 'number') liveState.fpsX = raw.fpsX;
    if (typeof raw.fpsY === 'number') liveState.fpsY = raw.fpsY;
    if (typeof raw.keystrokesX === 'number') liveState.keystrokesX = raw.keystrokesX;
    if (typeof raw.keystrokesY === 'number') liveState.keystrokesY = raw.keystrokesY;
    if (typeof raw.compassX === 'number') liveState.compassX = raw.compassX;
    if (typeof raw.compassY === 'number') liveState.compassY = raw.compassY;
    if (typeof raw.hudScale === 'number') liveState.hudScale = clampScale(raw.hudScale);
    for (const id of SCALE_OPACITY_IDS) {
      const sk = `${id}Scale`;
      const ok = `${id}Opacity`;
      if (typeof raw[sk] === 'number') liveState[sk] = clampScale(raw[sk]);
      if (typeof raw[ok] === 'number') liveState[ok] = clampOpacity(raw[ok], defaultOpacityFor(id));
    }
    if (raw.tipPos && typeof raw.tipPos === 'object') {
      for (const id of TIP_FEATURE_IDS) {
        const p = raw.tipPos[id];
        if (p && typeof p.x === 'number' && typeof p.y === 'number') {
          liveState.tipPos[id] = { x: Math.round(p.x), y: Math.round(p.y) };
        }
      }
    }
  } catch {
    /* ignore */
  }
}

/**
 * While Minecraft is running, Fabric owns toggles + crosshairPrefs writes.
 * Pull them into liveState so Electron saveLivePrefs cannot clobber them.
 * @returns {boolean} true if any live flag/pref changed
 */
function mergeFabricTogglesFromDisk(fromRaw) {
  let changed = false;
  try {
    const raw = fromRaw || readSettingsCached();
    if (!raw || typeof raw !== 'object') return false;
    for (const key of BOOLEAN_LIVE_KEYS) {
      if (typeof raw[key] === 'boolean' && liveState[key] !== raw[key]) {
        liveState[key] = raw[key];
        changed = true;
      }
    }
    if (typeof raw.motionBlur === 'boolean' && liveState.motionBlur !== raw.motionBlur) {
      liveState.motionBlur = raw.motionBlur;
      changed = true;
    }
    if (typeof raw.motionBlurStrength === 'number') {
      const next = clamp(Math.round(raw.motionBlurStrength), 1, 10);
      if (liveState.motionBlurStrength !== next) {
        liveState.motionBlurStrength = next;
        changed = true;
      }
    }
    if (typeof raw.slowSwingSpeed === 'number') {
      const next = clamp(Math.round(raw.slowSwingSpeed), 1, 20);
      if (liveState.slowSwingSpeed !== next) {
        liveState.slowSwingSpeed = next;
        changed = true;
      }
    }
    if (typeof raw.fullbrightStrength === 'number') {
      const next = clamp(Math.round(raw.fullbrightStrength), 1, 20);
      if (liveState.fullbrightStrength !== next) {
        liveState.fullbrightStrength = next;
        changed = true;
      }
    }
    if (raw.crosshairPrefs && typeof raw.crosshairPrefs === 'object') {
      const next = normalizeCrosshairPrefs(raw.crosshairPrefs);
      if (JSON.stringify(next) !== JSON.stringify(liveState.crosshairPrefs)) {
        liveState.crosshairPrefs = next;
        changed = true;
      }
    }
    // Don't clobber an in-progress Electron rebind (or a key we just wrote).
    if (
      !rebinding &&
      typeof raw.menuKeycode === 'number' &&
      raw.menuKeycode > 0 &&
      liveState.menuKeycode !== raw.menuKeycode
    ) {
      liveState.menuKeycode = raw.menuKeycode;
      changed = true;
    }
    if (applyCrystalPrefsFrom(raw)) changed = true;
  } catch {
    /* ignore */
  }
  return changed;
}

function saveLivePrefs(extra = {}) {
  try {
    fs.mkdirSync(path.dirname(settingsPath()), { recursive: true });
    let existing = {};
    try {
      if (fs.existsSync(settingsPath())) {
        const parsed = JSON.parse(fs.readFileSync(settingsPath(), 'utf8'));
        if (parsed && typeof parsed === 'object') existing = parsed;
      }
    } catch {
      existing = {};
    }
    applyCrystalPrefsFrom(existing);
    // While Fabric owns Adjust / in-game menu, pull its latest disk writes first.
    if (adjustingTarget) {
      mergeFabricLayoutFromDisk();
    }
    if (gameRunning && !extra.__electronOwned) {
      mergeFabricTogglesFromDisk(existing);
      mergeFabricLayoutFromDisk(existing);
    } else if (gameRunning && typeof existing.hudScale === 'number') {
      // Electron-owned saves (toggles, font, profiles) still must not snap back a HUD scale
      // the in-game menu just wrote; the fresh read has Fabric's latest value.
      liveState.hudScale = clampScale(existing.hudScale);
    }
    if (typeof extra.hudScale === 'number') {
      liveState.hudScale = clampScale(extra.hudScale);
    }
    const owned = extra && typeof extra === 'object' ? { ...extra } : {};
    delete owned.__electronOwned;
    delete owned.hudScale;
    const data = {
      ...existing,
      fps: liveState.fps,
      armor: liveState.armor,
      keystrokes: liveState.keystrokes,
      compass: liveState.compass,
      clock: liveState.clock,
      session: liveState.session,
      coords: liveState.coords,
      ping: liveState.ping,
      potions: liveState.potions,
      crosshair: liveState.crosshair,
      direction: liveState.direction,
      waypoints: liveState.waypoints,
      death_waypoints: liveState.death_waypoints,
      chat_keys: liveState.chat_keys,
      fullbright: Boolean(liveState.fullbright),
      fullbrightStrength: clamp(Math.round(liveState.fullbrightStrength || 10), 1, 20),
      slow_swing: Boolean(liveState.slow_swing),
      viewmodel: Boolean(liveState.viewmodel),
      slowSwingSpeed: clamp(Math.round(liveState.slowSwingSpeed || 10), 1, 20),
      motionBlur: Boolean(liveState.motionBlur),
      motionBlurStrength: clamp(Math.round(liveState.motionBlurStrength || 5), 1, 10),
      toggle_sprint: Boolean(liveState.toggle_sprint),
      hide_health: Boolean(liveState.hide_health),
      hide_hunger: Boolean(liveState.hide_hunger),
      always_day: Boolean(liveState.always_day),
      always_night: Boolean(liveState.always_night),
      crystal: Boolean(liveState.crystal),
      memory: Boolean(liveState.memory),
      inventory_logo: liveState.inventory_logo !== false,
      media_player: liveState.media_player !== false,
      crystalColor: liveState.crystalColor || '#ffffff',
      crystalSound: liveState.crystalSound || 'bubble',
      crystalSoundFile: liveState.crystalSoundFile || '',
      hudProfiles: liveState.hudProfiles,
      activeHudProfileId: liveState.activeHudProfileId,
      gameFontId: liveState.gameFontId,
      menuKeycode: liveState.menuKeycode,
      armorX: liveState.armorX,
      armorY: liveState.armorY,
      keystrokesX: liveState.keystrokesX,
      keystrokesY: liveState.keystrokesY,
      fpsX: liveState.fpsX,
      fpsY: liveState.fpsY,
      compassX: liveState.compassX,
      compassY: liveState.compassY,
      hudScale: liveState.hudScale,
      // Keep positions of tips only the in-game mod knows about (reach, combo, …).
      tipPos: {
        ...(existing.tipPos && typeof existing.tipPos === 'object' ? existing.tipPos : {}),
        ...liveState.tipPos,
      },
      crosshairPrefs: liveState.crosshairPrefs,
      adjusting: Boolean(adjustingTarget),
      adjustTarget: adjustingTarget || null,
      ...owned,
    };
    if (typeof liveState.hudBgOpacity === 'number') {
      data.hudBgOpacity = liveState.hudBgOpacity;
    }
    // Settings only the in-game mod knows (newer HUD toggles, their positions, menu look):
    // keep them when the launcher saves, instead of silently turning them off.
    if (existing && typeof existing === 'object') {
      for (const [key, value] of Object.entries(existing)) {
        if (data[key] === undefined && key !== '__electronOwned') data[key] = value;
      }
    }
    for (const id of SCALE_OPACITY_IDS) {
      data[`${id}Scale`] = liveState[`${id}Scale`];
      data[`${id}Opacity`] = liveState[`${id}Opacity`];
    }
    fs.writeFileSync(settingsPath(), JSON.stringify(data, null, 2), 'utf8');
    if (appRef) {
      writeSessionBridge(appRef, liveState.sessionStart);
    }
  } catch {
    /* ignore */
  }
}

function refreshOverlayLocks() {
  if (!appRef) return;
  syncOverlayLocks(appRef, { armor: liveState.armor, fps: liveState.fps });
}

function pollHudBridges() {
  if (!appRef || !gameRunning) return;
  let changed = false;

  if (liveState.armor) {
    const armor = readArmorBridge(appRef);
    if (armor && !armor.stale && armor.data) {
      const next = {
        helmet: armor.data.helmet ?? null,
        chestplate: armor.data.chestplate ?? null,
        leggings: armor.data.leggings ?? null,
        boots: armor.data.boots ?? null,
        updatedAt: armor.data.updatedAt || Date.now(),
      };
      const prev = liveState.armorEquipment;
      if (JSON.stringify(prev) !== JSON.stringify(next)) {
        liveState.armorEquipment = next;
        changed = true;
      }
    } else if (armor && armor.stale && liveState.armorEquipment) {
      // Keep last known equipment briefly; clear if stale too long
      if (armor.age > 8000) {
        liveState.armorEquipment = {
          helmet: null,
          chestplate: null,
          leggings: null,
          boots: null,
          updatedAt: Date.now(),
          stale: true,
        };
        changed = true;
      }
    }
  }

  if (liveState.fps && gameFocused) {
    const fpsBridge = readFpsBridge(appRef);
    if (fpsBridge && !fpsBridge.stale && fpsBridge.data && typeof fpsBridge.data.fps === 'number') {
      const next = Math.max(0, Math.round(fpsBridge.data.fps));
      if (liveState.fpsValue !== next) {
        liveState.fpsValue = next;
        changed = true;
      }
    }
  }

  if (changed) pushOverlayHudState();
}

function pollFabricLivePrefs() {
  if (!gameRunning) return;
  const togglesChanged = mergeFabricTogglesFromDisk();
  mergeFabricLayoutFromDisk();
  if (togglesChanged) {
    syncHudVisibility();
    pushOverlayHudState();
    pushMenuState();
    pushLiveHudState();
  }
}

function syncBridgePollTimer() {
  // Always poll while the game runs so Fabric toggle/crosshair writes stay in sync.
  const need = Boolean(gameRunning);
  if (need && !bridgePollTimer) {
    bridgePollTimer = setInterval(() => {
      pollHudBridges();
      pollFabricAdjustFlag();
      pollFabricLivePrefs();
    }, 300);
    pollHudBridges();
    pollFabricAdjustFlag();
    pollFabricLivePrefs();
  } else if (!need && bridgePollTimer) {
    clearInterval(bridgePollTimer);
    bridgePollTimer = null;
  } else if (need && bridgePollTimer) {
    pollFabricAdjustFlag();
    pollFabricLivePrefs();
  }
}

function mainWindows() {
  return BrowserWindow.getAllWindows().filter((w) => {
    if (w === menuWin || w === hudWin || w.isDestroyed()) return false;
    // The video HUD (overlay/video.html) is not the launcher, askRenderer
    // picking it would wait out the 20s timeout.
    try {
      return !/[\\/]overlay[\\/]/.test(decodeURIComponent(w.webContents.getURL()));
    } catch {
      return true;
    }
  });
}

function askRenderer(channel, payload) {
  return new Promise((resolve) => {
    const wins = mainWindows();
    if (!wins.length) {
      resolve({ ok: false, message: 'Launcher UI not ready' });
      return;
    }
    const win = wins[0];
    const reply = `${channel}-reply-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`;
    const timer = setTimeout(() => {
      ipcMain.removeAllListeners(reply);
      resolve({ ok: false, message: 'Timed out' });
    }, 20000);
    ipcMain.once(reply, (_e, result) => {
      clearTimeout(timer);
      resolve(result || { ok: true });
    });
    win.webContents.send(channel, { ...(payload || {}), reply });
  });
}

function keyLabel(keycode) {
  if (!uiohookMod) {
    return keycode === DEFAULT_MENU_KEYCODE ? 'Right Shift' : `Key ${keycode}`;
  }
  const { UiohookKey } = uiohookMod;
  for (const [name, code] of Object.entries(UiohookKey)) {
    if (code === keycode) {
      return name
        .replace(/([a-z])([A-Z])/g, '$1 $2')
        .replace(/^Arrow /, '')
        .replace(/^Ctrl$/, 'Ctrl')
        .replace(/^Shift$/, 'Left Shift')
        .replace(/^Shift Right$/, 'Right Shift')
        .replace(/^Ctrl Right$/, 'Right Ctrl')
        .replace(/^Alt Right$/, 'Right Alt');
    }
  }
  // Friendly aliases
  if (keycode === UiohookKey.ShiftRight) return 'Right Shift';
  if (keycode === UiohookKey.Shift) return 'Left Shift';
  return `Key ${keycode}`;
}

function anyOverlayOn() {
  return [...OVERLAY_FEATURE_IDS].some((id) => liveState[id]);
}

function pruneClicks(list, now) {
  const cutoff = now - 1000;
  while (list.length && list[0] < cutoff) list.shift();
  return list.length;
}

function keystrokesSnapshot() {
  const now = Date.now();
  const active = Boolean(liveState.keystrokes && gameRunning && gameFocused);
  if (!active) {
    return {
      keys: { w: false, a: false, s: false, d: false },
      lcps: 0,
      rcps: 0,
    };
  }
  return {
    keys: { ...heldKeys },
    lcps: pruneClicks(leftClicks, now),
    rcps: pruneClicks(rightClicks, now),
  };
}

function resetKeystrokeInput() {
  heldKeys.w = false;
  heldKeys.a = false;
  heldKeys.s = false;
  heldKeys.d = false;
  leftClicks.length = 0;
  rightClicks.length = 0;
}

function syncKeystrokesTimer() {
  const need = Boolean(liveState.keystrokes && gameRunning);
  if (need && !keystrokesTimer) {
    keystrokesTimer = setInterval(() => {
      // Skip while the HUD is hidden (game unfocused / Fabric HUD owns widgets).
      if (liveState.keystrokes && hudWin && !hudWin.isDestroyed() && hudWin.isVisible()) {
        pushOverlayHudState();
      }
    }, 100);
  } else if (!need && keystrokesTimer) {
    clearInterval(keystrokesTimer);
    keystrokesTimer = null;
  }
}

async function pollPingLatency() {
  // No-op: Fabric xclient-hud owns ping display (player list / vanilla RTT).
  if (liveState.pingValue != null) {
    liveState.pingValue = null;
    pushOverlayHudState();
  }
}

function syncPingTimer() {
  // Ping is read in-game by Fabric xclient-hud (player list / vanilla RTT).
  // Stop the Electron TCP/status sampler so it cannot overwrite overlay state with 0/null.
  if (pingTimer) {
    clearInterval(pingTimer);
    pingTimer = null;
  }
  if (liveState.pingValue != null) {
    liveState.pingValue = null;
  }
}

function setLaunchContext(opts = {}) {
  launchMcVersion = String(opts.mcVersion || '');
  launchLoader = String(opts.loader || '');
  if (typeof opts.fabricHud === 'boolean') {
    fabricHudActive = opts.fabricHud;
  } else {
    fabricHudActive = fabricHudSupported(launchMcVersion, launchLoader);
  }
  if (registered) syncUiohookForLoader();
  try {
    syncHudVisibility();
    pushOverlayHudState();
  } catch {
    /* windows may not exist yet */
  }
}

function setConnectedServer(address) {
  try {
    const { normalizeAddress, saveLastServer } = require('./servers.cjs');
    const ip = normalizeAddress(address);
    // null/undefined from SP launch → '' so we don't ping a stale last-server.
    connectedServerAddress = ip || (address == null ? '' : null);
    if (appRef && ip) saveLastServer(appRef, ip);
  } catch {
    connectedServerAddress =
      typeof address === 'string' && address.trim() ? address.trim() : address == null ? '' : null;
  }
  if (liveState.ping && gameRunning) void pollPingLatency();
}

function applyCrosshairPrefs(patch = {}) {
  liveState.crosshairPrefs = normalizeCrosshairPrefs({
    ...liveState.crosshairPrefs,
    ...(patch || {}),
  });
  saveLivePrefs({
    __electronOwned: true,
    crosshair: liveState.crosshair,
    crosshairPrefs: liveState.crosshairPrefs,
  });
  pushOverlayHudState();
  return liveState.crosshairPrefs;
}

function tipPosPayload() {
  const out = {};
  for (const id of TIP_FEATURE_IDS) {
    const p = liveState.tipPos[id] || DEFAULT_TIP_LAYOUT[id] || { x: 16, y: 16 };
    out[`${id}X`] = p.x;
    out[`${id}Y`] = p.y;
  }
  return out;
}

function liveHudPayload() {
  return {
    fps: liveState.fps,
    armor: liveState.armor,
    keystrokes: liveState.keystrokes,
    compass: liveState.compass,
    clock: liveState.clock,
    session: liveState.session,
    coords: liveState.coords,
    ping: liveState.ping,
    potions: liveState.potions,
    crosshair: liveState.crosshair,
    direction: liveState.direction,
    waypoints: liveState.waypoints,
    sessionStart: liveState.sessionStart,
    gameRunning: Boolean(gameRunning || snapshot.gameRunning),
    // In-app strip only needs clock/session flags + session timing
  };
}

function overlayHudPayload() {
  const ks = keystrokesSnapshot();
  const emptyArmor = {
    helmet: null,
    chestplate: null,
    leggings: null,
    boots: null,
  };
  const fabric = Boolean(fabricHudActive);
  const on = (id) => !fabric && Boolean(liveState[id]);
  let militaryTime = false;
  try {
    militaryTime = Boolean(loadAppearance(appRef).militaryTime);
  } catch {
    /* ignore */
  }
  return {
    overlayMode: fabric ? 'fabric' : 'electron',
    fps: on('fps'),
    armor: on('armor'),
    keystrokes: on('keystrokes'),
    clock: on('clock'),
    session: on('session'),
    sessionStart: liveState.sessionStart,
    coords: on('coords'),
    ping: on('ping'),
    potions: on('potions'),
    direction: on('direction'),
    compass: on('compass'),
    crosshair: on('crosshair'),
    crosshairPrefs: { ...liveState.crosshairPrefs },
    pingValue: fabric ? null : liveState.pingValue ?? null,
    armorX: liveState.armorX,
    armorY: liveState.armorY,
    keystrokesX: liveState.keystrokesX,
    keystrokesY: liveState.keystrokesY,
    fpsX: liveState.fpsX,
    fpsY: liveState.fpsY,
    compassX: liveState.compassX,
    compassY: liveState.compassY,
    ...tipPosPayload(),
    hudScale: liveState.hudScale,
    armorScale: liveState.armorScale,
    keystrokesScale: liveState.keystrokesScale,
    fpsScale: liveState.fpsScale,
    compassScale: liveState.compassScale,
    armorOpacity: liveState.armorOpacity,
    keystrokesOpacity: liveState.keystrokesOpacity,
    fpsOpacity: liveState.fpsOpacity,
    compassOpacity: liveState.compassOpacity,
    adjusting: !fabric && Boolean(adjustingTarget),
    adjustTarget: !fabric ? adjustingTarget : null,
    fpsValue: fabric ? null : liveState.fpsValue,
    armorEquipment: fabric ? emptyArmor : liveState.armorEquipment || emptyArmor,
    keys: ks.keys,
    lcps: ks.lcps,
    rcps: ks.rcps,
    militaryTime,
    gameFocused,
    gameRunning: Boolean(gameRunning || snapshot.gameRunning),
  };
}

function pushLiveHudState() {
  const payload = liveHudPayload();
  for (const win of mainWindows()) {
    try {
      win.webContents.send('live-hud-state', payload);
    } catch {
      /* ignore */
    }
  }
}

function pushOverlayHudState() {
  if (!hudWin || hudWin.isDestroyed()) return;
  try {
    hudWin.webContents.send('mod-menu-hud', overlayHudPayload());
  } catch {
    /* ignore */
  }
}

function pushMenuState() {
  if (!menuWin || menuWin.isDestroyed()) return;
  const mods = Array.isArray(snapshot.mods) ? snapshot.mods : [];
  const addons = QUICK_ADDONS.map((a) => {
    if (a.live) {
      return {
        ...a,
        installed: Boolean(liveState[a.liveId]),
        enabled: Boolean(liveState[a.liveId]),
      };
    }
    const match = mods.find(
      (m) =>
        m.id === a.id ||
        m.id === `mr-${a.projectId}` ||
        m.projectId === a.projectId ||
        (a.projectId && String(m.id || '').includes(a.projectId)),
    );
    return {
      ...a,
      installed: Boolean(match),
      enabled: Boolean(match && match.enabled !== false),
    };
  });
  menuWin.webContents.send('mod-menu-state', {
    mods,
    live: LIVE_FEATURES.map((f) => ({
      ...f,
      enabled: Boolean(liveState[f.id]),
      overlay: OVERLAY_FEATURE_IDS.has(f.id),
      adjustable: ADJUSTABLE_IDS.has(f.id),
    })),
    addons,
    fonts: fontMenuState(),
    hudProfiles: liveState.hudProfiles,
    activeHudProfileId: liveState.activeHudProfileId,
    gameRunning: Boolean(gameRunning || snapshot.gameRunning),
    toast: lastToast,
    hudScale: liveState.hudScale,
    menuKey: {
      keycode: liveState.menuKeycode,
      label: keyLabel(liveState.menuKeycode),
      rebinding,
    },
    adjustingArmor: Boolean(adjustingTarget),
    adjustingTarget,
  });
}

function fontMenuState() {
  try {
    const { getFontState } = require('./gameFont.cjs');
    const st = getFontState(appRef);
    liveState.gameFontId = st.id || liveState.gameFontId;
    return st;
  } catch {
    return { id: liveState.gameFontId || 'minecraft', fonts: [] };
  }
}

function snapshotToggles() {
  const toggles = {};
  for (const key of BOOLEAN_LIVE_KEYS) toggles[key] = Boolean(liveState[key]);
  return toggles;
}

function applyToggleSnapshot(toggles) {
  if (!toggles || typeof toggles !== 'object') return;
  for (const key of BOOLEAN_LIVE_KEYS) {
    if (typeof toggles[key] === 'boolean') liveState[key] = toggles[key];
  }
}

function applyOverlayWindowChrome(win) {
  if (!win || win.isDestroyed()) return;
  try {
    win.setMenuBarVisibility(false);
  } catch {
    /* ignore */
  }
  try {
    win.removeMenu?.();
  } catch {
    /* ignore */
  }
  try {
    win.setAutoHideMenuBar(true);
  } catch {
    /* ignore */
  }
}

/**
 * Keep overlays above exclusive/borderless fullscreen Minecraft when the OS allows it.
 * Limitation: some exclusive-fullscreen (exclusive FS / flip-model) modes can still
 * suppress always-on-top or low-level hooks; uiohook + screen-saver level is best-effort.
 */
function assertOverlayTopmost(win) {
  if (!win || win.isDestroyed()) return;
  try {
    win.setAlwaysOnTop(true, 'screen-saver');
  } catch {
    try {
      win.setAlwaysOnTop(true);
    } catch {
      /* ignore */
    }
  }
  try {
    win.setVisibleOnAllWorkspaces(true, { visibleOnFullScreen: true });
  } catch {
    /* ignore */
  }
  if (process.platform === 'win32') {
    try {
      // Helps some borderless-fullscreen stacking cases on Windows.
      win.setAlwaysOnTop(true, 'screen-saver', 1);
    } catch {
      /* ignore */
    }
  }
}

function primaryDisplayBounds() {
  try {
    return screen.getPrimaryDisplay().bounds;
  } catch {
    return { x: 0, y: 0, width: 1920, height: 1080 };
  }
}

function displayKey(bounds) {
  if (!bounds) return '';
  return `${Math.round(bounds.x)},${Math.round(bounds.y)},${Math.round(bounds.width)},${Math.round(bounds.height)}`;
}

function rememberGameDisplayBounds(bounds) {
  if (!bounds) return;
  const next = {
    x: Math.round(bounds.x),
    y: Math.round(bounds.y),
    width: Math.round(bounds.width),
    height: Math.round(bounds.height),
  };
  const key = displayKey(next);
  if (key === cachedGameDisplayKey) return;
  cachedGameDisplayBounds = next;
  cachedGameDisplayKey = key;
}

function applyHudWindowBounds(win, bounds) {
  if (!win || win.isDestroyed() || !bounds) return;
  const next = {
    x: Math.round(bounds.x),
    y: Math.round(bounds.y),
    width: Math.round(bounds.width),
    height: Math.round(bounds.height),
  };
  const key = `${next.x},${next.y},${next.width},${next.height}`;
  if (key === lastHudBoundsKey) return;
  try {
    const cur = win.getBounds();
    if (
      cur.x === next.x &&
      cur.y === next.y &&
      cur.width === next.width &&
      cur.height === next.height
    ) {
      lastHudBoundsKey = key;
      return;
    }
  } catch {
    /* ignore */
  }
  win.setBounds(next);
  lastHudBoundsKey = key;
}

/**
 * Resolve the display that hosts the Minecraft game window.
 * Never follows the cursor/monitor the user clicks, that caused HUD widgets
 * to jump to a second screen. Falls back to the last known game display,
 * then primary (not cursor).
 */
async function resolveGameDisplayBounds() {
  const candidates = [];
  const root = getTrackedGamePid();
  if (root) candidates.push(root);
  for (const p of cachedRelatedPids) {
    if (p && !candidates.includes(p)) candidates.push(p);
  }
  for (const pid of candidates) {
    try {
      const rect = await getMainWindowBounds(pid);
      if (!rect || !(rect.width > 32 && rect.height > 32)) continue;
      const cx = Math.round(rect.x + rect.width / 2);
      const cy = Math.round(rect.y + rect.height / 2);
      const display = screen.getDisplayNearestPoint({ x: cx, y: cy });
      if (display?.bounds) {
        rememberGameDisplayBounds(display.bounds);
        return display.bounds;
      }
    } catch {
      /* try next pid */
    }
  }
  if (cachedGameDisplayBounds) return cachedGameDisplayBounds;
  return primaryDisplayBounds();
}

async function syncHudWindowBounds() {
  if (!hudWin || hudWin.isDestroyed() || hudBoundsSyncInFlight) return;
  hudBoundsSyncInFlight = true;
  try {
    const bounds = await resolveGameDisplayBounds();
    // Only move when the game itself is on a (different) display.
    applyHudWindowBounds(hudWin, bounds);
  } catch {
    /* ignore */
  } finally {
    hudBoundsSyncInFlight = false;
  }
}

function ensureHudWindow() {
  if (hudWin && !hudWin.isDestroyed()) return hudWin;
  // Pin to last known game display (or primary), never the cursor monitor.
  const bounds = cachedGameDisplayBounds || primaryDisplayBounds();
  hudWin = new BrowserWindow({
    width: bounds.width,
    height: bounds.height,
    x: bounds.x,
    y: bounds.y,
    frame: false,
    thickFrame: false,
    transparent: true,
    resizable: false,
    movable: false,
    maximizable: false,
    minimizable: false,
    closable: true,
    fullscreenable: false,
    skipTaskbar: true,
    hasShadow: false,
    focusable: false,
    show: false,
    autoHideMenuBar: true,
    backgroundColor: '#00000000',
    ...(process.platform === 'darwin' ? { type: 'panel' } : {}),
    webPreferences: {
      preload: path.join(__dirname, 'overlayPreload.cjs'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      webSecurity: true,
      webviewTag: false,
      allowRunningInsecureContent: false,
    },
  });
  lastHudBoundsKey = `${bounds.x},${bounds.y},${bounds.width},${bounds.height}`;
  applyOverlayWindowChrome(hudWin);
  assertOverlayTopmost(hudWin);
  hudWin.setIgnoreMouseEvents(true, { forward: true });
  hudWin.setMenuBarVisibility(false);
  hudWin.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  hudWin.webContents.on('will-navigate', (e, url) => {
    if (!String(url || '').startsWith('file://')) e.preventDefault();
  });
  hudWin.loadFile(path.join(overlayDir(), 'hud.html'));
  hudWin.on('closed', () => {
    hudWin = null;
    lastHudBoundsKey = '';
  });
  return hudWin;
}

function setHudClickThrough(clickThrough) {
  if (!hudWin || hudWin.isDestroyed()) return;
  try {
    if (clickThrough) {
      hudWin.setIgnoreMouseEvents(true, { forward: true });
      hudWin.setFocusable(false);
    } else {
      hudWin.setIgnoreMouseEvents(false);
      hudWin.setFocusable(true);
    }
  } catch {
    /* ignore */
  }
}

function shouldShowGameOverlay() {
  if (fabricHudActive) {
    // Fabric xclient-hud owns in-game widgets (crosshair adjust opens in-game settings).
    return false;
  }
  return Boolean(gameRunning && gameFocused && anyOverlayOn());
}

function syncHudVisibility() {
  if (!appRef) return;
  if (shouldShowGameOverlay()) {
    const win = ensureHudWindow();
    applyOverlayWindowChrome(win);
    assertOverlayTopmost(win);
    setHudClickThrough(fabricHudActive || !adjustingTarget);
    syncHudWindowBounds().catch(() => {});
    if (!win.isVisible()) win.showInactive();
    pushOverlayHudState();
  } else if (hudWin && !hudWin.isDestroyed()) {
    hudWin.hide();
  }
}

const MENU_WIDTH = 1000;
const MENU_HEIGHT = 680;

function ensureMenuWindow() {
  if (menuWin && !menuWin.isDestroyed()) return menuWin;
  menuWin = new BrowserWindow({
    width: MENU_WIDTH,
    height: MENU_HEIGHT,
    show: false,
    frame: false,
    thickFrame: false,
    transparent: true,
    resizable: false,
    maximizable: false,
    minimizable: false,
    skipTaskbar: true,
    alwaysOnTop: true,
    autoHideMenuBar: true,
    hasShadow: false,
    backgroundColor: '#00000000',
    webPreferences: {
      preload: path.join(__dirname, 'overlayPreload.cjs'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      webSecurity: true,
      webviewTag: false,
      allowRunningInsecureContent: false,
      backgroundThrottling: false,
    },
  });
  applyOverlayWindowChrome(menuWin);
  assertOverlayTopmost(menuWin);
  menuWin.setMenuBarVisibility(false);
  menuWin.webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  menuWin.webContents.on('will-navigate', (e, url) => {
    if (!String(url || '').startsWith('file://')) e.preventDefault();
  });
  menuWin.loadFile(path.join(overlayDir(), 'mod-menu.html'));
  menuWin.on('closed', () => {
    menuWin = null;
  });
  return menuWin;
}

function centerMenuOnBounds(win, displayBounds) {
  if (!win || win.isDestroyed() || !displayBounds) return;
  // Prefer workArea when we can resolve the display; else use raw bounds.
  let wa = displayBounds;
  try {
    const display = screen.getDisplayNearestPoint({
      x: Math.round(displayBounds.x + displayBounds.width / 2),
      y: Math.round(displayBounds.y + displayBounds.height / 2),
    });
    if (display?.workArea) wa = display.workArea;
  } catch {
    /* use bounds */
  }
  const x = Math.round(wa.x + (wa.width - MENU_WIDTH) / 2);
  const y = Math.round(wa.y + (wa.height - MENU_HEIGHT) / 2);
  win.setBounds({ x, y, width: MENU_WIDTH, height: MENU_HEIGHT });
}

function centerMenuOnDisplay(win) {
  // Prefer cached game display over cursor so menu never opens on the wrong monitor.
  centerMenuOnBounds(win, cachedGameDisplayBounds || primaryDisplayBounds());
}

async function centerMenuOnGameDisplay(win) {
  if (!win || win.isDestroyed()) return;
  const bounds = await resolveGameDisplayBounds();
  centerMenuOnBounds(win, bounds);
}

function isMenuFocused() {
  if (!menuWin || menuWin.isDestroyed() || !menuWin.isVisible()) return false;
  try {
    if (menuWin.isFocused()) return true;
  } catch {
    /* ignore */
  }
  try {
    return BrowserWindow.getFocusedWindow() === menuWin;
  } catch {
    return false;
  }
}

/** True when the X Client launcher (not Minecraft / overlay) has keyboard focus. */
function isLauncherChromeFocused() {
  try {
    const focused = BrowserWindow.getFocusedWindow();
    if (!focused || focused.isDestroyed()) return false;
    if (menuWin && focused === menuWin) return false;
    if (hudWin && focused === hudWin) return false;
    return focused.isVisible();
  } catch {
    return false;
  }
}

function shouldKeepMenuOpen() {
  return Boolean(gameRunning && (gameFocused || isMenuFocused() || adjustingTarget));
}

function getTrackedGamePid() {
  try {
    return require('./launchGame.cjs').getGamePid?.() || null;
  } catch {
    return null;
  }
}

async function refreshGameFocus() {
  if (!gameRunning) {
    gameFocused = false;
    cachedRelatedPids = [];
    return false;
  }
  const rootPid = getTrackedGamePid();
  if (!rootPid) {
    gameFocused = false;
    cachedRelatedPids = [];
    return false;
  }
  try {
    const now = Date.now();
    const treeStale = now - relatedPidsFetchedAt > RELATED_PIDS_TTL_MS || !cachedRelatedPids.length;
    if (treeStale) {
      const result = await queryGameFocus(rootPid);
      cachedRelatedPids = result.relatedPids?.length ? result.relatedPids : [rootPid];
      relatedPidsFetchedAt = now;
      gameFocused = Boolean(result.gameFocused);
    } else {
      const fgPid = await getForegroundPid();
      gameFocused = fgPid > 0 && cachedRelatedPids.includes(fgPid);
    }
  } catch {
    gameFocused = false;
  }
  return gameFocused;
}

async function pauseGameForMenu() {
  if (pausedByModMenu || pauseInFlight) return;
  const pid = getTrackedGamePid();
  if (!pid) return;
  pauseInFlight = true;
  try {
    // Only mark pause ownership after a successful focus + Escape send.
    const ok = await focusAndSendEscape(pid);
    pausedByModMenu = Boolean(ok);
  } catch {
    pausedByModMenu = false;
  } finally {
    pauseInFlight = false;
  }
}

async function unpauseGameFromMenu() {
  if (!pausedByModMenu || pauseInFlight) return;
  const pid = getTrackedGamePid();
  const shouldUnpause = pausedByModMenu;
  // Clear immediately so a second hide / Escape close cannot double-send.
  pausedByModMenu = false;
  if (!shouldUnpause) return;
  pauseInFlight = true;
  try {
    if (pid && gameRunning) {
      // Brief delay so overlay Escape keyup finishes before we synthesize Escape
      // for resume (avoids an extra toggle from the close key).
      await new Promise((r) => setTimeout(r, 120));
      if (gameRunning && !pausedByModMenu) {
        await focusAndSendEscape(pid);
      }
    }
  } catch {
    /* ignore: flag already cleared */
  } finally {
    pausedByModMenu = false;
    pauseInFlight = false;
  }
}

async function tickFocusWatch() {
  if (focusCheckInFlight || !gameRunning) return;
  focusCheckInFlight = true;
  try {
    await refreshGameFocus();
    if (!shouldKeepMenuOpen() && !rebinding) {
      await hideMenu({ lostFocus: true });
    }
    // Don't leave game overlay floating over browsers
    if (!gameFocused && !adjustingTarget && !isMenuFocused()) {
      if (hudWin && !hudWin.isDestroyed() && hudWin.isVisible()) hudWin.hide();
      if (!gameFocused) resetKeystrokeInput();
    } else {
      // Refresh game-monitor pin only while the game owns focus (not cursor monitor).
      if (gameFocused || adjustingTarget) {
        await syncHudWindowBounds();
      }
      syncHudVisibility();
    }
    if (liveState.fps && gameRunning) {
      syncFpsProbeForState();
    }
  } finally {
    focusCheckInFlight = false;
  }
}

function startFocusWatch() {
  if (focusWatchTimer) return;
  focusWatchTimer = setInterval(() => {
    tickFocusWatch().catch(() => {});
  }, 750);
  tickFocusWatch().catch(() => {});
}

function stopFocusWatch() {
  if (focusWatchTimer) {
    clearInterval(focusWatchTimer);
    focusWatchTimer = null;
  }
  focusCheckInFlight = false;
  gameFocused = false;
  cachedRelatedPids = [];
  relatedPidsFetchedAt = 0;
  stopFpsProbe();
  liveState.fpsValue = null;
}

function applyAccentToOverlayWindow(win) {
  if (!win || win.isDestroyed() || !appRef) return;
  try {
    const prefs = loadAppearance(appRef);
    const js = accentCssSnippet(prefs);
    win.webContents.executeJavaScript(js).catch(() => {});
  } catch {
    /* ignore */
  }
}

function refreshOverlayAppearance() {
  applyAccentToOverlayWindow(menuWin);
  applyAccentToOverlayWindow(hudWin);
}

async function openMenuWindow() {
  const win = ensureMenuWindow();
  // Paint immediately: do not wait on focus/Escape IPC before first show.
  // Use cached game display for instant placement; refine async if needed.
  centerMenuOnDisplay(win);
  assertOverlayTopmost(win);
  if (win.isDestroyed()) return;
  applyAccentToOverlayWindow(win);
  win.show();
  win.focus();
  lastToast = 'Live features turn on and off instantly. Use Adjust to move HUD widgets.';
  pushMenuState();
  // Refine bounds + pause game without blocking the first paint.
  centerMenuOnGameDisplay(win).catch(() => {});
  pauseGameForMenu().catch(() => {});
}

function showMenu() {
  // Electron overlay is the mod menu, only while Minecraft is running and focused.
  if (!gameRunning || !gameFocused) return;
  if (!gameFocused && !isMenuFocused()) {
    refreshGameFocus().catch(() => {});
  }
  openMenuWindow().catch(() => {});
}

async function hideMenu(opts = {}) {
  const keepAdjusting = Boolean(opts && opts.keepAdjusting);
  const wasVisible = menuWin && !menuWin.isDestroyed() && menuWin.isVisible();
  if (menuWin && !menuWin.isDestroyed()) menuWin.hide();
  if (rebinding) {
    rebinding = false;
    pushMenuState();
  }
  if (adjustingTarget && !keepAdjusting) {
    mergeFabricLayoutFromDisk();
    adjustingTarget = null;
    saveLivePrefs();
    setHudClickThrough(true);
    syncHudVisibility();
  }
  // Leaving the menu (not entering Adjust): resume if we paused the game.
  if (!keepAdjusting && (wasVisible || pausedByModMenu)) {
    await unpauseGameFromMenu();
  }
  // Tabbed out: keep the shader change waiting rather than pressing keys into another app.
  if (!keepAdjusting && pendingIrisKey && !opts.lostFocus) {
    const which = pendingIrisKey;
    pendingIrisKey = null;
    await pressIrisKey(which);
  }
}

/**
 * Shader changes are written to iris.properties; Iris only re-reads that on its reload
 * key, which works once no screen is open. So press it for the player after the menu
 * closes and the pause screen is gone.
 */
let pendingIrisKey = null;
async function pressIrisKey(which) {
  const pid = getTrackedGamePid();
  if (!pid || !gameRunning) return false;
  try {
    const { irisKey } = require('./shaders.cjs');
    const { vk } = irisKey(appRef, which);
    if (!vk) return false;
    // Let the pause screen finish closing so the key reaches the game, not a menu.
    await new Promise((r) => setTimeout(r, 180));
    return await require('./winInput.cjs').focusAndSendKey(pid, vk);
  } catch {
    return false;
  }
}

function shaderState() {
  try {
    return require('./shaders.cjs').shaderMenuState(appRef);
  } catch (err) {
    return {
      packs: [],
      active: null,
      irisInstalled: false,
      problem: err instanceof Error ? err.message : 'Could not read shader packs.',
      reloadKey: 'R',
    };
  }
}

function toggleMenu() {
  if (rebinding) return;
  if (menuWin && !menuWin.isDestroyed() && menuWin.isVisible()) {
    hideMenu().catch(() => {});
    return;
  }
  if (!gameRunning || !gameFocused) return;
  showMenu();
}

function beginRebind() {
  rebinding = true;
  lastToast = 'Press a key… Escape cancels.';
  pushMenuState();
  if (menuWin && !menuWin.isDestroyed()) {
    try {
      menuWin.focus();
    } catch {
      /* ignore */
    }
  }
}

function cancelRebind() {
  rebinding = false;
  lastToast = 'Keybind unchanged.';
  pushMenuState();
}

const DOM_CODE_TO_UIO = {
  ShiftRight: 54,
  ShiftLeft: 42,
  ControlLeft: 29,
  ControlRight: 3613,
  AltLeft: 56,
  AltRight: 3640,
  Space: 57,
  Enter: 28,
  Backspace: 14,
  Tab: 15,
  CapsLock: 58,
  Minus: 12,
  Equal: 13,
  BracketLeft: 26,
  BracketRight: 27,
  Semicolon: 39,
  Quote: 40,
  Comma: 51,
  Period: 52,
  Slash: 53,
  Backslash: 43,
  Backquote: 41,
  Insert: 3666,
  Home: 3655,
  PageUp: 3657,
  Delete: 3667,
  End: 3663,
  PageDown: 3665,
  ArrowUp: 57416,
  ArrowLeft: 57419,
  ArrowRight: 57421,
  ArrowDown: 57424,
};

function keycodeFromDomCode(code) {
  const raw = String(code || '');
  if (DOM_CODE_TO_UIO[raw]) return DOM_CODE_TO_UIO[raw];
  const digit = /^Digit([0-9])$/.exec(raw);
  if (digit) {
    const n = Number(digit[1]);
    return n === 0 ? 11 : n + 1;
  }
  const key = /^Key([A-Z])$/.exec(raw);
  if (key) {
    const letters = {
      A: 30, B: 48, C: 46, D: 32, E: 18, F: 33, G: 34, H: 35, I: 23, J: 36, K: 37, L: 38, M: 50,
      N: 49, O: 24, P: 25, Q: 16, R: 19, S: 31, T: 20, U: 22, V: 47, W: 17, X: 45, Y: 21, Z: 44,
    };
    return letters[key[1]] || 0;
  }
  const fn = /^F([0-9]{1,2})$/.exec(raw);
  if (fn) {
    const n = Number(fn[1]);
    const table = {
      1: 59, 2: 60, 3: 61, 4: 62, 5: 63, 6: 64, 7: 65, 8: 66, 9: 67, 10: 68, 11: 87, 12: 88,
    };
    return table[n] || 0;
  }
  return 0;
}

function applyRebind(keycode) {
  const code = Number(keycode);
  if (!Number.isFinite(code) || code <= 0) return false;
  if (uiohookMod && code === uiohookMod.UiohookKey.Escape) {
    cancelRebind();
    return false;
  }
  liveState.menuKeycode = code;
  rebinding = false;
  saveLivePrefs({ __electronOwned: true, menuKeycode: liveState.menuKeycode });
  lastToast = `Menu key set to ${keyLabel(code)}.`;
  pushMenuState();
  return true;
}

function normalizeAdjustTarget(target) {
  const id = String(target || '');
  if (ADJUSTABLE_IDS.has(id)) return id;
  return 'armor';
}

async function beginHudAdjust(target) {
  const id = normalizeAdjustTarget(target);
  if (!liveState[id]) {
    liveState[id] = true;
    saveLivePrefs();
    refreshOverlayLocks();
    syncBridgePollTimer();
  }
  if (id === 'crosshair') {
    liveState.crosshair = true;
  }
  adjustingTarget = id;
  lastToast =
    id === 'crosshair'
      ? fabricHudActive
        ? 'Crosshair settings opened in-game · Esc to save.'
        : 'Adjust crosshair · Esc / Done.'
      : fabricHudActive
        ? 'In-game HUD edit: drag · corner handles resize · Esc to save.'
        : 'Drag HUD widgets · Esc / Done to save.';
  if (menuWin && !menuWin.isDestroyed() && menuWin.isVisible()) {
    await hideMenu({ keepAdjusting: true });
  }
  await unpauseGameFromMenu();
  saveLivePrefs();
  syncHudVisibility();
  pushOverlayHudState();
  pushMenuState();
  pushLiveHudState();
  setHudClickThrough(fabricHudActive);
  syncBridgePollTimer();
}

function selectHudAdjustTarget(target) {
  if (!adjustingTarget) return null;
  const id = normalizeAdjustTarget(target);
  if (!liveState[id]) return adjustingTarget;
  adjustingTarget = id;
  pushOverlayHudState();
  pushMenuState();
  return adjustingTarget;
}

function endHudAdjust() {
  if (!adjustingTarget) return;
  // Pull Fabric's final layout before clearing the flag so we don't rewrite stale coords.
  mergeFabricLayoutFromDisk();
  adjustingTarget = null;
  saveLivePrefs();
  setHudClickThrough(true);
  lastToast = 'HUD layout saved.';
  syncHudVisibility();
  pushOverlayHudState();
  pushMenuState();
  // Do not send Escape here, Fabric already closed edit; an extra Escape toggles pause.
}

/** Fabric clears adjusting in mod-menu.json when Esc saves, sync Electron state. */
function pollFabricAdjustFlag() {
  if (!adjustingTarget) return;
  try {
    const raw = readSettingsCached();
    if (raw && raw.adjusting === false) {
      loadLivePrefs();
      adjustingTarget = null;
      lastToast = 'HUD layout saved.';
      setHudClickThrough(true);
      syncHudVisibility();
      pushOverlayHudState();
      pushMenuState();
      pushLiveHudState();
    } else if (raw && typeof raw === 'object') {
      mergeFabricLayoutFromDisk();
    }
  } catch {
    /* ignore */
  }
}

function applyGlobalHudScale(scale) {
  const next = clampScale(scale);
  liveState.hudScale = next;
  saveLivePrefs({ hudScale: next });
  pushOverlayHudState();
  pushMenuState();
  return next;
}

function applyHudScale(target, scale) {
  const id = normalizeAdjustTarget(target);
  if (!SCALE_OPACITY_IDS.has(id)) return 1;
  const key = `${id}Scale`;
  liveState[key] = clampScale(scale);
  saveLivePrefs();
  pushOverlayHudState();
  return liveState[key];
}

function applyHudOpacity(target, opacity) {
  const id = normalizeAdjustTarget(target);
  if (!SCALE_OPACITY_IDS.has(id)) return 1;
  const key = `${id}Opacity`;
  liveState[key] = clampOpacity(opacity, defaultOpacityFor(id));
  saveLivePrefs();
  pushOverlayHudState();
  return liveState[key];
}

function applyTipPos(id, x, y) {
  if (!TIP_FEATURE_IDS.includes(id)) return false;
  if (typeof x !== 'number' || typeof y !== 'number') return false;
  liveState.tipPos[id] = { x: Math.round(x), y: Math.round(y) };
  saveLivePrefs();
  pushOverlayHudState();
  return true;
}

function syncFpsProbeForState() {
  // Prefer Fabric hud-fps.json; BitBlt probe is only a fallback when the bridge file is missing/stale.
  syncBridgePollTimer();
  // The in-game X Client HUD (26.2 / 26.3) draws FPS itself. Never BitBlt the game window then: copying pixels out
  // of a running OpenGL window stalls its render thread (100–450 ms freezes every couple of seconds). The fps-hud
  // bridge mod that wrote hud-fps.json has no 26.3 build, so on 26.3 this fallback ran for the whole session.
  if (fabricHudActive) {
    stopFpsProbe();
    liveState.fpsValue = null;
    pushOverlayHudState();
    return;
  }
  if (liveState.fps && gameRunning) {
    pollHudBridges();
    const bridged = appRef ? readFpsBridge(appRef) : null;
    if (bridged && !bridged.stale && bridged.data && typeof bridged.data.fps === 'number') {
      stopFpsProbe();
      if (gameFocused) {
        liveState.fpsValue = Math.max(0, Math.round(bridged.data.fps));
      } else {
        liveState.fpsValue = null;
      }
      pushOverlayHudState();
      return;
    }
    const pid = getTrackedGamePid();
    if (pid && gameFocused) {
      startFpsProbe(pid, {
        onFps: (fps) => {
          // Don't overwrite a fresh Fabric bridge reading
          const fresh = appRef ? readFpsBridge(appRef) : null;
          if (fresh && !fresh.stale && fresh.data && typeof fresh.data.fps === 'number') {
            liveState.fpsValue = Math.max(0, Math.round(fresh.data.fps));
          } else {
            liveState.fpsValue = gameFocused ? fps : null;
          }
          pushOverlayHudState();
        },
      });
      return;
    }
  }
  stopFpsProbe();
  if (!liveState.fps || !gameFocused) liveState.fpsValue = null;
  pushOverlayHudState();
}

function bindIpc() {
  if (handlersBound) return;
  handlersBound = true;

  ipcMain.handle('mod-menu-push-state', async (_e, payload = {}) => {
    snapshot = {
      mods: Array.isArray(payload.mods) ? payload.mods : [],
      gameRunning: Boolean(payload.gameRunning),
    };
    if (typeof payload.gameRunning === 'boolean') {
      const next = payload.gameRunning;
      if (next && !gameRunning) {
        gameRunning = true;
        startFocusWatch();
      } else if (!next && gameRunning) {
        gameRunning = false;
        stopFocusWatch();
        await hideMenu();
        if (hudWin && !hudWin.isDestroyed()) hudWin.hide();
      } else {
        gameRunning = next;
      }
      pushLiveHudState();
      syncHudVisibility();
      syncFpsProbeForState();
    }
    pushMenuState();
    return { ok: true };
  });
  ipcMain.handle('mod-menu-request-state', async () => {
    pushMenuState();
    return { ok: true };
  });
  ipcMain.handle('mod-menu-hide', async () => {
    await hideMenu();
    return { ok: true };
  });
  ipcMain.handle('mod-menu-toggle-live', async (_e, payload = {}) => {
    const id = String(payload.id || '');
    if (!LIVE_FEATURES.some((f) => f.id === id)) return { ok: false };
    liveState[id] = Boolean(payload.enabled);
    if (id === 'always_day' && liveState.always_day) liveState.always_night = false;
    if (id === 'always_night' && liveState.always_night) liveState.always_day = false;
    if (id === 'crosshair' && liveState.crosshair) {
      liveState.crosshairPrefs = normalizeCrosshairPrefs(liveState.crosshairPrefs);
    }
    saveLivePrefs({ __electronOwned: true, [id]: liveState[id] });
    refreshOverlayLocks();
    const title = LIVE_FEATURES.find((f) => f.id === id)?.title || id;
    lastToast = liveState[id]
      ? `${title} enabled. Works instantly.`
      : `${title} disabled.`;
    if (id === 'fps') syncFpsProbeForState();
    if (id === 'armor') {
      if (!liveState.armor) liveState.armorEquipment = null;
      syncBridgePollTimer();
      pollHudBridges();
    }
    if (id === 'keystrokes') {
      if (!liveState.keystrokes) resetKeystrokeInput();
      syncKeystrokesTimer();
    }
    if (id === 'ping') {
      if (!liveState.ping) liveState.pingValue = null;
      syncPingTimer();
    }
    pushLiveHudState();
    syncHudVisibility();
    pushOverlayHudState();
    pushMenuState();
    return { ok: true };
  });
  ipcMain.handle('mod-menu-toggle-mod', async (_e, payload = {}) => {
    const result = await askRenderer('mod-menu-toggle-mod', {
      id: String(payload.id || ''),
      enabled: Boolean(payload.enabled),
    });
    if (gameRunning) {
      lastToast = payload.enabled
        ? 'Mod enabled on disk. Restart Minecraft to apply.'
        : 'Mod disabled on disk. Restart Minecraft to apply.';
    } else {
      lastToast =
        result?.message ||
        (payload.enabled
          ? 'Mod enabled. Restart Minecraft to use it.'
          : 'Mod disabled. Restart Minecraft to apply.');
    }
    pushMenuState();
    return { ok: true, ...(result || {}), message: lastToast };
  });
  ipcMain.handle('mod-menu-add-addon', async (_e, payload = {}) => {
    const id = String(payload.id || '');
    const addon = QUICK_ADDONS.find((a) => a.id === id);
    if (!addon) return { ok: false, message: 'Unknown addon' };
    if (addon.live) {
      liveState[addon.liveId] = true;
      saveLivePrefs();
      refreshOverlayLocks();
      lastToast = `${addon.title} enabled. Works instantly.`;
      if (addon.liveId === 'fps') syncFpsProbeForState();
      if (addon.liveId === 'armor') {
        syncBridgePollTimer();
        pollHudBridges();
      }
      if (addon.liveId === 'keystrokes') syncKeystrokesTimer();
      if (addon.liveId === 'ping') syncPingTimer();
      pushLiveHudState();
      syncHudVisibility();
      pushOverlayHudState();
      pushMenuState();
      return { ok: true, message: lastToast };
    }
    const result = await askRenderer('mod-menu-add-addon', { addon });
    lastToast = gameRunning
      ? `${addon.title} added. Restart Minecraft to use it.`
      : result?.message || `${addon.title} added. Restart Minecraft to use it.`;
    pushMenuState();
    return { ok: Boolean(result?.ok !== false), ...(result || {}), message: lastToast };
  });
  ipcMain.handle('mod-menu-request-hud', async () => {
    pushLiveHudState();
    pushOverlayHudState();
    return { ok: true };
  });
  ipcMain.handle('mod-menu-begin-rebind', async () => {
    beginRebind();
    return { ok: true, label: keyLabel(liveState.menuKeycode) };
  });
  ipcMain.handle('mod-menu-cancel-rebind', async () => {
    cancelRebind();
    return { ok: true };
  });
  ipcMain.handle('mod-menu-apply-rebind', async (_e, payload = {}) => {
    if (!rebinding) return { ok: false, message: 'Not listening' };
    let code = Number(payload.keycode) || 0;
    if (!code && payload.code) code = keycodeFromDomCode(payload.code);
    if (!code) {
      lastToast = 'Key not supported.';
      pushMenuState();
      return { ok: false, message: lastToast };
    }
    const ok = applyRebind(code);
    return { ok, label: keyLabel(liveState.menuKeycode) };
  });
  ipcMain.handle('mod-menu-set-font', async (_e, payload = {}) => {
    try {
      const { applyFont } = require('./gameFont.cjs');
      const result = applyFont(appRef, payload.id);
      if (result?.ok) {
        liveState.gameFontId = result.id;
        saveLivePrefs({ __electronOwned: true, gameFontId: result.id });
        lastToast = result.message || 'Font updated.';
      } else {
        lastToast = result?.message || 'Could not apply that font.';
      }
      pushMenuState();
      return result;
    } catch (err) {
      lastToast = err instanceof Error ? err.message : 'Font update failed.';
      pushMenuState();
      return { ok: false, message: lastToast };
    }
  });
  ipcMain.handle('mod-menu-shaders', async () => shaderState());
  ipcMain.handle('mod-menu-set-shader', async (_e, payload = {}) => {
    const name = payload.name ? String(payload.name) : null;
    let result;
    try {
      result = require('./shaders.cjs').setActiveShader(appRef, name);
    } catch (err) {
      result = { ok: false, message: err instanceof Error ? err.message : 'Could not change shaders.' };
    }
    const st = shaderState();
    if (!result.ok) {
      lastToast = result.message || 'Could not change shaders.';
    } else if (!st.irisInstalled) {
      pendingIrisKey = null;
      lastToast = name
        ? 'Iris loads on your next launch. Restart Minecraft to see shaders.'
        : 'Shaders off.';
    } else {
      // The Shaders tab shows its own "applies when you close the menu" banner.
      pendingIrisKey = 'reload';
    }
    pushMenuState();
    return { ...result, shaders: st, pending: Boolean(pendingIrisKey) };
  });
  ipcMain.handle('mod-menu-shader-options', async () => {
    // Iris's own pack screen holds each pack's settings (quality, shadows, …).
    pendingIrisKey = 'packs';
    await hideMenu();
    return { ok: true };
  });
  ipcMain.handle('mod-menu-save-hud-profile', async () => {
    const n = liveState.hudProfiles.length + 1;
    const profile = {
      id: `p${Date.now().toString(36)}`,
      name: `Profile ${n}`,
      toggles: snapshotToggles(),
    };
    liveState.hudProfiles.push(profile);
    liveState.activeHudProfileId = profile.id;
    saveLivePrefs();
    lastToast = `Saved ${profile.name}.`;
    pushMenuState();
    return { ok: true, profile };
  });
  ipcMain.handle('mod-menu-load-hud-profile', async (_e, payload = {}) => {
    const id = String(payload.id || '');
    const profile = liveState.hudProfiles.find((p) => p.id === id);
    if (!profile) return { ok: false };
    liveState.activeHudProfileId = profile.id;
    if (profile.toggles) applyToggleSnapshot(profile.toggles);
    saveLivePrefs({ __electronOwned: true });
    refreshOverlayLocks();
    lastToast = `Loaded ${profile.name}.`;
    pushMenuState();
    pushLiveHudState();
    return { ok: true };
  });
  ipcMain.handle('mod-menu-armor-adjust', async () => {
    await beginHudAdjust('armor');
    return { ok: true };
  });
  ipcMain.handle('mod-menu-hud-adjust', async (_e, payload = {}) => {
    const target = normalizeAdjustTarget(payload?.target);
    await beginHudAdjust(target);
    return { ok: true };
  });
  ipcMain.handle('mod-menu-hud-select', async (_e, payload = {}) => {
    const selected = selectHudAdjustTarget(payload?.target);
    return { ok: Boolean(selected), target: selected };
  });
  ipcMain.handle('mod-menu-armor-adjust-done', async () => {
    endHudAdjust();
    return { ok: true };
  });
  ipcMain.handle('mod-menu-set-armor-pos', async (_e, payload = {}) => {
    if (typeof payload.x === 'number') liveState.armorX = Math.round(payload.x);
    if (typeof payload.y === 'number') liveState.armorY = Math.round(payload.y);
    saveLivePrefs();
    pushOverlayHudState();
    return { ok: true };
  });
  ipcMain.handle('mod-menu-set-keystrokes-pos', async (_e, payload = {}) => {
    if (typeof payload.x === 'number') liveState.keystrokesX = Math.round(payload.x);
    if (typeof payload.y === 'number') liveState.keystrokesY = Math.round(payload.y);
    saveLivePrefs();
    pushOverlayHudState();
    return { ok: true };
  });
  ipcMain.handle('mod-menu-set-fps-pos', async (_e, payload = {}) => {
    if (typeof payload.x === 'number') liveState.fpsX = Math.round(payload.x);
    if (typeof payload.y === 'number') liveState.fpsY = Math.round(payload.y);
    saveLivePrefs();
    pushOverlayHudState();
    return { ok: true };
  });
  ipcMain.handle('mod-menu-set-tip-pos', async (_e, payload = {}) => {
    const id = String(payload?.id || '');
    const ok = applyTipPos(id, payload?.x, payload?.y);
    return { ok };
  });
  ipcMain.handle('mod-menu-get-hud-scale', async () => {
    return { ok: true, scale: liveState.hudScale };
  });
  ipcMain.handle('mod-menu-set-global-hud-scale', async (_e, payload = {}) => {
    const scale = applyGlobalHudScale(payload?.scale);
    return { ok: true, scale };
  });
  ipcMain.handle('mod-menu-set-hud-scale', async (_e, payload = {}) => {
    if (payload?.target == null || payload?.target === '' || payload?.target === 'hud') {
      const scale = applyGlobalHudScale(payload?.scale);
      return { ok: true, scale };
    }
    const target = normalizeAdjustTarget(payload?.target);
    const scale = applyHudScale(target, payload?.scale);
    return { ok: true, scale };
  });
  ipcMain.handle('mod-menu-set-hud-opacity', async (_e, payload = {}) => {
    const target = normalizeAdjustTarget(payload?.target);
    const opacity = applyHudOpacity(target, payload?.opacity);
    return { ok: true, opacity };
  });
  ipcMain.handle('mod-menu-get-crosshair', async () => {
    return { ok: true, enabled: Boolean(liveState.crosshair), prefs: { ...liveState.crosshairPrefs } };
  });
  ipcMain.handle('mod-menu-set-crosshair', async (_e, payload = {}) => {
    if (typeof payload.enabled === 'boolean') {
      liveState.crosshair = payload.enabled;
    } else if (payload.prefs && typeof payload.prefs === 'object') {
      // Style/size tweaks from Settings should enable the in-game crosshair.
      liveState.crosshair = true;
    }
    if (payload.prefs && typeof payload.prefs === 'object') {
      liveState.crosshairPrefs = normalizeCrosshairPrefs({
        ...liveState.crosshairPrefs,
        ...payload.prefs,
      });
    } else if (payload && typeof payload === 'object') {
      const { enabled: _eIgn, prefs: _pIgn, ...rest } = payload;
      if (Object.keys(rest).length) {
        liveState.crosshairPrefs = normalizeCrosshairPrefs({
          ...liveState.crosshairPrefs,
          ...rest,
        });
      }
    }
    // Electron owns this write: do not re-merge stale Fabric disk values over it.
    saveLivePrefs({
      __electronOwned: true,
      crosshair: liveState.crosshair,
      crosshairPrefs: liveState.crosshairPrefs,
    });
    syncHudVisibility();
    pushOverlayHudState();
    pushMenuState();
    pushLiveHudState();
    return { ok: true, enabled: Boolean(liveState.crosshair), prefs: { ...liveState.crosshairPrefs } };
  });
}

function tryToggleFromHotkey() {
  const now = Date.now();
  if (now - lastToggleAt < HOTKEY_DEBOUNCE_MS) return;
  lastToggleAt = now;
  if (!gameRunning) return;
  const menuOpen = Boolean(menuWin && !menuWin.isDestroyed() && menuWin.isVisible());
  // Close is always instant: overlay has focus, so a FG-PID check would fail/delay.
  if (menuOpen) {
    toggleMenu();
    return;
  }
  // Never open while the launcher (or any other app) is the focused window.
  if (isLauncherChromeFocused()) return;
  void (async () => {
    const fgPid = await getForegroundPid();
    if (!fgPid || fgPid === process.pid) return;
    if (isLauncherChromeFocused()) return;
    let focused = cachedRelatedPids.includes(fgPid);
    if (focused) gameFocused = true;
    else focused = await refreshGameFocus();
    if (!focused || isLauncherChromeFocused()) return;
    toggleMenu();
  })();
}

function mapWasdKey(keycode, UiohookKey) {
  if (keycode === UiohookKey.W) return 'w';
  if (keycode === UiohookKey.A) return 'a';
  if (keycode === UiohookKey.S) return 's';
  if (keycode === UiohookKey.D) return 'd';
  return null;
}

function startUiohook() {
  if (!uiohookMod || uiohookStarted) return false;
  const { uIOhook, UiohookKey } = uiohookMod;
  try {
    if (!uiohookListenersBound) {
      uiohookListenersBound = true;
      uIOhook.on('keydown', (e) => {
        const code = e.keycode;
        if (rebinding) {
          if (code === UiohookKey.Escape) {
            cancelRebind();
            return;
          }
          // Reject bare Escape already handled; accept common keys including modifiers.
          applyRebind(code);
          return;
        }
        // Esc during Adjust is handled in-game by Fabric HudEditScreen.
        // Electron only syncs when mod-menu.json adjusting flips to false (poll).
        if (adjustingTarget && code === UiohookKey.Escape) {
          return;
        }
        const wasd = mapWasdKey(code, UiohookKey);
        // Match CPS: only track WASD while the game is focused (clear on focus loss).
        if (wasd && gameRunning && gameFocused) {
          if (!heldKeys[wasd]) {
            heldKeys[wasd] = true;
            if (liveState.keystrokes) pushOverlayHudState();
          }
        }
        if (code !== liveState.menuKeycode) return;
        // Fabric in-game menu owns the hotkey on MC 26.2 Fabric/Quilt.
        // On other loaders/versions, Electron must toggle the overlay menu.
        if (fabricHudActive) return;
        if (hotkeyDown) return;
        hotkeyDown = true;
        tryToggleFromHotkey();
      });
      uIOhook.on('keyup', (e) => {
        if (e.keycode === liveState.menuKeycode) hotkeyDown = false;
        const wasd = mapWasdKey(e.keycode, UiohookKey);
        if (wasd && heldKeys[wasd]) {
          heldKeys[wasd] = false;
          if (liveState.keystrokes) pushOverlayHudState();
        }
      });
      uIOhook.on('mousedown', (e) => {
        if (!liveState.keystrokes || !gameRunning || !gameFocused) return;
        const now = Date.now();
        const button = Number(e.button);
        if (button === 1) {
          leftClicks.push(now);
          pruneClicks(leftClicks, now);
          pushOverlayHudState();
        } else if (button === 2) {
          rightClicks.push(now);
          pruneClicks(rightClicks, now);
          pushOverlayHudState();
        }
      });
    }
    uIOhook.start();
    uiohookStarted = true;
    console.log(`[mod-menu] Keystrokes hook armed via uiohook-napi (menu is in-game)`);
    return true;
  } catch (err) {
    console.error(
      '[mod-menu] Failed to start uiohook-napi:',
      err && err.message ? err.message : err,
    );
    return false;
  }
}

function stopUiohook() {
  if (!uiohookMod || !uiohookStarted) return;
  try {
    uiohookMod.uIOhook.stop();
  } catch {
    /* ignore */
  }
  uiohookStarted = false;
  hotkeyDown = false;
}

function registerFallbackShortcuts() {
  const combos = ['Shift+F8', 'CommandOrControl+Shift+M'];
  for (const accel of combos) {
    try {
      globalShortcut.register(accel, () => {
        if (!rebinding && gameRunning && gameFocused) tryToggleFromHotkey();
      });
    } catch {
      /* try next */
    }
  }
}

function registerHotkey() {
  if (registered) return;
  syncUiohookForLoader();
  registerFallbackShortcuts();
  registered = true;
}

/**
 * uiohook installs system-wide low-level keyboard + mouse hooks, so every mouse move in-game
 * round-trips through this process: a source of camera-flick hitching. When the Fabric
 * xclient-hud mod is active it owns the menu key and draws keystrokes/CPS itself, so the hook
 * has no job; only arm it for the Electron overlay path.
 */
function syncUiohookForLoader() {
  if (fabricHudActive) stopUiohook();
  else startUiohook();
}

function unregisterHotkey() {
  stopUiohook();
  try {
    globalShortcut.unregisterAll();
  } catch {
    /* ignore */
  }
  registered = false;
}

function init(app) {
  appRef = app;
  loadLivePrefs();
  try {
    liveState.gameFontId = require('./gameFont.cjs').getFontState(app).id;
  } catch {
    /* ignore */
  }
  try {
    const { loadLastServer } = require('./servers.cjs');
    connectedServerAddress = loadLastServer(app) || connectedServerAddress;
  } catch {
    /* ignore */
  }
  refreshOverlayLocks();
  bindIpc();
  // Hotkey arms on game start only. HUD jars are installed per-launch for the
  // selected Minecraft version: do not copy the 26.2 jar into every profile.
  // Push initial live HUD prefs so title-bar clock/session hydrate without waiting for a toggle.
  setTimeout(() => {
    try {
      pushLiveHudState();
    } catch {
      /* ignore */
    }
  }, 300);
}

function onGameStarted() {
  gameRunning = true;
  gameFocused = false;
  // Arm global hotkey for in-game menu only (disabled again on game close / app quit).
  registerHotkey();
  liveState.sessionStart = Date.now();
  pausedByModMenu = false;
  resetKeystrokeInput();
  refreshOverlayLocks();
  if (appRef) writeSessionBridge(appRef, liveState.sessionStart);
  saveLivePrefs();
  try {
    ensureMenuWindow().hide();
  } catch {
    /* ignore */
  }
  startFocusWatch();
  syncKeystrokesTimer();
  syncBridgePollTimer();
  syncPingTimer();
  // Resolve game monitor early so HUD never opens on the cursor display.
  resolveGameDisplayBounds().catch(() => {});
  pushLiveHudState();
  syncHudVisibility();
  syncFpsProbeForState();
  pollHudBridges();
  void pollPingLatency();
}

async function onGameClosed() {
  gameRunning = false;
  // A shader change queued in this session must not press Iris keys into the next one.
  pendingIrisKey = null;
  try {
    mergeFabricLayoutFromDisk();
    saveLivePrefs();
  } catch {
    /* ignore */
  }
  // No global menu hotkey outside Minecraft, Right Shift must not open the overlay on desktop.
  unregisterHotkey();
  pausedByModMenu = false;
  adjustingTarget = null;
  rebinding = false;
  cachedGameDisplayBounds = null;
  cachedGameDisplayKey = '';
  connectedServerAddress = null;
  stopFocusWatch();
  stopFpsProbe();
  syncKeystrokesTimer();
  syncBridgePollTimer();
  syncPingTimer();
  resetKeystrokeInput();
  liveState.fpsValue = null;
  liveState.armorEquipment = null;
  liveState.pingValue = null;
  // Free the overlay renderers (two Chromium processes) between sessions;
  // onGameStarted / syncHudVisibility recreate them on the next launch.
  destroyOverlayWindow(menuWin);
  destroyOverlayWindow(hudWin);
  menuWin = null;
  hudWin = null;
  lastHudBoundsKey = '';
  // Stop the Win32 helper host now rather than waiting for its idle exit.
  psHost.stop();
  pushLiveHudState();
}

function destroyOverlayWindow(win) {
  if (!win || win.isDestroyed()) return;
  try {
    win.setClosable(true);
  } catch {
    /* ignore */
  }
  try {
    win.destroy();
  } catch {
    try {
      win.close();
    } catch {
      /* ignore */
    }
  }
}

function dispose() {
  unregisterHotkey();
  stopFocusWatch();
  stopFpsProbe();
  if (keystrokesTimer) {
    clearInterval(keystrokesTimer);
    keystrokesTimer = null;
  }
  if (bridgePollTimer) {
    clearInterval(bridgePollTimer);
    bridgePollTimer = null;
  }
  if (pingTimer) {
    clearInterval(pingTimer);
    pingTimer = null;
  }
  resetKeystrokeInput();
  pausedByModMenu = false;
  rebinding = false;
  adjustingTarget = null;
  destroyOverlayWindow(menuWin);
  destroyOverlayWindow(hudWin);
  menuWin = null;
  hudWin = null;
}

module.exports = {
  init,
  dispose,
  onGameStarted,
  onGameClosed,
  showMenu,
  hideMenu,
  toggleMenu,
  refreshOverlayAppearance,
  setConnectedServer,
  setLaunchContext,
  applyCrosshairPrefs,
  LIVE_FEATURES,
  QUICK_ADDONS,
  keyLabel,
  getLastFps,
  // Shared with the video HUD window.
  resolveGameDisplayBounds,
  assertOverlayTopmost,
};
