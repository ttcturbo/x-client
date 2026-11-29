//! Port of electron/xTotem.cjs: the 16×16 X Client totem in the accent colour, with two
//! sparks circling the outline, baked as a 16-frame vertical animation strip.
//!
//! Trig goes through `libm` (fdlibm, like V8's Math.sin/cos/atan2/pow) so every pixel
//! rounds the same way as in the Electron app.

use crate::js;
use crate::png;
use std::f64::consts::PI;

const SIZE: usize = 16;
pub const X_TOTEM_FRAMES: usize = 16;
const INSET: usize = 3;
pub const X_TOTEM_VERSION: u32 = 2;
pub const MCMETA: &str = "{\n  \"animation\": {\n    \"frametime\": 2,\n    \"interpolate\": true\n  }\n}";

type C = [f64; 3];

fn hex_to_rgb(hex: &str) -> C {
    let s = hex.replacen('#', "", 1);
    let n = if s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        u32::from_str_radix(&s, 16).unwrap()
    } else {
        0xa855f7
    };
    [f64::from((n >> 16) & 255), f64::from((n >> 8) & 255), f64::from(n & 255)]
}

fn mix(a: C, b: C, t: f64) -> C {
    [0, 1, 2].map(|i| js::round(a[i] + (b[i] - a[i]) * t))
}

const WHITE: C = [255.0, 255.0, 255.0];
const OUTLINE: C = [12.0, 11.0, 16.0];

fn body_mask() -> [bool; SIZE * SIZE] {
    let mut m = [false; SIZE * SIZE];
    for y in INSET..SIZE - INSET {
        for x in INSET..SIZE - INSET {
            let d1 = x as i64 - y as i64;
            let d2 = x as i64 + y as i64 - (SIZE as i64 - 1);
            if d1 == 0 || d1 == 1 || d2 == 0 || d2 == -1 {
                m[y * SIZE + x] = true;
            }
        }
    }
    m
}

fn outline_mask(body: &[bool; SIZE * SIZE]) -> [bool; SIZE * SIZE] {
    let mut out = [false; SIZE * SIZE];
    for y in 0..SIZE as i64 {
        for x in 0..SIZE as i64 {
            if body[y as usize * SIZE + x as usize] {
                continue;
            }
            let near = (-1..=1).any(|dy| {
                (-1..=1).any(|dx| {
                    let (nx, ny) = (x + dx, y + dy);
                    nx >= 0 && ny >= 0 && nx < SIZE as i64 && ny < SIZE as i64 && body[ny as usize * SIZE + nx as usize]
                })
            });
            out[y as usize * SIZE + x as usize] = near;
        }
    }
    out
}

pub struct XTotem {
    pub png: Vec<u8>,
    pub mcmeta: &'static str,
    pub frames: usize,
}

/// `generateXTotem(accentHex)`; `accent` is `String(hex || '')`.
pub fn generate_x_totem(accent: &str) -> XTotem {
    let accent = hex_to_rgb(accent);
    let light = mix(accent, WHITE, 0.22);
    let shine = mix(accent, WHITE, 0.6);
    let dark = accent.map(|v| js::round(v * 0.62));
    let deep = accent.map(|v| js::round(v * 0.35));
    let body = body_mask();
    let outline = outline_mask(&body);
    let is_body = |x: i64, y: i64| x >= 0 && y >= 0 && x < SIZE as i64 && y < SIZE as i64 && body[y as usize * SIZE + x as usize];
    let center = (SIZE as f64 - 1.0) / 2.0;

    let mut rgba = vec![0u8; SIZE * SIZE * X_TOTEM_FRAMES * 4];
    for f in 0..X_TOTEM_FRAMES {
        let phase = (f as f64 / X_TOTEM_FRAMES as f64) * PI * 2.0;
        let pulse = 0.5 + 0.5 * libm::sin(phase * 2.0);
        for y in 0..SIZE {
            for x in 0..SIZE {
                let i = y * SIZE + x;
                let (xi, yi) = (x as i64, y as i64);
                let (xf, yf) = (x as f64, y as f64);
                let c = if body[i] {
                    let t = (xf + yf) / (2.0 * (SIZE as f64 - 1.0));
                    let mut c = mix(light, dark, t);
                    if !is_body(xi, yi - 1) || !is_body(xi - 1, yi) {
                        c = mix(c, shine, 0.55);
                    }
                    if !is_body(xi, yi + 1) || !is_body(xi + 1, yi) {
                        c = mix(c, deep, 0.55);
                    }
                    let core = (xf - center).abs().max((yf - center).abs());
                    if core <= 0.5 {
                        c = mix(c, shine, 0.35 + 0.45 * pulse);
                    }
                    Some(c)
                } else if outline[i] {
                    let a = libm::atan2(yf - center, xf - center);
                    let spark = libm::pow(libm::cos(a - phase).max(0.0), 5.0)
                        + libm::pow(libm::cos(a - phase - PI).max(0.0), 5.0);
                    Some(mix(OUTLINE, if spark > 0.6 { shine } else { accent }, (spark * 1.6).min(1.0)))
                } else {
                    None
                };
                if let Some(c) = c {
                    let o = ((f * SIZE + y) * SIZE + x) * 4;
                    rgba[o] = c[0] as u8;
                    rgba[o + 1] = c[1] as u8;
                    rgba[o + 2] = c[2] as u8;
                    rgba[o + 3] = 255;
                }
            }
        }
    }
    XTotem {
        png: png::write_png_rgba(SIZE as u32, (SIZE * X_TOTEM_FRAMES) as u32, &rgba),
        mcmeta: MCMETA,
        frames: X_TOTEM_FRAMES,
    }
}
