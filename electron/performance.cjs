/**
 * X Client FPS Boost: client JVM tuning, heap size, video options, process priority, launcher idle.
 * On by default. Settings live in %APPDATA%\.xclient\performance.json
 */
const fs = require('fs');
const os = require('os');
const path = require('path');
const { spawn } = require('child_process');

/**
 * Tuned for a game client, not a server: a 200ms pause target is a visible hitch at 240 FPS.
 * IgnoreUnrecognizedVMOptions stays first so older Java versions don't refuse to start.
 */
function clientJvmArgs() {
  const gcThreads = cpuChunkThreads();
  return [
    '-XX:+IgnoreUnrecognizedVMOptions',
    '-XX:+UnlockExperimentalVMOptions',
    '-XX:+DisableExplicitGC',
    // No AlwaysPreTouch: it made the whole heap resident at startup (GBs of RAM for a ~300 MB live set).
    '-XX:+UseG1GC',
    '-XX:+ParallelRefProcEnabled',
    '-XX:MaxGCPauseMillis=30',
    // The default uses most logical cores, so pauses wait on the slow E-cores of hybrid CPUs.
    `-XX:ParallelGCThreads=${gcThreads}`,
    '-XX:ConcGCThreads=2',
    '-XX:+PerfDisableSharedMem',
    '-XX:G1NewSizePercent=23',
    '-XX:G1MaxNewSizePercent=40',
    '-XX:G1HeapRegionSize=16M',
    '-XX:G1ReservePercent=20',
    '-XX:G1HeapWastePercent=5',
    '-XX:G1MixedGCCountTarget=4',
    '-XX:InitiatingHeapOccupancyPercent=20',
    '-XX:G1MixedGCLiveThresholdPercent=90',
    '-XX:G1RSetUpdatingPauseTimePercent=5',
    '-XX:G1SATBBufferEnqueueingThresholdPercent=30',
    '-XX:G1ConcMarkStepDurationMillis=5.0',
    '-XX:SurvivorRatio=32',
    '-XX:MaxTenuringThreshold=1',
    '-XX:ReservedCodeCacheSize=400M',
    // Loading Fabric + mods grows class metadata past the default ~21 MB trigger again and again:
    // gc.log showed 13 forced "Metadata GC Threshold" collections (up to 76 ms) in the first 25 s.
    // This is the trigger point, not a cap; metaspace still grows past it normally.
    '-XX:MetaspaceSize=512M',
  ];
}

/** Video keys applied every launch while FPS Boost is on. Never touches renderDistance or maxFps. */
const VIDEO_OPTIONS = {
  // VSync off: when turning hitchs, VSync often locks you to ~half refresh (70/36).
  // maxFps is the player's choice, forcing 144 held 240 Hz monitors back every launch.
  enableVsync: 'false',
  entityShadows: 'false',
  particles: '0',
  ao: 'false',
  improvedTransparency: 'false',
  // None (0): Nearby (1) rebuilds chunks on every look flick and tanks FPS on NVIDIA.
  prioritizeChunkUpdates: '0',
  useNativeTransport: 'true',
  biomeBlendRadius: '0',
  mipmapLevels: '2',
};

const PERF_MOD_PATTERNS = [
  /^(sodium|embeddium)[-_].*\.jar$/i,
  /^lithium[-_].*\.jar$/i,
  /^ferritecore[-_].*\.jar$/i,
  /^entityculling[-_].*\.jar$/i,
  /^immediatelyfast[-_].*\.jar$/i,
  /^dynamic-fps[-_].*\.jar$/i,
  /^sodium-extra[-_].*\.jar$/i,
  /^krypton[-_].*\.jar$/i,
  /^badoptimizations[-_].*\.jar$/i,
  /^modernfix[-_].*\.jar$/i,
];

const DEFAULTS = {
  enabled: true,
  installPerfMods: true,
  // Off unless the player turns it on: X Client leaves their game settings alone.
  applyVideoSettings: false,
  // High can starve the NVIDIA driver thread and feel like frame skips when turning, so the
  // default is Above Normal (see boostGamePriority) and High stays opt-in.
  highPriority: false,
  minimizeLauncher: true,
  // Pin X Client to the least-busy core at lowest priority while you play (see pinLauncherToQuietCores).
  pinLauncher: true,
};

