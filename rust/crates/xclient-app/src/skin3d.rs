//! A small software renderer for the 3D character (SkinViewer3D.tsx used skinview3d): the skin's
//! boxes (head, body, arms, legs and their second layers) and an optional cape or elytra, drawn with
//! an orthographic camera, nearest-neighbour texturing, simple lighting and a depth buffer, then
//! shrunk for smooth edges. GPUI has no 3D, so pages show the result as an image; the Skins page
//! redraws it every frame to play skinview3d's poses (idle, walk, run, wave, crouch).
//!
//! The player faces +z and the camera looks from +z; x is the player's left. Texture layout is the
//! Minecraft skin layout (64x64, with the old 64x32 skins converted to it first).

use image::{Rgba, RgbaImage};

pub const OUT_W: u32 = 280;
pub const OUT_H: u32 = 340;
/// Output pixels per skin pixel for `render`: the 32-unit-tall player (plus hat layer) fits OUT_H.
const SCALE: f32 = 9.0;

type V3 = [f32; 3];
type M3 = [[f32; 3]; 3];

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn mul(m: &M3, v: V3) -> V3 {
    [m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2], m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2], m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2]]
}

fn mm(a: &M3, b: &M3) -> M3 {
    let mut o = [[0.0; 3]; 3];
    for (i, row) in o.iter_mut().enumerate() {
        for (j, cell) in row.iter_mut().enumerate() {
            *cell = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    o
}


/// three.js rotations: x turns y toward z (a hanging arm swings back for positive angles), z turns
/// x toward y, y turns z toward x.
fn rx(a: f32) -> M3 {
    let (s, c) = a.sin_cos();
    [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]]
}

fn ry(a: f32) -> M3 {
    let (s, c) = a.sin_cos();
    [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]]
}

fn rz(a: f32) -> M3 {
    let (s, c) = a.sin_cos();
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}

/// three.js Euler order XYZ: z is applied first.
fn euler(x: f32, y: f32, z: f32) -> M3 {
    mm(&mm(&rx(x), &ry(y)), &rz(z))
}

/// A part's pose: turn by `m` about `pivot`, then move by `off`.
#[derive(Clone, Copy)]
struct Xf {
    pivot: V3,
    m: M3,
    off: V3,
}

impl Xf {
    fn at(&self, p: V3) -> V3 {
        add(add(mul(&self.m, sub(p, self.pivot)), self.pivot), self.off)
    }

    fn dir(&self, v: V3) -> V3 {
        mul(&self.m, v)
    }
}

/// Which face of a box (names are the player's side: right = the player's right, x-).
#[derive(Clone, Copy)]
enum Face {
    Front,
    Back,
    Right,
    Left,
    Top,
    Bottom,
}

/// Where a box's faces sit in the texture: origin (u, v), size (w, h, d).
#[derive(Clone, Copy)]
struct Tex {
    u: u32,
    v: u32,
    w: u32,
    h: u32,
    d: u32,
}

impl Tex {
    /// (x, y, w, h) of a face in the texture.
    fn rect(&self, f: Face) -> (u32, u32, u32, u32) {
        let (u, v, w, h, d) = (self.u, self.v, self.w, self.h, self.d);
        match f {
            Face::Top => (u + d, v, w, d),
            Face::Bottom => (u + d + w, v, w, d),
            Face::Right => (u, v + d, d, h),
            Face::Front => (u + d, v + d, w, h),
            Face::Left => (u + d + w, v + d, d, h),
            Face::Back => (u + 2 * d + w, v + d, w, h),
        }
    }
}

