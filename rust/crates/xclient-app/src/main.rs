#![cfg_attr(all(not(debug_assertions), windows), windows_subsystem = "windows")]
//! X Client, native shell (GPUI): the launcher window rebuilt on xclient-core, one screen at a
//! time. Reads and writes the same files as the Electron app.
//!
//!   xclient-app            open the window
//!   xclient-app --smoke    open it, load the Play page's data, print a summary, quit
//!
//! `XCLIENT_APPDATA=<dir>` points it at a copy of `%APPDATA%` instead of the real one.

mod about;
mod assets;
mod chrome;
mod svgimg;
mod ui;
mod versions;
mod browse;
mod actions;
mod applog;
mod data;
mod game;
mod input;
mod login;
mod library;
mod logs;
mod mods;
mod packs;
mod play;
mod screenshots;
mod settings;
mod share;
mod skins;
mod shaders;
mod shell;
mod shots;
mod taskbar;
mod discord;
mod home_theme;
mod incompat;
mod moddetail;
mod overlay;
mod payload;
mod paint;
mod record;
mod skin3d;
mod theme;
mod winshell;
mod totems;
mod ui_prefs;
mod updater;
mod sponsor;

use gpui::{App, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};

fn main() {
    // A GUI exe has no console of its own; use the one it was started from, so --smoke and friends can print.
    #[cfg(all(not(debug_assertions), windows))]
    unsafe {
        windows_sys::Win32::System::Console::AttachConsole(u32::MAX);
    }
    if std::env::args().any(|a| a == "--ms-login") {
        login::run_helper();
        return;
    }
    if std::env::args().any(|a| a == "--payload-check") {
        payload::install();
        println!("packaged={} electron={} ffmpeg={:?}", payload::is_packaged(), game::electron_dir(), game::bundled_ffmpeg());
        return;
    }
    if std::env::args().any(|a| a == "--overlay-selftest") {
        std::process::exit(if overlay::host::selftest() { 0 } else { 1 });
    }
    if std::env::args().any(|a| a == "--overlay-host") {
        overlay::helper::run();
        return;
    }
    let smoke = std::env::args().any(|a| a == "--smoke");
    let shots = shots::dir().is_some();
    if !smoke {
        let ap = xclient_core::appearance::load_appearance(&data::app_data());
        theme::set_accent_hex(ap["accentColor"].as_str().unwrap_or("#a855f7"));
        theme::set_ui_scale(ap["uiScale"].as_f64().unwrap_or(100.0));
    }
    if !smoke && !shots {
        // Clicking the taskbar pin while X Client is open brings that window forward instead.
        if !taskbar::claim() {
            return;
        }
        let dir = data::app_data();
        applog::init(&dir);
        discord::start();
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        applog::info(&format!("X Client native {} starting: exe {exe}, appData {}", env!("XCLIENT_VERSION"), dir.display()));
        payload::install();
        applog::info(&format!("electron dir {}", game::electron_dir()));
        winshell::refresh();
        updater::start();
    }
    Application::new().with_assets(assets::Assets).run(move |cx: &mut App| {
        if let Err(e) = cx.text_system().add_fonts(vec![std::borrow::Cow::Borrowed(ui::PIXEL_TTF)]) {
            eprintln!("pixel font: {e}");
        }
        cx.on_app_quit(|_| async {
            updater::before_quit();
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(1280.), px(800.)), cx);
        let window = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions { title: Some("X Client".into()), appears_transparent: true, traffic_light_position: None }),
                window_min_size: Some(size(px(960.), px(600.))),
                ..Default::default()
            },
            |window, cx| cx.new(|cx| shell::Shell::new(smoke, window, cx)),
        )
        .expect("open window");
        // So "Pin to taskbar" pins X Client itself, named and with its icon.
        taskbar::label_windows();
        if let Some(out) = shots::dir() {
            shots::run(window, out, cx);
        }
        cx.activate(true);
    });
}
