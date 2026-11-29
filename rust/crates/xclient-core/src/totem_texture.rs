//! Port of electron/totemTexture.cjs: turn a skin, a big picture or a 16×16 sprite into a
//! totem item texture (transparent background, 16×16).
//!
//! The template (`assets/totem-item.png`) is passed in. The dev-only helpers that rewrite
//! the template inside the source tree (`makePreviewTransparent`) are not ported.

use crate::js;
use crate::png::{self, Image, PngError};
use std::path::Path;

pub const SIZE: usize = 16;

/// Node's `pixel()` on a Buffer: reads past the end give `undefined`, written back as 0.
fn pixel(rgba: &[u8], w: usize, x: usize, y: usize) -> [u8; 4] {
    let o = (y * w + x) * 4;
    let g = |i: usize| rgba.get(o + i).copied().unwrap_or(0);
    [g(0), g(1), g(2), g(3)]
}

fn set_pixel(rgba: &mut [u8], w: usize, x: i64, y: i64, c: [u8; 4]) {
    let h = (rgba.len() / 4 / w) as i64;
    if x < 0 || y < 0 || x >= w as i64 || y >= h {
        return;
    }
    let o = (y as usize * w + x as usize) * 4;
    rgba[o..o + 4].copy_from_slice(&c);
}

fn is_skin_layout(w: u32, h: u32) -> bool {
    w == 64 && (h == 64 || h == 32)
}

fn is_near_black(r: u8, g: u8, b: u8, a: u8) -> bool {
    a < 8 || (r <= 24 && g <= 24 && b <= 24)
}

/// Flood-fill near-black pixels from the edges to transparent (same LIFO order as the
/// original, so the result is identical).
fn punch_edge_background(rgba: &mut [u8], w: usize, h: usize) {
    let mut seen = vec![false; w * h];
    let mut stack: Vec<usize> = Vec::new();
    let push = |x: i64, y: i64, seen: &mut Vec<bool>, stack: &mut Vec<usize>| {
        if x < 0 || y < 0 || x >= w as i64 || y >= h as i64 {
            return;
        }
        let i = y as usize * w + x as usize;
        if seen[i] {
            return;
        }
        seen[i] = true;
        stack.push(i);
    };
    for x in 0..w as i64 {
        push(x, 0, &mut seen, &mut stack);
        push(x, h as i64 - 1, &mut seen, &mut stack);
    }
    for y in 0..h as i64 {
        push(0, y, &mut seen, &mut stack);
        push(w as i64 - 1, y, &mut seen, &mut stack);
    }
    while let Some(i) = stack.pop() {
        let o = i * 4;
        if !is_near_black(rgba[o], rgba[o + 1], rgba[o + 2], rgba[o + 3]) {
            continue;
        }
        rgba[o + 3] = 0;
        let (x, y) = ((i % w) as i64, (i / w) as i64);
        push(x + 1, y, &mut seen, &mut stack);
        push(x - 1, y, &mut seen, &mut stack);
        push(x, y + 1, &mut seen, &mut stack);
        push(x, y - 1, &mut seen, &mut stack);
    }
}

#[derive(Clone, Copy)]
struct Box_ {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}

fn bounds(rgba: &[u8], w: usize, h: usize) -> Box_ {
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (w as i64, h as i64, -1i64, -1i64);
    for y in 0..h {
        for x in 0..w {
            if rgba[(y * w + x) * 4 + 3] < 12 {
                continue;
            }
            min_x = min_x.min(x as i64);
            min_y = min_y.min(y as i64);
            max_x = max_x.max(x as i64);
            max_y = max_y.max(y as i64);
        }
    }
    if max_x < min_x {
        return Box_ { x: 0, y: 0, w, h };
    }
    Box_ { x: min_x as usize, y: min_y as usize, w: (max_x - min_x + 1) as usize, h: (max_y - min_y + 1) as usize }
}

