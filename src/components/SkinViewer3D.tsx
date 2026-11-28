import { useEffect, useRef, useState } from 'react';
import {
  CrouchAnimation,
  IdleAnimation,
  RunningAnimation,
  SkinViewer,
  WalkingAnimation,
  WaveAnimation,
  type PlayerAnimation,
} from 'skinview3d';
import { capeFrameCount, playCapeOnViewer, runCapeFrames } from '../lib/capeFrames';

export type SkinPose = 'idle' | 'walk' | 'run' | 'wave' | 'crouch';

function makeAnimation(pose: SkinPose): PlayerAnimation {
  switch (pose) {
    case 'idle':
      return new IdleAnimation();
    case 'run': {
      const a = new RunningAnimation();
      a.speed = 0.6;
      return a;
    }
    case 'wave':
      return new WaveAnimation('right');
    case 'crouch':
      return new CrouchAnimation();
    default: {
      const a = new WalkingAnimation();
      a.speed = 0.55;
      return a;
    }
  }
}

type Props = {
  skinUrl: string | null;
  capeUrl?: string | null;
  /** classic = Steve arms, slim = Alex arms */
  model?: 'classic' | 'slim' | 'auto';
  /** Cape texture can render as cape or elytra */
  backEquipment?: 'cape' | 'elytra';
  pose?: SkinPose;
  /** Slowly turn the player on its own */
  autoSpin?: boolean;
  className?: string;
};

export function SkinViewer3D({
  skinUrl,
  capeUrl = null,
  model = 'auto',
  backEquipment = 'cape',
  pose = 'walk',
  autoSpin = false,
  className,
}: Props) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const viewerRef = useRef<SkinViewer | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    const wrap = wrapRef.current;
    if (!canvas || !wrap) return;

    const width = Math.max(160, Math.floor(wrap.clientWidth));
    const height = Math.max(200, Math.floor(wrap.clientHeight));

    const viewer = new SkinViewer({
      canvas,
      width,
      height,
      enableControls: true,
      pixelRatio: 'match-device',
    });
    viewer.controls.enableRotate = true;
    viewer.controls.enableZoom = true;
    viewer.controls.enablePan = false;
    // Leaves headroom for the wave pose's raised arm.
    viewer.zoom = 0.72;
    viewer.fov = 55;
    viewer.globalLight.intensity = 2.4;
    viewer.cameraLight.intensity = 0.7;
    // Transparent so the page's stage (glow + floor) shows through.
    viewer.background = null;
    viewerRef.current = viewer;

    const ro = new ResizeObserver((entries) => {
      const entry = entries[0];
      if (!entry || !viewerRef.current) return;
      const { width: w, height: h } = entry.contentRect;
      if (w < 40 || h < 40) return;
      viewerRef.current.width = Math.floor(w);
      viewerRef.current.height = Math.floor(h);
    });
    ro.observe(wrap);

    return () => {
      ro.disconnect();
      viewer.dispose();
      viewerRef.current = null;
    };
  }, []);

  useEffect(() => {
    const viewer = viewerRef.current;
    if (!viewer) return;
    viewer.animation = makeAnimation(pose);
  }, [pose]);

  useEffect(() => {
    const viewer = viewerRef.current;
    if (!viewer) return;
    viewer.autoRotate = autoSpin;
    viewer.autoRotateSpeed = 1.2;
  }, [autoSpin]);

  useEffect(() => {
    const viewer = viewerRef.current;
    if (!viewer) return;

    let cancelled = false;
    let stopCape = () => {};

    void (async () => {
      try {
        if (!skinUrl) {
          viewer.loadSkin(null);
        } else {
          const modelOpt =
            model === 'slim' ? 'slim' : model === 'classic' ? 'default' : 'auto-detect';
          await viewer.loadSkin(skinUrl, { model: modelOpt });
        }
        if (cancelled) return;

        if (!capeUrl) {
          viewer.loadCape(null);
        } else {
          const stop = await playCapeOnViewer(viewer, capeUrl, {
            backEquipment: backEquipment === 'elytra' ? 'elytra' : 'cape',
          });
          if (cancelled) {
            stop();
            return;
          }
          stopCape = stop;
          // Face the camera toward the back so elytra / cape is visible
          try {
            // Turn the player around (slightly angled) so the cape on their back faces you.
            viewer.playerObject.rotation.y = backEquipment === 'elytra' ? Math.PI : Math.PI - 0.45;
          } catch {
            /* ignore */
          }
        }
      } catch {
        /* keep previous texture */
      }
    })();

    return () => {
      cancelled = true;
      stopCape();
    };
  }, [skinUrl, capeUrl, model, backEquipment]);

  return (
    <div ref={wrapRef} className={className || 'skin-viewer-3d'}>
      <canvas ref={canvasRef} className="skin-viewer-canvas" />
      <div className="skin-viewer-hint">
        {backEquipment === 'elytra' ? 'Elytra view · drag to spin' : 'Drag to spin · scroll to zoom'}
      </div>
    </div>
  );
}

/**
 * Just the cape's back panel (10×16 at 1,1 of a 64×32 sheet), not the whole texture with
 * the elytra and edge strips. Scales with HD capes; legacy 22×17 sheets use the same layout.
 */
