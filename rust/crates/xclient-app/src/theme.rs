//! Colours and sizes from src/styles/tokens.css with the src/styles/handmade.css overrides
//! (flat colours, sharp corners), and the UI scale from Settings (appearance.json uiScale).

use gpui::{Hsla, Pixels, Rgba, rgb, rgba};
use std::sync::atomic::{AtomicU32, Ordering};

/// The UI scale as f32 bits (1.0 = 100%). The React app scales its whole page with a CSS
/// transform; here every size goes through `px`, which applies it.
static SCALE: AtomicU32 = AtomicU32::new(0x3f80_0000);

pub fn ui_scale() -> f32 {
    f32::from_bits(SCALE.load(Ordering::Relaxed))
}

/// Settings' range is 75..=125 percent.
pub fn set_ui_scale(pct: f64) {
    let s = (pct.clamp(75.0, 125.0) / 100.0) as f32;
    SCALE.store(s.to_bits(), Ordering::Relaxed);
}

/// A CSS pixel at the current UI scale.
pub fn px(v: f32) -> Pixels {
    gpui::px(v * ui_scale())
}

/// Corners: XS for tags and small icon buttons, SM for controls and rows, MD for cards, XL for dialogs.
/// (Home keeps its own, older set in home_theme.rs.)
pub const R_XS: f32 = 6.;
pub const R_SM: f32 = 8.;
pub const R_MD: f32 = 12.;
pub const R_XL: f32 = 14.;

pub const SIDEBAR_W: f32 = 228.;
pub const TITLEBAR_H: f32 = 36.;

pub fn bg_void() -> Rgba {
    rgb(0x0a0a0b)
}
pub fn bg_deep() -> Rgba {
    rgb(0x0d0d0e)
}
pub fn bg_base() -> Rgba {
    rgb(0x101011)
}
pub fn bg_panel() -> Rgba {
    rgb(0x17171a)
}
pub fn bg_elevated() -> Rgba {
    rgb(0x202024)
}
pub fn bg_hover() -> Rgba {
    rgb(0x2a2a2f)
}
pub fn line_subtle() -> Rgba {
    rgb(0x1e1e22)
}
pub fn line() -> Rgba {
    rgb(0x26262b)
}
pub fn line_strong() -> Rgba {
    rgb(0x3a3a41)
}
/// --accent-deep: the accent mixed 28% toward black (appearance.ts mixes for custom accents).
pub fn accent_deep() -> Rgba {
    let (r, g, b) = accent_rgb();
    let m = |c: u32| (c as f32 * 0.72).round() as u32;
    rgb((m(r) << 16) | (m(g) << 8) | m(b))
}
/// The accent as 0xRRGGBB.
pub fn accent_hex() -> u32 {
    ACCENT.load(Ordering::Relaxed)
}
pub fn success() -> Rgba {
    rgb(0x34d399)
}
pub fn warning() -> Rgba {
    rgb(0xfbbf24)
}
/// The accent colour (0xRRGGBB), changed from Settings; the launcher reads it on every draw.
static ACCENT: AtomicU32 = AtomicU32::new(0xa855f7);

/// Set the accent from a #rrggbb string (anything else is ignored).
pub fn set_accent_hex(hex: &str) {
    if let Some(h) = hex.strip_prefix('#')
        && h.len() == 6
        && let Ok(v) = u32::from_str_radix(h, 16)
    {
        ACCENT.store(v, Ordering::Relaxed);
    }
}

fn accent_rgb() -> (u32, u32, u32) {
    let v = ACCENT.load(Ordering::Relaxed);
    ((v >> 16) & 255, (v >> 8) & 255, v & 255)
}

pub fn accent() -> Rgba {
    rgb(ACCENT.load(Ordering::Relaxed))
}
/// The accent mixed 28% toward white, like the React tokens.
pub fn accent_bright() -> Rgba {
    let (r, g, b) = accent_rgb();
    let m = |c: u32| ((c as f32 + (255.0 - c as f32) * 0.28).round() as u32).min(255);
    rgb((m(r) << 16) | (m(g) << 8) | m(b))
}
pub fn accent_soft() -> Rgba {
    rgba((ACCENT.load(Ordering::Relaxed) << 8) | 0x24)
}
/// Ink on a filled accent surface: black on light accents, white otherwise.
pub fn on_accent() -> Rgba {
    let (r, g, b) = accent_rgb();
    let lin = |c: u32| {
        let s = c as f32 / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    if 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b) > 0.38 { rgb(0x111113) } else { rgb(0xffffff) }
}
pub fn text() -> Rgba {
    rgb(0xf4f4f6)
}
pub fn text_dim() -> Rgba {
    rgb(0xa1a1aa)
}
pub fn text_mute() -> Rgba {
    rgb(0x80808c)
}
pub fn danger() -> Rgba {
    rgb(0xf43f5e)
}

/// The close button's red on hover.
pub fn close_hover() -> Hsla {
    gpui::hsla(0.0, 0.72, 0.5, 1.0)
}

/// #rrggbb for a hue (degrees), saturation and lightness (0..1).
pub fn hsl_hex(h: f32, s: f32, l: f32) -> String {
    let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let hp = (h % 360.0) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 { 0 => (c, x, 0.0), 1 => (x, c, 0.0), 2 => (0.0, c, x), 3 => (0.0, x, c), 4 => (x, 0.0, c), _ => (c, 0.0, x) };
    let m = l - c / 2.0;
    let f = |v: f32| ((v + m) * 255.0).round().clamp(0.0, 255.0) as u32;
    format!("#{:02x}{:02x}{:02x}", f(r), f(g), f(b))
}

#[cfg(test)]
mod hsl_tests {
    use super::hsl_hex;
    #[test]
    fn hues() {
        assert_eq!(hsl_hex(0.0, 1.0, 0.5), "#ff0000");
        assert_eq!(hsl_hex(120.0, 1.0, 0.5), "#00ff00");
        assert_eq!(hsl_hex(240.0, 1.0, 0.5), "#0000ff");
    }
}

/// --line-accent: the accent at 45%.
pub fn line_accent() -> Rgba {
    rgba((ACCENT.load(Ordering::Relaxed) << 8) | 0x73)
}

/// The accent at any alpha (0..1).
pub fn accent_a(a: f32) -> Rgba {
    rgba((ACCENT.load(Ordering::Relaxed) << 8) | ((a.clamp(0.0, 1.0) * 255.0).round() as u32))
}

/// Any colour at a CSS opacity (multiplies its alpha).
pub fn alpha(c: Rgba, a: f32) -> Rgba {
    Rgba { a: c.a * a, ..c }
}
