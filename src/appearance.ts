import { syncAccentIcon } from './accentIcon';
/** Launcher chrome appearance (UI scale + accent). Not applied to the game. */

export const UI_SCALE_KEY = 'xclient.uiScale';
export const ACCENT_COLOR_KEY = 'xclient.accentColor';
export const ACCENT_MODE_KEY = 'xclient.accentMode';
export const MILITARY_TIME_KEY = 'xclient.militaryTime';
export const KILL_LOGS_KEY = 'xclient.logs.killFilter';

export const UI_SCALE_MIN = 75;
export const UI_SCALE_MAX = 125;
export const UI_SCALE_DEFAULT = 100;

export const ACCENT_PRESETS = [
  { id: 'purple', label: 'Purple', color: '#a855f7' },
  { id: 'blue', label: 'Blue', color: '#3b82f6' },
  { id: 'cyan', label: 'Cyan', color: '#22d3ee' },
  { id: 'green', label: 'Green', color: '#34d399' },
  { id: 'amber', label: 'Amber', color: '#f59e0b' },
  { id: 'rose', label: 'Rose', color: '#f43f5e' },
  { id: 'white', label: 'White', color: '#e5e7eb' },
] as const;

export type AccentMode = 'solid' | 'rainbow';

export type AppearancePrefs = {
  uiScale: number;
  accentColor: string;
  accentMode: AccentMode;
  militaryTime: boolean;
};

export function formatClock(date: Date = new Date(), military = loadAppearance().militaryTime) {
  return date.toLocaleTimeString([], {
    hour12: !military,
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  });
}

function clampScale(n: number) {
  if (!Number.isFinite(n)) return UI_SCALE_DEFAULT;
  return Math.min(UI_SCALE_MAX, Math.max(UI_SCALE_MIN, Math.round(n)));
}