let settings = { ...DEFAULTS };
let storePath = null;
let launcherPrioritySaved = null;
let didMinimizeLauncher = false;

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
  storePath = path.join(root, 'performance.json');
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
    enabled: fromFile.enabled !== false,
    installPerfMods: fromFile.installPerfMods !== false,
    // Older builds saved true by default; only honor a value the player picked (videoChoice).
    applyVideoSettings: fromFile.videoChoice === true && fromFile.applyVideoSettings === true,
    // Honor DEFAULTS.highPriority (false) when the key was never saved.
    highPriority:
      typeof fromFile.highPriority === 'boolean'
        ? fromFile.highPriority
        : DEFAULTS.highPriority,
    minimizeLauncher: fromFile.minimizeLauncher !== false,
  };
  return getStatus();
}

function saveSettings(app, patch = {}) {
  loadSettings(app);
  const prev = { ...settings };
  for (const key of Object.keys(DEFAULTS)) {
    if (typeof patch[key] === 'boolean') settings[key] = patch[key];
  }
  const videoChoice = typeof patch.applyVideoSettings === 'boolean' || prev.applyVideoSettings === true;
  try {
    fs.writeFileSync(
      settingsFile(app),
      JSON.stringify({ ...settings, videoChoice, updatedAt: Date.now() }, null, 2),
      'utf8',
    );
  } catch {
    /* ignore */
  }
  const applied = applySettingsSideEffects(app, prev, settings);
  return { ...getStatus(), applied };
}

/**
 * When the user toggles FPS Boost options, apply disk changes immediately
 * (don't wait until the next Play click).
 */
function applySettingsSideEffects(app, prev, next) {
  const root =
    typeof app?.getPath === 'function'
      ? path.join(app.getPath('appData'), '.xclient')
      : path.join(process.env.APPDATA || process.cwd(), '.xclient');
  const result = { parkedMods: [], camera: null };

  const modsWanted =
    next.enabled !== false && next.installPerfMods !== false;
  const modsWereWanted =
    prev.enabled !== false && prev.installPerfMods !== false;

  try {
    const { parkPerformanceMods } = require('./perfMods.cjs');
    if (!modsWanted) {
      const parked = parkPerformanceMods(app, root, { loader: 'fabric' });
      result.parkedMods = parked.parked || [];
    }
  } catch {
    /* ignore */
  }

  // Turning the competitive video settings on applies them now instead of next launch.
  if (next.enabled !== false && next.applyVideoSettings === true && prev.applyVideoSettings !== true) {
    try {
      result.camera = applyVideoOptions(root, { enabled: true, applyVideo: true });
    } catch {
      /* ignore */
    }
  }

  result.modsToggledOff = Boolean(modsWereWanted && !modsWanted);
  return result;
}

function getStatus() {
  return { ok: true, ...settings };
}

function isEnabled(app) {
  loadSettings(app);
  return settings.enabled !== false;
}

function shouldInstallMods(app) {
  return isEnabled(app) && settings.installPerfMods !== false;
}

function shouldMinimizeLauncher(app) {
  return isEnabled(app) && settings.minimizeLauncher !== false;
}

function isPerformanceModJar(fileName) {
  const n = String(fileName || '').replace(/\.disabled$/i, '');
  return PERF_MOD_PATTERNS.some((re) => re.test(n));
}

function jvmFlagKey(arg) {
  const s = String(arg || '').trim();
  if (!s) return '';
  if (/^-Xmx/i.test(s) || /^-Xms/i.test(s) || /^-Xss/i.test(s)) return s.slice(0, 4).toLowerCase();
  const eq = s.indexOf('=');
  if (eq > 0) return s.slice(0, eq);
  return s.replace(/^(-XX:[+-])/, '-XX:');
}

function userHasGcFlags(args) {
  return args.some((a) => /^-XX:[+-]Use(G1|Z|Shenandoah|Parallel|Serial|ZGenerational)GC$/i.test(String(a)));
}

