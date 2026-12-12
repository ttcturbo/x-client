//! `--overlay-host`: the process that owns the in-game overlay windows (mod menu and HUD).
//!
//! GPUI owns the launcher's event loop, so these WebView2 windows run here, in their own process
//! (like the sign-in window). The launcher talks to it with one JSON object per line: commands on
//! stdin, events on stdout. Pages get `window.xclientOverlay` / `window.xclientHud` from shim.js.
//!
//! Commands: create, load, show, show_inactive, hide, focus, destroy, bounds, ignore_mouse,
//! focusable, topmost, send, exec, reply, hook, quit.
//! Events: ready, ipc, closed, focus, key_down, key_up, mouse_down.

use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, Write};
use std::sync::Mutex;
use tao::dpi::{PhysicalPosition, PhysicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Window, WindowBuilder, WindowId};
use wry::{WebViewBuilder, WebViewBuilderExtWindows};

const SHIM: &str = include_str!("shim.js");
const SHIM_VIDEO: &str = include_str!("shim_video.js");

static OUT: Mutex<()> = Mutex::new(());

/// One event line to the launcher.
pub fn emit(v: Value) {
    let _g = OUT.lock().unwrap();
    let mut o = std::io::stdout().lock();
    let _ = writeln!(o, "{v}");
    let _ = o.flush();
}

struct Win {
    window: Window,
    view: wry::WebView,
    /// An off-screen player for the game (video_mod): captured to frames instead of shown.
    capture: bool,
    last: Vec<u8>,
}

fn f(v: &Value, k: &str) -> Option<f64> {
    v.get(k).and_then(Value::as_f64)
}

