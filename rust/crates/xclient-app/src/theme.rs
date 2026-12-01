//! Colours and sizes from src/styles/tokens.css (the default purple accent).

use gpui::{Hsla, Rgba, rgb, rgba};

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
pub fn accent() -> Rgba {
    rgb(0xa855f7)
}
pub fn accent_bright() -> Rgba {
    rgb(0xc084fc)
}
pub fn accent_soft() -> Rgba {
    rgba(0xa855f721)
}
pub fn on_accent() -> Rgba {
    rgb(0xffffff)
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
