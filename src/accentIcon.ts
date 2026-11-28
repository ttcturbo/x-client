import { X_PATH_D, X_SLITS } from './data/xMark';

/**
 * Re-tint the window / taskbar icon and favicon to the current accent.
 * The .exe file icon itself is baked at build time and cannot change.
 */

const DEFAULT_ACCENT = '#a855f7';
const SIZE = 256;

let timer: ReturnType<typeof setTimeout> | null = null;
let lastKey = '';

function mix(a: string, b: string, t: number) {
  const pa = parseInt(a.slice(1), 16);
  const pb = parseInt(b.slice(1), 16);
  const ch = (shift: number) =>
    Math.round(((pa >> shift) & 255) * (1 - t) + ((pb >> shift) & 255) * t);
  return `#${[16, 8, 0].map((s) => ch(s).toString(16).padStart(2, '0')).join('')}`;
}

function iconSvg(accent: string) {
  const bright = mix(accent, '#ffffff', 0.28);
  const deep = mix(accent, '#000000', 0.28);
  const rim = mix(bright, '#ffffff', 0.45);
  const slit = mix(deep, '#050508', 0.55);
  const slits = X_SLITS.map(
    (d) => `<path d="${d}" fill="${slit}" stroke="${rim}" stroke-width="5" stroke-linejoin="round"/>`,
  ).join('');
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="${SIZE}" height="${SIZE}">
  <defs>
    <filter id="g" x="-30%" y="-30%" width="160%" height="160%"><feGaussianBlur stdDeviation="26"/></filter>
    <linearGradient id="b" x1="140" y1="150" x2="900" y2="880" gradientUnits="userSpaceOnUse">
      <stop stop-color="${mix(bright, accent, 0.3)}"/><stop offset="0.5" stop-color="${accent}"/><stop offset="1" stop-color="${mix(accent, deep, 0.2)}"/>
    </linearGradient>
    <clipPath id="c"><path d="${X_PATH_D}"/></clipPath>
  </defs>
  <rect width="1024" height="1024" rx="180" fill="#050507"/>
  <path d="${X_PATH_D}" fill="${accent}" opacity="0.6" filter="url(#g)"/>
  <path d="${X_PATH_D}" fill="url(#b)" stroke="${rim}" stroke-width="12"/>
  <g clip-path="url(#c)">${slits}</g>
</svg>`;
}

async function renderPng(accent: string): Promise<string> {
  const img = new Image();
  img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(iconSvg(accent))}`;
  await img.decode();
  const canvas = document.createElement('canvas');
  canvas.width = SIZE;
  canvas.height = SIZE;
  canvas.getContext('2d')!.drawImage(img, 0, 0, SIZE, SIZE);
  return canvas.toDataURL('image/png');
}

/** Debounced so dragging the colour picker doesn't flood the main process. */
export function syncAccentIcon(accent: string | null) {
  const color = /^#[0-9a-f]{6}$/i.test(accent || '') ? accent! : DEFAULT_ACCENT;
  if (color === lastKey) return;
  if (timer) clearTimeout(timer);
  timer = setTimeout(() => {
    lastKey = color;
    void renderPng(color)
      .then((png) => {
        let link = document.querySelector<HTMLLinkElement>('link[rel="icon"]');
        if (!link) {
          link = document.createElement('link');
          link.rel = 'icon';
          document.head.appendChild(link);
        }
        link.type = 'image/png';
        link.href = png;
        return window.xclient?.setWindowIcon?.(png);
      })
      .catch(() => {
        lastKey = '';
      });
  }, 250);
}
