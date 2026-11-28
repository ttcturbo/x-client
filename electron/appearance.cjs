const path = require('path');
const fs = require('fs');

const DEFAULTS = {
  uiScale: 100,
  accentColor: '#a855f7',
  accentMode: 'solid',
  militaryTime: false,
};

function appearancePath(app) {
  return path.join(app.getPath('appData'), '.xclient', 'appearance.json');
}

function normalizeHex(input) {
  const raw = String(input || '').trim();
  if (/^#[0-9a-fA-F]{6}$/.test(raw)) return raw.toLowerCase();
  if (/^#[0-9a-fA-F]{3}$/.test(raw)) {
    const r = raw[1];
    const g = raw[2];
    const b = raw[3];
    return `#${r}${r}${g}${g}${b}${b}`.toLowerCase();
  }
  return DEFAULTS.accentColor;
}

function hexToRgb(hex) {
  const h = normalizeHex(hex).slice(1);
  return {
    r: parseInt(h.slice(0, 2), 16),
    g: parseInt(h.slice(2, 4), 16),
    b: parseInt(h.slice(4, 6), 16),
  };
}

function mixRgb(a, b, t) {
  return {
    r: Math.round(a.r + (b.r - a.r) * t),
    g: Math.round(a.g + (b.g - a.g) * t),
    b: Math.round(a.b + (b.b - a.b) * t),
  };
}

function rgbToHex({ r, g, b }) {
  return (
    '#' +
    [r, g, b]
      .map((n) => Math.max(0, Math.min(255, n)).toString(16).padStart(2, '0'))
      .join('')
  );
}

function relativeLuminance({ r, g, b }) {
  const toLin = (c) => {
    const s = c / 255;
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * toLin(r) + 0.7152 * toLin(g) + 0.0722 * toLin(b);
}

function onAccentInk(rgb) {
  return relativeLuminance(rgb) > 0.38 ? '#111113' : '#ffffff';
}

function loadAppearance(app) {
  try {
    const file = appearancePath(app);
    if (!fs.existsSync(file)) return { ...DEFAULTS };
    const raw = JSON.parse(fs.readFileSync(file, 'utf8'));
    return {
      uiScale:
        typeof raw.uiScale === 'number' && Number.isFinite(raw.uiScale)
          ? Math.min(125, Math.max(75, Math.round(raw.uiScale)))
          : DEFAULTS.uiScale,
      accentColor: normalizeHex(raw.accentColor || DEFAULTS.accentColor),
      accentMode: raw.accentMode === 'rainbow' ? 'rainbow' : 'solid',
      militaryTime: Boolean(raw.militaryTime),
    };
  } catch {
    return { ...DEFAULTS };
  }
}

function saveAppearance(app, patch = {}) {
  const next = { ...loadAppearance(app), ...(patch || {}) };
  next.uiScale =
    typeof next.uiScale === 'number' && Number.isFinite(next.uiScale)
      ? Math.min(125, Math.max(75, Math.round(next.uiScale)))
      : DEFAULTS.uiScale;
  next.accentColor = normalizeHex(next.accentColor);
  next.accentMode = next.accentMode === 'rainbow' ? 'rainbow' : 'solid';
  next.militaryTime = Boolean(next.militaryTime);
  try {
    fs.mkdirSync(path.dirname(appearancePath(app)), { recursive: true });
    fs.writeFileSync(appearancePath(app), JSON.stringify(next, null, 2), 'utf8');
  } catch {
    /* ignore */
  }
  return next;
}

function accentCssSnippet(prefs) {
  const accent = normalizeHex(prefs?.accentColor || DEFAULTS.accentColor);
  const mode = prefs?.accentMode === 'rainbow' ? 'rainbow' : 'solid';
  if (mode === 'rainbow') {
    return `
      document.documentElement.classList.add('accent-rainbow');
      document.documentElement.dataset.accentMode = 'rainbow';
      ['--accent','--accent-bright','--accent-deep','--accent-soft','--accent-rgb','--line-accent','--on-accent','--on-accent-deep','--purple','--purple-bright','--purple-deep'].forEach((k) => {
        document.documentElement.style.removeProperty(k);
      });
    `;
  }
  const rgb = hexToRgb(accent);
  const bright = rgbToHex(mixRgb(rgb, { r: 255, g: 255, b: 255 }, 0.28));
  const deepRgb = mixRgb(rgb, { r: 0, g: 0, b: 0 }, 0.28);
  const deep = rgbToHex(deepRgb);
  const soft = `rgba(${rgb.r}, ${rgb.g}, ${rgb.b}, 0.14)`;
  const lineAccent = `rgba(${rgb.r}, ${rgb.g}, ${rgb.b}, 0.45)`;
  const rgbTriplet = `${rgb.r}, ${rgb.g}, ${rgb.b}`;
  const onAccent = onAccentInk(rgb);
  const onAccentDeep = onAccentInk(deepRgb);
  return `
      document.documentElement.classList.remove('accent-rainbow');
      document.documentElement.dataset.accentMode = 'solid';
      document.documentElement.style.setProperty('--accent', ${JSON.stringify(accent)});
      document.documentElement.style.setProperty('--accent-bright', ${JSON.stringify(bright)});
      document.documentElement.style.setProperty('--accent-deep', ${JSON.stringify(deep)});
      document.documentElement.style.setProperty('--accent-soft', ${JSON.stringify(soft)});
      document.documentElement.style.setProperty('--accent-rgb', ${JSON.stringify(rgbTriplet)});
      document.documentElement.style.setProperty('--line-accent', ${JSON.stringify(lineAccent)});
      document.documentElement.style.setProperty('--on-accent', ${JSON.stringify(onAccent)});
      document.documentElement.style.setProperty('--on-accent-deep', ${JSON.stringify(onAccentDeep)});
      document.documentElement.style.setProperty('--purple', ${JSON.stringify(accent)});
      document.documentElement.style.setProperty('--purple-bright', ${JSON.stringify(bright)});
      document.documentElement.style.setProperty('--purple-deep', ${JSON.stringify(deep)});
  `;
}

module.exports = {
  loadAppearance,
  saveAppearance,
  accentCssSnippet,
  DEFAULTS,
};
