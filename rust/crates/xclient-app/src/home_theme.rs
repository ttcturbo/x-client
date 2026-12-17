//! Home's look, kept exactly as it was before the rest of the app was restyled: the same names as
//! `theme`, with the older corners and greys. play.rs and sponsor.rs use this instead of `theme`.

pub use crate::theme::*;
use gpui::{Rgba, rgb};

pub const R_XS: f32 = 2.;
pub const R_SM: f32 = 3.;
pub const R_MD: f32 = 4.;
pub const R_XL: f32 = 5.;

pub fn bg_panel() -> Rgba {
    rgb(0x141415)
}
pub fn bg_elevated() -> Rgba {
    rgb(0x1b1b1d)
}
pub fn bg_hover() -> Rgba {
    rgb(0x242427)
}
pub fn line_subtle() -> Rgba {
    rgb(0x1d1d20)
}
pub fn line() -> Rgba {
    rgb(0x27272b)
}
pub fn line_strong() -> Rgba {
    rgb(0x3a3a40)
}
pub fn text_mute() -> Rgba {
    rgb(0x6c6c77)
}
