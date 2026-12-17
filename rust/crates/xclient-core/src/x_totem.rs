//! Port of electron/xTotem.cjs: the slim 32×32 X Client totem in the accent colour, with a
//! glint sweeping across it, baked as a 16-frame vertical animation strip.

use crate::js;
use crate::png;

const SIZE: usize = 32;
pub const X_TOTEM_FRAMES: usize = 16;
pub const X_TOTEM_VERSION: u32 = 3;
pub const MCMETA: &str = "{\n  \"animation\": {\n    \"frametime\": 2,\n    \"interpolate\": true\n  }\n}";
/// Left arm, from the crossing outwards: (first column, one past the last). Mirrored for the rest.
const ARM: [(usize, usize); 12] = [(14, 17), (13, 17), (12, 16), (11, 15), (11, 15), (10, 14), (9, 13), (8, 13), (7, 12), (6, 11), (6, 11), (5, 10)];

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

#[derive(Clone, Copy, PartialEq)]
enum Face {
    Empty,
    Lit,
    Flat,
    Shaded,
}

/// Every arm is lit on its left edge and shaded on its right, like a chiselled bar.
fn body_faces() -> [Face; SIZE * SIZE] {
    let mut face = [Face::Empty; SIZE * SIZE];
    for (r, &(from, to)) in ARM.iter().enumerate() {
        for y in [SIZE / 2 - 1 - r, SIZE / 2 + r] {
            for (a, b) in [(from, to), (SIZE - to, SIZE - from)] {
                for x in a..b {
                    // Where the arms meet they are one shape, so only its outer edges are lit or shaded.
                    let i = y * SIZE + x;
                    face[i] = if x == a && face[i] == Face::Empty {
                        Face::Lit
                    } else if x == b - 1 {
                        Face::Shaded
                    } else {
                        Face::Flat
                    };
                }
            }
        }
    }
    face
}

pub struct XTotem {
    pub png: Vec<u8>,
    pub mcmeta: &'static str,
    pub frames: usize,
}

/// `generateXTotem(accentHex)`; `accent` is `String(hex || '')`.
pub fn generate_x_totem(accent: &str) -> XTotem {
    let accent = hex_to_rgb(accent);
    let light = mix(accent, WHITE, 0.55);
    let dark = accent.map(|v| js::round(v * 0.58));
    let face = body_faces();
    let at = |x: usize, y: usize| if x < SIZE && y < SIZE { face[y * SIZE + x] } else { Face::Empty };
    let solid = |x: usize, y: usize| at(x, y) != Face::Empty;

    let mut rgba = vec![0u8; SIZE * SIZE * X_TOTEM_FRAMES * 4];
    for f in 0..X_TOTEM_FRAMES {
        // Diagonal glint, top left to bottom right. It starts and ends off the X, so the loop is seamless.
        let glint = -4.0 + f as f64 * 4.75;
        for y in 0..SIZE {
            for x in 0..SIZE {
                let base = match at(x, y) {
                    Face::Lit => light,
                    Face::Flat => accent,
                    Face::Shaded => dark,
                    Face::Empty => {
                        if solid(x.wrapping_sub(1), y) || solid(x + 1, y) || solid(x, y.wrapping_sub(1)) || solid(x, y + 1) {
                            put(&mut rgba, f, x, y, OUTLINE);
                        }
                        continue;
                    }
                };
                let half = SIZE as f64 / 2.0;
                let yf = y as f64;
                let mut c = if yf < half { mix(base, WHITE, (half - yf) * 0.012) } else { mix(base, OUTLINE, (yf - half) * 0.016) };
                let near = 1.0 - (x as f64 + yf - glint).abs() / 6.0;
                if near > 0.0 {
                    c = mix(c, WHITE, near * 0.85);
                }
                put(&mut rgba, f, x, y, c);
            }
        }
    }
    XTotem {
        png: png::write_png_rgba(SIZE as u32, (SIZE * X_TOTEM_FRAMES) as u32, &rgba),
        mcmeta: MCMETA,
        frames: X_TOTEM_FRAMES,
    }
}

fn put(rgba: &mut [u8], frame: usize, x: usize, y: usize, c: C) {
    let o = ((frame * SIZE + y) * SIZE + x) * 4;
    rgba[o..o + 4].copy_from_slice(&[c[0] as u8, c[1] as u8, c[2] as u8, 255]);
}