/// An old 64x32 skin as a 64x64 one (the left limbs are the right ones mirrored).
pub fn modernize(img: &RgbaImage) -> RgbaImage {
    if img.height() >= 64 {
        return img.clone();
    }
    let mut out = RgbaImage::new(64, 64);
    image::imageops::replace(&mut out, img, 0, 0);
    // (source origin, destination origin) of a 4x12x4 limb.
    for (src, dst) in [((0u32, 16u32), (16u32, 48u32)), ((40, 16), (32, 48))] {
        let t = Tex { u: src.0, v: src.1, w: 4, h: 12, d: 4 };
        let n = Tex { u: dst.0, v: dst.1, w: 4, h: 12, d: 4 };
        for (from, to) in [(Face::Top, Face::Top), (Face::Bottom, Face::Bottom), (Face::Front, Face::Front), (Face::Back, Face::Back), (Face::Right, Face::Left), (Face::Left, Face::Right)] {
            let (sx, sy, w, h) = t.rect(from);
            let (dx, dy, _, _) = n.rect(to);
            for y in 0..h {
                for x in 0..w {
                    out.put_pixel(dx + (w - 1 - x), dy + y, *img.get_pixel(sx + x, sy + y));
                }
            }
        }
    }
    out
}

/// A HD skin (128, 256 ... wide) brought down to 64 wide so texture rects line up.
fn normalize(img: &RgbaImage) -> RgbaImage {
    let img = if img.width() > 64 && img.width() % 64 == 0 {
        let f = img.width() / 64;
        image::imageops::resize(img, 64, img.height() / f, image::imageops::FilterType::Nearest)
    } else {
        img.clone()
    };
    modernize(&img)
}

/// capeFrames.ts: an animated cape is 2:1 frames stacked top to bottom, one every 100 ms (the
/// Cape Provider format). Returns the frame for now; a normal cape comes back as it is.
/// Decoded skin and cape PNGs by file (and its modified time), so a frame doesn't decode them
/// again 30-60 times a second. A handful are kept: the shown skin, cape and previews.
pub fn texture(path: &std::path::Path) -> Option<std::sync::Arc<RgbaImage>> {
    use std::time::{Duration, Instant, SystemTime};
    type Cache = Vec<(std::path::PathBuf, Option<SystemTime>, Instant, std::sync::Arc<RgbaImage>)>;
    static CACHE: std::sync::Mutex<Cache> = std::sync::Mutex::new(Vec::new());
    let mtime = || std::fs::metadata(path).and_then(|m| m.modified()).ok();
    if let Ok(mut g) = CACHE.lock()
        && let Some(e) = g.iter_mut().find(|e| e.0 == path)
    {
        // The file is looked at again at most every 2 s, not on every frame.
        if e.2.elapsed() < Duration::from_secs(2) {
            return Some(e.3.clone());
        }
        if mtime() == e.1 {
            e.2 = Instant::now();
            return Some(e.3.clone());
        }
    }
    let m = mtime();
    let img = std::sync::Arc::new(image::open(path).ok()?.to_rgba8());
    if let Ok(mut g) = CACHE.lock() {
        g.retain(|e| e.0 != path);
        if g.len() >= 8 {
            g.remove(0);
        }
        g.push((path.to_path_buf(), m, Instant::now(), img.clone()));
    }
    Some(img)
}

/// Wait `d` on a worker thread. GPUI's timer rides Windows thread-pool timers, which wake on
/// the 15.6 ms system tick: a 16 ms frame wait came out at 30 ms and the characters ran at
/// 20-30 frames a second. `std::thread::sleep` uses a high-resolution timer.
pub fn sleep(ex: &gpui::BackgroundExecutor, d: std::time::Duration) -> gpui::Task<()> {
    ex.spawn(async move { std::thread::sleep(d) })
}

/// The next frame time after `due`: one `period` on, or now if drawing fell behind (no catch-up burst).
pub fn next_frame(due: std::time::Instant, period: std::time::Duration) -> std::time::Instant {
    (due + period).max(std::time::Instant::now())
}

