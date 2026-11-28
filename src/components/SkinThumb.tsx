import { useEffect, useRef } from 'react';
import { drawHat } from '../skinTexture';

type Props = {
  /** Skin texture (64×64 or legacy 64×32), data URL or http */
  src: string;
  className?: string;
  title?: string;
};

type Rect = [sx: number, sy: number, w: number, h: number];

/** Each body part's front face, base layer then overlay, and where it goes on a 16×32 figure. */
function parts(slim: boolean, legacy: boolean): { base: Rect; over?: Rect; dx: number; dy: number; mirror?: boolean }[] {
  const arm = slim ? 3 : 4;
  return [
    { base: [8, 8, 8, 8], over: [40, 8, 8, 8], dx: 4, dy: 0 },
    { base: [20, 20, 8, 12], over: legacy ? undefined : [20, 36, 8, 12], dx: 4, dy: 8 },
    // Player's right side appears on the viewer's left.
    { base: [44, 20, arm, 12], over: legacy ? undefined : [44, 36, arm, 12], dx: 4 - arm, dy: 8 },
    legacy
      ? { base: [44, 20, arm, 12], dx: 12, dy: 8, mirror: true }
      : { base: [36, 52, arm, 12], over: [52, 52, arm, 12], dx: 12, dy: 8 },
    { base: [4, 20, 4, 12], over: legacy ? undefined : [4, 36, 4, 12], dx: 4, dy: 20 },
    legacy
      ? { base: [4, 20, 4, 12], dx: 8, dy: 20, mirror: true }
      : { base: [20, 52, 4, 12], over: [4, 52, 4, 12], dx: 8, dy: 20 },
  ];
}

/** Slim skins leave the 4th arm column transparent; a cross-origin image can't be read, so it counts as classic. */
function detectSlim(img: HTMLImageElement): boolean {
  try {
    const c = document.createElement('canvas');
    c.width = img.naturalWidth;
    c.height = img.naturalHeight;
    const ctx = c.getContext('2d');
    if (!ctx) return false;
    ctx.drawImage(img, 0, 0);
    const scale = img.naturalWidth / 64;
    const alpha = ctx.getImageData(Math.floor(54 * scale), Math.floor(24 * scale), 1, 1).data[3];
    return alpha === 0;
  } catch {
    return false;
  }
}

/** Flat front-facing render of a skin, instead of showing the raw texture sheet. */
export function SkinThumb({ src, className, title }: Props) {
  const ref = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    let cancelled = false;
    const img = new Image();
    img.onload = () => {
      if (cancelled) return;
      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      const scale = img.naturalWidth / 64;
      const legacy = img.naturalHeight * 2 === img.naturalWidth;
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      ctx.imageSmoothingEnabled = false;
      const hat = drawHat(img);
      for (const [n, p] of parts(detectSlim(img), legacy).entries()) {
        const over = n === 0 && !hat ? undefined : p.over;
        for (const r of over ? [p.base, over] : [p.base]) {
          const [sx, sy, w, h] = r;
          ctx.save();
          if (p.mirror) {
            ctx.translate(p.dx * 4 + w * 2, 0);
            ctx.scale(-1, 1);
          }
          // Overlays sit one pixel proud on the real model; a 1px outset reads the same here.
          const grow = r === over ? 0.5 : 0;
          ctx.drawImage(img, sx * scale, sy * scale, w * scale, h * scale, (p.dx - grow) * 2, (p.dy - grow) * 2, (w + grow * 2) * 2, (h + grow * 2) * 2);
          ctx.restore();
        }
      }
    };
    img.onerror = () => {
      if (cancelled) return;
      canvas.getContext('2d')?.clearRect(0, 0, canvas.width, canvas.height);
    };
    img.src = src;
    return () => {
      cancelled = true;
    };
  }, [src]);

  // 16×32 figure drawn at 2× so the half-pixel overlay outset stays crisp.
  return <canvas ref={ref} className={className || 'skin-thumb'} width={32} height={64} title={title} aria-hidden />;
}
