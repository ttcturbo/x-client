//! A small 16x16 texture painter for the totem: pencil, eraser, fill, a palette and a hex box;
//! Save writes a PNG and sets it as the totem texture through the core.

use crate::input::{InputEvent, TextInput};
use crate::mods::btn;
use crate::shell::Shell;
use crate::theme::*;
use gpui::{Context, Entity, FontWeight, IntoElement, SharedString, div, prelude::*, px};
use xclient_core::png;

pub const N: usize = 16;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Pencil,
    Eraser,
    Fill,
}

pub struct Paint {
    pub px: Vec<[u8; 4]>,
    pub color: [u8; 4],
    pub tool: Tool,
    pub hex: Entity<TextInput>,
}

const PALETTE: [u32; 16] = [0x000000, 0xffffff, 0x9d9d97, 0x474f52, 0xf9ffff, 0xb02e26, 0xf9801d, 0xfed83d, 0x80c71f, 0x5e7c16, 0x3ab3da, 0x3c44aa, 0x8932b8, 0xc74ebd, 0xf38baa, 0x835432];

fn rgb(v: u32) -> [u8; 4] {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]
}

/// Paint every cell connected to (x, y) that matches its colour (4-way flood fill).
pub fn flood(px: &mut [[u8; 4]], x: usize, y: usize, to: [u8; 4]) {
    let from = px[y * N + x];
    if from == to {
        return;
    }
    let mut stack = vec![(x, y)];
    while let Some((cx, cy)) = stack.pop() {
        if px[cy * N + cx] != from {
            continue;
        }
        px[cy * N + cx] = to;
        if cx > 0 { stack.push((cx - 1, cy)); }
        if cx + 1 < N { stack.push((cx + 1, cy)); }
        if cy > 0 { stack.push((cx, cy - 1)); }
        if cy + 1 < N { stack.push((cx, cy + 1)); }
    }
}

pub fn to_png(px: &[[u8; 4]]) -> Vec<u8> {
    let rgba: Vec<u8> = px.iter().flatten().copied().collect();
    png::write_png_rgba(N as u32, N as u32, &rgba)
}

impl Shell {
    pub(crate) fn open_paint(&mut self, cx: &mut Context<Self>) {
        let hex = cx.new(|cx| TextInput::new("#rrggbb", cx));
        cx.subscribe(&hex, |this: &mut Shell, input, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Submit) {
                let t = input.read(cx).text().trim().trim_start_matches('#').to_string();
                if t.len() == 6 && let Ok(v) = u32::from_str_radix(&t, 16) && let Some(p) = this.paint.as_mut() {
                    p.color = rgb(v);
                    p.tool = Tool::Pencil;
                    cx.notify();
                }
            }
        })
        .detach();
        self.paint = Some(Paint { px: vec![[0, 0, 0, 0]; N * N], color: rgb(0xb02e26), tool: Tool::Pencil, hex });
        cx.notify();
    }

    fn paint_cell(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(p) = self.paint.as_mut() else { return };
        match p.tool {
            Tool::Pencil => p.px[i] = p.color,
            Tool::Eraser => p.px[i] = [0, 0, 0, 0],
            Tool::Fill => flood(&mut p.px, i % N, i / N, p.color),
        }
        cx.notify();
    }

    fn save_paint(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.paint.as_ref() else { return };
        if p.px.iter().all(|c| c[3] == 0) {
            self.status = "Draw something first".into();
            cx.notify();
            return;
        }
        let dir = crate::data::app_data().join(".xclient").join("drawn-totems");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join(format!("totem-{}.png", xclient_core::clock::now_ms() as u64));
        if let Err(e) = std::fs::write(&file, to_png(&p.px)) {
            self.status = format!("Could not save the drawing: {e}").into();
            cx.notify();
            return;
        }
        self.paint = None;
        self.totem_texture_file(file, cx);
    }
}

