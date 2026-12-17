//! SVG drawn in real colour (gpui's own `svg()` is a one-colour mask): the React app's inline
//! SVGs (nav icons, the X mark, title bar glyphs) rasterised with resvg, cached per markup and size.

use crate::theme::{px, ui_scale};
use gpui::{ImageSource, Img, RenderImage, Rgba, img, prelude::*};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

/// Rendered at this many device pixels per CSS pixel so edges stay sharp on scaled displays.
const OVERSAMPLE: f32 = 2.0;

static CACHE: LazyLock<Mutex<HashMap<(u64, u32, u32), Arc<RenderImage>>>> = LazyLock::new(Default::default);

fn hash(s: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// The pixels for an SVG document at `w`x`h` device pixels.
pub fn render(svg: &str, w: u32, h: u32) -> Option<Arc<RenderImage>> {
    let key = (hash(svg), w, h);
    if let Some(r) = CACHE.lock().unwrap().get(&key) {
        return Some(r.clone());
    }
    let tree = resvg::usvg::Tree::from_str(svg, &resvg::usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w.max(1), h.max(1))?;
    let size = tree.size();
    let t = resvg::tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
    resvg::render(&tree, t, &mut pixmap.as_mut());
    // tiny-skia is premultiplied RGBA; gpui wants straight-alpha BGRA (it premultiplies itself,
    // so leaving it premultiplied darkens every translucent pixel twice).
    let mut data = pixmap.take();
    for p in data.chunks_exact_mut(4) {
        let a = p[3] as u32;
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((*c as u32 * 255 + a / 2) / a).min(255) as u8;
            }
        }
        p.swap(0, 2);
    }
    let buf = image::RgbaImage::from_raw(w.max(1), h.max(1), data)?;
    let out = Arc::new(RenderImage::new([image::Frame::new(buf)]));
    CACHE.lock().unwrap().insert(key, out.clone());
    Some(out)
}

/// An `img` of the SVG sized `w`x`h` CSS pixels (at the UI scale).
pub fn svg_img(svg: &str, w: f32, h: f32) -> Img {
    let s = ui_scale() * OVERSAMPLE;
    let (dw, dh) = ((w * s).round() as u32, (h * s).round() as u32);
    match render(svg, dw, dh) {
        Some(r) => img(ImageSource::Render(r)).w(px(w)).h(px(h)).flex_none(),
        None => img("").w(px(w)).h(px(h)).flex_none(),
    }
}

pub fn hex(c: Rgba) -> String {
    let f = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", f(c.r), f(c.g), f(c.b))
}

/// A 24x24 Feather-style icon from the React markup: `inner` is the paths, drawn with the
/// given stroke colour (and `fill` when the icon is solid). `opacity` is the CSS opacity.
pub fn icon(inner: &str, size: f32, color: Rgba, opacity: f32, solid: bool) -> Img {
    let c = hex(color);
    let paint = if solid { format!(r#"fill="{c}" stroke="none""#) } else { format!(r#"fill="none" stroke="{c}" stroke-width="2""#) };
    let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" {paint} opacity="{opacity}">{inner}</svg>"#);
    svg_img(&svg, size, size)
}

/// The X silhouette from the app icon (src/data/xMark.ts), in its 1024px space.
pub const X_PATH_D: &str = "M 125 148 L 378 148 L 515 312 L 655 148 L 905 148 L 612 492 L 912 870 L 730 870 L 515 605 L 300 870 L 120 870 L 415 492 Z";
/// The four blade cuts on the arms of the icon.
pub const X_SLITS: [&str; 4] = ["M 228 272 L 446 420 L 262 314 Z", "M 802 272 L 584 420 L 768 314 Z", "M 226 726 L 446 596 L 254 692 Z", "M 804 726 L 584 596 L 776 692 Z"];

fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    Rgba { r: a.r * t + b.r * (1.0 - t), g: a.g * t + b.g * (1.0 - t), b: a.b * t + b.b * (1.0 - t), a: 1.0 }
}

/// HeroX `clean` (the sidebar mark): the gradient body with a light stroke and dark cuts.
pub fn brand_x(size: f32) -> Img {
    use crate::theme::{accent, accent_bright, accent_deep};
    let (a, b, d) = (accent(), accent_bright(), accent_deep());
    let white = gpui::rgb(0xffffff);
    let stop0 = hex(mix(b, a, 0.7));
    let stop2 = hex(mix(a, d, 0.8));
    let stroke = hex(mix(b, white, 0.55));
    let slit_fill = hex(mix(d, gpui::rgb(0x050508), 0.45));
    let slit_stroke = hex(mix(b, white, 0.6));
    let slits: String = X_SLITS.iter().map(|s| format!(r#"<path d="{s}" fill="{slit_fill}" stroke="{slit_stroke}" stroke-width="5" stroke-linejoin="round"/>"#)).collect();
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="80 80 864 864"><defs><linearGradient id="b" x1="140" y1="150" x2="900" y2="880" gradientUnits="userSpaceOnUse"><stop stop-color="{stop0}"/><stop offset="0.5" stop-color="{a}"/><stop offset="1" stop-color="{stop2}"/></linearGradient><clipPath id="c"><path d="{X_PATH_D}"/></clipPath></defs><path d="{X_PATH_D}" fill="url(#b)" stroke="{stroke}" stroke-width="12" stroke-linejoin="miter"/><g clip-path="url(#c)">{slits}</g></svg>"#,
        a = hex(a)
    );
    svg_img(&svg, size, size)
}

/// The big flat X behind the Play hero (handmade.css: accent at 18%, the cuts in the panel
/// colour), rendered once at 1024px and sized by its box.
pub fn hero_x_img() -> Img {
    use crate::home_theme::{accent, bg_panel};
    let slits: String = X_SLITS.iter().map(|s| format!(r#"<path d="{s}" fill="{}"/>"#, hex(bg_panel()))).collect();
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><g opacity="0.18"><path d="{X_PATH_D}" fill="{}"/><g>{slits}</g></g></svg>"#,
        hex(accent())
    );
    match render(&svg, 1024, 1024) {
        Some(r) => img(ImageSource::Render(r)),
        None => img(""),
    }
}
