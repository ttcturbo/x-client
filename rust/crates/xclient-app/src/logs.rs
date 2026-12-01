//! The Logs page (src/components/LogsView.tsx, the basics: the game log as it arrives) and the
//! launch overlay (XLoadingOverlay: progress, what it is doing, Cancel).

use crate::shell::Shell;
use crate::theme::*;
use gpui::{Context, FontWeight, IntoElement, SharedString, div, prelude::*, px, relative};

fn level_color(level: &str) -> gpui::Rgba {
    match level {
        "error" => danger(),
        "warn" => gpui::rgb(0xfbbf24),
        "debug" => text_mute(),
        _ => text_dim(),
    }
}

pub fn render(shell: &Shell) -> impl IntoElement {
    let mut list = div().flex().flex_col().gap(px(1.)).font_family("Consolas").text_size(px(12.));
    if shell.logs.is_empty() {
        list = list.child(div().text_color(text_mute()).child("No game log yet. Press Play to start Minecraft."));
    }
    // The newest 400 lines: enough to follow a launch without laying out thousands of rows.
    let start = shell.logs.len().saturating_sub(400);
    for (text, level) in &shell.logs[start..] {
        list = list.child(div().text_color(level_color(level)).child(text.clone()));
    }
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .justify_between()
                .child(div().text_size(px(12.)).text_color(text_mute()).child(match crate::applog::path() {
                    Some(p) => format!("{} lines \u{b7} launcher log: {}", shell.logs.len(), p.display()),
                    None => format!("{} lines", shell.logs.len()),
                }))
                .child(div().text_size(px(12.)).text_color(if shell.game_running { accent_bright() } else { text_mute() }).child(if shell.game_running {
                    "Minecraft is running"
                } else {
                    "Minecraft isn't running"
                })),
        )
        .child(div().p(px(12.)).rounded(px(8.)).bg(bg_void()).border_1().border_color(line_subtle()).child(list))
}

pub fn launch_overlay(shell: &Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    let (pct, label) = (&shell.progress.0, &shell.progress.1);
    let label: SharedString = if label.is_empty() { "Launching Minecraft\u{2026}".into() } else { label.clone() };
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(gpui::rgba(0x060609c7))
        .child(
            div()
                .w(px(420.))
                .p(px(24.))
                .flex()
                .flex_col()
                .gap(px(14.))
                .rounded(px(12.))
                .bg(bg_elevated())
                .border_1()
                .border_color(line_strong())
                .child(div().text_size(px(40.)).font_weight(FontWeight::BLACK).text_color(accent()).child("X"))
                .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(label))
                .child(
                    div()
                        .h(px(6.))
                        .w_full()
                        .rounded_full()
                        .bg(line())
                        .child(div().h_full().rounded_full().bg(accent()).w(relative((pct / 100.0).clamp(0.0, 1.0) as f32))),
                )
                .child(
                    div().flex().justify_between().items_center().child(div().text_size(px(12.)).text_color(text_mute()).child(format!("{}%", pct.round()))).child(
                        div()
                            .id("cancel-launch")
                            .px(px(12.))
                            .py(px(6.))
                            .rounded(px(6.))
                            .border_1()
                            .border_color(line())
                            .text_size(px(12.))
                            .cursor_pointer()
                            .hover(|s| s.bg(bg_hover()))
                            .child("Cancel")
                            .on_click(cx.listener(|this, _, _, cx| this.cancel_launch(cx))),
                    ),
                ),
        )
}
