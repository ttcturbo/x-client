export type CrosshairStyle = 'cross' | 'crossdot' | 'dot' | 'circle' | 'box' | 'arrow' | 'tshape' | 'xcross';

export type CrosshairPrefs = {
  style: string;
  color: string;
  size: number;
  gap: number;
  thickness: number;
  outline: boolean;
  /** Center dot on Classic and Box */
  dot?: boolean;
  /** Red on players/hostiles, green on other mobs */
  dynamic?: boolean;
  /** Also draw in third person (F5) */
  showInF5?: boolean;
};

type Props = {
  prefs: CrosshairPrefs;
  /** Resolved paint color (accent already substituted). */
  color: string;
  className?: string;
  /** Screen pixels per Minecraft GUI pixel. The game at GUI scale 4 is 4. */
  scale?: number;
};

type Rect = [number, number, number, number];

/**
 * The crosshair as the game draws it: same rectangles as CrosshairRenderer.java, in GUI pixels
 * around the center, so the preview is exactly what you get in game.
 */
export function crosshairRects(prefs: CrosshairPrefs): Rect[] {
  const out: Rect[] = [];
  const rect = (x0: number, y0: number, x1: number, y1: number) => {
    if (x1 > x0 && y1 > y0) out.push([x0, y0, x1, y1]);
  };
  const num = (v: unknown, d: number) => (v === null || v === undefined || v === '' || !Number.isFinite(Number(v)) ? d : Number(v));
  const size = Math.max(0, Math.round(num(prefs.size, 16)));
  const gap = Math.max(0, Math.round(Number(prefs.gap) || 0));
  const t = Math.max(0, Math.round(num(prefs.thickness, 2)));
  const half = (n: number) => Math.trunc(n / 2);

  const dot = (d: number) => {
    const x0 = -half(d);
    rect(x0, x0, x0 + d, x0 + d);
  };
  const cross = () => {
    const span = Math.max(3, size | 1);
    const radius = half(span);
    const gapHalf = Math.min(half(gap), Math.max(0, radius - 1));
    const arm = Math.max(1, radius - gapHalf);
    const x0 = -half(t);
    const outer = gapHalf + arm;
    if (gapHalf <= 0) {
      rect(x0, -outer, x0 + t, outer + 1);
      rect(-outer, x0, outer + 1, x0 + t);
    } else {
      rect(x0, -outer, x0 + t, -gapHalf);
      rect(x0, gapHalf + 1, x0 + t, outer + 1);
      rect(-outer, x0, -gapHalf, x0 + t);
      rect(gapHalf + 1, x0, outer + 1, x0 + t);
    }
  };

  // Same as CrosshairRenderer.java: thickness 0 hides it, size 0 leaves only the center dot.
  if (t <= 0) return out;
  if (size <= 0 && prefs.style !== 'dot') {
    if (prefs.dot || prefs.style === 'crossdot') dot(t);
    return out;
  }
  switch (prefs.style) {
    case 'dot':
      dot(Math.max(t, 2));
      break;
    case 'circle': {
      const outer = Math.max(2, half(size));
      const inner = Math.max(0, outer - t);
      for (let y = -outer; y <= outer; y++) {
        let start: number | null = null;
        for (let x = -outer; x <= outer + 1; x++) {
          const d2 = x * x + y * y;
          // Same half-pixel ring test as CrosshairRenderer.java (no bumps at the axes).
          const inside = x <= outer && d2 <= outer * outer + outer && d2 >= (inner === 0 ? 0 : inner * inner - inner + 1);
          if (inside && start === null) start = x;
          else if (!inside && start !== null) {
            rect(start, y, x, y + 1);
            start = null;
          }
        }
      }
      break;
    }
    case 'box': {
      const h = Math.max(2, half(size));
      rect(-h, -h, h + 1, -h + t);
      rect(-h, h - t + 1, h + 1, h + 1);
      rect(-h, -h, -h + t, h + 1);
      rect(h - t + 1, -h, h + 1, h + 1);
      if (prefs.dot) dot(t);
      break;
    }
    case 'arrow': {
      const h = Math.max(3, half(size));
      const x0 = -half(t);
      rect(x0, -half(gap), x0 + t, h + 1);
      for (let i = 0; i < h; i++) rect(-(1 + i), -h + i, 2 + i, -h + i + t);
      break;
    }
    case 'tshape': {
      // Same as CrosshairRenderer.tshape: a cross without its top arm.
      const radius = half(Math.max(3, size | 1));
      const gapHalf = Math.min(half(gap), Math.max(0, radius - 1));
      const x0 = -half(t);
      rect(x0, gapHalf + (gapHalf > 0 ? 1 : 0), x0 + t, radius + 1);
      if (gapHalf <= 0) rect(-radius, x0, radius + 1, x0 + t);
      else {
        rect(-radius, x0, -gapHalf, x0 + t);
        rect(gapHalf + 1, x0, radius + 1, x0 + t);
      }
      if (prefs.dot) dot(t);
      break;
    }
    case 'xcross': {
      const radius = Math.trunc((Math.max(2, half(size)) * 7) / 10);
      const start = Math.max(1, Math.trunc((half(gap) * 7) / 10));
      const x0 = -half(t);
      for (let k = start; k <= radius; k++) {
        for (const [sx, sy] of [[1, 1], [-1, 1], [1, -1], [-1, -1]]) {
          rect(sx * k + x0, sy * k + x0, sx * k + x0 + t, sy * k + x0 + t);
        }
      }
      if (prefs.dot) dot(t);
      break;
    }
    case 'crossdot':
      cross();
      dot(t);
      break;
    default:
      cross();
      if (prefs.dot) dot(t);
  }
  return out;
}

export function CrosshairMark({ prefs, color, className, scale = 2 }: Props) {
  const rects = crosshairRects(prefs);
  const outline = prefs.outline !== false;
  let ext = 4;
  for (const [x0, y0, x1, y1] of rects) ext = Math.max(ext, -x0, -y0, x1, y1);
  ext += 2;
  const span = ext * 2;

  return (
    <div className={['crosshair-mark', className || ''].filter(Boolean).join(' ')} aria-hidden="true">
      <svg
        width={span * scale}
        height={span * scale}
        viewBox={`${-ext} ${-ext} ${span} ${span}`}
        shapeRendering="crispEdges"
      >
        {outline &&
          rects.map(([x0, y0, x1, y1], i) => (
            <rect key={`o${i}`} x={x0 - 1} y={y0 - 1} width={x1 - x0 + 2} height={y1 - y0 + 2} fill="#000" />
          ))}
        {rects.map(([x0, y0, x1, y1], i) => (
          <rect key={`f${i}`} x={x0} y={y0} width={x1 - x0} height={y1 - y0} style={{ fill: color }} />
        ))}
      </svg>
    </div>
  );
}

export function resolveCrosshairPaintColor(colorPref: string, accentColor: string): string {
  const c = String(colorPref || 'accent').toLowerCase();
  // Prefer live CSS accent (supports rainbow animation); fall back to stored hex.
  if (c === 'accent') return 'var(--accent, ' + (accentColor || '#a855f7') + ')';
  return colorPref || '#ffffff';
}
