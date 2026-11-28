/**
 * Turns an ordinary picture (a logo, an emoji, a photo) into a real Minecraft cape texture,
 * so it shows up on the player's back instead of being smeared across the cape's UV layout.
 *
 * Cape sheet layout (in units of width/64): the panel seen from behind is 10×16 at (1,1),
 * the elytra's two big faces are 10×20 at (24,2) and (36,2). Everything else gets a solid colour.
 */

const SHEET_W = 512; // 64 units × 8 px — sharp enough for pictures, small enough to upload
const MAX_BYTES = 250 * 1024;

export function loadImage(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error('Could not read that image.'));
    img.src = src;
  });
}

/** True when the image already uses the Minecraft cape layout (64×32-style or legacy 22×17-style). */
export function isCapeLayout(w: number, h: number): boolean {
  if (w === h * 2 && w >= 64 && w % 64 === 0) return true;
  // Animated cape: 2:1 frames stacked top to bottom.
  if (w >= 64 && w % 64 === 0 && h > w / 2 && h % (w / 2) === 0) return true;
  return w % 22 === 0 && h % 17 === 0 && w / 22 === h / 17;
}

/** Average colour of the visible pixels, pushed toward black so the picture stands out. */
function backdropColour(img: HTMLImageElement): string {
  const c = document.createElement('canvas');
  c.width = 32;
  c.height = 32;
  const ctx = c.getContext('2d');
  if (!ctx) return '#141418';
  ctx.drawImage(img, 0, 0, 32, 32);
  let r = 0;
  let g = 0;
  let b = 0;
  let n = 0;
  try {
    const d = ctx.getImageData(0, 0, 32, 32).data;
    for (let i = 0; i < d.length; i += 4) {
      if (d[i + 3] < 128) continue;
      r += d[i];
      g += d[i + 1];
      b += d[i + 2];
      n++;
    }
  } catch {
    return '#141418';
  }
  if (!n) return '#141418';
  const dark = (v: number) => Math.round((v / n) * 0.22 + 14);
  return `rgb(${dark(r)}, ${dark(g)}, ${dark(b)})`;
}

/** Draws `img` scaled to fit (letterboxed, never cropped) inside the rectangle. */
function drawContained(ctx: CanvasRenderingContext2D, img: HTMLImageElement, x: number, y: number, w: number, h: number) {
  const s = Math.min(w / img.naturalWidth, h / img.naturalHeight);
  const dw = img.naturalWidth * s;
  const dh = img.naturalHeight * s;
  ctx.drawImage(img, x + (w - dw) / 2, y + (h - dh) / 2, dw, dh);
}

function render(img: HTMLImageElement, sheetW: number): string {
  const u = sheetW / 64;
  const canvas = document.createElement('canvas');
  canvas.width = sheetW;
  canvas.height = sheetW / 2;
  const ctx = canvas.getContext('2d');
  if (!ctx) throw new Error('Canvas unavailable');
  ctx.imageSmoothingEnabled = true;
  ctx.imageSmoothingQuality = 'high';
  const bg = backdropColour(img);

  // Cape box (edges, inside, top/bottom) and elytra area in the backdrop colour.
  ctx.fillStyle = bg;
  ctx.fillRect(0, 0, 22 * u, 17 * u);
  ctx.fillRect(22 * u, 0, 24 * u, 22 * u);

  // The panel everyone sees on your back, and the outside of the elytra wings.
  drawContained(ctx, img, 1 * u + u * 0.5, 1 * u + u * 0.5, 9 * u, 15 * u);
  // Both large faces of the elytra wing (outside and inside), so it reads from any side.
  drawContained(ctx, img, 24 * u + u * 0.5, 2 * u + u * 0.5, 9 * u, 19 * u);
  drawContained(ctx, img, 36 * u + u * 0.5, 2 * u + u * 0.5, 9 * u, 19 * u);
  return canvas.toDataURL('image/png');
}

function dataUrlBytes(dataUrl: string): number {
  const b64 = dataUrl.slice(dataUrl.indexOf(',') + 1);
  return Math.floor((b64.length * 3) / 4);
}

/**
 * Returns a PNG data URL of a proper cape texture made from `src`, or null when `src`
 * already is a cape texture (then it should be used as-is).
 */
export async function pictureToCapeTexture(src: string): Promise<string | null> {
  const img = await loadImage(src);
  if (isCapeLayout(img.naturalWidth, img.naturalHeight)) return null;
  for (const w of [SHEET_W, 256, 128]) {
    const out = render(img, w);
    if (dataUrlBytes(out) <= MAX_BYTES) return out;
  }
  return render(img, 64);
}