/**
 * Diagnostics, relative to the game's working directory (.xclient): a JVM crash leaves its report in
 * logs/ instead of vanishing, and a small rotating GC log shows whether a freeze was a collector pause.
 * Relative paths on purpose: -Xlog splits on ':', so a "C:\..." path would break the option.
 */
const DIAG_JVM_ARGS = [
  // Resource reloads nest deep on the Worker-Main threads; with the 1 MB default, 26.3 + mods overflowed
  // the stack inside jvm.dll (a hard crash, no report) instead of throwing. Only address space is reserved.
  '-Xss4M',
  '-XX:ErrorFile=logs/hs_err_pid%p.log',
  '-Xlog:gc:file=logs/gc.log:time,uptime:filecount=2,filesize=5m',
];

/**
 * G1 for every Java version. Generational ZGC (used in 1.0.16-1.0.19) crashed Java 25 inside jvm.dll
 * during resource reloads and stalled the render thread for 400-600 ms on allocation bursts
 * (opening menus, refreshing the server list, disconnecting) with a fixed Minecraft-sized heap.
 */
function mergeJvmArgs(existing = [], { enabled } = {}) {
  const user = Array.isArray(existing) ? existing.filter(Boolean) : [];
  if (!enabled) return user;
  const have = new Set(user.map(jvmFlagKey).filter(Boolean));
  const extra = [];
  for (const flag of DIAG_JVM_ARGS) {
    const key = flag.startsWith('-Xlog') ? '-Xlog' : jvmFlagKey(flag);
    if (user.some((a) => (key === '-Xlog' ? String(a).startsWith('-Xlog') : jvmFlagKey(a) === key))) continue;
    extra.push(flag);
  }
  if (userHasGcFlags(user)) return [...extra, ...user];
  const base = clientJvmArgs();
  for (const flag of base) {
    const key = jvmFlagKey(flag);
    if (key && have.has(key)) continue;
    extra.push(flag);
    if (key) have.add(key);
  }
  return [...extra, ...user];
}

function parseMemGb(value, fallback = 4) {
  const raw = String(value || '').trim().toUpperCase();
  const m = raw.match(/^(\d+(?:\.\d+)?)([GM])?$/);
  if (!m) return fallback;
  const n = Number(m[1]);
  if (!Number.isFinite(n)) return fallback;
  return m[2] === 'M' ? n / 1024 : n;
}

/** Keep RAM reserved modestly unless heap is small, smoother GC without hogging 12G+ at start. */
function boostedMinMemory(maxMem) {
  const maxGb = parseMemGb(maxMem, 4);
  if (maxGb <= 8) return String(maxMem);
  const minGb = Math.max(2, Math.min(4, Math.floor(maxGb / 2)));
  return `${minGb}G`;
}

/**
 * A heap near total RAM pushes Windows into paging, which stutters far worse than GC.
 * Only ever lowers the profile's value, and never below 4G so big packs still load.
 */
function boostedMaxMemory(maxMem, totalBytes = os.totalmem()) {
  const maxGb = parseMemGb(maxMem, 4);
  const totalGb = totalBytes / 1024 ** 3;
  const safeGb = Math.max(4, Math.floor(totalGb * 0.4));
  return maxGb > safeGb ? `${safeGb}G` : String(maxMem);
}

function upsertOptionLine(text, key, value) {
  const re = new RegExp(`^${key}:.*$`, 'm');
  const line = `${key}:${value}`;
  if (re.test(text)) return text.replace(re, () => line);
  const body = String(text || '').replace(/\s*$/, '');
  return `${body}${body ? '\n' : ''}${line}\n`;
}

function capSimulationDistance(text) {
  const m = String(text || '').match(/^simulationDistance:(\d+)\s*$/m);
  if (!m) return upsertOptionLine(text, 'simulationDistance', '8');
  const n = Number(m[1]);
  if (Number.isFinite(n) && n > 12) return upsertOptionLine(text, 'simulationDistance', '12');
  return text;
}

/** Fancy clouds down to fast; leaves clouds the player already turned off alone. */
function fastClouds(text) {
  const m = String(text || '').match(/^renderClouds:"?(\w+)"?\s*$/m);
  return m && m[1] === 'true' ? upsertOptionLine(text, 'renderClouds', '"fast"') : text;
}

