//! Port of electron/elytraBake.cjs: paint the elytra half of a cape texture from the cape's
//! own faces, so custom capes look designed when flying.

use crate::js;
use crate::png::{self, PngError};
use std::path::Path;

/// Unused corner pixel stamped on capes that ship a hand-designed elytra.
pub const ELYTRA_MARKER: (usize, usize, [u8; 4]) = (63, 31, [88, 0, 88, 1]);

fn pixel(rgba: &[u8], w: usize, x: usize, y: usize) -> [u8; 4] {
    let o = (y * w + x) * 4;
    [rgba[o], rgba[o + 1], rgba[o + 2], rgba[o + 3]]
}

/// Like the original: no height check, so a write past the end is dropped.
fn set_pixel(rgba: &mut [u8], w: usize, x: i64, y: i64, c: [u8; 4]) {
    if x < 0 || y < 0 || x >= w as i64 {
        return;
    }
    let o = (y as usize * w + x as usize) * 4;
    if o + 4 <= rgba.len() {
        rgba[o..o + 4].copy_from_slice(&c);
    }
}

fn sample(rgba: &[u8], w: usize, h: usize, x: i64, y: i64) -> [u8; 4] {
    let sx = x.clamp(0, w as i64 - 1) as usize;
    let sy = y.clamp(0, h as i64 - 1) as usize;
    pixel(rgba, w, sx, sy)
}

fn shade([r, g, b, a]: [u8; 4], mul: f64) -> [u8; 4] {
    let f = |v: u8| js::round(f64::from(v) * mul).clamp(0.0, 255.0) as u8;
    [f(r), f(g), f(b), a]
}

#[allow(clippy::too_many_arguments)]
fn copy_scaled(
    src: &[u8],
    (sw, sh): (usize, usize),
    (sx, sy, s_w, s_h): (i64, i64, i64, i64),
    dest: &mut [u8],
    dw: usize,
    (dx, dy, d_w, d_h): (i64, i64, i64, i64),
    tint: f64,
) {
    for y in 0..d_h {
        for x in 0..d_w {
            let u = sx + (x * s_w).div_euclid(d_w);
            let v = sy + (y * s_h).div_euclid(d_h);
            let c = shade(sample(src, sw, sh, u, v), tint);
            set_pixel(dest, dw, dx + x, dy + y, c);
        }
    }
}

fn has_designed_elytra(rgba: &[u8], w: usize, h: usize) -> bool {
    if w < 64 || h < 32 {
        return false;
    }
    let (x, y, color) = ELYTRA_MARKER;
    pixel(rgba, w, x, y) == color
}

pub fn bake_elytra_rgba(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    if w < 64 || h < 32 || has_designed_elytra(rgba, w, h) {
        return rgba.to_vec();
    }
    let mut out = rgba.to_vec();
    for y in 0..32 {
        for x in 22..64 {
            set_pixel(&mut out, w, x, y, [0, 0, 0, 0]);
        }
    }
    let s = (w, h);
    copy_scaled(rgba, s, (1, 1, 10, 16), &mut out, w, (24, 2, 10, 20), 1.0);
    copy_scaled(rgba, s, (12, 1, 10, 16), &mut out, w, (36, 2, 10, 20), 0.82);
    copy_scaled(rgba, s, (1, 0, 10, 1), &mut out, w, (24, 0, 10, 2), 0.9);
    copy_scaled(rgba, s, (11, 0, 10, 1), &mut out, w, (34, 0, 10, 2), 0.7);
    copy_scaled(rgba, s, (0, 1, 1, 16), &mut out, w, (22, 2, 2, 20), 0.75);
    copy_scaled(rgba, s, (11, 1, 1, 16), &mut out, w, (34, 2, 2, 20), 0.65);

    for y in 2..22 {
        let c = pixel(&out, w, 24, y);
        if c[3] < 8 {
            continue;
        }
        set_pixel(&mut out, w, 24, y as i64, shade(c, 1.18));
        let inner = pixel(&out, w, 33, y);
        if inner[3] >= 8 {
            set_pixel(&mut out, w, 33, y as i64, shade(inner, 0.72));
        }
    }
    out
}

pub fn bake_elytra_png(png_bytes: &[u8]) -> Result<Vec<u8>, PngError> {
    let img = png::read_png_rgba(png_bytes)?;
    let baked = bake_elytra_rgba(&img.rgba, img.width, img.height);
    Ok(png::write_png_rgba(img.width, img.height, &baked))
}

/// `bakeElytraFile(file, dest = file)`.
pub fn bake_elytra_file(file: &Path, dest: Option<&Path>) -> Result<(), String> {
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
    let baked = bake_elytra_png(&bytes).map_err(|e| e.to_string())?;
    std::fs::write(dest.unwrap_or(file), baked).map_err(|e| e.to_string())
}
