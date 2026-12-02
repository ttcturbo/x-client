//! A small software renderer for the Skins page's 3D character: the skin's boxes (head, body,
//! arms, legs and their second layers) and an optional cape, drawn with an orthographic camera,
//! nearest-neighbour texturing and a depth buffer, then shrunk 2x for smooth edges. GPUI has no 3D,
//! so the page shows the result as an image and re-renders it when the view turns.
//!
//! The player faces +z and the camera looks from +z; x is the player's left. Texture layout is the
//! Minecraft skin layout (64x64, with the old 64x32 skins converted to it first).

use image::{Rgba, RgbaImage};

pub const OUT_W: u32 = 280;
pub const OUT_H: u32 = 340;
const SS: u32 = 2;
const SCALE: f32 = 16.0;

type V3 = [f32; 3];

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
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

struct Canvas {
    w: u32,
    h: u32,
    color: Vec<[u8; 4]>,
    depth: Vec<f32>,
    yaw: f32,
    pitch: f32,
}

impl Canvas {
    fn new(w: u32, h: u32, yaw: f32, pitch: f32) -> Self {
        Self { w, h, color: vec![[0; 4]; (w * h) as usize], depth: vec![f32::NEG_INFINITY; (w * h) as usize], yaw, pitch }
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
        (self.w as f32 / 2.0 + p[0] * SCALE * SS as f32, self.h as f32 / 2.0 - (p[1] - 16.0) * SCALE * SS as f32, p[2])
    }

    #[allow(clippy::too_many_arguments)]
    fn face(&mut self, tex: &RgbaImage, rect: (u32, u32, u32, u32), p: V3, u: V3, v: V3, normal: V3, mirror: bool) {
        // Facing away from the camera: skip.
        if self.rot(normal)[2] <= 0.0 {
            return;
        }
        let a = self.project(self.rot(p));
        let b = self.project(self.rot(add(p, u)));
        let c = self.project(self.rot(add(p, v)));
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
                self.color[i] = [px4[0], px4[1], px4[2], 255];
            }
        }
    }

    /// A box centred at `c` with size (w, h, d) grown by `grow` on every side.
    fn boxed(&mut self, tex: &RgbaImage, t: Tex, c: V3, grow: f32) {
        let (hx, hy, hz) = (t.w as f32 / 2.0 + grow, t.h as f32 / 2.0 + grow, t.d as f32 / 2.0 + grow);
        let faces: [(Face, V3, V3, V3, V3); 6] = [
            (Face::Front, [c[0] - hx, c[1] + hy, c[2] + hz], [2.0 * hx, 0.0, 0.0], [0.0, -2.0 * hy, 0.0], [0.0, 0.0, 1.0]),
            (Face::Back, [c[0] + hx, c[1] + hy, c[2] - hz], [-2.0 * hx, 0.0, 0.0], [0.0, -2.0 * hy, 0.0], [0.0, 0.0, -1.0]),
            (Face::Right, [c[0] - hx, c[1] + hy, c[2] - hz], [0.0, 0.0, 2.0 * hz], [0.0, -2.0 * hy, 0.0], [-1.0, 0.0, 0.0]),
            (Face::Left, [c[0] + hx, c[1] + hy, c[2] + hz], [0.0, 0.0, -2.0 * hz], [0.0, -2.0 * hy, 0.0], [1.0, 0.0, 0.0]),
            (Face::Top, [c[0] - hx, c[1] + hy, c[2] - hz], [2.0 * hx, 0.0, 0.0], [0.0, 0.0, 2.0 * hz], [0.0, 1.0, 0.0]),
            (Face::Bottom, [c[0] - hx, c[1] - hy, c[2] + hz], [2.0 * hx, 0.0, 0.0], [0.0, 0.0, -2.0 * hz], [0.0, -1.0, 0.0]),
        ];
        for (f, p, u, v, n) in faces {
            self.face(tex, t.rect(f), p, u, v, n, false);
        }
    }
}