pub fn run() {
    let event_loop = EventLoopBuilder::<Value>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines().map_while(Result::ok) {
            if let Ok(v) = serde_json::from_str::<Value>(&line) {
                if proxy.send_event(v).is_err() {
                    break;
                }
            }
        }
        // the launcher went away: close with it
        let _ = proxy.send_event(json!({ "cmd": "quit" }));
    });
    let mut wins: HashMap<u64, Win> = HashMap::new();
    let mut fps: u32 = 30;
    let tick_proxy = event_loop.create_proxy();
    std::thread::spawn(move || {
        // Frame pacing for off-screen players; ticks are cheap when there is nothing to capture.
        loop {
            std::thread::sleep(std::time::Duration::from_millis(16));
            if tick_proxy.send_event(json!({ "cmd": "tick_wake" })).is_err() {
                break;
            }
        }
    });
    let mut last_tick = std::time::Instant::now();
    let mut by_window: HashMap<WindowId, u64> = HashMap::new();
    emit(json!({ "ev": "ready" }));

    event_loop.run(move |event, target, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(cmd) => {
                let name = cmd.get("cmd").and_then(Value::as_str).unwrap_or("");
                let id = cmd.get("id").and_then(Value::as_u64).unwrap_or(0);
                match name {
                    "quit" => {
                        *flow = ControlFlow::Exit;
                    }
                    "create" => {
                        let kind = cmd.get("kind").and_then(Value::as_str).unwrap_or("hud").to_string();
                        let b = cmd.get("bounds").cloned().unwrap_or(Value::Null);
                        let (w, h) = (f(&b, "width").unwrap_or(1000.0), f(&b, "height").unwrap_or(680.0));
                        let video = kind == "video" || kind == "video_mod";
                        let capture = kind == "video_mod";
                        let scale = f(&cmd, "scale").unwrap_or(1.0);
                        let root = cmd.get("root").and_then(Value::as_str).unwrap_or("").to_string();
                        let (w, h) = if capture { (w * scale, h * scale) } else { (w, h) };
                        let mut wb = WindowBuilder::new().with_title("X Client overlay").with_decorations(false).with_transparent(true).with_visible(false).with_always_on_top(true).with_resizable(false).with_inner_size(PhysicalSize::new(w.max(1.0), h.max(1.0)));
                        if let (Some(x), Some(y)) = (f(&b, "x"), f(&b, "y")) {
                            wb = wb.with_position(PhysicalPosition::new(x, y));
                        }
                        #[cfg(windows)]
                        {
                            use tao::platform::windows::WindowBuilderExtWindows;
                            wb = wb.with_skip_taskbar(true).with_undecorated_shadow(false);
                        }
                        let Ok(window) = wb.build(target) else {
                            emit(json!({ "ev": "closed", "id": id }));
                            return;
                        };
                        if kind == "hud" || kind == "video" || capture {
                            let _ = window.set_ignore_cursor_events(true);
                        }
                        if capture {
                            make_invisible(&window);
                        }
                        let mut vb = WebViewBuilder::new()
                            .with_transparent(true)
                            .with_background_color((0, 0, 0, 0))
                            .with_initialization_script(if video { SHIM_VIDEO } else { SHIM })
                            .with_ipc_handler(move |req| {
                                if let Ok(mut v) = serde_json::from_str::<Value>(req.body()) {
                                    v["ev"] = json!("ipc");
                                    v["id"] = json!(id);
                                    emit(v);
                                }
                            })
                            ;
                        if video {
                            // YouTube refuses pages with no referrer (file://): serve the page from an http origin.
                            vb = vb
                                .with_additional_browser_args("--autoplay-policy=no-user-gesture-required --disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection")
                                .with_custom_protocol("xclient".into(), move |_, req| serve_overlay_file(&root, req.uri().path()))
                                .with_on_page_load_handler(move |ev, _| {
                                    if matches!(ev, wry::PageLoadEvent::Finished) {
                                        emit(json!({ "ev": "loaded", "id": id }));
                                    }
                                });
                        }
                        let view = vb.build(&window);
                        match view {
                            Ok(view) => {
                                if capture {
                                    let dpr = window.scale_factor();
                                    let _ = view.zoom(if dpr > 0.0 { scale / dpr } else { 1.0 });
                                }
                                by_window.insert(window.id(), id);
                                wins.insert(id, Win { window, view, capture, last: Vec::new() });
                            }
                            Err(e) => {
                                eprintln!("overlay window {id}: {e}");
                                emit(json!({ "ev": "closed", "id": id }));
                            }
                        }
                    }
                    "load" => {
                        if let (Some(w), Some(file)) = (wins.get(&id), cmd.get("file").and_then(Value::as_str)) {
                            let url = if file.starts_with("http") { file.to_string() } else { format!("file:///{}", file.replace('\\', "/")) };
                            let _ = w.view.load_url(&url);
                        }
                    }
                    "show" => {
                        if let Some(w) = wins.get(&id) {
                            w.window.set_visible(true);
                            w.window.set_focus();
                        }
                    }
                    "show_inactive" => {
                        if let Some(w) = wins.get(&id) {
                            show_no_activate(&w.window);
                        }
                    }
                    "hide" => {
                        if let Some(w) = wins.get(&id) {
                            w.window.set_visible(false);
                        }
                    }
                    "focus" => {
                        if let Some(w) = wins.get(&id) {
                            w.window.set_focus();
                            let _ = w.view.focus();
                        }
                    }
                    "destroy" => {
                        if let Some(w) = wins.remove(&id) {
                            by_window.remove(&w.window.id());
                        }
                    }
                    "bounds" => {
                        if let Some(w) = wins.get(&id) {
                            let b = &cmd;
                            if let (Some(x), Some(y)) = (f(b, "x"), f(b, "y")) {
                                w.window.set_outer_position(PhysicalPosition::new(x, y));
                            }
                            if let (Some(wd), Some(h)) = (f(b, "width"), f(b, "height")) {
                                w.window.set_inner_size(PhysicalSize::new(wd.max(1.0), h.max(1.0)));
                            }
                        }
                    }
                    "ignore_mouse" => {
                        if let Some(w) = wins.get(&id) {
                            let _ = w.window.set_ignore_cursor_events(cmd.get("ignore").and_then(Value::as_bool).unwrap_or(false));
                        }
                    }
                    "focusable" => {
                        if let Some(w) = wins.get(&id) {
                            w.window.set_focusable(cmd.get("on").and_then(Value::as_bool).unwrap_or(true));
                        }
                    }
                    "topmost" => {
                        if let Some(w) = wins.get(&id) {
                            w.window.set_always_on_top(true);
                            assert_topmost(&w.window);
                        }
                    }
                    "send" => {
                        if let Some(w) = wins.get(&id) {
                            let ch = cmd.get("channel").cloned().unwrap_or(Value::Null);
                            let p = cmd.get("payload").cloned().unwrap_or(Value::Null);
                            let _ = w.view.evaluate_script(&format!("window.__xcDispatch&&window.__xcDispatch({ch},{p})"));
                        }
                    }
                    "exec" => {
                        if let (Some(w), Some(code)) = (wins.get(&id), cmd.get("code").and_then(Value::as_str)) {
                            let _ = w.view.evaluate_script(code);
                        }
                    }
                    "reply" => {
                        if let Some(w) = wins.get(&id) {
                            let rid = cmd.get("rid").and_then(Value::as_u64).unwrap_or(0);
                            let v = cmd.get("value").cloned().unwrap_or(Value::Null);
                            let _ = w.view.evaluate_script(&format!("window.__xcResolve&&window.__xcResolve({rid},{v})"));
                        }
                    }
                    "frame_rate" => {
                        fps = (cmd.get("fps").and_then(Value::as_u64).unwrap_or(30) as u32).clamp(1, 60);
                    }
                    "invalidate" => {
                        if let Some(w) = wins.get_mut(&id) {
                            w.last.clear();
                        }
                    }
                    "tick_wake" => {
                        if wins.values().any(|w| w.capture) && last_tick.elapsed() >= std::time::Duration::from_millis(1000 / fps as u64 - 1) {
                            last_tick = std::time::Instant::now();
                            for (wid, w) in wins.iter_mut().filter(|(_, w)| w.capture) {
                                capture_frame(*wid, w);
                            }
                        }
                    }
                    "tick" => {
                        for (wid, w) in wins.iter_mut().filter(|(_, w)| w.capture) {
                            capture_frame(*wid, w);
                        }
                    }
                    "input" => {
                        if let Some(w) = wins.get(&id) {
                            let ev = cmd.get("event").cloned().unwrap_or(Value::Null);
                            let _ = w.view.evaluate_script(&format!("window.__xcInput&&window.__xcInput({ev})"));
                        }
                    }
                    "blur" => {
                        if let Some(w) = wins.get(&id) {
                            let _ = w.view.focus_parent();
                        }
                    }
                    "hook" => hook(cmd.get("on").and_then(Value::as_bool).unwrap_or(false)),
                    _ => {}
                }
            }
            Event::WindowEvent { window_id, event, .. } => {
                if let Some(&id) = by_window.get(&window_id) {
                    match event {
                        WindowEvent::CloseRequested => emit(json!({ "ev": "closed", "id": id })),
                        WindowEvent::Focused(on) => emit(json!({ "ev": "focus", "id": id, "focused": on })),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    });
}

#[cfg(windows)]
fn hwnd(window: &Window) -> isize {
    use tao::platform::windows::WindowExtWindows;
    window.hwnd() as isize
}

fn serve_overlay_file(root: &str, path: &str) -> wry::http::Response<std::borrow::Cow<'static, [u8]>> {
    let rel = path.trim_start_matches('/');
    let file = std::path::Path::new(root).join(rel);
    let ok = !rel.contains("..") && file.is_file();
    let bytes = if ok { std::fs::read(&file).unwrap_or_default() } else { Vec::new() };
    let mime = match file.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript",
        "css" => "text/css",
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        _ => "application/octet-stream",
    };
    wry::http::Response::builder().status(if ok { 200 } else { 404 }).header("Content-Type", mime).body(std::borrow::Cow::Owned(bytes)).unwrap()
}

