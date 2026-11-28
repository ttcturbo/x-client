import { useEffect, useRef, useState, type PointerEvent } from 'react';
import { FunctionAnimation, NameTagObject, SkinViewer } from 'skinview3d';
import { CanvasTexture, NearestFilter } from 'three';
import type { MsProfile, SkinProfileResult } from '../types/xclient';
import { playCapeOnViewer } from '../lib/capeFrames';

type Props = {
  account: MsProfile | null;
  className?: string;
  /** Minecraft is running: render at 1x resolution to leave GPU headroom for the game. */
  paused?: boolean;
};

type SkinState = { skin: string; cape: string | null; slim: boolean };

/** Seconds for each beat of the intro: walk in → turn to face you → wave. */
const WALK_S = 2.6;
const TURN_S = 0.45;
const WAVE_S = 2.2;
/** After letting go of a spin, wait this long (ms) before easing back to face the camera. */
const SPIN_SETTLE_MS = 2500;

/**
 * Vanilla-style name tag: white bitmap text on a translucent black plate, drawn pixel-for-pixel
 * from a Minecraft-like 8-row font (rows 0–6 cap height, row 7 descenders) and scaled up with
 * NearestFilter so it stays hard-edged like in-game.
 */
const GLYPHS: Record<string, string> = {
  A: '.###./#...#/#...#/#####/#...#/#...#/#...#',
  B: '####./#...#/####./#...#/#...#/#...#/####.',
  C: '.###./#...#/#..../#..../#..../#...#/.###.',
  D: '####./#...#/#...#/#...#/#...#/#...#/####.',
  E: '#####/#..../###../#..../#..../#..../#####',
  F: '#####/#..../###../#..../#..../#..../#....',
  G: '.####/#..../#..##/#...#/#...#/#...#/.###.',
  H: '#...#/#...#/#####/#...#/#...#/#...#/#...#',
  I: '###/.#./.#./.#./.#./.#./###',
  J: '....#/....#/....#/....#/....#/#...#/.###.',
  K: '#...#/#..#./###../#..#./#...#/#...#/#...#',
  L: '#..../#..../#..../#..../#..../#..../#####',
  M: '#...#/##.##/#.#.#/#...#/#...#/#...#/#...#',
  N: '#...#/##..#/#.#.#/#..##/#...#/#...#/#...#',
  O: '.###./#...#/#...#/#...#/#...#/#...#/.###.',
  P: '####./#...#/####./#..../#..../#..../#....',
  Q: '.###./#...#/#...#/#...#/#...#/#..#./.##.#',
  R: '####./#...#/####./#...#/#...#/#...#/#...#',
  S: '.####/#..../.###./....#/....#/#...#/.###.',
  T: '#####/..#../..#../..#../..#../..#../..#..',
  U: '#...#/#...#/#...#/#...#/#...#/#...#/.###.',
  V: '#...#/#...#/#...#/#...#/.#.#./.#.#./..#..',
  W: '#...#/#...#/#...#/#...#/#.#.#/##.##/#...#',
  X: '#...#/.#.#./..#../.#.#./#...#/#...#/#...#',
  Y: '#...#/.#.#./..#../..#../..#../..#../..#..',
  Z: '#####/....#/...#./..#../.#.../#..../#####',
  a: '...../...../.###./....#/.####/#...#/.####',
  b: '#..../#..../#.##./##..#/#...#/#...#/####.',
  c: '...../...../.###./#...#/#..../#...#/.###.',
  d: '....#/....#/.##.#/#..##/#...#/#...#/.####',
  e: '...../...../.###./#...#/#####/#..../.####',
  f: '..##/.#../####/.#../.#../.#../.#..',
  g: '...../...../.####/#...#/#...#/.####/....#/####.',
  h: '#..../#..../#.##./##..#/#...#/#...#/#...#',
  i: '#/./#/#/#/#/#',
  j: '....#/...../....#/....#/....#/....#/#...#/.###.',
  k: '#.../#.../#..#/#.#./##../#.#./#..#',
  l: '#./#./#./#./#./#./.#',
  m: '...../...../##.#./#.#.#/#.#.#/#...#/#...#',
  n: '...../...../####./#...#/#...#/#...#/#...#',
  o: '...../...../.###./#...#/#...#/#...#/.###.',
  p: '...../...../#.##./##..#/#...#/####./#..../#....',
  q: '...../...../.##.#/#..##/#...#/.####/....#/....#',
  r: '...../...../#.##./##..#/#..../#..../#....',
  s: '...../...../.####/#..../.###./....#/####.',
  t: '.#./.#./###/.#./.#./.#./..#',
  u: '...../...../#...#/#...#/#...#/#...#/.####',
  v: '...../...../#...#/#...#/#...#/.#.#./..#..',
  w: '...../...../#...#/#...#/#.#.#/#.#.#/.####',
  x: '...../...../#...#/.#.#./..#../.#.#./#...#',
  y: '...../...../#...#/#...#/#...#/.####/....#/####.',
  z: '...../...../#####/...#./..#../.#.../#####',
  '0': '.###./#...#/#..##/#.#.#/##..#/#...#/.###.',
  '1': '..#../.##../..#../..#../..#../..#../#####',
  '2': '.###./#...#/....#/..##./.#.../#...#/#####',
  '3': '.###./#...#/....#/..##./....#/#...#/.###.',
  '4': '...##/..#.#/.#..#/#...#/#####/....#/....#',
  '5': '#####/#..../####./....#/....#/#...#/.###.',
  '6': '..##./.#.../#..../####./#...#/#...#/.###.',
  '7': '#####/#...#/....#/...#./..#../..#../..#..',
  '8': '.###./#...#/#...#/.###./#...#/#...#/.###.',
  '9': '.###./#...#/#...#/.####/....#/...#./.##..',
  _: '...../...../...../...../...../...../...../#####',
  ' ': '.../.../.../.../.../.../...',
  '?': '.###./#...#/....#/...#./..#../...../..#..',
};