function applyVideoOptions(gameDir, { enabled, applyVideo } = {}) {
  if (!enabled || applyVideo === false) return { ok: false, skipped: true };
  const file = path.join(gameDir, 'options.txt');
  let text = '';
  try {
    if (fs.existsSync(file)) text = fs.readFileSync(file, 'utf8');
  } catch {
    text = '';
  }
  for (const [key, value] of Object.entries(VIDEO_OPTIONS)) {
    text = upsertOptionLine(text, key, value);
  }
  text = capSimulationDistance(text);
  text = fastClouds(text);
  fs.mkdirSync(gameDir, { recursive: true });
  const out = text.endsWith('\n') ? text : `${text}\n`;
  fs.writeFileSync(file, out, 'utf8');
  return { ok: true };
}

/**
 * NVIDIA "Threaded Optimizations" causes camera-turn hitching with Sodium.
 * Never enable it. Also avoid forcing driver vsync-off, that fights frame pacing.
 */
function boostEnv(existing = {}, { enabled } = {}) {
  const env = { ...(existing && typeof existing === 'object' ? existing : {}) };
  // Always force off (override stale profile env that may still set 1).
  env.__GL_THREADED_OPTIMIZATIONS = '0';
  if (!enabled) return env;
  return env;
}

function cpuChunkThreads() {
  try {
    const n = os.cpus()?.length || 8;
    return Math.max(4, Math.min(8, Math.floor(n / 2)));
  } catch {
    return 6;
  }
}

/** Tune Sodium so looking around doesn't hitch on meshing / missing culling. */
function applySodiumStutterFixes(gameDir) {
  if (!gameDir) return { ok: false };
  const file = path.join(gameDir, 'config', 'sodium-options.json');
  if (!fs.existsSync(file)) return { ok: false, missing: true };
  try {
    const raw = JSON.parse(fs.readFileSync(file, 'utf8'));
    if (!raw || typeof raw !== 'object') return { ok: false };
    const performance = raw.performance && typeof raw.performance === 'object' ? { ...raw.performance } : {};
    let changed = false;
    const set = (key, value) => {
      if (performance[key] !== value) {
        performance[key] = value;
        changed = true;
      }
    };
    // ALWAYS piles deferred mesh work, spikes when the camera swings into new chunks.
    set('chunk_build_defer_mode', 'ONE_FRAME');
    // Fixed thread count: auto (0) under-builds when spinning the camera.
    set('chunk_builder_threads', cpuChunkThreads());
    set('animate_only_visible_textures', true);
    set('use_entity_culling', true);
    set('use_fog_occlusion', true);
    set('use_block_face_culling', true);
    set('use_no_error_g_l_context', false);

    if (!changed) return { ok: true, changed: false };
    raw.performance = performance;
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, `${JSON.stringify(raw, null, 2)}\n`, 'utf8');
    return { ok: true, changed: true };
  } catch {
    return { ok: false };
  }
}

/**
 * Always-on smoothness tweaks for camera flick stutter (even if "apply video" is off).
 * Caps FPS for pacing, prefers vsync, nearby chunk updates, lighter simulation distance.
 */
function applyCameraStutterFixes(gameDir) {
  if (!gameDir) return { ok: false };
  const file = path.join(gameDir, 'options.txt');
  let text = '';
  try {
    if (fs.existsSync(file)) text = fs.readFileSync(file, 'utf8');
  } catch {
    text = '';
  }
  const before = text;

  // None (0): don't rebuild nearby chunks every camera flick, "1" hitchs hard on NVIDIA+Sodium.
  text = upsertOptionLine(text, 'prioritizeChunkUpdates', '0');
  // Uncapped-with-cap: VSync half-rate traps feel like "30 FPS when I turn".
  text = upsertOptionLine(text, 'enableVsync', 'false');
  // Only repair a broken cap; never lower the player's own (a forced 144 capped 240 Hz screens).
  const fpsMatch = text.match(/^maxFps:(\d+)\s*$/m);
  const fps = fpsMatch ? Number(fpsMatch[1]) : NaN;
  if (fpsMatch && (!Number.isFinite(fps) || fps < 30)) {
    text = upsertOptionLine(text, 'maxFps', '260');
  }
  // SMP entity walls when looking around, keep entity distance low.
  text = upsertOptionLine(text, 'entityDistanceScaling', '0.5');
  text = upsertOptionLine(text, 'entityShadows', 'false');
  text = upsertOptionLine(text, 'particles', '0');
  // Keep simulation distance from eating CPU while the camera is swinging.
  text = capSimulationDistance(text);
  // Render distance is left to the player: resetting it to 12 every launch just made them raise
  // it again in-game (often to 32, which costs far more FPS than the reset ever saved).
  text = fastClouds(text);
  // Don't touch resourcePacks here: the player's in-game Selected list must persist.

  const optionsChanged = text !== before;
  if (optionsChanged) {
    fs.mkdirSync(gameDir, { recursive: true });
    fs.writeFileSync(file, text.endsWith('\n') ? text : `${text}\n`, 'utf8');
  }
  const sodium = applySodiumStutterFixes(gameDir);
  return { ok: true, optionsChanged, sodium };
}