/// A layered, click-through, never-activated window at alpha 0: it keeps rendering (so it can be
/// captured) without ever being seen or touched.
fn make_invisible(window: &Window) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GWL_EXSTYLE, GetWindowLongW, LWA_ALPHA, SetLayeredWindowAttributes, SetWindowLongW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT};
        let h = hwnd(window) as _;
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        SetWindowLongW(h, GWL_EXSTYLE, (ex | WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT) as i32);
        SetLayeredWindowAttributes(h, 0, 1, LWA_ALPHA);
    }
    #[cfg(not(windows))]
    let _ = window;
}

/// Grab the window's pixels (BGRA, opaque) with PrintWindow. Returns (width, height, bytes).
pub fn grab(window: &Window) -> Option<(usize, usize, Vec<u8>)> {
    grab_hwnd(hwnd(window) as isize)
}

/// The client area of any window of ours, as BGRA rows (PrintWindow, so it works off-screen too).
pub fn grab_hwnd(h: isize) -> Option<(usize, usize, Vec<u8>)> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Graphics::Gdi::{BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject};
        use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
        unsafe extern "system" {
            fn PrintWindow(hwnd: isize, hdc: isize, flags: u32) -> i32;
        }
        let mut rc = std::mem::zeroed();
        GetClientRect(h as _, &mut rc);
        let (w, ht) = ((rc.right - rc.left) as usize, (rc.bottom - rc.top) as usize);
        if w == 0 || ht == 0 {
            return None;
        }
        let screen = GetDC(0 as _);
        let dc = CreateCompatibleDC(screen);
        let mut bmi: BITMAPINFO = std::mem::zeroed();
        bmi.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: -(ht as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, 0 as _, 0);
        let mut out = None;
        if !bmp.is_null() && !bits.is_null() {
            let old = SelectObject(dc, bmp);
            // PW_CLIENTONLY | PW_RENDERFULLCONTENT
            if PrintWindow(h, dc as isize, 1 | 2) != 0 {
                let mut v = std::slice::from_raw_parts(bits as *const u8, w * ht * 4).to_vec();
                for px in v.chunks_exact_mut(4) {
                    px[3] = 255;
                }
                out = Some((w, ht, v));
            }
            SelectObject(dc, old);
        }
        if !bmp.is_null() {
            DeleteObject(bmp);
        }
        DeleteDC(dc);
        ReleaseDC(0 as _, screen);
        out
    }
    #[cfg(not(windows))]
    {
        let _ = h;
        None
    }
}