function normalizeHex(input: string) {
  const raw = String(input || '').trim();
  if (/^#[0-9a-fA-F]{6}$/.test(raw)) return raw.toLowerCase();
  if (/^#[0-9a-fA-F]{3}$/.test(raw)) {
    const r = raw[1];
    const g = raw[2];
    const b = raw[3];
    return `#${r}${r}${g}${g}${b}${b}`.toLowerCase();
  }
  return '#a855f7';
}

function hexToRgb(hex: string) {
  const h = normalizeHex(hex).slice(1);
  return {
    r: parseInt(h.slice(0, 2), 16),
    g: parseInt(h.slice(2, 4), 16),
    b: parseInt(h.slice(4, 6), 16),
  };
}

function mixRgb(a: { r: number; g: number; b: number }, b: { r: number; g: number; b: number }, t: number) {
  return {
    r: Math.round(a.r + (b.r - a.r) * t),
    g: Math.round(a.g + (b.g - a.g) * t),
    b: Math.round(a.b + (b.b - a.b) * t),
  };
}

function rgbToHex({ r, g, b }: { r: number; g: number; b: number }) {
  return (
    '#' +
    [r, g, b]
      .map((n) => Math.max(0, Math.min(255, n)).toString(16).padStart(2, '0'))
      .join('')
  );
}

function relativeLuminance({ r, g, b }: { r: number; g: number; b: number }) {
  const toLin = (c: number) => {
    const s = c / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * toLin(r) + 0.7152 * toLin(g) + 0.0722 * toLin(b);
}

/** Ink on a filled accent surface. Light swatches (White, Cyan, …) get black. */
function onAccentInk(rgb: { r: number; g: number; b: number }) {
  return relativeLuminance(rgb) > 0.38 ? '#111113' : '#ffffff';
}

export function loadAppearance(): AppearancePrefs {
  try {
    const uiScale = clampScale(Number(localStorage.getItem(UI_SCALE_KEY) || UI_SCALE_DEFAULT));
    const accentColor = normalizeHex(localStorage.getItem(ACCENT_COLOR_KEY) || '#a855f7');
    const modeRaw = localStorage.getItem(ACCENT_MODE_KEY) || 'solid';
    const accentMode: AccentMode = modeRaw === 'rainbow' ? 'rainbow' : 'solid';
    const militaryTime = localStorage.getItem(MILITARY_TIME_KEY) === '1';
    return { uiScale, accentColor, accentMode, militaryTime };
  } catch {
    return { uiScale: UI_SCALE_DEFAULT, accentColor: '#a855f7', accentMode: 'solid', militaryTime: false };
  }
}

export function saveAppearance(patch: Partial<AppearancePrefs>): AppearancePrefs {
  const next = { ...loadAppearance(), ...patch };
  next.uiScale = clampScale(next.uiScale);
  next.accentColor = normalizeHex(next.accentColor);
  next.accentMode = next.accentMode === 'rainbow' ? 'rainbow' : 'solid';
  next.militaryTime = Boolean(next.militaryTime);
  try {
    localStorage.setItem(UI_SCALE_KEY, String(next.uiScale));
    localStorage.setItem(ACCENT_COLOR_KEY, next.accentColor);
    localStorage.setItem(ACCENT_MODE_KEY, next.accentMode);
    localStorage.setItem(MILITARY_TIME_KEY, next.militaryTime ? '1' : '0');
  } catch {
    /* ignore */
  }
  applyAppearance(next, { animateScale: false });
  // Mirror into %APPDATA%\.xclient for mod-menu overlay accents.
  void window.xclient?.setAppearance?.(next);
  return next;
}

/** Last committed target scale (fraction). Used when computed style is unavailable. */
let lastUiScale = 1;

const UI_SCALE_TRANSFORM_MS = 240;

function prefersReducedMotion() {
  try {
    return typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches;
  } catch {
    return false;
  }
}

/** Read the live transform scale (handles mid-animation slider moves). */
function readVisualScale(el: HTMLElement): number {
  try {
    const t = getComputedStyle(el).transform;
    if (!t || t === 'none') return lastUiScale;
    if (t.startsWith('matrix3d(')) {
      const parts = t.slice(9, -1).split(',').map((v) => Number(v.trim()));
      const sx = Math.abs(parts[0] ?? 0);
      return sx > 0.01 ? sx : lastUiScale;
    }
    if (t.startsWith('matrix(')) {
      const parts = t.slice(7, -1).split(',').map((v) => Number(v.trim()));
      const sx = Math.abs(parts[0] ?? 0);
      return sx > 0.01 ? sx : lastUiScale;
    }
  } catch {
    /* ignore */
  }
  return lastUiScale;
}

/**
 * Compensated UI scale on #app-scale:
 * - width/height = 100%/scale update instantly (never transitioned)
 * - transform: scale(...) eases (~240ms) so the chrome grows/shrinks smoothly
 * Host clips overflow; origin stays top-left.
 */
export function applyUiScale(scalePct: number, options?: { animate?: boolean }) {
  const target = clampScale(scalePct) / 100;
  const root = document.documentElement;
  const animate =
    Boolean(options?.animate) && !prefersReducedMotion() && Math.abs(lastUiScale - target) > 0.0001;

  // Box compensation always commits to the target immediately.
  root.style.setProperty('--ui-scale', String(target));
  root.style.setProperty('--ui-scale-box', String(target));
  root.style.setProperty('--ui-scale-visual', String(target));

  // Avoid Chromium zoom: it reflows the layout viewport and jumps chrome.
  const style = root.style as CSSStyleDeclaration & { zoom?: string };
  if (style.zoom != null && style.zoom !== '') {
    style.zoom = '';
  }

  const el = document.getElementById('app-scale');
  if (!el) {
    lastUiScale = target;
    return;
  }

  // Instant layout size: never animated (avoids morphing vs transform).
  el.style.width = `calc(100% / ${target})`;
  el.style.height = `calc(100% / ${target})`;

  if (animate) {
    const from = readVisualScale(el);
    el.style.transition = 'none';
    el.style.transform = `scale(${from})`;
    // Force style flush so the next transform change transitions.
    void el.offsetWidth;
    el.style.transition = `transform ${UI_SCALE_TRANSFORM_MS}ms ease-out`;
    el.style.transform = `scale(${target})`;
  } else if (Math.abs(lastUiScale - target) > 0.0001 || !el.style.transform) {
    el.style.transition = 'none';
    el.style.transform = `scale(${target})`;
    void el.offsetWidth;
    el.style.transition = `transform ${UI_SCALE_TRANSFORM_MS}ms ease-out`;
  }

  lastUiScale = target;
}

export function applyAppearance(
  prefs: AppearancePrefs = loadAppearance(),
  options?: { animateScale?: boolean },
) {
  const root = document.documentElement;
  applyUiScale(prefs.uiScale, { animate: Boolean(options?.animateScale) });

  root.dataset.accentMode = prefs.accentMode;
  const rainbow = prefs.accentMode === 'rainbow';
  root.classList.toggle('accent-rainbow', rainbow);

  // Inline accent vars beat stylesheet rules, clear them in rainbow so hue animation works.
  const accentVars = [
    '--accent',
    '--accent-bright',
    '--accent-deep',
    '--accent-soft',
    '--accent-rgb',
    '--line-accent',
    '--on-accent',
    '--on-accent-deep',
    '--purple',
    '--purple-bright',
    '--purple-deep',
  ] as const;

  if (rainbow) {
    for (const key of accentVars) root.style.removeProperty(key);
    syncAccentIcon(null);
  } else {
    const accent = normalizeHex(prefs.accentColor);
    syncAccentIcon(accent);
    const rgb = hexToRgb(accent);
    const bright = rgbToHex(mixRgb(rgb, { r: 255, g: 255, b: 255 }, 0.28));
    const deepRgb = mixRgb(rgb, { r: 0, g: 0, b: 0 }, 0.28);
    const deep = rgbToHex(deepRgb);
    const soft = `rgba(${rgb.r}, ${rgb.g}, ${rgb.b}, 0.14)`;
    const rgbTriplet = `${rgb.r}, ${rgb.g}, ${rgb.b}`;
    const lineAccent = `rgba(${rgb.r}, ${rgb.g}, ${rgb.b}, 0.45)`;
    root.style.setProperty('--accent', accent);
    root.style.setProperty('--accent-bright', bright);
    root.style.setProperty('--accent-deep', deep);
    root.style.setProperty('--accent-soft', soft);
    root.style.setProperty('--accent-rgb', rgbTriplet);
    root.style.setProperty('--line-accent', lineAccent);
    root.style.setProperty('--on-accent', onAccentInk(rgb));
    root.style.setProperty('--on-accent-deep', onAccentInk(deepRgb));
    root.style.setProperty('--purple', accent);
    root.style.setProperty('--purple-bright', bright);
    root.style.setProperty('--purple-deep', deep);
  }
}

export function loadKillLogsFilter(): boolean {
  try {
    return localStorage.getItem(KILL_LOGS_KEY) === '1';
  } catch {
    return false;
  }
}

export function saveKillLogsFilter(enabled: boolean) {
  try {
    localStorage.setItem(KILL_LOGS_KEY, enabled ? '1' : '0');
  } catch {
    /* ignore */
  }
}

/** Minecraft / X Client death & kill-like log lines. */
export function isKillLogLine(text: string) {
  const t = String(text || '');
  return (
    /\b(was slain by|was shot by|was killed by|was blown up by|was fireballed by|was pummeled by|was burnt to a crisp whilst fighting|was killed trying to hurt|hit the ground too hard|fell from a high place|fell out of the world|drowned|burned to death|blew up|was squashed|starved to death|suffocated in a wall|experienced kinetic energy|didn't want to live|was poked to death|was impaled|was stung to death|withered away|was frozen to death)\b/i.test(
      t,
    ) ||
    /\b(killed|death|died|slain|eliminated)\b/i.test(t) ||
    /\[(?:CHAT|System)\]\s*.*\b(killed|slain|died)\b/i.test(t)
  );
}
