/**
 * Animated capes: 2:1 frames stacked top to bottom, one frame every 100 ms, the same format
 * Cape Provider plays in game. A normal cape is simply one frame.
 */
import type { SkinViewer } from 'skinview3d';

export const CAPE_FRAME_MS = 100;

/** Number of frames in a cape sheet of this size (1 for a normal cape). */
export function capeFrameCount(w: number, h: number): number {
  if (w < 64 || h <= w / 2 || h % (w / 2) !== 0) return 1;
  return h / (w / 2);
}

/** The frame to show right now, so every animated cape on screen stays in step. */
export function currentCapeFrame(frames: number): number {
  return frames > 1 ? Math.floor(Date.now() / CAPE_FRAME_MS) % frames : 0;
}

/**
 * Calls `draw(frame)` now and then on every frame change while there is more than one frame.
 * Returns a stop function.
 */
export function runCapeFrames(frames: number, draw: (frame: number) => void): () => void {
  let last = -1;
  const tick = () => {
    const f = currentCapeFrame(frames);
    if (f !== last) {
      last = f;
      draw(f);
    }
  };
  tick();
  if (frames <= 1) return () => {};
  const id = window.setInterval(tick, CAPE_FRAME_MS / 2);
  return () => window.clearInterval(id);
}

function loadImage(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error('Could not load cape'));
    img.src = src;
  });
}

/**
 * Puts a cape on a skinview3d player and keeps animated capes playing.
 * Returns a stop function (call it before loading another cape).
 */
export async function playCapeOnViewer(
  viewer: SkinViewer,
  url: string,
  options: { backEquipment?: 'cape' | 'elytra' } = {},
): Promise<() => void> {
  const img = await loadImage(url);
  const w = img.naturalWidth;
  const frames = capeFrameCount(w, img.naturalHeight);
  if (frames <= 1) {
    viewer.loadCape(img, options);
    return () => {};
  }
  const fh = w / 2;
  const canvas = document.createElement('canvas');
  canvas.width = w;
  canvas.height = fh;
  const ctx = canvas.getContext('2d');
  if (!ctx) {
    viewer.loadCape(img, options);
    return () => {};
  }
  let first = true;
  return runCapeFrames(frames, (f) => {
    ctx.clearRect(0, 0, w, fh);
    ctx.drawImage(img, 0, f * fh, w, fh, 0, 0, w, fh);
    viewer.loadCape(canvas, first ? options : { ...options, makeVisible: false });
    first = false;
  });
}
