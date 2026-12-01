//! X Client, native shell (GPUI): the launcher window rebuilt on xclient-core, one screen at a
//! time. Reads and writes the same files as the Electron app.
//!
//!   xclient-app            open the window
//!   xclient-app --smoke    open it, load the Play page's data, print a summary, quit
//!
//! `XCLIENT_APPDATA=<dir>` points it at a copy of `%APPDATA%` instead of the real one.

mod actions;
mod data;
mod game;
mod login;
mod logs;
mod play;
mod shell;
mod theme;

use gpui::{App, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};

fn main() {
    if std::env::args().any(|a| a == "--ms-login") {
        login::run_helper();
        return;
    }
    let smoke = std::env::args().any(|a| a == "--smoke");
    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions { title: Some("X Client".into()), appears_transparent: true, traffic_light_position: None }),
                window_min_size: Some(size(px(960.), px(600.))),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| shell::Shell::new(smoke, window, cx)),
        )
        .expect("open window");
        cx.activate(true);
    });
}
