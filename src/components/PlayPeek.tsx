import { useEffect, useRef } from 'react';
import type { MsProfile } from '../types/xclient';
import { drawHat } from '../skinTexture';
import { setDragBuddySkin } from '../dragBuddy';

type Props = {
  account: MsProfile | null;
  /** Bump to make the character pop up again (e.g. on hover). */
  pokeKey: number;
};

// Timeline, ms: rise, wave, sink.
const RISE = 380;
const WAVE = 1500;
const SINK = 420;
const TOTAL = RISE + WAVE + SINK;
/** Also pops up on its own every so often. */
const IDLE_REPEAT_MS = 45000;
/** Pixel scale of the drawn figure inside the canvas. */
const PX = 2;

const easeOut = (t: number) => 1 - (1 - t) ** 3;
const easeIn = (t: number) => t * t * t;

/**
 * The player's skin, drawn flat in 2D (no WebGL in the sidebar): head, shoulders and a
 * waving right arm, rising out of the bottom of the Play button and sinking back down.
 */
export function PlayPeek({ account, pokeKey }: Props) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const imgRef = useRef<HTMLImageElement | null>(null);
  const hatRef = useRef(true);
  const startRef = useRef<number | null>(null);
  const rafRef = useRef<number | null>(null);
  const uuid = account?.uuid?.replace(/-/g, '') || '';

  const draw = (t: number) => {
    const canvas = canvasRef.current;
    const img = imgRef.current;
    const ctx = canvas?.getContext('2d');
    if (!canvas || !ctx) return;
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    if (!img || t < 0 || t >= TOTAL) return;

    // How far up the figure is: 0 = hidden below the edge, 1 = fully peeking.
    const up = t < RISE ? easeOut(t / RISE) : t < RISE + WAVE ? 1 : 1 - easeIn((t - RISE - WAVE) / SINK);
    const waveT = Math.max(0, Math.min(1, (t - RISE) / WAVE));
    // Arm lifts, waves three times, lowers again.
    const lift = Math.min(1, waveT * 6, (1 - waveT) * 6);
    const swing = Math.sin(waveT * Math.PI * 6) * 0.35;

    const scale = img.naturalWidth / 64;
    const legacy = img.naturalHeight * 2 === img.naturalWidth;
    const part = (sx: number, sy: number, w: number, h: number, dx: number, dy: number) =>
      ctx.drawImage(img, sx * scale, sy * scale, w * scale, h * scale, dx * PX, dy * PX, w * PX, h * PX);

    const hiddenY = canvas.height / PX + 1;
    const shownY = 3;
    const top = hiddenY + (shownY - hiddenY) * up;
    // Sit against the right edge; the space on the left is for the raised arm.
    const left = canvas.width / PX - 18;

    ctx.imageSmoothingEnabled = false;
    ctx.save();
    ctx.translate(0, top * PX);
    // Body + jacket, then the resting left arm (viewer's right).
    part(20, 20, 8, 12, left + 4, 8);
    if (!legacy) part(20, 36, 8, 12, left + 4, 8);
    if (legacy) {
      // 64×32 skins have no separate left arm; reuse the right one.
      part(44, 20, 4, 12, left + 12, 8);
    } else {
      part(36, 52, 4, 12, left + 12, 8);
      part(52, 52, 4, 12, left + 12, 8);
    }
    // Waving right arm (viewer's left), pivoting at the shoulder.
    ctx.save();
    ctx.translate((left + 4) * PX, (8 + 1) * PX);
    ctx.rotate((Math.PI * 0.85 + swing) * lift);
    ctx.translate(-4 * PX, -1 * PX);
    ctx.drawImage(img, 44 * scale, 20 * scale, 4 * scale, 12 * scale, 0, 0, 4 * PX, 12 * PX);
    if (!legacy) ctx.drawImage(img, 44 * scale, 36 * scale, 4 * scale, 12 * scale, 0, 0, 4 * PX, 12 * PX);
    ctx.restore();
    // Head + hat on top, tilting a little with the wave.
    ctx.save();
    ctx.translate((left + 8) * PX, 8 * PX);
    ctx.rotate(Math.sin(waveT * Math.PI * 3) * 0.08 * lift);
    ctx.translate(-(left + 8) * PX, -8 * PX);
    part(8, 8, 8, 8, left + 4, 0);
    if (hatRef.current) part(40, 8, 8, 8, left + 4, 0);
    ctx.restore();
    ctx.restore();
  };

  const play = () => {
    if (!imgRef.current) return;
    if (startRef.current != null && performance.now() - startRef.current < TOTAL) return;
    if (window.matchMedia?.('(prefers-reduced-motion: reduce)').matches) return;
    startRef.current = performance.now();
    const step = () => {
      const t = performance.now() - (startRef.current ?? 0);
      draw(t);
      if (t < TOTAL) rafRef.current = requestAnimationFrame(step);
      else rafRef.current = null;
    };
    if (rafRef.current != null) cancelAnimationFrame(rafRef.current);
    rafRef.current = requestAnimationFrame(step);
  };

  // Load the signed-in player's skin, then say hi once.
  useEffect(() => {
    imgRef.current = null;
    if (!uuid) return;
    let cancelled = false;
    const img = new Image();
    img.onload = () => {
      if (cancelled) return;
      hatRef.current = drawHat(img);
      imgRef.current = img;
      setDragBuddySkin(img, hatRef.current);
      window.setTimeout(() => !cancelled && play(), 1200);
    };
    img.src = `https://mc-heads.net/skin/${uuid}`;
    const idle = window.setInterval(() => !cancelled && play(), IDLE_REPEAT_MS);
    return () => {
      cancelled = true;
      window.clearInterval(idle);
      if (rafRef.current != null) cancelAnimationFrame(rafRef.current);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [uuid]);

  useEffect(() => {
    if (pokeKey > 0) play();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pokeKey]);

  if (!uuid) return null;
  return <canvas ref={canvasRef} className="play-peek" width={56} height={40} aria-hidden />;
}
