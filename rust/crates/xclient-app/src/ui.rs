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

/// A button: flat, 7px 14px, 0.8rem semibold.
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
        Btn::Primary => d
            .bg(accent())
            .text_color(on_accent())
            .when(!disabled, |d| d.hover(|s| s.bg(accent_bright()))),
        Btn::Ghost => d.bg(rgba(0xffffff12)).text_color(text()).when(!disabled, |d| d.hover(|s| s.bg(rgba(0xffffff21)))),
        Btn::Danger => d.bg(rgba(0xf43f5e1f)).text_color(rgba(0xfb7185ff)).when(!disabled, |d| d.hover(|s| s.bg(rgba(0xf43f5e3d)))),
    };
    if disabled { d.opacity(0.42) } else { d.cursor_pointer() }
}

/// An on / off switch: a pill with a round knob.
pub fn switch(id: impl Into<ElementId>, on: bool, disabled: bool) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .flex_none()
        .w(px(38.))
        .h(px(22.))
        .rounded_full()
        .bg(if on { accent() } else { rgba(0xffffff1f) })
        .child(div().absolute().top(px(3.)).left(px(if on { 19. } else { 3. })).size(px(16.)).rounded_full().bg(if on { on_accent() } else { text_dim() }))
        .when(disabled, |d| d.opacity(0.4))
        .when(!disabled, |d| d.cursor_pointer())
}

/// The track of a row of tabs; fill it with `tab`s.
pub fn tab_bar() -> Div {
    div().flex().flex_none().gap(px(2.)).p(px(3.)).rounded(px(R_SM + 2.)).bg(bg_panel())
}

/// One choice in a `tab_bar`.
pub fn tab(id: impl Into<SharedString>, label: impl Into<SharedString>, active: bool) -> Stateful<Div> {
    let id: SharedString = id.into();
    let sel = id.to_string();
    div()
        .id(id)
        .debug_selector(move || sel.clone())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .gap(px(6.))
        .px(px(13.))
        .py(px(6.))
        .rounded(px(R_SM))
        .text_size(rem(0.8))
        .line_height(rem(1.0))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .cursor_pointer()
        .when(active, |d| d.bg(bg_hover()).text_color(text()))
        .when(!active, |d| d.text_color(text_mute()).hover(|s| s.text_color(text())))
        .child(label.into())
}

/// A square button with only an icon. `danger` turns it red under the pointer.
pub fn icon_button(id: impl Into<SharedString>, glyph: &'static str, tip: &'static str, danger_style: bool) -> Stateful<Div> {
    let id: SharedString = id.into();
    let (sel, group) = (id.to_string(), id.clone());
    div()
        .id(id.clone())
        .group(id)
        .debug_selector(move || sel.clone())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(30.))
        .rounded(px(R_SM))
        .cursor_pointer()
        .hover(move |s| s.bg(if danger_style { rgba(0xf43f5e26) } else { rgba(0xffffff14) }))
        .child(crate::assets::icon(glyph).size(px(16.)).text_color(text_mute()).group_hover(group, move |s| s.text_color(if danger_style { rgba(0xfb7185ff) } else { text() })))
        .tooltip(move |_, cx| cx.new(|_| Tip(tip.into())).into())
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
    (t * t * t * (t * (t * 6.0 - 15.0) + 10.0)).min(1.0)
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