/// With XCLIENT_FPS set, log each animated view's frames a second and draw time every 2 s.
pub fn fps_tick(view: &'static str, draw: std::time::Duration, main_wait: std::time::Duration) {
    use std::sync::Mutex;
    use std::time::Instant;
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("XCLIENT_FPS").is_some()) {
        return;
    }
    static STATS: Mutex<Vec<(&'static str, Instant, u32, f64, f64)>> = Mutex::new(Vec::new());
    let Ok(mut g) = STATS.lock() else { return };
    let i = match g.iter().position(|e| e.0 == view) {
        Some(i) => i,
        None => {
            g.push((view, Instant::now(), 0, 0.0, 0.0));
            g.len() - 1
        }
    };
    let e = &mut g[i];
    e.2 += 1;
    e.3 += draw.as_secs_f64() * 1000.0;
    e.4 += main_wait.as_secs_f64() * 1000.0;
    let secs = e.1.elapsed().as_secs_f64();
    if secs >= 2.0 {
        crate::applog::info(&format!("fps {view}: {:.1} frames/s, draw {:.1} ms, waiting on the UI thread {:.1} ms", e.2 as f64 / secs, e.3 / e.2 as f64, e.4 / e.2 as f64));
        *e = (view, Instant::now(), 0, 0.0, 0.0);
    }
}

pub fn cape_frame(cape: &RgbaImage) -> RgbaImage {
    let (w, h) = cape.dimensions();
    let fh = w / 2;
    if w < 64 || h <= fh || h % fh != 0 {
        return cape.clone();
    }
    let frames = h / fh;
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let f = (ms / 100 % frames as u128) as u32;
    image::imageops::crop_imm(cape, 0, f * fh, w, fh).to_image()
}

/// Joint angles (radians) and offsets (skin pixels) of one frame of a pose.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Rig {
    /// Head (x, y).
    pub head: (f32, f32),
    /// Torso lean forward (about the hips).
    pub body_x: f32,
    /// Arms (x, z): x swings forward/back, z spreads out.
    pub r_arm: (f32, f32),
    pub l_arm: (f32, f32),
    pub r_leg: f32,
    pub l_leg: f32,
    /// Legs turned outward after their swing (sitting with the knees apart).
    pub leg_out: f32,
    pub cape_x: f32,
    /// The whole player moved (x, y).
    pub pos: (f32, f32),
}

/// skinview3d's animations at `t` seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Pose {
    Idle,
    #[default]
    Walk,
    Run,
    Wave,
    Crouch,
}

impl Pose {
    pub const ALL: [(Pose, &'static str); 5] = [(Pose::Idle, "Idle"), (Pose::Walk, "Walk"), (Pose::Run, "Run"), (Pose::Wave, "Wave"), (Pose::Crouch, "Crouch")];

    pub fn key(self) -> &'static str {
        match self {
            Pose::Idle => "idle",
            Pose::Walk => "walk",
            Pose::Run => "run",
            Pose::Wave => "wave",
            Pose::Crouch => "crouch",
        }
    }

    pub fn from_key(k: &str) -> Pose {
        Pose::ALL.iter().map(|p| p.0).find(|p| p.key() == k).unwrap_or_default()
    }

    pub fn rig(self, t: f32) -> Rig {
        use std::f32::consts::PI;
        let idle_arms = |t: f32| ((t.cos() * 0.03 + PI * 0.02), (t + PI).cos() * 0.03 - PI * 0.02);
        let mut r = Rig::default();
        match self {
            Pose::Idle => {
                let t = t * 2.0;
                let (l, rr) = idle_arms(t);
                r.l_arm.1 = l;
                r.r_arm.1 = rr;
                r.cape_x = t.sin() * 0.01 + PI * 0.06;
            }
            Pose::Walk => {
                let t = t * 0.55 * 8.0;
                r.l_leg = t.sin() * 0.5;
                r.r_leg = (t + PI).sin() * 0.5;
                r.l_arm.0 = (t + PI).sin() * 0.5;
                r.r_arm.0 = t.sin() * 0.5;
                let (l, rr) = idle_arms(t);
                r.l_arm.1 = l;
                r.r_arm.1 = rr;
                r.head = ((t / 5.0).sin() * 0.1, (t / 4.0).sin() * 0.2);
                r.cape_x = (t / 1.5).sin() * 0.06 + PI * 0.06;
            }
            Pose::Run => {
                let t = t * 0.6 * 15.0 + PI * 0.5;
                r.l_leg = (t + PI).cos() * 1.3;
                r.r_leg = t.cos() * 1.3;
                r.l_arm = (t.cos() * 1.5, t.cos() * 0.1 + PI * 0.1);
                r.r_arm = ((t + PI).cos() * 1.5, (t + PI).cos() * 0.1 - PI * 0.1);
                // Bob up from the ground, never down through it.
                r.pos = (t.cos() * 0.15, (1.0 - (t * 2.0).cos()) * 0.5);
                r.cape_x = (t * 2.0).sin() * 0.1 + PI * 0.3;
            }
            Pose::Wave => {
                let w = t * PI;
                let (l, _) = idle_arms(t * 2.0);
                r.l_arm.1 = l;
                r.r_arm = (180.0, -(w.sin() * 0.5));
                r.cape_x = PI * 0.06;
            }
            Pose::Crouch => {
                let c = (t * PI / 2.0).sin().abs();
                r.body_x = 0.453_786 * c;
                r.r_arm.0 = 0.410_367 * c;
                r.l_arm.0 = 0.410_367 * c;
                r.r_arm.1 = -PI * 0.02;
                r.l_arm.1 = PI * 0.02;
                r.pos.1 = -2.1 * c;
                r.cape_x = 10.8f32.to_radians() + 0.294_22 * c;
            }
        }
        r
    }
}

/// How the camera looks at the player.
#[derive(Clone, Copy, Debug)]
pub struct View {
    /// Radians the player is turned (0 = facing you) and the camera's tilt from above.
    pub yaw: f32,
    pub pitch: f32,
    /// Output pixels per skin pixel.
    pub scale: f32,
    /// Supersampling (drawn this many times larger, then shrunk).
    pub ss: u32,
}

struct Canvas {
    w: u32,
    h: u32,
    color: Vec<[u8; 4]>,
    depth: Vec<f32>,
    yaw: f32,
    pitch: f32,
    scale: f32,
}

impl Canvas {
    fn new(w: u32, h: u32, yaw: f32, pitch: f32, scale: f32) -> Self {
        Self { w, h, color: vec![[0; 4]; (w * h) as usize], depth: vec![f32::NEG_INFINITY; (w * h) as usize], yaw, pitch, scale }
    }