function CapeFront({ url, alt }: { url: string; alt: string }) {
  const ref = useRef<HTMLCanvasElement | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    let cancelled = false;
    let stop = () => {};
    setFailed(false);
    const img = new Image();
    img.onload = () => {
      if (cancelled) return;
      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      const w = img.naturalWidth;
      const h = img.naturalHeight;
      const frames = capeFrameCount(w, h);
      const capeSheet = frames > 1 || (w === h * 2 && w >= 64) || (w % 22 === 0 && h % 17 === 0 && w / 22 === h / 17);
      if (!capeSheet) {
        // A plain picture (not converted yet): show all of it, fitted inside the frame.
        ctx.imageSmoothingEnabled = true;
        const s = Math.min(canvas.width / w, canvas.height / h);
        ctx.drawImage(img, (canvas.width - w * s) / 2, (canvas.height - h * s) / 2, w * s, h * s);
        return;
      }
      const unit = w >= 64 ? w / 64 : w / 22;
      ctx.imageSmoothingEnabled = false;
      // Animated capes play here too, in step with the 3D preview.
      stop = runCapeFrames(frames, (f) => {
        ctx.clearRect(0, 0, canvas.width, canvas.height);
        ctx.drawImage(img, unit, f * 32 * unit + unit, 10 * unit, 16 * unit, 0, 0, canvas.width, canvas.height);
      });
    };
    img.onerror = () => {
      if (!cancelled) setFailed(true);
    };
    img.src = url;
    return () => {
      cancelled = true;
      stop();
    };
  }, [url]);

  if (failed) return <div className="skins-cape-flat skins-cape-missing" title={alt || 'Cape'}>?</div>;
  return <canvas ref={ref} className="skins-cape-flat" width={40} height={64} role="img" aria-label={alt || 'Cape'} />;
}

/**
 * Both elytra wings as they look from behind, cut from the elytra UVs of the cape sheet
 * (outer face 10×20 at 24,2 of a 64×32 sheet). Sheets without an elytra area (legacy 22×17,
 * or a blank elytra region) fall back to the cape panel, like the game does after baking.
 */
function ElytraWings({ url, alt }: { url: string; alt: string }) {
  const ref = useRef<HTMLCanvasElement | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    const canvas = ref.current;
    if (!canvas) return;
    let cancelled = false;
    let stop = () => {};
    setFailed(false);
    const img = new Image();
    img.crossOrigin = 'anonymous';
    img.onload = () => {
      if (cancelled) return;
      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      const hasElytraArea = img.naturalWidth >= 64;
      const unit = hasElytraArea ? img.naturalWidth / 64 : img.naturalWidth / 22;
      const frames = capeFrameCount(img.naturalWidth, img.naturalHeight);
      let src = { x: 24 * unit, y: 2 * unit, w: 10 * unit, h: 20 * unit };
      if (!hasElytraArea || isBlank(img, src)) src = { x: unit, y: unit, w: 10 * unit, h: 16 * unit };
      stop = runCapeFrames(frames, (f) => drawWings(ctx, canvas, img, { ...src, y: src.y + f * 32 * unit }));
    };
    const drawWings = (
      ctx: CanvasRenderingContext2D,
      canvas: HTMLCanvasElement,
      img: HTMLImageElement,
      src: { x: number; y: number; w: number; h: number },
    ) => {
      const W = canvas.width;
      const H = canvas.height;
      const wingH = H - 32;
      const wingW = wingH * (src.w / src.h);
      const tilt = 0.22;
      ctx.clearRect(0, 0, W, H);
      ctx.imageSmoothingEnabled = false;
      for (const side of [-1, 1]) {
        ctx.save();
        ctx.translate(W / 2 + side * 2, 10);
        ctx.scale(side === -1 ? 1 : -1, 1);
        ctx.rotate(tilt);
        ctx.drawImage(img, src.x, src.y, src.w, src.h, -wingW, 0, wingW, wingH);
        // Soft shade toward the trailing edge so the wings read as folded fabric.
        const shade = ctx.createLinearGradient(-wingW, 0, 0, 0);
        shade.addColorStop(0, 'rgba(0,0,0,0.28)');
        shade.addColorStop(1, 'rgba(0,0,0,0)');
        ctx.globalCompositeOperation = 'source-atop';
        ctx.fillStyle = shade;
        ctx.fillRect(-wingW, 0, wingW, wingH);
        ctx.restore();
      }
    };
    img.onerror = () => {
      if (cancelled) return;
      // Hosts without CORS headers refuse anonymous loads; draw tainted instead (no blank check).
      if (img.crossOrigin) {
        img.removeAttribute('crossorigin');
        img.src = url;
        return;
      }
      setFailed(true);
    };
    img.src = url;
    return () => {
      cancelled = true;
      stop();
    };
  }, [url]);

  if (failed) return <div className='skins-elytra-preview skins-cape-missing' title={alt || 'Elytra'}>?</div>;
  return (
    <div className='skins-elytra-preview' title='Elytra'>
      <canvas ref={ref} width={144} height={112} role='img' aria-label={alt || 'Elytra preview'} />
    </div>
  );
}

/** True when a texture region is fully transparent (or unreadable, which counts as not blank). */
function isBlank(img: HTMLImageElement, r: { x: number; y: number; w: number; h: number }) {
  try {
    const c = document.createElement('canvas');
    c.width = Math.max(1, Math.round(r.w));
    c.height = Math.max(1, Math.round(r.h));
    const ctx = c.getContext('2d');
    if (!ctx) return false;
    ctx.drawImage(img, r.x, r.y, r.w, r.h, 0, 0, c.width, c.height);
    const data = ctx.getImageData(0, 0, c.width, c.height).data;
    for (let i = 3; i < data.length; i += 4) if (data[i] > 0) return false;
    return true;
  } catch {
    return false;
  }
}

/** Cape texture thumb: flat cape panel, or the rendered elytra wings. */
export function CapePreviewImage({
  url,
  asElytra,
  alt = '',
}: {
  url: string;
  asElytra: boolean;
  alt?: string;
}) {
  if (!asElytra) {
    return <CapeFront url={url} alt={alt} />;
  }
  return <ElytraWings url={url} alt={alt} />;
}