function trySetPriority(pid, level) {
  if (!pid) return false;
  try {
    os.setPriority(pid, level);
    return true;
  } catch {
    return false;
  }
}

function boostGamePriority(pid) {
  if (!pid || settings.enabled === false) return null;
  const { PRIORITY_HIGH, PRIORITY_ABOVE_NORMAL } = os.constants.priority;
  if (settings.highPriority === false) {
    return trySetPriority(pid, PRIORITY_ABOVE_NORMAL) ? 'above normal' : null;
  }
  if (trySetPriority(pid, PRIORITY_HIGH)) return 'high';
  if (trySetPriority(pid, PRIORITY_ABOVE_NORMAL)) return 'above normal';
  if (process.platform === 'win32') {
    try {
      spawn(
        'powershell.exe',
        [
          '-NoProfile',
          '-Command',
          `try { (Get-Process -Id ${Number(pid)}).PriorityClass = 'High' } catch {}`,
        ],
        { detached: true, stdio: 'ignore', windowsHide: true },
      ).unref();
      return 'high';
    } catch {
      /* ignore */
    }
  }
  return null;
}

/**
 * The launcher used to drop itself to Below Normal here. While Minecraft loads it pegs every core
 * at Above Normal, so a Below Normal launcher got no CPU, Windows flagged it "Not Responding" and
 * sometimes closed it. It now stays at Normal; minimizing it is enough to free the GPU.
 */
function idleLauncherPriority() {
  launcherPrioritySaved = null;
}

function restoreLauncherPriority() {
  if (launcherPrioritySaved == null) return;
  try {
    os.setPriority(process.pid, launcherPrioritySaved);
  } catch {
    try {
      os.setPriority(process.pid, os.constants.priority.PRIORITY_NORMAL);
    } catch {
      /* ignore */
    }
  }
  launcherPrioritySaved = null;
}

function getMainWindows() {
  try {
    const { BrowserWindow } = require('electron');
    return BrowserWindow.getAllWindows();
  } catch {
    return [];
  }
}

function minimizeLauncherWindows() {
  if (!shouldMinimizeLauncher()) return false;
  let did = false;
  for (const win of getMainWindows()) {
    try {
      if (win.isDestroyed()) continue;
      win.minimize();
      did = true;
    } catch {
      /* ignore */
    }
  }
  didMinimizeLauncher = did;
  return did;
}

function restoreLauncherWindows() {
  if (!didMinimizeLauncher) return false;
  didMinimizeLauncher = false;
  for (const win of getMainWindows()) {
    try {
      if (win.isDestroyed()) continue;
      if (win.isMinimized()) win.restore();
      win.show();
    } catch {
      /* ignore */
    }
  }
  return true;
}

/*
 * Launcher pinning, same idea and defaults as Bunny Launcher ("Launcher only. Picks the
 * least-busy cores", cores 1, priority Lowest): once Minecraft has loaded, every X Client
 * process moves to the least-busy CPU core at the lowest priority, so the launcher never
 * competes with the game for a core. Undone when the game closes, when a new launch starts
 * (a game spawned by a pinned launcher would inherit the one-core limit), and while the
 * launcher window has focus (a starved window is what used to show "Not Responding").
 */