/// Send the part of the picture that changed since the last frame.
fn capture_frame(id: u64, w: &mut Win) {
    use base64::Engine;
    let Some((fw, fh, px)) = grab(&w.window) else { return };
    let (mut x0, mut y0, mut x1, mut y1) = (fw, fh, 0usize, 0usize);
    if w.last.len() != px.len() {
        (x0, y0, x1, y1) = (0, 0, fw, fh);
    } else {
        for y in 0..fh {
            let row = y * fw * 4;
            if w.last[row..row + fw * 4] == px[row..row + fw * 4] {
                continue;
            }
            y0 = y0.min(y);
            y1 = y1.max(y + 1);
            for x in 0..fw {
                if w.last[row + x * 4..row + x * 4 + 4] != px[row + x * 4..row + x * 4 + 4] {
                    x0 = x0.min(x);
                    x1 = x1.max(x + 1);
                }
            }
        }
    }
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let mut patch = Vec::with_capacity((x1 - x0) * (y1 - y0) * 4);
    for y in y0..y1 {
        patch.extend_from_slice(&px[(y * fw + x0) * 4..(y * fw + x1) * 4]);
    }
    w.last = px;
    emit(json!({ "ev": "frame", "id": id, "fw": fw, "fh": fh, "x": x0, "y": y0, "w": x1 - x0, "h": y1 - y0, "b64": base64::engine::general_purpose::STANDARD.encode(&patch) }));
}

