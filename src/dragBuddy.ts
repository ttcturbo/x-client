/**
 * The player's character hanging on to the cursor while something is drag-scrolled.
 * Dragging down they fall (legs kicking, arms straining up), dragging up they fly (body
 * streaming out below), sideways they swing like a pendulum. Letting go drops them.
 */

/** Screen pixels per skin pixel. */
const PX = 2.5;
const CANVAS = 220;
/** Where the hands sit inside the canvas. */
const ORIGIN_X = CANVAS / 2;
const ORIGIN_Y = 46;
const GRAVITY = 2600;
/** Pendulum length in px (hands to roughly the hips). */
const LENGTH = 60;
const DAMPING = 3.2;
const MAX_SWING = 1.25;
/** Speed (px/s) at which the fall / fly pose is at full strength. */
const FULL_SPEED = 1100;
const DROP_MS = 900;
/** Cap on the sampled hand speed (px/s), so a page jump on the scrollbar track doesn't whip them about. */
const MAX_SPEED = 3200;

let skin: HTMLImageElement | null = null;
let hat = true;

export function setDragBuddySkin(img: HTMLImageElement | null, drawHat = true) {
  skin = img;
  hat = drawHat;
}

type Vec = { x: number; y: number };

let canvas: HTMLCanvasElement | null = null;
let raf: number | null = null;
let last = 0;
let grip: Vec = { x: 0, y: 0 };
let prevGrip: Vec = { x: 0, y: 0 };
let vel: Vec = { x: 0, y: 0 };
let prevVel: Vec = { x: 0, y: 0 };
let angle = 0;
let angleVel = 0;
/** -1 flying up … 0 hanging … 1 falling. */
let fall = 0;
let fallVel = 0;
let phase = 0;
let holding = false;
/** Set once the cursor lets go: the character drops free. */
let drop: { pos: Vec; vel: Vec; spin: number; started: number } | null = null;

function ensureCanvas() {
  if (canvas) return canvas;
  canvas = document.createElement('canvas');
  canvas.className = 'drag-buddy';
  canvas.width = CANVAS * devicePixelRatio;
  canvas.height = CANVAS * devicePixelRatio;
  canvas.style.width = `${CANVAS}px`;
  canvas.style.height = `${CANVAS}px`;
  canvas.setAttribute('aria-hidden', 'true');
  document.body.appendChild(canvas);
  return canvas;
}

function place(x: number, y: number) {
  if (!canvas) return;
  canvas.style.transform = `translate(${Math.round(x - ORIGIN_X)}px, ${Math.round(y - ORIGIN_Y)}px)`;
}

export function grabBuddy(x: number, y: number) {
  if (!skin || window.matchMedia?.('(prefers-reduced-motion: reduce)').matches) return;
  ensureCanvas();
  holding = true;
  drop = null;
  grip = { x, y };
  prevGrip = { x, y };
  vel = { x: 0, y: 0 };
  prevVel = { x: 0, y: 0 };
  angle = 0;
  angleVel = 0;
  fall = 0;
  fallVel = 0;
  if (canvas) canvas.style.opacity = '1';
  place(x, y);
  if (raf == null) {
    last = performance.now();
    raf = requestAnimationFrame(tick);
  }
}

export function moveBuddy(x: number, y: number) {
  if (holding) grip = { x, y };
}

export function releaseBuddy() {
  if (!holding) return;
  holding = false;
  drop = {
    pos: { ...grip },
    // Thrown along with the bar's last motion: a fast flick down flings them down, a flick
    // up tosses them up before gravity takes over. Standing still they just hop off.
    vel: { x: vel.x * 0.6, y: vel.y * 0.6 - 260 },
    spin: angleVel * 0.6 + (vel.x >= 0 ? 1.4 : -1.4),
    started: performance.now(),
  };
}

function stop() {
  if (raf != null) cancelAnimationFrame(raf);
  raf = null;
  canvas?.remove();
  canvas = null;
  drop = null;
}

function tick(now: number) {
  const dt = Math.min(0.05, Math.max(0.001, (now - last) / 1000));
  last = now;

  if (holding) {
    // Smoothed hand velocity / acceleration from the cursor path.
    const clampSpeed = (v: number) => Math.max(-MAX_SPEED, Math.min(MAX_SPEED, v));
    const raw = { x: clampSpeed((grip.x - prevGrip.x) / dt), y: clampSpeed((grip.y - prevGrip.y) / dt) };
    prevGrip = { ...grip };
    const k = 1 - Math.exp(-dt * 14);
    vel = { x: vel.x + (raw.x - vel.x) * k, y: vel.y + (raw.y - vel.y) * k };
    const acc = { x: (vel.x - prevVel.x) / dt, y: (vel.y - prevVel.y) / dt };
    prevVel = { ...vel };

    // Pendulum hanging from an accelerating pivot. Effective gravity never goes below a
    // floor, so a hard upward yank can't flip them over the top of the cursor.
    const g = Math.max(500, GRAVITY + acc.y);
    const angAcc = (-g * Math.sin(angle) + acc.x * Math.cos(angle)) / LENGTH - DAMPING * angleVel;
    angleVel += angAcc * dt;
    angle = Math.max(-MAX_SWING, Math.min(MAX_SWING, angle + angleVel * dt));

    // Fall / fly pose follows vertical speed through a soft spring, so it overshoots a little.
    const target = Math.max(-1, Math.min(1, vel.y / FULL_SPEED));
    fallVel += ((target - fall) * 120 - fallVel * 14) * dt;
    fall += fallVel * dt;
    phase += dt * (5 + Math.abs(vel.y) / 90);
    place(grip.x, grip.y);
    draw(fall, angle, phase, 1);
  } else if (drop) {
    const t = (now - drop.started) / DROP_MS;
    drop.vel.y += GRAVITY * dt;
    drop.pos.x += drop.vel.x * dt;
    drop.pos.y += drop.vel.y * dt;
    angle += drop.spin * dt;
    phase += dt * 22;
    place(drop.pos.x, drop.pos.y);
    // Falling flat out: legs flailing hard.
    draw(1, angle, phase, Math.max(0, 1 - t * t));
    if (t >= 1 || drop.pos.y > window.innerHeight + 200) {
      stop();
      return;
    }
  } else {
    stop();
    return;
  }
  raf = requestAnimationFrame(tick);
}

