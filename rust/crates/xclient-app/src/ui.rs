//! Shared pieces of the React styling (index.css + handmade.css): fonts, rem sizes, `.btn`.

use crate::theme::*;
use gpui::{AnimationExt, Div, ElementId, FontWeight, Pixels, SharedString, Stateful, div, prelude::*, rgba};

/// `--font-body` (handmade.css): Segoe UI first.
pub const BODY: &str = "Segoe UI";
/// `--font-display`: the XPixel face (public/fonts/pixel.ttf, family "Puffy Pixel").
pub const DISPLAY: &str = "Puffy Pixel";

/// The pixel font, registered at start.
pub static PIXEL_TTF: &[u8] = include_bytes!("../../../../public/fonts/pixel.ttf");

/// CSS rem (16px) at the UI scale.
pub fn rem(r: f32) -> Pixels {
    px(r * 16.0)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Btn {
    Primary,
    Ghost,
    Danger,
}

/// `.btn` + `.btn-primary` / `.btn-ghost` / `.btn-danger`: 7px 14px, 0.8rem semibold, 3px corners.
pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, kind: Btn, disabled: bool) -> Stateful<Div> {
    let d = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .px(px(14.))
        .py(px(7.))
        .rounded(px(R_SM))
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(rem(0.8))
        .line_height(rem(1.0))
        .whitespace_nowrap()
        .child(label.into());
    let d = match kind {
        // handmade.css: flat block with a pressed-in bottom edge (a translucent bottom border here)
        Btn::Primary => d
            .pb(px(5.))
            .border_b(px(2.))
            .border_color(rgba(0x0000004d))
            .bg(accent())
            .text_color(on_accent())
            .when(!disabled, |d| d.hover(|s| s.bg(accent_bright()))),
        Btn::Ghost => d
            .border_1()
            .border_color(line())
            .bg(rgba(0xffffff08))
            .text_color(text_dim())
            .when(!disabled, |d| d.hover(|s| s.border_color(line_strong()).bg(bg_hover()).text_color(text()))),
        Btn::Danger => d
            .border_1()
            .border_color(gpui::rgba(0xf43f5e6b))
            .bg(gpui::rgba(0xf43f5e24))
            .text_color(danger())
            .when(!disabled, |d| d.hover(|s| s.border_color(danger()).bg(gpui::rgba(0xf43f5e3d)))),
    };
    if disabled { d.opacity(0.42) } else { d.cursor_pointer() }
}

thread_local! {
    /// The slider being dragged (its id), so moves outside the track still steer it.
    static DRAGGING: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

/// `<input type="range">` with `accent-color`: a thin grey track, the filled part and a round
/// thumb in the accent. `on_change` gets the value snapped to `step`, on click and while dragging.
pub fn slider(id: &'static str, value: f32, min: f32, max: f32, step: f32, on_change: impl Fn(f32, &mut gpui::Window, &mut gpui::App) + 'static) -> impl IntoElement {
    use gpui::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, canvas, relative};
    let on_change = std::rc::Rc::new(on_change);
    let frac = if max > min { ((value - min) / (max - min)).clamp(0.0, 1.0) } else { 0.0 };
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .relative()
        .w_full()
        .h(px(16.))
        .flex()
        .items_center()
        .cursor_pointer()
        .child(div().w_full().h(px(4.)).rounded_full().bg(bg_hover()).child(div().h_full().w(relative(frac)).rounded_full().bg(accent())))
        .child(div().absolute().top_0().left(relative(frac)).ml(px(-8.)).size(px(16.)).rounded_full().bg(accent()).border_2().border_color(accent_bright()))
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, _| {
                    let pick = move |x: gpui::Pixels| {
                        let f = ((x - bounds.left()) / bounds.size.width).clamp(0.0, 1.0);
                        (((min + f * (max - min)) / step).round() * step).clamp(min, max)
                    };
                    let down = on_change.clone();
                    window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
                        if phase.bubble() && ev.button == MouseButton::Left && bounds.contains(&ev.position) {
                            DRAGGING.with(|d| d.set(Some(id)));
                            down(pick(ev.position.x), window, cx);
                        }
                    });
                    let mv = on_change.clone();
                    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                        if phase.bubble() && ev.pressed_button == Some(MouseButton::Left) && DRAGGING.with(|d| d.get()) == Some(id) {
                            mv(pick(ev.position.x), window, cx);
                        }
                    });
                    window.on_mouse_event(|_: &MouseUpEvent, _, _, _| DRAGGING.with(|d| d.set(None)));
                },
            )
            .absolute()
            .inset_0(),
        )
}

/// A small dark tooltip (the `title` attribute).
pub struct Tip(pub SharedString);

impl gpui::Render for Tip {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        div().px(px(8.)).py(px(4.)).rounded(px(R_SM)).border_1().border_color(line_strong()).bg(bg_elevated()).text_size(rem(0.76)).text_color(text()).font_family(BODY).child(self.0.clone())
    }
}

/// `.nav-label` and friends after handmade.css: 0.74rem semibold, muted.
pub fn small_label(text: impl Into<SharedString>) -> Div {
    div().text_size(rem(0.74)).font_weight(FontWeight::SEMIBOLD).text_color(text_mute()).child(text.into())
}

// ---- Calm motion -----------------------------------------------------------------------------

/// How long things take to settle in: short enough to feel quick, long enough to read as smooth.
pub const SETTLE: std::time::Duration = std::time::Duration::from_millis(260);

/// Gentle in, gentle out: changes start softly and ease to a stop instead of jumping or halting.
pub fn calm(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    // smootherstep
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// A dropdown dropping open: quicker than a page, so menus still feel instant.
pub fn menu_in() -> gpui::Animation {
    gpui::Animation::new(std::time::Duration::from_millis(140)).with_easing(|t| 1.0 - (1.0 - t) * (1.0 - t))
}

/// A full-size overlay (dialog, viewer, launch screen) that fades in when it appears instead of
/// popping. `id` must stay the same while it is open; it fades again each time it reopens.
pub fn fade_in(id: impl Into<ElementId>, overlay: impl IntoElement) -> impl IntoElement {
    div()
        .absolute()
        .inset_0()
        .child(overlay)
        .with_animation(id, gpui::Animation::new(std::time::Duration::from_millis(180)).with_easing(calm), |d, t| d.opacity(t))
}
