//! `--shots <dir>`: open the window, show every page in turn and save each one as
//! `<dir>/<page>.png` (PrintWindow of our own window), then quit. A tool for comparing the native
//! pages with the React ones side by side.

use crate::shell::{Page, Shell};
use gpui::{App, WindowHandle};
use std::time::Duration;

pub const PAGES: [Page; 12] = [
    Page::Play,
    Page::Logs,
    Page::Browse,
    Page::Library,
    Page::Packs,
    Page::Resources,
    Page::Shaders,
    Page::Skins,
    Page::Totems,
    Page::Screenshots,
    Page::Settings,
    Page::About,
];

pub fn dir() -> Option<std::path::PathBuf> {
    let args: Vec<String> = std::env::args().collect();
    args.iter().position(|a| a == "--shots").and_then(|i| args.get(i + 1)).map(Into::into)
}

/// Optional `--shot-pages play,settings` to capture only some pages.
fn wanted(page: Page) -> bool {
    let args: Vec<String> = std::env::args().collect();
    match args.iter().position(|a| a == "--shot-pages").and_then(|i| args.get(i + 1)) {
        Some(list) => list.split(',').any(|p| p.eq_ignore_ascii_case(&format!("{page:?}"))),
        None => true,
    }
}

/// Optional `--shot-scroll 700,1400`: also capture each page scrolled down that far.
fn scrolls() -> Vec<f32> {
    let args: Vec<String> = std::env::args().collect();
    let mut out = vec![0.0];
    if let Some(list) = args.iter().position(|a| a == "--shot-scroll").and_then(|i| args.get(i + 1)) {
        out.extend(list.split(',').filter_map(|v| v.trim().parse::<f32>().ok()));
    }
    out
}

/// What to show for each picture: the page, then with `--shot-ui` every Settings tab and every top bar menu.
fn views() -> Vec<(String, Page, Option<crate::settings::Tab>, Option<crate::chrome::Menu>)> {
    use crate::chrome::Menu;
    let mut out: Vec<_> = PAGES.into_iter().filter(|p| wanted(*p)).map(|p| (format!("{p:?}").to_lowercase(), p, None, None)).collect();
    if std::env::args().any(|a| a == "--shot-ui") {
        out.extend(crate::settings::Tab::ALL.into_iter().map(|(t, key, _)| (format!("settings-{key}"), Page::Settings, Some(t), None)));
        out.extend([("profile", Menu::Profile), ("mc", Menu::Mc), ("loader", Menu::Loader)].into_iter().map(|(n, m)| (format!("menu-{n}"), Page::Library, None, Some(m))));
    }
    out
}

pub fn run(handle: WindowHandle<Shell>, out: std::path::PathBuf, cx: &mut App) {
    let _ = std::fs::create_dir_all(&out);
    cx.spawn(async move |cx| {
        cx.background_executor().timer(Duration::from_millis(2500)).await;
        for (name, page, tab, menu) in views() {
            let _ = handle.update(cx, |shell, _, cx| {
                shell.navigate(page, cx);
                if let Some(t) = tab {
                    shell.settings.tab = t;
                }
                shell.open_menu = menu;
            });
            // XCLIENT_SHOT_SETTLE_MS: capture sooner, e.g. mid tab transition.
            let settle = std::env::var("XCLIENT_SHOT_SETTLE_MS").ok().and_then(|v| v.parse().ok());
            cx.background_executor().timer(Duration::from_millis(settle.unwrap_or(1800))).await;
            if settle.is_none() {
                let _ = handle.update(cx, |_, window, cx| {
                    window.refresh();
                    cx.notify();
                });
                cx.background_executor().timer(Duration::from_millis(300)).await;
            }
            for (i, y) in scrolls().into_iter().enumerate() {
                let _ = handle.update(cx, |shell, window, cx| {
                    shell.content_scroll.set_offset(gpui::point(gpui::px(0.), gpui::px(-y)));
                    window.refresh();
                    cx.notify();
                });
                cx.background_executor().timer(Duration::from_millis(if i == 0 { 0 } else { 400 })).await;
                let file = out.join(if i == 0 { format!("{name}.png") } else { format!("{name}-{i}.png") });
                match own_window().and_then(crate::overlay::helper::grab_hwnd) {
                    Some((w, h, mut bgra)) => {
                        for px in bgra.chunks_exact_mut(4) {
                            px.swap(0, 2);
                        }
                        let saved = image::RgbaImage::from_raw(w as u32, h as u32, bgra).map(|img| img.save(&file));
                        println!("shot {} {:?}", file.display(), saved.map(|r| r.is_ok()));
                    }
                    None => println!("shot {} failed", file.display()),
                }
            }
        }
        let _ = cx.update(|cx| cx.quit());
    })
    .detach();
}

/// The biggest visible top-level window of this process: the launcher window.
fn own_window() -> Option<isize> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
        use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowRect, GetWindowThreadProcessId, IsWindowVisible};
        struct Best {
            pid: u32,
            hwnd: isize,
            area: i64,
        }
        unsafe extern "system" fn each(h: HWND, l: LPARAM) -> i32 {
            unsafe {
                let best = &mut *(l as *mut Best);
                let mut pid = 0;
                GetWindowThreadProcessId(h, &mut pid);
                if pid == best.pid && IsWindowVisible(h) != 0 {
                    let mut r: RECT = std::mem::zeroed();
                    GetWindowRect(h, &mut r);
                    let area = (r.right - r.left) as i64 * (r.bottom - r.top) as i64;
                    if area > best.area {
                        best.area = area;
                        best.hwnd = h as isize;
                    }
                }
                1
            }
        }
        let mut best = Best { pid: std::process::id(), hwnd: 0, area: 0 };
        EnumWindows(Some(each), &mut best as *mut Best as LPARAM);
        (best.hwnd != 0).then_some(best.hwnd)
    }
    #[cfg(not(windows))]
    None
}