    /// Turn a point: yaw about the vertical axis, then pitch about the horizontal one.
    fn rot(&self, p: V3) -> V3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        let x1 = p[0] * cy + p[2] * sy;
        let z1 = -p[0] * sy + p[2] * cy;
        [x1, p[1] * cp - z1 * sp, p[1] * sp + z1 * cp]
    }

    /// Screen position of a (turned) point; the character is centred at height 16.
    fn project(&self, p: V3) -> (f32, f32, f32) {
        (self.w as f32 / 2.0 + p[0] * self.scale, self.h as f32 / 2.0 - (p[1] - 16.0) * self.scale, p[2])
    }

    #[allow(clippy::too_many_arguments)]
    fn face(&mut self, tex: &RgbaImage, rect: (u32, u32, u32, u32), p: V3, u: V3, v: V3, normal: V3, mirror: bool, xf: &Xf) {
        let n = self.rot(xf.dir(normal));
        // Facing away from the camera: skip.
        if n[2] <= 0.0 {
            return;
        }
        // skinview3d lights the model from all round plus a light at the camera.
        let shade = (0.72 + 0.28 * n[2] + 0.08 * n[1]).clamp(0.5, 1.0);
        let wp = xf.at(p);
        let a = self.project(self.rot(wp));
        let b = self.project(self.rot(xf.at(add(p, u))));
        let c = self.project(self.rot(xf.at(add(p, v))));
        let d = (b.0 + c.0 - a.0, b.1 + c.1 - a.1);
        let (e1x, e1y, e2x, e2y) = (b.0 - a.0, b.1 - a.1, c.0 - a.0, c.1 - a.1);
        let det = e1x * e2y - e1y * e2x;
        if det.abs() < 1e-3 {
            return;
        }
        let min_x = a.0.min(b.0).min(c.0).min(d.0).floor().max(0.0) as i32;
        let max_x = a.0.max(b.0).max(c.0).max(d.0).ceil().min(self.w as f32 - 1.0) as i32;
        let min_y = a.1.min(b.1).min(c.1).min(d.1).floor().max(0.0) as i32;
        let max_y = a.1.max(b.1).max(c.1).max(d.1).ceil().min(self.h as f32 - 1.0) as i32;
        let (rx, ry, rw, rh) = rect;
        if rw == 0 || rh == 0 {
            return;
        }
        for py in min_y..=max_y {
            for px in min_x..=max_x {
                let (qx, qy) = (px as f32 + 0.5 - a.0, py as f32 + 0.5 - a.1);
                let s = (qx * e2y - qy * e2x) / det;
                let t = (qy * e1x - qx * e1y) / det;
                if !(0.0..1.0).contains(&s) || !(0.0..1.0).contains(&t) {
                    continue;
                }
                let z = a.2 + s * (b.2 - a.2) + t * (c.2 - a.2);
                let i = (py as u32 * self.w + px as u32) as usize;
                if z <= self.depth[i] {
                    continue;
                }
                let s = if mirror { 1.0 - s } else { s };
                let tx = (rx + ((s * rw as f32) as u32).min(rw - 1)).min(tex.width() - 1);
                let ty = (ry + ((t * rh as f32) as u32).min(rh - 1)).min(tex.height() - 1);
                let Rgba(px4) = *tex.get_pixel(tx, ty);
                if px4[3] < 128 {
                    continue;
                }
                self.depth[i] = z;
                let l = |c: u8| (c as f32 * shade).round().min(255.0) as u8;
                self.color[i] = [l(px4[0]), l(px4[1]), l(px4[2]), 255];
            }
        }
    }