const PIN_CORES = 1;
let pinned = null; // { mask, cores }
const pinFocusHooked = new WeakSet();
let pinFocused = false;

const sumTimes = (t) => t.user + t.nice + t.sys + t.idle + t.irq;

/** Busy fraction of each logical CPU over `ms`, like Bunny's CPU sampling. */
function sampleCpuBusy(ms = 750) {
  const a = os.cpus();
  return new Promise((resolve) => {
    setTimeout(() => {
      const b = os.cpus();
      resolve(
        b.map((c, i) => {
          const total = sumTimes(c.times) - sumTimes(a[i].times);
          const idle = c.times.idle - a[i].times.idle;
          return total > 0 ? 1 - idle / total : 0;
        }),
      );
    }, ms);
  });
}

function launcherPids(app) {
  try {
    return [...new Set([process.pid, ...app.getAppMetrics().map((m) => m.pid)])].filter(Boolean);
  } catch {
    return [process.pid];
  }
}

/** Set affinity mask and priority class on our own processes. Resolves when Windows is done. */
function setLauncherCpu(app, mask, priorityClass) {
  if (process.platform !== 'win32') return Promise.resolve(false);
  const pids = launcherPids(app).join(',');
  const script =
    `foreach ($id in @(${pids})) { try { $p = Get-Process -Id $id -ErrorAction Stop; ` +
    `$p.ProcessorAffinity = [IntPtr]${mask}; $p.PriorityClass = '${priorityClass}' } catch {} }`;
  return new Promise((resolve) => {
    try {
      const child = spawn('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', script], {
        stdio: 'ignore',
        windowsHide: true,
      });
      child.on('exit', () => resolve(true));
      child.on('error', () => resolve(false));
    } catch {
      resolve(false);
    }
  });
}

const allCoresMask = () => {
  const n = Math.min(os.cpus().length || 1, 63);
  return 2 ** n - 1;
};

function hookPinFocus(app) {
  for (const win of getMainWindows()) {
    if (win.isDestroyed() || pinFocusHooked.has(win)) continue;
    pinFocusHooked.add(win);
    win.on('focus', () => {
      pinFocused = true;
      if (pinned) void setLauncherCpu(app, allCoresMask(), 'Normal');
    });
    win.on('blur', () => {
      pinFocused = false;
      if (pinned) void setLauncherCpu(app, pinned.mask, 'Idle');
    });
  }
}

/** Call once Minecraft has finished loading. Returns the chosen core numbers, or null. */
async function pinLauncherToQuietCores(app) {
  if (process.platform !== 'win32' || settings.enabled === false || settings.pinLauncher === false) return null;
  const count = os.cpus().length || 0;
  if (count < 4) return null;
  const busy = await sampleCpuBusy();
  const cores = busy
    .map((b, i) => [b, i])
    .sort((x, y) => x[0] - y[0])
    .slice(0, PIN_CORES)
    .map(([, i]) => i)
    .sort((x, y) => x - y);
  const mask = cores.reduce((m, i) => m + 2 ** i, 0);
  pinned = { mask, cores };
  hookPinFocus(app);
  if (!pinFocused) await setLauncherCpu(app, mask, 'Idle');
  return cores;
}

/** Back to every core at Normal. Awaited before launching so the game doesn't inherit the pin. */
async function unpinLauncher(app) {
  if (!pinned) return false;
  pinned = null;
  await setLauncherCpu(app, allCoresMask(), 'Normal');
  return true;
}

module.exports = {
  pinLauncherToQuietCores,
  unpinLauncher,
  clientJvmArgs,
  loadSettings,
  saveSettings,
  getStatus,
  isEnabled,
  shouldInstallMods,
  shouldMinimizeLauncher,
  isPerformanceModJar,
  mergeJvmArgs,
  boostedMinMemory,
  boostedMaxMemory,
  applyVideoOptions,
  applyCameraStutterFixes,
  applySodiumStutterFixes,
  applySettingsSideEffects,
  boostEnv,
  boostGamePriority,
  idleLauncherPriority,
  restoreLauncherPriority,
  minimizeLauncherWindows,
  restoreLauncherWindows,
};