/// The character (and cape) turned by `yaw` / `pitch` (radians), as an `OUT_W` x `OUT_H` image.
pub fn render(skin: &RgbaImage, cape: Option<&RgbaImage>, slim: bool, yaw: f32, pitch: f32) -> RgbaImage {
    let skin = modernize(skin);
    let mut cv = Canvas::new(OUT_W * SS, OUT_H * SS, yaw, pitch);
    let arm_w = if slim { 3 } else { 4 };
    let arm_x = if slim { 5.5 } else { 6.0 };
    // (texture, centre, grow): base layer first, then the second layer a little larger.
    let parts: [(Tex, V3); 6] = [
        (Tex { u: 0, v: 0, w: 8, h: 8, d: 8 }, [0.0, 28.0, 0.0]),
        (Tex { u: 16, v: 16, w: 8, h: 12, d: 4 }, [0.0, 18.0, 0.0]),
        (Tex { u: 40, v: 16, w: arm_w, h: 12, d: 4 }, [-arm_x, 18.0, 0.0]),
        (Tex { u: 32, v: 48, w: arm_w, h: 12, d: 4 }, [arm_x, 18.0, 0.0]),
        (Tex { u: 0, v: 16, w: 4, h: 12, d: 4 }, [-2.0, 6.0, 0.0]),
        (Tex { u: 16, v: 48, w: 4, h: 12, d: 4 }, [2.0, 6.0, 0.0]),
    ];
    for (t, c) in parts {
        cv.boxed(&skin, t, c, 0.0);
    }
    let overlays: [(Tex, V3, f32); 6] = [
        (Tex { u: 32, v: 0, w: 8, h: 8, d: 8 }, [0.0, 28.0, 0.0], 0.5),
        (Tex { u: 16, v: 32, w: 8, h: 12, d: 4 }, [0.0, 18.0, 0.0], 0.25),
        (Tex { u: 40, v: 32, w: arm_w, h: 12, d: 4 }, [-arm_x, 18.0, 0.0], 0.25),
        (Tex { u: 48, v: 48, w: arm_w, h: 12, d: 4 }, [arm_x, 18.0, 0.0], 0.25),
        (Tex { u: 0, v: 32, w: 4, h: 12, d: 4 }, [-2.0, 6.0, 0.0], 0.25),
        (Tex { u: 0, v: 48, w: 4, h: 12, d: 4 }, [2.0, 6.0, 0.0], 0.25),
    ];
    for (t, c, g) in overlays {
        cv.boxed(&skin, t, c, g);
    }
    if let Some(cape) = cape {
        // 10x16x1, hanging behind the body; its outside (texture 1,1) faces away from the player.
        let t = Tex { u: 0, v: 0, w: 10, h: 16, d: 1 };
        let c = [0.0, 20.0, -2.5];
        let (hx, hy, hz) = (5.0, 8.0, 0.5);
        cv.face(cape, t.rect(Face::Front), [c[0] + hx, c[1] + hy, c[2] - hz], [-2.0 * hx, 0.0, 0.0], [0.0, -2.0 * hy, 0.0], [0.0, 0.0, -1.0], false);
        cv.face(cape, t.rect(Face::Back), [c[0] - hx, c[1] + hy, c[2] + hz], [2.0 * hx, 0.0, 0.0], [0.0, -2.0 * hy, 0.0], [0.0, 0.0, 1.0], false);
        cv.face(cape, t.rect(Face::Top), [c[0] - hx, c[1] + hy, c[2] - hz], [2.0 * hx, 0.0, 0.0], [0.0, 0.0, 2.0 * hz], [0.0, 1.0, 0.0], false);
        cv.face(cape, t.rect(Face::Bottom), [c[0] - hx, c[1] - hy, c[2] + hz], [2.0 * hx, 0.0, 0.0], [0.0, 0.0, -2.0 * hz], [0.0, -1.0, 0.0], false);
        cv.face(cape, t.rect(Face::Right), [c[0] - hx, c[1] + hy, c[2] - hz], [0.0, 0.0, 2.0 * hz], [0.0, -2.0 * hy, 0.0], [-1.0, 0.0, 0.0], false);
        cv.face(cape, t.rect(Face::Left), [c[0] + hx, c[1] + hy, c[2] + hz], [0.0, 0.0, -2.0 * hz], [0.0, -2.0 * hy, 0.0], [1.0, 0.0, 0.0], false);
    }
    let mut big = RgbaImage::new(cv.w, cv.h);
    for (i, c) in cv.color.iter().enumerate() {
        big.put_pixel(i as u32 % cv.w, i as u32 / cv.w, Rgba(*c));
    }
    image::imageops::resize(&big, OUT_W, OUT_H, image::imageops::FilterType::Triangle)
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
}