    /// A box centred at `c` with size (w, h, d) grown by `grow` on every side. `swap` draws the
    /// back texture on the front and the front on the back (the elytra's outside faces away).
    #[allow(clippy::too_many_arguments)]
    fn boxed(&mut self, tex: &RgbaImage, t: Tex, c: V3, grow: f32, xf: &Xf, mirror: bool, swap: bool) {
        let (hx, hy, hz) = (t.w as f32 / 2.0 + grow, t.h as f32 / 2.0 + grow, t.d as f32 / 2.0 + grow);
        let (front, back) = if swap { (Face::Back, Face::Front) } else { (Face::Front, Face::Back) };
        let (right, left) = if mirror { (Face::Left, Face::Right) } else { (Face::Right, Face::Left) };
        let faces: [(Face, V3, V3, V3, V3); 6] = [
            (front, [c[0] - hx, c[1] + hy, c[2] + hz], [2.0 * hx, 0.0, 0.0], [0.0, -2.0 * hy, 0.0], [0.0, 0.0, 1.0]),
            (back, [c[0] + hx, c[1] + hy, c[2] - hz], [-2.0 * hx, 0.0, 0.0], [0.0, -2.0 * hy, 0.0], [0.0, 0.0, -1.0]),
            (right, [c[0] - hx, c[1] + hy, c[2] - hz], [0.0, 0.0, 2.0 * hz], [0.0, -2.0 * hy, 0.0], [-1.0, 0.0, 0.0]),
            (left, [c[0] + hx, c[1] + hy, c[2] + hz], [0.0, 0.0, -2.0 * hz], [0.0, -2.0 * hy, 0.0], [1.0, 0.0, 0.0]),
            (Face::Top, [c[0] - hx, c[1] + hy, c[2] - hz], [2.0 * hx, 0.0, 0.0], [0.0, 0.0, 2.0 * hz], [0.0, 1.0, 0.0]),
            (Face::Bottom, [c[0] - hx, c[1] - hy, c[2] + hz], [2.0 * hx, 0.0, 0.0], [0.0, 0.0, -2.0 * hz], [0.0, -1.0, 0.0]),
        ];
        for (f, p, u, v, n) in faces {
            self.face(tex, t.rect(f), p, u, v, n, mirror, xf);
        }
    }

