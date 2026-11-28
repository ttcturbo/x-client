//! X Client, native shell (GPUI). Proof of concept: one window, wired to xclient-core.
//!
//!   xclient-app            open the window
//!   xclient-app --smoke    open it, run the Modrinth lookup once, print the result, quit

use gpui::{
    App, Application, Bounds, Context, SharedString, Window, WindowBounds, WindowOptions, div, prelude::*, px, rgb,
    size,
};
use xclient_core::http;

const BG: u32 = 0x0e0e10;
const PANEL: u32 = 0x18181c;
const LINE: u32 = 0x2a2a30;
const TEXT: u32 = 0xe8e8e8;
const MUTED: u32 = 0x8a8a92;
const ACCENT: u32 = 0xd9ff3f;

struct Shell {
    status: SharedString,
    busy: bool,
    smoke: bool,
}

impl Shell {
    fn lookup(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status = "Asking Modrinth…".into();
        cx.notify();
        let smoke = self.smoke;
        cx.spawn(async move |this, cx| {
            // Network work runs on the core's tokio runtime; the UI just awaits the handle.
            let task = http::runtime().spawn(async {
                let url = "https://api.modrinth.com/v2/project/sodium/version?loaders=%5B%22fabric%22%5D&game_versions=%5B%221.21.4%22%5D&limit=20";
                let ua = [("User-Agent".to_string(), "X-Client/1.0".to_string())];
                http::request_json(url, &ua, http::JSON_TIMEOUT).await
            });
            let text: SharedString = match task.await {
                Ok(Ok(versions)) => {
                    let newest = versions
                        .as_array()
                        .and_then(|v| v.iter().find(|x| x["version_type"] == "release"))
                        .and_then(|v| v["version_number"].as_str())
                        .unwrap_or("none");
                    format!("Sodium for 1.21.4: {newest}").into()
                }
                Ok(Err(err)) => format!("Modrinth error: {err}").into(),
                Err(err) => format!("Task failed: {err}").into(),
            };
            if smoke {
                println!("SMOKE window=ok lookup={text}");
            }
            let _ = this.update(cx, |this, cx| {
                this.status = text;
                this.busy = false;
                cx.notify();
                if smoke {
                    cx.quit();
                }
            });
        })
        .detach();
    }
}

impl Render for Shell {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let busy = self.busy;
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .px_6()
                    .py_4()
                    .border_b_1()
                    .border_color(rgb(LINE))
                    .child(div().text_xl().text_color(rgb(ACCENT)).child("X"))
                    .child(div().text_lg().child("X Client"))
                    .child(div().text_sm().text_color(rgb(MUTED)).child("native preview")),
            )
            .child(
                div().flex_1().flex().flex_col().gap_4().p_6().child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .p_4()
                        .bg(rgb(PANEL))
                        .border_1()
                        .border_color(rgb(LINE))
                        .child(div().text_sm().text_color(rgb(MUTED)).child("Rust core check"))
                        .child(div().child(self.status.clone()))
                        .child(
                            div()
                                .id("lookup")
                                .w(px(220.))
                                .px_4()
                                .py_2()
                                .bg(rgb(if busy { LINE } else { ACCENT }))
                                .text_color(rgb(if busy { MUTED } else { BG }))
                                .cursor_pointer()
                                .child(if busy { "Working…" } else { "Look up Sodium" })
                                .on_click(cx.listener(|this, _, _, cx| this.lookup(cx))),
                        ),
                ),
            )
    }
}

fn main() {
    let smoke = std::env::args().any(|a| a == "--smoke");
    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(960.), px(600.)), cx);
        let window = cx
            .open_window(
                WindowOptions { window_bounds: Some(WindowBounds::Windowed(bounds)), ..Default::default() },
                |_, cx| cx.new(|_| Shell { status: "Not checked yet.".into(), busy: false, smoke }),
            )
            .expect("open window");
        cx.activate(true);
        if smoke {
            window.update(cx, |shell, _, cx| shell.lookup(cx)).expect("update window");
        }
    });
}