pub fn modal(shell: &mut Shell, cx: &mut Context<Shell>) -> Option<impl IntoElement> {
    let p = shell.paint.as_ref()?;
    let mut grid = div().flex().flex_col().border_1().border_color(line());
    for y in 0..N {
        let mut row = div().flex();
        for x in 0..N {
            let i = y * N + x;
            let c = p.px[i];
            let checker = if (x + y) % 2 == 0 { 0x2a2a30 } else { 0x35353c };
            row = row.child(
                div()
                    .id(SharedString::from(format!("px-{i}")))
                    .debug_selector(move || format!("px-{i}"))
                    .size(px(22.))
                    .cursor_pointer()
                    .bg(if c[3] == 0 { gpui::rgb(checker) } else { gpui::rgb(((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32) })
                    .on_click(cx.listener(move |this, _, _, cx| this.paint_cell(i, cx))),
            );
        }
        grid = grid.child(row);
    }
    let mut pal = div().flex().flex_wrap().gap(px(4.)).w(px(190.));
    for (n, v) in PALETTE.iter().enumerate() {
        let v = *v;
        let on = p.tool != Tool::Eraser && p.color == rgb(v);
        pal = pal.child(
            div()
                .id(SharedString::from(format!("pal-{n}")))
                .debug_selector(move || format!("pal-{n}"))
                .size(px(22.))
                .rounded(px(4.))
                .cursor_pointer()
                .border_2()
                .border_color(if on { accent() } else { line() })
                .bg(gpui::rgb(v))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(p) = this.paint.as_mut() {
                        p.color = rgb(v);
                        if p.tool == Tool::Eraser {
                            p.tool = Tool::Pencil;
                        }
                    }
                    cx.notify();
                })),
        );
    }
    let tool_btn = |id: &'static str, label: &'static str, t: Tool, cx: &mut Context<Shell>| {
        btn(id.into(), label, p.tool == t, false).on_click(cx.listener(move |this, _, _, cx| {
            if let Some(p) = this.paint.as_mut() {
                p.tool = t;
            }
            cx.notify();
        }))
    };
    let tools = div().flex().gap(px(6.)).child(tool_btn("paint-pencil", "Pencil", Tool::Pencil, cx)).child(tool_btn("paint-eraser", "Eraser", Tool::Eraser, cx)).child(tool_btn("paint-fill", "Fill", Tool::Fill, cx));
    Some(
        div()
            .id("paint-scrim")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgba(0x000000b8))
            .occlude()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .p(px(20.))
                    .rounded(px(10.))
                    .bg(bg_panel())
                    .border_1()
                    .border_color(line())
                    .child(div().text_size(px(18.)).font_weight(FontWeight::BOLD).child("Draw a totem"))
                    .child(
                        div()
                            .flex()
                            .gap(px(20.))
                            .child(grid)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(10.))
                                    .child(tools)
                                    .child(pal)
                                    .child(div().w(px(190.)).child(p.hex.clone()))
                                    .child(div().text_size(px(11.)).text_color(text_mute()).child("Type a hex colour and press Enter.")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .justify_end()
                            .child(btn("paint-clear".into(), "Clear", false, true).on_click(cx.listener(|this, _, _, cx| {
                                if let Some(p) = this.paint.as_mut() {
                                    p.px = vec![[0, 0, 0, 0]; N * N];
                                }
                                cx.notify();
                            })))
                            .child(btn("paint-save".into(), "Use as totem", true, false).on_click(cx.listener(|this, _, _, cx| this.save_paint(cx))))
                            .child(btn("paint-close".into(), "Close", false, false).on_click(cx.listener(|this, _, _, cx| {
                                this.paint = None;
                                cx.notify();
                            }))),
                    ),
            ),
    )
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_stays_inside_its_region() {
        let mut p = vec![[0u8, 0, 0, 0]; N * N];
        for y in 0..N {
            p[y * N + 8] = [1, 1, 1, 255]; // a wall down the middle
        }
        flood(&mut p, 2, 2, [9, 9, 9, 255]);
        assert_eq!(p[0], [9, 9, 9, 255]);
        assert_eq!(p[8], [1, 1, 1, 255], "wall kept");
        assert_eq!(p[12], [0, 0, 0, 0], "other side untouched");
        let img = png::read_png_rgba(&to_png(&p)).unwrap();
        assert_eq!((img.width, img.height), (16, 16));
    }
}