    fn image(&self, out_w: u32, out_h: u32) -> RgbaImage {
        // Drawn exactly 2x: average each 2x2 block (alpha-weighted, so edges don't go dark),
        // much quicker than a general resize and the same result for this.
        if self.w == out_w * 2 && self.h == out_h * 2 {
            let mut out = RgbaImage::new(out_w, out_h);
            for y in 0..out_h {
                for x in 0..out_w {
                    let i = ((y * 2) * self.w + x * 2) as usize;
                    let px = [self.color[i], self.color[i + 1], self.color[i + self.w as usize], self.color[i + self.w as usize + 1]];
                    let a: u32 = px.iter().map(|p| p[3] as u32).sum();
                    if a == 0 {
                        continue;
                    }
                    let ch = |c: usize| ((px.iter().map(|p| p[c] as u32 * p[3] as u32).sum::<u32>() + a / 2) / a) as u8;
                    out.put_pixel(x, y, Rgba([ch(0), ch(1), ch(2), ((a + 2) / 4) as u8]));
                }
            }
            return out;
        }
        let mut big = RgbaImage::new(self.w, self.h);
        for (i, c) in self.color.iter().enumerate() {
            big.put_pixel(i as u32 % self.w, i as u32 / self.w, Rgba(*c));
        }
        if self.w == out_w && self.h == out_h {
            return big;
        }
        image::imageops::resize(&big, out_w, out_h, image::imageops::FilterType::Triangle)
    }
}

/// The character (and cape) turned by `yaw` / `pitch` (radians), as an `OUT_W` x `OUT_H` image.
pub fn render(skin: &RgbaImage, cape: Option<&RgbaImage>, slim: bool, yaw: f32, pitch: f32) -> RgbaImage {
    render_posed(skin, cape, slim, false, &Rig::default(), View { yaw, pitch, scale: SCALE, ss: 2 }, OUT_W, OUT_H)
}