fn scale_to_square(src: &[u8], sw: usize, b: Box_, size: usize) -> Vec<u8> {
    let mut out = vec![0u8; size * size * 4];
    let fit = (size as f64 / b.w as f64).min(size as f64 / b.h as f64);
    let dw = js::round(b.w as f64 * fit).max(1.0) as usize;
    let dh = js::round(b.h as f64 * fit).max(1.0) as usize;
    let ox = ((size as f64 - dw as f64) / 2.0).floor() as i64;
    let oy = ((size as f64 - dh as f64) / 2.0).floor() as i64;
    for y in 0..dh {
        for x in 0..dw {
            let sx = b.x + (b.w - 1).min((x * b.w) / dw);
            let sy = b.y + (b.h - 1).min((y * b.h) / dh);
            let c = pixel(src, sw, sx, sy);
            if c[3] < 8 {
                continue;
            }
            set_pixel(&mut out, size, ox + x as i64, oy + y as i64, c);
        }
    }
    out
}

fn load_template(template: &Path) -> Result<Vec<u8>, PngError> {
    if !template.exists() {
        return Ok(vec![0u8; SIZE * SIZE * 4]);
    }
    let bytes = std::fs::read(template).map_err(|_| PngError::Corrupt("read template"))?;
    let mut img = png::read_png_rgba(&bytes)?;
    if img.width as usize == SIZE && img.height as usize == SIZE {
        return Ok(img.rgba);
    }
    let (w, h) = (img.width as usize, img.height as usize);
    punch_edge_background(&mut img.rgba, w, h);
    let b = bounds(&img.rgba, w, h);
    Ok(scale_to_square(&img.rgba, w, b, SIZE))
}

type Px = [f64; 4];

fn px(c: [u8; 4]) -> Px {
    c.map(f64::from)
}

fn mix_px(base: Px, over: Option<Px>) -> Px {
    let Some(over) = over else { return base };
    if over[3] < 12.0 {
        return base;
    }
    let t = over[3] / 255.0;
    [
        js::round(over[0] * t + base[0] * (1.0 - t)),
        js::round(over[1] * t + base[1] * (1.0 - t)),
        js::round(over[2] * t + base[2] * (1.0 - t)),
        base[3].max(over[3]),
    ]
}

fn sample_box(skin: &Image, b: Option<Box_>, u: f64, v: f64) -> Px {
    let Some(b) = b else { return [0.0; 4] };
    let uu = u.max(0.0).min(0.999);
    let vv = v.max(0.0).min(0.999);
    let sx = b.x + (b.w - 1).min((uu * b.w as f64).floor() as usize);
    let sy = b.y + (b.h - 1).min((vv * b.h as f64).floor() as usize);
    px(pixel(&skin.rgba, skin.width as usize, sx, sy))
}

fn is_slim_skin(skin: &Image) -> bool {
    if skin.width != 64 || skin.height < 64 {
        return false;
    }
    pixel(&skin.rgba, 64, 50, 16)[3] < 64
}

fn sample_limb(skin: &Image, b: Option<Box_>, over: Option<Box_>, u: f64, v: f64, mirror: bool) -> Px {
    let uu = if mirror { 1.0 - u } else { u };
    // `over` null → sampleBox returns [0,0,0,0], which mixPx ignores (alpha < 12).
    mix_px(sample_box(skin, b, uu, v), Some(sample_box(skin, over, uu, v)))
}

fn unit(i: i64, n: i64) -> f64 {
    if n <= 1 {
        return 0.5;
    }
    (i as f64 / (n - 1) as f64).max(0.0).min(1.0)
}

const fn bx(x: usize, y: usize, w: usize, h: usize) -> Option<Box_> {
    Some(Box_ { x, y, w, h })
}