function pixelNameTag(text: string): NameTagObject {
  const tag = new NameTagObject(text, { repaintAfterLoaded: false });
  const glyphs = [...text].map((ch) => (GLYPHS[ch] ?? GLYPHS['?']).split('/'));
  const pad = 1;
  const rows = 8;
  const width = glyphs.reduce((w, g) => w + g[0].length, 0) + Math.max(0, glyphs.length - 1) + pad * 2;
  const canvas = document.createElement('canvas');
  canvas.width = width;
  canvas.height = rows + pad * 2;
  const ctx = canvas.getContext('2d')!;
  ctx.fillStyle = 'rgba(0, 0, 0, 0.25)';
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  ctx.fillStyle = '#fff';
  let x = pad;
  for (const g of glyphs) {
    g.forEach((row, y) => {
      for (let i = 0; i < row.length; i++) if (row[i] === '#') ctx.fillRect(x + i, pad + y, 1, 1);
    });
    x += g[0].length + 1;
  }

  const texture = new CanvasTexture(canvas);
  texture.magFilter = NearestFilter;
  texture.minFilter = NearestFilter;
  // Swap the default (smooth-font) texture for ours.
  tag.material.map?.dispose();
  tag.material.map = texture;
  tag.material.depthTest = false;
  tag.material.needsUpdate = true;
  tag.renderOrder = 10;
  const pxSize = 0.34;
  tag.scale.set(canvas.width * pxSize, canvas.height * pxSize, 1);
  return tag;
}

const easeOut = (t: number) => 1 - Math.pow(1 - Math.min(1, Math.max(0, t)), 3);
const easeInOut = (t: number) => {
  const c = Math.min(1, Math.max(0, t));
  return c < 0.5 ? 4 * c * c * c : 1 - Math.pow(-2 * c + 2, 3) / 2;
};

function skinFromProfile(p: SkinProfileResult | null | undefined, uuid: string): SkinState | null {
  const id = uuid.replace(/-/g, '');
  const skin = p?.activeSkin?.url || p?.skinUrl || (id ? `https://mc-heads.net/skin/${id}` : null);
  if (!skin) return null;
  return {
    skin,
    cape: p?.activeCape?.url || p?.capeUrl || null,
    slim: (p?.activeSkin?.variant || '').toLowerCase() === 'slim',
  };
}

