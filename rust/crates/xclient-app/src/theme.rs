//! Colours and sizes from src/styles/tokens.css (the default purple accent).

use gpui::{Hsla, Rgba, rgb, rgba};
use std::sync::atomic::{AtomicU32, Ordering};

pub const SIDEBAR_W: f32 = 228.;
pub const TITLEBAR_H: f32 = 36.;

pub fn bg_void() -> Rgba {
    rgb(0x08080a)
}
pub fn bg_deep() -> Rgba {
    rgb(0x0b0b0e)
}
pub fn bg_base() -> Rgba {
    rgb(0x0d0d11)
}
pub fn bg_panel() -> Rgba {
    rgb(0x121216)
}
pub fn bg_elevated() -> Rgba {
    rgb(0x18181d)
}
pub fn bg_hover() -> Rgba {
    rgb(0x212128)
}
pub fn line_subtle() -> Rgba {
    rgba(0xffffff0e)
}
pub fn line() -> Rgba {
    rgba(0xffffff17)
}
pub fn line_strong() -> Rgba {
    rgba(0xffffff29)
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
    rgba((ACCENT.load(Ordering::Relaxed) << 8) | 0x21)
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
    rgb(0x6c6c77)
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