/// ShowWindow(SW_SHOWNOACTIVATE) so the overlay never takes the game's focus.
fn show_no_activate(window: &Window) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SW_SHOWNOACTIVATE, ShowWindow};
        ShowWindow(hwnd(window) as _, SW_SHOWNOACTIVATE);
    }
    #[cfg(not(windows))]
    window.set_visible(true);
    assert_topmost(window);
}

fn assert_topmost(window: &Window) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos};
        SetWindowPos(hwnd(window) as _, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
    #[cfg(not(windows))]
    let _ = window;
}

// ---- the global keyboard / mouse hook (uiohook's job in Electron) ----

/// A keyboard event as uiohook's keycode: the scan code, with 0xE000 / 0x0E00 prefixes on extended keys.
pub fn uiohook_code(vk: u32, scan: u32, extended: bool) -> u32 {
    const VK_RCONTROL: u32 = 0xA3;
    const VK_RMENU: u32 = 0xA5;
    match vk {
        0xA1 => 54, // right shift
        VK_RCONTROL | VK_RMENU => 0x0E00 | scan,
        0x21..=0x28 | 0x2D | 0x2E if extended => {
            // PageUp/Down, End, Home, arrows, Insert, Delete
            if (0x25..=0x28).contains(&vk) { 0xE000 | scan } else { 0x0E00 | scan }
        }
        _ => scan,
    }
}

static HOOKS: Mutex<(isize, isize)> = Mutex::new((0, 0));

fn hook(on: bool) {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::{CallNextHookEx, KBDLLHOOKSTRUCT, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL};
        unsafe extern "system" fn kb(code: i32, w: usize, l: isize) -> isize {
            if code >= 0 {
                let k = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
                let down = w == 0x100 || w == 0x104;
                let up = w == 0x101 || w == 0x105;
                if down || up {
                    let c = uiohook_code(k.vkCode, k.scanCode, k.flags & 1 != 0);
                    emit(json!({ "ev": if down { "key_down" } else { "key_up" }, "code": c }));
                }
            }
            unsafe { CallNextHookEx(0 as _, code, w, l) }
        }
        unsafe extern "system" fn ms(code: i32, w: usize, l: isize) -> isize {
            if code >= 0 {
                match w {
                    0x201 => emit(json!({ "ev": "mouse_down", "button": 1 })),
                    0x204 => emit(json!({ "ev": "mouse_down", "button": 2 })),
                    _ => {}
                }
            }
            unsafe { CallNextHookEx(0 as _, code, w, l) }
        }
        let mut h = HOOKS.lock().unwrap();
        if on && h.0 == 0 {
            let m = GetModuleHandleW(std::ptr::null());
            h.0 = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb), m, 0) as isize;
            h.1 = SetWindowsHookExW(WH_MOUSE_LL, Some(ms), m, 0) as isize;
        } else if !on && h.0 != 0 {
            UnhookWindowsHookEx(h.0 as _);
            UnhookWindowsHookEx(h.1 as _);
            *h = (0, 0);
        }
    }
    #[cfg(not(windows))]
    let _ = on;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keycodes_follow_uiohook() {
        assert_eq!(uiohook_code(0xA1, 0x36, false), 54, "right shift");
        assert_eq!(uiohook_code(0x1B, 0x01, false), 1, "escape");
        assert_eq!(uiohook_code(0x57, 0x11, false), 17, "W");
        assert_eq!(uiohook_code(0xA3, 0x1D, true), 3613, "right ctrl");
        assert_eq!(uiohook_code(0x26, 0x48, true), 57416, "arrow up");
        assert_eq!(uiohook_code(0x24, 0x47, true), 3655, "home");
        assert_eq!(uiohook_code(0x2D, 0x52, true), 3666, "insert");
    }
}