const skinCacheKey = (uuid: string) => `xclient.homeSkin.${uuid.replace(/-/g, '').toLowerCase()}`;

function readCachedSkin(uuid: string): SkinState | null {
  try {
    const raw = JSON.parse(localStorage.getItem(skinCacheKey(uuid)) || 'null');
    return raw && typeof raw.skin === 'string' && !raw.skin.includes('mc-heads.net') ? (raw as SkinState) : null;
  } catch {
    return null;
  }
}

function writeCachedSkin(uuid: string, s: SkinState) {
  if (s.skin.includes('mc-heads.net')) return;
  try {
    localStorage.setItem(skinCacheKey(uuid), JSON.stringify(s));
  } catch {
    /* storage unavailable */
  }
}

/** The signed-in player's own skin: walks in from the right, turns to the camera and waves. */
export function HomeCharacter({ account, className, paused = false }: Props) {
  const wrapRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const viewerRef = useRef<SkinViewer | null>(null);
  /** Time since the intro started; reset to replay it, or to WALK_S + TURN_S to re-wave. */
  const clockRef = useRef(0);
  const spinRef = useRef({ angle: 0, dragging: false, moved: false, lastX: 0, releasedAt: 0 });
  const [skin, setSkin] = useState<SkinState | null>(null);
  /** X Client custom cape you're wearing; wins over the Mojang cape, like on the Skins page. */
  const [customCape, setCustomCape] = useState<string | null>(null);
  const [ready, setReady] = useState(false);

  const uuid = account?.uuid || '';

  useEffect(() => {
    let alive = true;
    const load = async () => {
      try {
        const r = await window.xclient?.getActiveCustomCape?.();
        if (alive && r?.ok) setCustomCape(r.dataUrl || null);
      } catch {
        /* keep the last one */
      }
    };
    void load();
    const onChange = () => void load();
    window.addEventListener('xclient:cape-changed', onChange);
    window.addEventListener('focus', onChange);
    return () => {
      alive = false;
      window.removeEventListener('xclient:cape-changed', onChange);
      window.removeEventListener('focus', onChange);
    };
  }, [uuid]);

  // Resolve the account's real skin (and cape) from Mojang; keep it in sync with Skins page edits.
  useEffect(() => {
    if (!uuid) {
      setSkin(null);
      return;
    }
    let cancelled = false;
    let retry: ReturnType<typeof setTimeout> | undefined;
    // Start on the last skin we confirmed for this account; mc-heads.net caches skins for
    // hours, so it is only a last resort (it showed an old skin after a failed lookup).
    setSkin(readCachedSkin(uuid) || skinFromProfile(null, uuid));
    const apply = (p: SkinProfileResult) => {
      const next = skinFromProfile(p, uuid);
      if (!next) return;
      setSkin(next);
      writeCachedSkin(uuid, next);
    };
    const load = async (attempt: number) => {
      try {
        const result = await window.xclient?.getSkinProfile?.();
        if (cancelled) return;
        if (result?.ok) {
          apply(result);
          return;
        }
      } catch {
        /* retry below */
      }
      if (!cancelled && attempt < 3) retry = setTimeout(() => void load(attempt + 1), 4000 * attempt);
    };
    void load(1);
    const unsub = window.xclient?.onSkinProfileUpdated?.((payload) => {
      if (payload?.ok && (!payload.uuid || payload.uuid.replace(/-/g, '') === uuid.replace(/-/g, ''))) {
        apply(payload);
      }
    });
    return () => {
      cancelled = true;
      if (retry) clearTimeout(retry);
      unsub?.();
    };
  }, [uuid]);

  useEffect(() => {
    const canvas = canvasRef.current;
    const wrap = wrapRef.current;
    if (!canvas || !wrap) return;

    const viewer = new SkinViewer({
      canvas,
      width: Math.max(200, Math.floor(wrap.clientWidth)),
      height: Math.max(200, Math.floor(wrap.clientHeight)),
      enableControls: false,
      pixelRatio: 'match-device',
    });
    viewer.background = null;
    viewer.fov = 40;
    viewer.zoom = 0.6;
    viewer.globalLight.intensity = 2.6;
    viewer.cameraLight.intensity = 0.8;
    viewerRef.current = viewer;

    const reduceMotion = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
    clockRef.current = reduceMotion ? WALK_S + TURN_S : 0;

    viewer.animation = new FunctionAnimation((player, _progress, delta) => {
      clockRef.current += delta;
      const t = clockRef.current;

      // Drag-to-spin turns the whole wrapper; ease back to the front once let go for a bit.
      const spin = spinRef.current;
      if (!spin.dragging && spin.angle !== 0 && performance.now() - spin.releasedAt > SPIN_SETTLE_MS) {
        let a = spin.angle % (Math.PI * 2);
        if (a > Math.PI) a -= Math.PI * 2;
        if (a < -Math.PI) a += Math.PI * 2;
        a -= a * Math.min(1, delta * 3);
        spin.angle = Math.abs(a) < 0.005 ? 0 : a;
      }
      viewer.playerWrapper.rotation.y = spin.angle;
      const s = player.skin;

      // Half-width of what the camera sees at the player's depth, so "off-screen right" is real.
      const cam = viewer.camera;
      const dist = cam.position.length();
      const halfW = dist * Math.tan(((cam.fov * Math.PI) / 180) / 2) * cam.aspect;
      const endX = 0;
      const startX = halfW + 14;

      // Reset limbs each frame; each phase sets what it needs.
      s.leftArm.rotation.set(0, 0, 0);
      s.rightArm.rotation.set(0, 0, 0);
      s.leftLeg.rotation.set(0, 0, 0);
      s.rightLeg.rotation.set(0, 0, 0);
      s.head.rotation.set(0, 0, 0);
      s.body.rotation.set(0, 0, 0);
      player.position.y = 0;

      // Idle breathing applies everywhere.
      const breathe = Math.sin(t * 2) * 0.03;
      s.leftArm.rotation.z = Math.PI * 0.02 + breathe;
      s.rightArm.rotation.z = -Math.PI * 0.02 - breathe;

      if (t < WALK_S) {
        // Walk in from the right, facing left.
        const k = easeOut(t / WALK_S);
        player.position.x = startX + (endX - startX) * k;
        player.rotation.y = -Math.PI / 2;
        // Stride slows as they arrive.
        const stride = 0.55 * (1 - Math.pow(t / WALK_S, 3) * 0.85);
        const w = t * 9;
        s.leftLeg.rotation.x = Math.sin(w) * stride;
        s.rightLeg.rotation.x = Math.sin(w + Math.PI) * stride;
        s.leftArm.rotation.x = Math.sin(w + Math.PI) * stride;
        s.rightArm.rotation.x = Math.sin(w) * stride;
        player.position.y = Math.abs(Math.sin(w)) * 0.35 * stride;
        s.head.rotation.y = Math.sin(t * 1.6) * 0.12;
        if (viewer.nameTag) viewer.nameTag.position.x = player.position.x;
        return;
      }

      player.position.x = endX;
      if (viewer.nameTag) viewer.nameTag.position.x = endX;
      const turnT = t - WALK_S;
      if (turnT < TURN_S) {
        // Turn to face the camera (slightly angled toward the copy on the left).
        player.rotation.y = -Math.PI / 2 + (Math.PI / 2 - 0.35) * easeInOut(turnT / TURN_S);
        s.head.rotation.y = 0.25 * easeInOut(turnT / TURN_S);
        return;
      }

      player.rotation.y = -0.35;
      const waveT = turnT - TURN_S;
      if (waveT < WAVE_S) {
        // Raise the right arm, wave, lower it.
        const up = easeInOut(Math.min(1, waveT / 0.3)) * easeInOut(Math.min(1, (WAVE_S - waveT) / 0.35));
        s.rightArm.rotation.z = -Math.PI * 0.02 + (-2.7 + Math.sin(waveT * 11) * 0.38) * up;
        s.head.rotation.z = Math.sin(waveT * 5.5) * 0.06 * up;
        s.head.rotation.x = -0.06 * up;
        s.head.rotation.y = 0.2;
        return;
      }

      // Idle: look around a little.
      s.head.rotation.y = 0.2 + Math.sin(t * 0.6) * 0.18;
      s.head.rotation.x = Math.sin(t * 0.45) * 0.05;
    });

    const ro = new ResizeObserver((entries) => {
      const entry = entries[0];
      if (!entry || !viewerRef.current) return;
      const { width, height } = entry.contentRect;
      if (width < 40 || height < 40) return;
      viewerRef.current.width = Math.floor(width);
      viewerRef.current.height = Math.floor(height);
    });
    ro.observe(wrap);

    return () => {
      ro.disconnect();
      viewer.dispose();
      viewerRef.current = null;
    };
  }, []);

  // Paused = Minecraft is running. Keep the full-rate loop (a 10fps tick looked laggy) and only
  // drop to 1x resolution: one skin model at 60fps costs the game next to nothing. When the
  // window is hidden, Chromium stops rAF on its own.
  useEffect(() => {
    const viewer = viewerRef.current;
    if (!viewer) return;
    viewer.pixelRatio = paused ? 1 : 'match-device';
  }, [paused]);

  // Minecraft-style name tag floating over their head (part of the 3D scene, so it follows them).
  const name = account?.name || '';
  useEffect(() => {
    const viewer = viewerRef.current;
    if (!viewer) return;
    viewer.nameTag = ready && name ? pixelNameTag(name) : null;
  }, [ready, name]);

  useEffect(() => {
    const viewer = viewerRef.current;
    if (!viewer) return;
    if (!skin) {
      setReady(false);
      return;
    }
    let cancelled = false;
    let stopCape = () => {};
    void (async () => {
      try {
        await viewer.loadSkin(skin.skin, { model: skin.slim ? 'slim' : 'auto-detect' });
        if (cancelled) return;
        const cape = customCape || skin.cape;
        if (cape) {
          // Animated capes keep playing on the home page too.
          const stop = await playCapeOnViewer(viewer, cape).catch(() => {
            viewer.loadCape(null);
            return () => {};
          });
          if (cancelled) stop();
          else stopCape = stop;
        } else {
          viewer.loadCape(null);
        }
        if (cancelled) return;
        // Start the entrance once the real texture is on, not a blank model.
        if (!ready) clockRef.current = window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ? WALK_S + TURN_S : 0;
        setReady(true);
      } catch {
        /* leave hidden until a skin loads */
      }
    })();
    return () => {
      cancelled = true;
      stopCape();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [skin, customCape]);

  const onPointerDown = (e: PointerEvent<HTMLCanvasElement>) => {
    // Only once they've arrived; spinning mid-walk would swing them around the origin.
    if (clockRef.current < WALK_S) return;
    const spin = spinRef.current;
    spin.dragging = true;
    spin.moved = false;
    spin.lastX = e.clientX;
    e.currentTarget.setPointerCapture(e.pointerId);
  };

  const onPointerMove = (e: PointerEvent<HTMLCanvasElement>) => {
    const spin = spinRef.current;
    if (!spin.dragging) return;
    const dx = e.clientX - spin.lastX;
    spin.lastX = e.clientX;
    if (Math.abs(dx) > 1) spin.moved = true;
    spin.angle += dx * 0.012;
  };

  const onPointerUp = (e: PointerEvent<HTMLCanvasElement>) => {
    const spin = spinRef.current;
    if (!spin.dragging) return;
    spin.dragging = false;
    spin.releasedAt = performance.now();
    e.currentTarget.releasePointerCapture(e.pointerId);
    // A click without a drag says hi again.
    if (!spin.moved && clockRef.current >= WALK_S + TURN_S + WAVE_S * 0.8) {
      clockRef.current = WALK_S + TURN_S;
    }
  };

  return (
    <div
      ref={wrapRef}
      className={`${className || 'home-character'}${ready ? ' is-ready' : ''}`}
      aria-label={account ? `${account.name} waving` : undefined}
    >
      <canvas
        ref={canvasRef}
        onPointerDown={onPointerDown}
        onPointerMove={onPointerMove}
        onPointerUp={onPointerUp}
        onPointerCancel={onPointerUp}
        title={account ? 'Drag to spin · click to say hi' : undefined}
      />
    </div>
  );
}