function draw(fallAmt: number, swing: number, ph: number, alpha: number) {
  const img = skin;
  const ctx = canvas?.getContext('2d');
  if (!img || !ctx || !canvas) return;
  const dpr = canvas.width / CANVAS;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, CANVAS, CANVAS);
  ctx.globalAlpha = alpha;
  ctx.imageSmoothingEnabled = false;

  const scale = img.naturalWidth / 64;
  const legacy = img.naturalHeight * 2 === img.naturalWidth;
  const falling = Math.max(0, fallAmt);
  const flying = Math.max(0, -fallAmt);
  const accent = getComputedStyle(document.documentElement).getPropertyValue('--accent').trim() || '#ff3355';

  /** One textured box face: skin rect (sx, sy, w, h) at local (dx, dy), in skin pixels. */
  const face = (sx: number, sy: number, w: number, h: number, dx: number, dy: number, flip = false) => {
    ctx.save();
    ctx.translate(dx * PX, dy * PX);
    if (flip) {
      ctx.translate(w * PX, 0);
      ctx.scale(-1, 1);
    }
    ctx.drawImage(img, sx * scale, sy * scale, w * scale, h * scale, 0, 0, w * PX, h * PX);
    ctx.restore();
  };
  /** A limb pivoting at local (px, py): rotate, then draw base + overlay. */
  const limb = (
    base: [number, number],
    over: [number, number] | null,
    px: number,
    py: number,
    rot: number,
    flip = false,
    upsideDown = false,
  ) => {
    ctx.save();
    ctx.translate(px * PX, py * PX);
    ctx.rotate(rot);
    if (upsideDown) ctx.rotate(Math.PI);
    face(base[0], base[1], 4, 12, -2, 0, flip);
    if (over && !legacy) face(over[0], over[1], 4, 12, -2, 0, flip);
    ctx.restore();
  };

  ctx.save();
  ctx.translate(ORIGIN_X, ORIGIN_Y);

  // Speed streaks behind the motion: above them when falling, below when flying up.
  const streak = Math.max(falling, flying);
  if (streak > 0.25) {
    ctx.save();
    ctx.rotate(swing);
    ctx.strokeStyle = accent;
    ctx.lineWidth = 2;
    ctx.lineCap = 'round';
    for (let i = 0; i < 4; i++) {
      const x = (-9 + i * 6) * PX;
      const len = (8 + ((i * 37 + Math.floor(ph * 3)) % 7)) * PX * streak;
      ctx.globalAlpha = alpha * 0.45 * streak;
      ctx.beginPath();
      if (falling) {
        ctx.moveTo(x, -4 * PX);
        ctx.lineTo(x, -4 * PX - len);
      } else {
        ctx.moveTo(x, 40 * PX);
        ctx.lineTo(x, 40 * PX + len);
      }
      ctx.stroke();
    }
    ctx.restore();
    ctx.globalAlpha = alpha;
  }

  // Whole body swings about the hands.
  ctx.rotate(swing);
  // Flying up: the body stretches out a touch below the hands.
  const stretch = flying * 2;
  // Arms reach up from the shoulders and meet at the cursor.
  const shoulderY = 12 + stretch;
  const reach = 0.3 - flying * 0.12;
  // Viewer's left = player's right arm.
  limb([44, 20], [44, 36], -6, shoulderY, reach, false, true);
  if (legacy) limb([44, 20], null, 6, shoulderY, -reach, true, true);
  else limb([36, 52], [52, 52], 6, shoulderY, -reach, false, true);

  // Legs: kicking and splayed when falling, trailing together when flying, idle sway otherwise.
  const kick = Math.sin(ph) * (0.15 + falling * 0.75);
  const splay = falling * 0.55 - flying * 0.05;
  const trail = Math.sin(ph * 0.7) * (0.05 + flying * 0.08);
  const hipY = 24 + stretch;
  limb([4, 20], [4, 36], -2, hipY, splay + kick + trail);
  if (legacy) limb([4, 20], null, 2, hipY, -splay - kick + trail, true);
  else limb([20, 52], [4, 52], 2, hipY, -splay - kick + trail);

  // Body, then head between the arms, looking up when falling and ahead when flying.
  face(20, 20, 8, 12, -4, 12 + stretch);
  if (!legacy) face(20, 36, 8, 12, -4, 12 + stretch);
  ctx.save();
  ctx.translate(0, (12 + stretch) * PX);
  ctx.rotate(-falling * 0.12 + Math.sin(ph * 0.5) * 0.04);
  face(8, 8, 8, 8, -4, -8);
  // Overlay drawn on the same pixel grid as the face. Scaling it up "half a pixel proud" like
  // the 3D model shifts every overlay pixel against the face below, so a hat layer that repeats
  // the face (eyes, mouth) shows as a second, slightly larger face on top of the first.
  if (hat) face(40, 8, 8, 8, -4, -8);
  ctx.restore();

  ctx.restore();
  ctx.globalAlpha = 1;
}