pub fn bake_skin_onto_totem(skin: &Image, template: &Path) -> Result<Vec<u8>, PngError> {
    let tpl = load_template(template)?;
    let mut out = vec![0u8; SIZE * SIZE * 4];
    let slim = is_slim_skin(skin);
    let aw = if slim { 3 } else { 4 };
    let tall = skin.height >= 64;
    let mirror_left = !tall;
    let head = bx(8, 8, 8, 8);
    let hat = bx(40, 8, 8, 8);
    let body = bx(20, 20, 8, 12);
    let body_over = if tall { bx(20, 36, 8, 12) } else { None };
    let arm_r = bx(44, 20, aw, 12);
    let arm_r_over = if tall { bx(44, 36, aw, 12) } else { None };
    let arm_l = if tall { bx(36, 52, aw, 12) } else { arm_r };
    let arm_l_over = if tall { bx(52, 52, aw, 12) } else { None };
    let leg_r = bx(4, 20, 4, 12);
    let leg_r_over = if tall { bx(4, 36, 4, 12) } else { None };
    let leg_l = if tall { bx(20, 52, 4, 12) } else { leg_r };
    let leg_l_over = if tall { bx(4, 52, 4, 12) } else { None };
    let shirt_fallback = sample_box(skin, body, 0.5, 0.25);

    for y in 0..SIZE as i64 {
        for x in 0..SIZE as i64 {
            if pixel(&tpl, SIZE, x as usize, y as usize)[3] < 8 {
                continue;
            }
            let mut c = if y <= 7 {
                let (u, v) = (unit(x - 4, 8), unit(y, 8));
                mix_px(sample_box(skin, head, u, v), Some(sample_box(skin, hat, u, v)))
            } else if y <= 10 && x <= 3 {
                sample_limb(skin, arm_r, arm_r_over, unit(x, 4), unit(y - 8, 3), false)
            } else if y <= 10 && x >= 12 {
                sample_limb(skin, arm_l, arm_l_over, unit(x - 12, 3), unit(y - 8, 3), mirror_left)
            } else if y >= 13 {
                if x <= 7 {
                    sample_limb(skin, leg_r, leg_r_over, unit(x - 5, 3), unit(y - 13, 3), false)
                } else {
                    sample_limb(skin, leg_l, leg_l_over, unit(x - 8, 3), unit(y - 13, 3), mirror_left)
                }
            } else {
                let u = unit(x - 4, 8);
                let v = 0.2 + unit(y - 8, 5) * 0.55;
                mix_px(sample_box(skin, body, u, v), Some(sample_box(skin, body_over, u, v)))
            };
            if c[3] < 12.0 {
                c = shirt_fallback;
            }
            set_pixel(&mut out, SIZE, x, y, [c[0] as u8, c[1] as u8, c[2] as u8, 255]);
        }
    }
    Ok(png::write_png_rgba(SIZE as u32, SIZE as u32, &out))
}

fn sprite_from_image(img: &Image) -> Vec<u8> {
    let (w, h) = (img.width as usize, img.height as usize);
    let mut rgba = img.rgba.clone();
    punch_edge_background(&mut rgba, w, h);
    let b = bounds(&rgba, w, h);
    png::write_png_rgba(SIZE as u32, SIZE as u32, &scale_to_square(&rgba, w, b, SIZE))
}

pub fn to_totem_item_png(png_bytes: &[u8], template: &Path) -> Result<Vec<u8>, PngError> {
    let img = png::read_png_rgba(png_bytes)?;
    if img.width as usize == SIZE && img.height as usize == SIZE {
        let mut rgba = img.rgba.clone();
        punch_edge_background(&mut rgba, SIZE, SIZE);
        return Ok(png::write_png_rgba(SIZE as u32, SIZE as u32, &rgba));
    }
    if is_skin_layout(img.width, img.height) {
        return bake_skin_onto_totem(&img, template);
    }
    Ok(sprite_from_image(&img))
}

fn has_opaque_black_corner(png_bytes: &[u8]) -> bool {
    match png::read_png_rgba(png_bytes) {
        Ok(img) => {
            let a = img.rgba[3];
            a > 8 && is_near_black(img.rgba[0], img.rgba[1], img.rgba[2], a)
        }
        Err(_) => false,
    }
}

pub fn needs_totem_fix(png_bytes: &[u8]) -> bool {
    match png::read_png_rgba(png_bytes) {
        Ok(img) => {
            is_skin_layout(img.width, img.height) || img.width > 32 || img.height > 32 || has_opaque_black_corner(png_bytes)
        }
        Err(_) => false,
    }
}

pub fn punch_transparent_png(png_bytes: &[u8]) -> Result<Vec<u8>, PngError> {
    let img = png::read_png_rgba(png_bytes)?;
    let mut rgba = img.rgba.clone();
    punch_edge_background(&mut rgba, img.width as usize, img.height as usize);
    Ok(png::write_png_rgba(img.width, img.height, &rgba))
}
