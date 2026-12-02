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
use wry::WebViewBuilder;

const SHIM: &str = include_str!("shim.js");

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
                        if kind == "hud" {
                            let _ = window.set_ignore_cursor_events(true);
                        }
                        let view = WebViewBuilder::new()
                            .with_transparent(true)
                            .with_background_color((0, 0, 0, 0))
                            .with_initialization_script(SHIM)
                            .with_ipc_handler(move |req| {
                                if let Ok(mut v) = serde_json::from_str::<Value>(req.body()) {
                                    v["ev"] = json!("ipc");
                                    v["id"] = json!(id);
                                    emit(v);
                                }
                            })
                            .build(&window);
                        match view {
                            Ok(view) => {
                                by_window.insert(window.id(), id);
                                wins.insert(id, Win { window, view });
                            }
                            Err(e) => {
                                eprintln!("overlay window {id}: {e}");
                                emit(json!({ "ev": "closed", "id": id }));
                            }
                        }
                    }
                    "load" => {
                        if let (Some(w), Some(file)) = (wins.get(&id), cmd.get("file").and_then(Value::as_str)) {
                            let url = format!("file:///{}", file.replace('\\', "/"));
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