/// The character in a pose, `w` x `h`, with a transparent background. `elytra` shows the cape
/// texture as elytra wings instead of a cape.
#[allow(clippy::too_many_arguments)]
pub fn render_posed(skin: &RgbaImage, cape: Option<&RgbaImage>, slim: bool, elytra: bool, rig: &Rig, view: View, w: u32, h: u32) -> RgbaImage {
    let skin = normalize(skin);
    let ss = view.ss.max(1);
    let mut cv = Canvas::new(w * ss, h * ss, view.yaw, view.pitch, view.scale * ss as f32);
    let arm_w = if slim { 3 } else { 4 };
    let arm_x = if slim { 5.5 } else { 6.0 };
    let root = [rig.pos.0, rig.pos.1, 0.0];
    let body = Xf { pivot: [0.0, 12.0, 0.0], m: rx(rig.body_x), off: root };
    let neck = [0.0, 24.0, 0.0];
    let head = Xf { pivot: neck, m: euler(rig.head.0, rig.head.1, 0.0), off: sub(body.at(neck), neck) };
    let arm = |sx: f32, (ax, az): (f32, f32)| {
        let s = [sx, 22.0, 0.0];
        Xf { pivot: s, m: euler(ax + rig.body_x, 0.0, az), off: sub(body.at(s), s) }
    };
    let r_arm = arm(-5.0, rig.r_arm);
    let l_arm = arm(5.0, rig.l_arm);
    let leg = |sx: f32, a: f32, out: f32| Xf { pivot: [sx, 12.0, 0.0], m: mm(&ry(out), &rx(a)), off: root };
    let (r_leg, l_leg) = (leg(-2.0, rig.r_leg, -rig.leg_out), leg(2.0, rig.l_leg, rig.leg_out));
    // (texture, centre, pose): base layer first, then the second layer a little larger.
    let parts: [(Tex, Tex, V3, &Xf, f32); 6] = [
        (Tex { u: 0, v: 0, w: 8, h: 8, d: 8 }, Tex { u: 32, v: 0, w: 8, h: 8, d: 8 }, [0.0, 28.0, 0.0], &head, 0.5),
        (Tex { u: 16, v: 16, w: 8, h: 12, d: 4 }, Tex { u: 16, v: 32, w: 8, h: 12, d: 4 }, [0.0, 18.0, 0.0], &body, 0.25),
        (Tex { u: 40, v: 16, w: arm_w, h: 12, d: 4 }, Tex { u: 40, v: 32, w: arm_w, h: 12, d: 4 }, [-arm_x, 18.0, 0.0], &r_arm, 0.25),
        (Tex { u: 32, v: 48, w: arm_w, h: 12, d: 4 }, Tex { u: 48, v: 48, w: arm_w, h: 12, d: 4 }, [arm_x, 18.0, 0.0], &l_arm, 0.25),
        (Tex { u: 0, v: 16, w: 4, h: 12, d: 4 }, Tex { u: 0, v: 32, w: 4, h: 12, d: 4 }, [-2.0, 6.0, 0.0], &r_leg, 0.25),
        (Tex { u: 16, v: 48, w: 4, h: 12, d: 4 }, Tex { u: 0, v: 48, w: 4, h: 12, d: 4 }, [2.0, 6.0, 0.0], &l_leg, 0.25),
    ];
    for (base, _, c, xf, _) in parts.iter() {
        cv.boxed(&skin, *base, *c, 0.0, xf, false, false);
    }
    for (_, over, c, xf, g) in parts.iter() {
        cv.boxed(&skin, *over, *c, *g, xf, false, false);
    }
    if let Some(cape) = cape {
        let cape = if cape.width() > 64 && cape.width() % 64 == 0 {
            let f = cape.width() / 64;
            image::imageops::resize(cape, 64, cape.height() / f, image::imageops::FilterType::Nearest)
        } else if cape.width() == 22 && cape.height() == 17 {
            // Legacy 22x17 capes share the 64x32 layout's top-left corner.
            let mut c = RgbaImage::new(64, 32);
            image::imageops::replace(&mut c, cape, 0, 0);
            c
        } else {
            cape.clone()
        };
        let top = [0.0, 24.0, -2.0];
        let at_back = sub(body.at(top), top);
        if elytra {
            // Two 10x20x2 wings (texture 22,0) hanging from the shoulders, tips spread out and back.
            let t = Tex { u: 22, v: 0, w: 10, h: 20, d: 2 };
            for (side, mirror) in [(1.0f32, false), (-1.0, true)] {
                let pivot = [5.0 * side, 24.0, -2.0];
                let xf = Xf { pivot, m: mm(&rx(rig.body_x + 0.2618), &rz(0.2618 * side)), off: at_back };
                cv.boxed(&cape, t, [pivot[0] - 5.0 * side, 14.0, -3.0], 0.0, &xf, mirror, true);
            }
        } else {
            // 10x16x1, hanging behind the body; its outside (texture 1,1) faces away from the player.
            let t = Tex { u: 0, v: 0, w: 10, h: 16, d: 1 };
            let xf = Xf { pivot: top, m: rx(rig.body_x + rig.cape_x), off: at_back };
            cv.boxed(&cape, t, [0.0, 16.0, -2.5], 0.0, &xf, false, true);
        }
    }
    cv.image(w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill(img: &mut RgbaImage, x: u32, y: u32, w: u32, h: u32, c: [u8; 4]) {
        for yy in y..y + h {
            for xx in x..x + w {
                img.put_pixel(xx, yy, Rgba(c));
            }
        }
    }

    /// Head front red, head back blue, body front green.
    fn skin() -> RgbaImage {
        let mut s = RgbaImage::new(64, 64);
        fill(&mut s, 8, 8, 8, 8, [255, 0, 0, 255]);
        fill(&mut s, 24, 8, 8, 8, [0, 0, 255, 255]);
        fill(&mut s, 20, 20, 8, 12, [0, 255, 0, 255]);
        s
    }

    fn at(img: &RgbaImage, ux: f32, uy: f32) -> [u8; 4] {
        // A point in character units (x right, y up from the feet).
        let px = (OUT_W as f32 / 2.0 + ux * SCALE) as u32;
        let py = (OUT_H as f32 / 2.0 - (uy - 16.0) * SCALE) as u32;
        img.get_pixel(px, py).0
    }

    #[test]
    fn front_and_back_show_their_faces() {
        let front = render(&skin(), None, false, 0.0, 0.0);
        assert_eq!(at(&front, 0.0, 28.0), [255, 0, 0, 255], "head front is red");
        assert_eq!(at(&front, 0.0, 18.0), [0, 255, 0, 255], "body front is green");
        assert_eq!(at(&front, 8.0, 28.0)[3], 0, "empty space stays clear");
        let back = render(&skin(), None, false, std::f32::consts::PI, 0.0);
        assert_eq!(at(&back, 0.0, 28.0), [0, 0, 255, 255], "turned round, the head back is blue");
    }

    #[test]
    fn cape_hangs_behind() {
        let mut cape = RgbaImage::new(64, 32);
        fill(&mut cape, 1, 1, 10, 16, [255, 255, 0, 255]);
        let from_back = render(&skin(), Some(&cape), false, std::f32::consts::PI, 0.0);
        assert_eq!(at(&from_back, 0.0, 18.0), [255, 255, 0, 255], "cape covers the back");
        let from_front = render(&skin(), Some(&cape), false, 0.0, 0.0);
        assert_eq!(at(&from_front, 0.0, 18.0), [0, 255, 0, 255], "body hides the cape from the front");
    }

    #[test]
    fn old_skins_get_mirrored_limbs() {
        let mut old = RgbaImage::new(64, 32);
        fill(&mut old, 4, 20, 4, 12, [9, 9, 9, 255]); // right leg front
        let m = modernize(&old);
        assert_eq!(m.height(), 64);
        assert_eq!(m.get_pixel(20, 52).0, [9, 9, 9, 255], "left leg front copied");
    }

    #[test]
    fn poses_move_the_limbs() {
        assert_eq!(Pose::Idle.rig(0.0).r_leg, 0.0, "idle keeps the legs still");
        let walk = Pose::Walk.rig(0.3);
        assert!(walk.l_leg > 0.0 && walk.r_leg < 0.0, "walking legs swing opposite ways");
        assert!(Pose::Crouch.rig(1.0).body_x > 0.4, "crouching leans in");
        let mut s = skin();
        fill(&mut s, 40, 16, 16, 16, [9, 200, 9, 255]); // right arm, every face
        let wave = render_posed(&s, None, false, false, &Pose::Wave.rig(0.5), View { yaw: 0.0, pitch: 0.0, scale: SCALE, ss: 1 }, OUT_W, OUT_H);
        let idle = render_posed(&s, None, false, false, &Pose::Idle.rig(0.5), View { yaw: 0.0, pitch: 0.0, scale: SCALE, ss: 1 }, OUT_W, OUT_H);
        assert_ne!(wave.as_raw(), idle.as_raw(), "a raised arm draws differently");
        assert_eq!(Pose::from_key("run"), Pose::Run);
        assert_eq!(Pose::from_key("nope"), Pose::Walk);
    }
}

#[cfg(test)]
mod bench {
    use super::*;

    /// cargo test --release -p xclient-app frame_timing -- --ignored --nocapture
    #[test]
    #[ignore]
    fn frame_timing() {
        let mut skin = RgbaImage::new(64, 64);
        for (x, y, p) in skin.enumerate_pixels_mut() {
            *p = Rgba([(x * 4) as u8, (y * 4) as u8, 128, 255]);
        }
        let cape = RgbaImage::from_pixel(64, 32, Rgba([200, 50, 200, 255]));
        let rig = Rig { r_arm: (-0.4, -0.1), l_arm: (0.4, 0.1), r_leg: 0.3, l_leg: -0.3, ..Default::default() };
        for (w, h, scale, ss) in [(560u32, 560u32, 11.7f32, 1u32), (560, 560, 11.7, 2), (440, 620, 13.0, 1), (440, 620, 13.0, 2)] {
            let n = 20;
            let t = std::time::Instant::now();
            for i in 0..n {
                let v = View { yaw: -0.35 + i as f32 * 0.1, pitch: 0.1, scale, ss };
                std::hint::black_box(render_posed(&skin, Some(&cape), false, false, &rig, v, w, h));
            }
            println!("{w}x{h} ss{ss}: {:.1} ms/frame", t.elapsed().as_secs_f64() * 1000.0 / n as f64);
        }
    }
}
