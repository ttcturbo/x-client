//! The launcher's side of the overlay helper (`--overlay-host`): a [`MenuHost`] that drives the
//! mod menu and HUD windows through the helper's JSON lines, plus the glue that starts the
//! [`ModMenu`] controller. Window facts the controller asks for synchronously (bounds, visible,
//! focused) are kept as a mirror, updated by every command and by the helper's events.

use crate::{data, library, record};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use tokio::task::AbortHandle;
use xclient_core::mod_menu::{MenuHost, ModMenu, TimerFn, TimerId};
use xclient_core::video_bridge::{Bridge, Event as BridgeEvent};
use xclient_core::video_overlay::{BoxFuture, Rect, VideoOverlay, WinId};
use xclient_core::{appearance, clock, game_font, hud_bridge, http, js, recording, servers, shaders, win32};

#[derive(Clone, Copy, Default)]
struct Wn {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    visible: bool,
    focused: bool,
    destroyed: bool,
}

pub struct Host {
    app_data: String,
    electron: String,
    tx: Mutex<Option<ChildStdin>>,
    child: Mutex<Option<Child>>,
    wins: Mutex<HashMap<u64, Wn>>,
    next: AtomicU64,
    timers: Mutex<HashMap<u64, AbortHandle>>,
    next_timer: AtomicU64,
    game_pid: AtomicU32,
    probe: Mutex<Option<win32::FpsProbe>>,
    menu: OnceLock<std::sync::Weak<ModMenu>>,
    video: OnceLock<std::sync::Weak<VideoOverlay>>,
    vwins: Mutex<HashMap<u64, VWin>>,
    loaded: Mutex<HashMap<u64, tokio::sync::oneshot::Sender<()>>>,
    bridge: OnceLock<Arc<Bridge>>,
}

/// A Video HUD window as the launcher sees it.
#[derive(Default)]
struct VWin {
    scale: f64,
    bounds: (f64, f64, f64, f64),
    destroyed: bool,
    buf: Vec<u8>,
    size: (usize, usize),
}

static GLOBAL: OnceLock<(Arc<Host>, Arc<ModMenu>)> = OnceLock::new();

/// The controller, created (inside the tokio runtime) the first time the game starts.
pub fn menu() -> Option<Arc<ModMenu>> {
    GLOBAL.get().map(|g| g.1.clone())
}

fn global() -> &'static (Arc<Host>, Arc<ModMenu>) {
    GLOBAL.get_or_init(|| {
        let _g = http::runtime().enter();
        let app_data = data::app_data().to_string_lossy().into_owned();
        let host = Arc::new(Host {
            app_data: app_data.clone(),
            electron: crate::game::electron_dir(),
            tx: Mutex::new(None),
            child: Mutex::new(None),
            wins: Mutex::new(HashMap::new()),
            next: AtomicU64::new(1),
            timers: Mutex::new(HashMap::new()),
            next_timer: AtomicU64::new(1),
            game_pid: AtomicU32::new(0),
            probe: Mutex::new(None),
            menu: OnceLock::new(),
            video: OnceLock::new(),
            vwins: Mutex::new(HashMap::new()),
            loaded: Mutex::new(HashMap::new()),
            bridge: OnceLock::new(),
        });
        let menu = ModMenu::new(&app_data, host.clone());
        let _ = host.menu.set(Arc::downgrade(&menu));
        menu.init();
        (host, menu)
    })
}

/// The game started: remember its process, show the HUD and arm the menu hotkey.
pub fn on_game_started(pid: Option<u32>, launch: &Value) {
    if cfg!(test) {
        return;
    }
    let (host, menu) = global();
    host.game_pid.store(pid.unwrap_or(0), Ordering::SeqCst);
    let _g = http::runtime().enter();
    menu.set_launch_context(launch);
    menu.on_game_started();
    let _ = video();
}

/// The game ended: close the overlay windows and stop the helper.
pub fn on_game_closed() {
    let Some((host, menu)) = GLOBAL.get() else { return };
    let _g = http::runtime().enter();
    menu.on_game_closed();
    host.game_pid.store(0, Ordering::SeqCst);
    host.stop_helper();
}

/// Tell the menu what the launcher knows (the game state and the mods list) like the React app's push-state.
pub fn push_state(mods: Value, running: bool) {
    let Some((_, menu)) = GLOBAL.get() else { return };
    let menu = menu.clone();
    http::runtime().spawn(async move {
        menu.ipc("mod-menu-push-state", &json!({ "mods": mods, "gameRunning": running })).await;
    });
}

impl Host {
    fn me(&self) -> Option<Arc<ModMenu>> {
        self.menu.get().and_then(std::sync::Weak::upgrade)
    }

    /// Start the helper process if it is not running.
    fn ensure_helper(self: &Arc<Self>) -> bool {
        if self.tx.lock().unwrap().is_some() {
            return true;
        }
        let Ok(exe) = std::env::current_exe() else { return false };
        let mut c = Command::new(exe);
        c.arg("--overlay-host").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        xclient_core::proc::hide_window(&mut c);
        let Ok(mut child) = c.spawn() else {
            crate::applog::error("overlay helper did not start");
            return false;
        };
        let (stdin, stdout, stderr) = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        *self.tx.lock().unwrap() = stdin;
        *self.child.lock().unwrap() = Some(child);
        if let Some(e) = stderr {
            std::thread::spawn(move || {
                for l in BufReader::new(e).lines().map_while(Result::ok) {
                    crate::applog::warn(&format!("overlay: {l}"));
                }
            });
        }
        if let Some(o) = stdout {
            let me = self.clone();
            std::thread::spawn(move || {
                for l in BufReader::new(o).lines().map_while(Result::ok) {
                    if let Ok(v) = serde_json::from_str::<Value>(&l) {
                        me.on_event(v);
                    }
                }
                // the helper ended: every window is gone with it
                *me.tx.lock().unwrap() = None;
                for w in me.wins.lock().unwrap().values_mut() {
                    w.destroyed = true;
                    w.visible = false;
                }
            });
        }
        true
    }

    fn stop_helper(&self) {
        self.cmd(json!({ "cmd": "hook", "on": false }));
        self.cmd(json!({ "cmd": "quit" }));
        *self.tx.lock().unwrap() = None;
        if let Some(mut c) = self.child.lock().unwrap().take() {
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(800));
                let _ = c.kill();
                let _ = c.wait();
            });
        }
        self.wins.lock().unwrap().clear();
    }

    fn cmd(&self, v: Value) {
        if let Some(tx) = self.tx.lock().unwrap().as_mut() {
            let _ = writeln!(tx, "{v}");
            let _ = tx.flush();
        }
    }

    fn on_event(self: &Arc<Self>, v: Value) {
        let ev = v.get("ev").and_then(Value::as_str).unwrap_or("");
        let id = v.get("id").and_then(Value::as_u64).unwrap_or(0);
        match ev {
            "loaded" => {
                if let Some(tx) = self.loaded.lock().unwrap().remove(&id) {
                    let _ = tx.send(());
                }
            }
            "frame" => self.on_frame(id, &v),
            "ipc" if self.vwins.lock().unwrap().contains_key(&id) => {
                let Some(video) = self.video.get().and_then(std::sync::Weak::upgrade) else { return };
                let payload = v.get("payload").cloned().unwrap_or(Value::Null);
                match js::or_empty(v.get("channel")).as_str() {
                    "video-ov-interactive" => video.ipc_interactive(id, js::truthy(Some(&payload))),
                    "video-ov-bounds" => video.ipc_bounds(id, &payload),
                    "video-ov-typing" => video.ipc_typing(id, js::truthy(Some(&payload))),
                    "video-ov-dismiss" => video.dismiss(),
                    _ => {}
                }
            }
            "closed" if self.vwins.lock().unwrap().contains_key(&id) => {
                if let Some(w) = self.vwins.lock().unwrap().get_mut(&id) {
                    w.destroyed = true;
                }
                if let Some(video) = self.video.get().and_then(std::sync::Weak::upgrade) {
                    video.on_closed(id);
                }
            }
            "ipc" => {
                let (Some(menu), Some(rid)) = (self.me(), v.get("rid").and_then(Value::as_u64)) else { return };
                let channel = js::or_empty(v.get("channel"));
                let payload = v.get("payload").cloned().unwrap_or(Value::Null);
                let me = self.clone();
                http::runtime().spawn(async move {
                    let value = match channel.as_str() {
                        "recording-write-command" => recording::write_command(&me.app_data, &payload, &record::command_broadcast()),
                        "recording-get-state" => recording::get_state(&me.app_data),
                        _ => menu.ipc(&channel, &payload).await,
                    };
                    me.cmd(json!({ "cmd": "reply", "id": id, "rid": rid, "value": value }));
                });
            }
            "closed" => {
                if let Some(w) = self.wins.lock().unwrap().get_mut(&id) {
                    w.destroyed = true;
                    w.visible = false;
                }
                if let Some(m) = self.me() {
                    m.on_closed(id);
                }
            }
            "focus" => {
                if let Some(w) = self.wins.lock().unwrap().get_mut(&id) {
                    w.focused = v.get("focused").and_then(Value::as_bool).unwrap_or(false);
                }
            }
            "key_down" | "key_up" | "mouse_down" => {
                let Some(m) = self.me() else { return };
                match ev {
                    "key_down" => m.on_key_down(js::to_number(v.get("code"))),
                    "key_up" => m.on_key_up(js::to_number(v.get("code"))),
                    _ => m.on_mouse_down(v.get("button").unwrap_or(&Value::Null)),
                }
            }
            _ => {}
        }
    }

    fn with_win(&self, w: WinId, f: impl FnOnce(&mut Wn)) {
        if let Some(x) = self.wins.lock().unwrap().get_mut(&w) {
            f(x);
        }
    }
}

fn rect(v: &Value) -> (f64, f64, f64, f64) {
    let g = |k: &str| js::to_number(v.get(k));
    (g("x"), g("y"), g("width"), g("height"))
}

#[cfg(windows)]
fn monitor_json(info: &windows_sys::Win32::Graphics::Gdi::MONITORINFO) -> Value {
    let (m, w) = (info.rcMonitor, info.rcWork);
    json!({
        "bounds": { "x": m.left, "y": m.top, "width": m.right - m.left, "height": m.bottom - m.top },
        "workArea": { "x": w.left, "y": w.top, "width": w.right - w.left, "height": w.bottom - w.top },
    })
}

/// `{ bounds, workArea }` of the monitor nearest a point (physical pixels).
fn monitor_at(x: i32, y: i32) -> Result<Value, String> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
        let h = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(h, &mut info) == 0 {
            return Err("no monitor".into());
        }
        Ok(monitor_json(&info))
    }
    #[cfg(not(windows))]
    {
        let _ = (x, y);
        Err("no monitor".into())
    }
}

impl MenuHost for Host {
    fn now(&self) -> f64 {
        clock::now_ms()
    }
    fn set_timer(&self, ms: u64, repeat: bool, f: TimerFn) -> TimerId {
        let id = self.next_timer.fetch_add(1, Ordering::SeqCst);
        let h = http::runtime().spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
                f();
                if !repeat {
                    break;
                }
            }
        });
        self.timers.lock().unwrap().insert(id, h.abort_handle());
        id
    }
    fn clear_timer(&self, id: TimerId) {
        if let Some(h) = self.timers.lock().unwrap().remove(&id) {
            h.abort();
        }
    }

    fn create_window(&self, kind: &str, bounds: Option<&Value>) -> WinId {
        let id = self.next.fetch_add(1, Ordering::SeqCst);
        let b = bounds.map(rect).unwrap_or((0.0, 0.0, 1000.0, 680.0));
        self.wins.lock().unwrap().insert(id, Wn { x: b.0, y: b.1, w: b.2, h: b.3, ..Default::default() });
        // Host is behind an Arc in `global()`; start the helper through it.
        if let Some((h, _)) = GLOBAL.get() {
            h.ensure_helper();
            h.cmd(json!({ "cmd": "create", "id": id, "kind": kind, "bounds": { "x": b.0, "y": b.1, "width": b.2, "height": b.3 } }));
            if kind == "hud" {
                h.cmd(json!({ "cmd": "hook", "on": true }));
            }
        }
        id
    }
    fn load_file(&self, w: WinId, file: &str) {
        let path = js::path_join(&self.electron, &format!(r"overlay\{file}"));
        self.cmd(json!({ "cmd": "load", "id": w, "file": path }));
    }
    fn is_destroyed(&self, w: WinId) -> bool {
        self.wins.lock().unwrap().get(&w).is_none_or(|x| x.destroyed)
    }
    fn is_visible(&self, w: WinId) -> bool {
        self.wins.lock().unwrap().get(&w).is_some_and(|x| x.visible && !x.destroyed)
    }
    fn is_focused(&self, w: WinId) -> bool {
        self.wins.lock().unwrap().get(&w).is_some_and(|x| x.focused && !x.destroyed)
    }
    fn focused_window(&self) -> Option<WinId> {
        self.wins.lock().unwrap().iter().find(|(_, x)| x.focused && !x.destroyed).map(|(k, _)| *k)
    }
    fn main_windows(&self) -> Vec<WinId> {
        vec![]
    }
    fn set_closable(&self, _w: WinId) {}
    fn destroy(&self, w: WinId) {
        self.cmd(json!({ "cmd": "destroy", "id": w }));
        self.with_win(w, |x| {
            x.destroyed = true;
            x.visible = false;
            x.focused = false;
        });
    }
    fn show(&self, w: WinId) {
        self.cmd(json!({ "cmd": "show", "id": w }));
        self.with_win(w, |x| {
            x.visible = true;
            x.focused = true;
        });
    }
    fn show_inactive(&self, w: WinId) {
        self.cmd(json!({ "cmd": "show_inactive", "id": w }));
        self.with_win(w, |x| x.visible = true);
    }
    fn hide(&self, w: WinId) {
        self.cmd(json!({ "cmd": "hide", "id": w }));
        self.with_win(w, |x| {
            x.visible = false;
            x.focused = false;
        });
    }
    fn focus(&self, w: WinId) {
        self.cmd(json!({ "cmd": "focus", "id": w }));
        self.with_win(w, |x| x.focused = true);
    }
    fn get_bounds(&self, w: WinId) -> Value {
        let x = self.wins.lock().unwrap().get(&w).copied().unwrap_or_default();
        json!({ "x": x.x, "y": x.y, "width": x.w, "height": x.h })
    }
    fn set_bounds(&self, w: WinId, b: Value) {
        let r = rect(&b);
        self.with_win(w, |x| {
            if r.0.is_finite() {
                x.x = r.0;
            }
            if r.1.is_finite() {
                x.y = r.1;
            }
            if r.2.is_finite() {
                x.w = r.2;
            }
            if r.3.is_finite() {
                x.h = r.3;
            }
        });
        let x = self.wins.lock().unwrap().get(&w).copied().unwrap_or_default();
        self.cmd(json!({ "cmd": "bounds", "id": w, "x": x.x, "y": x.y, "width": x.w, "height": x.h }));
    }
    fn set_ignore_mouse(&self, w: WinId, ignore: bool, forward: bool) {
        self.cmd(json!({ "cmd": "ignore_mouse", "id": w, "ignore": ignore, "forward": forward }));
    }
    fn set_focusable(&self, w: WinId, on: bool) {
        self.cmd(json!({ "cmd": "focusable", "id": w, "on": on }));
    }
    fn set_menu_bar_visibility(&self, _w: WinId, _on: bool) {}
    fn remove_menu(&self, _w: WinId) {}
    fn set_auto_hide_menu_bar(&self, _w: WinId, _on: bool) {}
    fn set_always_on_top(&self, w: WinId, _level: &str, _relative: Option<i32>) {
        self.cmd(json!({ "cmd": "topmost", "id": w }));
    }
    fn set_visible_on_all_workspaces(&self, _w: WinId) {}
    fn send(&self, w: WinId, channel: &str, payload: Value) {
        self.cmd(json!({ "cmd": "send", "id": w, "channel": channel, "payload": payload }));
    }
    fn exec_js(&self, w: WinId, code: &str) {
        self.cmd(json!({ "cmd": "exec", "id": w, "code": code }));
    }
    fn ask_renderer(&self, _w: WinId, channel: &str, payload: Value) -> BoxFuture<Option<Value>> {
        let channel = channel.to_string();
        Box::pin(async move {
            if channel != "mod-menu-toggle-mod" {
                return None;
            }
            // The launcher's renderer toggled a mod in the profile; do the same on its state file.
            let id = js::or_empty(payload.get("id"));
            let on = js::truthy(payload.get("enabled"));
            let dir = data::app_data();
            let mut state = crate::mods::load_state();
            if !state.is_object() {
                return Some(json!({ "ok": false, "message": "No launcher state yet" }));
            }
            library::set_enabled(&mut state, &id, on);
            Some(match xclient_core::launcher_store::save_launcher_state(&dir, &state) {
                Ok(_) => json!({ "ok": true, "message": if on { "Mod enabled." } else { "Mod disabled." } }),
                Err(e) => json!({ "ok": false, "message": format!("Could not save: {e}") }),
            })
        })
    }

    fn primary_display(&self) -> Result<Value, String> {
        monitor_at(0, 0).map(|m| m["bounds"].clone())
    }
    fn display_nearest(&self, x: f64, y: f64) -> Result<Value, String> {
        monitor_at(x as i32, y as i32)
    }

    fn game_pid(&self) -> Option<f64> {
        let p = self.game_pid.load(Ordering::SeqCst);
        (p > 0).then_some(p as f64)
    }
    fn own_pid(&self) -> f64 {
        std::process::id() as f64
    }
    fn query_game_focus(&self, pid: f64) -> BoxFuture<Result<Value, String>> {
        Box::pin(async move { tokio::task::spawn_blocking(move || win32::query_game_focus(pid as u32)).await.map_err(|e| e.to_string()) })
    }
    fn foreground_pid(&self) -> BoxFuture<Result<f64, String>> {
        Box::pin(async { Ok(win32::get_foreground_pid() as f64) })
    }
    fn focus_and_send_escape(&self, pid: f64) -> BoxFuture<Result<Value, String>> {
        Box::pin(async move {
            let ok = tokio::task::spawn_blocking(move || win32::focus_and_send_escape(pid as u32)).await.map_err(|e| e.to_string())?;
            Ok(json!({ "ok": ok }))
        })
    }
    fn focus_and_send_key(&self, pid: f64, vk: &Value) -> BoxFuture<Result<Value, String>> {
        let vk = js::to_number(Some(vk));
        Box::pin(async move {
            let ok = tokio::task::spawn_blocking(move || win32::focus_and_send_key(pid as u32, if vk.is_finite() { vk as u32 } else { 0 })).await.map_err(|e| e.to_string())?;
            Ok(json!({ "ok": ok }))
        })
    }
    fn main_window_bounds(&self, pid: f64) -> BoxFuture<Result<Value, String>> {
        Box::pin(async move { tokio::task::spawn_blocking(move || win32::get_main_window_bounds(pid as u32)).await.map_err(|e| e.to_string()) })
    }
    fn start_fps_probe(&self, pid: f64) {
        let weak = self.menu.get().cloned();
        let probe = win32::FpsProbe::start(pid as u32, move |fps| {
            if let Some(m) = weak.as_ref().and_then(std::sync::Weak::upgrade) {
                m.on_probe_fps(&fps.map_or(Value::Null, |v| json!(v)));
            }
        });
        *self.probe.lock().unwrap() = Some(probe);
    }
    fn stop_fps_probe(&self) {
        *self.probe.lock().unwrap() = None;
    }
    fn ps_host_stop(&self) {}

    fn hook_available(&self) -> bool {
        cfg!(windows)
    }
    fn hook_start(&self) -> Result<(), String> {
        if let Some((h, _)) = GLOBAL.get() {
            if !h.ensure_helper() {
                return Err("overlay helper not running".into());
            }
            h.cmd(json!({ "cmd": "hook", "on": true }));
        }
        Ok(())
    }
    fn hook_stop(&self) {
        self.cmd(json!({ "cmd": "hook", "on": false }));
    }
    fn register_shortcut(&self, _accel: &str) {}
    fn unregister_all_shortcuts(&self) {}

    fn sync_overlay_locks(&self, _armor: bool, _fps: bool) {
        hud_bridge::sync_overlay_locks(&self.app_data);
    }
    fn write_session_bridge(&self, start: &Value) {
        hud_bridge::write_session_bridge(&self.app_data, Some(start));
    }
    fn read_armor_bridge(&self) -> Value {
        hud_bridge::read_armor_bridge(&self.app_data)
    }
    fn read_fps_bridge(&self) -> Value {
        hud_bridge::read_fps_bridge(&self.app_data)
    }
    fn fabric_hud_supported(&self, mc: &str, loader: &str) -> bool {
        hud_bridge::fabric_hud_supported(Some(&json!(mc)), Some(&json!(loader)))
    }
    fn load_appearance(&self) -> Result<Value, String> {
        Ok(appearance::load_appearance(std::path::Path::new(&self.app_data)))
    }
    fn accent_css(&self, prefs: &Value) -> String {
        let p = appearance::accent_palette(Some(prefs));
        let s = |k: &str| js::or_empty(p.get(k));
        if p["mode"] == "rainbow" {
            return "document.documentElement.classList.add('accent-rainbow');document.documentElement.dataset.accentMode='rainbow';['--accent','--accent-bright','--accent-deep','--accent-soft','--accent-rgb','--line-accent','--on-accent','--on-accent-deep','--purple','--purple-bright','--purple-deep'].forEach(function(k){document.documentElement.style.removeProperty(k);});".into();
        }
        let set = |k: &str, v: String| format!("document.documentElement.style.setProperty('{k}', {});", json!(v));
        let mut out = String::from("document.documentElement.classList.remove('accent-rainbow');document.documentElement.dataset.accentMode='solid';");
        for (k, v) in [
            ("--accent", s("accent")),
            ("--accent-bright", s("bright")),
            ("--accent-deep", s("deep")),
            ("--accent-soft", s("soft")),
            ("--accent-rgb", s("rgb")),
            ("--line-accent", s("lineAccent")),
            ("--on-accent", s("onAccent")),
            ("--on-accent-deep", s("onAccentDeep")),
            ("--purple", s("accent")),
            ("--purple-bright", s("bright")),
            ("--purple-deep", s("deep")),
        ] {
            out.push_str(&set(k, v));
        }
        out
    }
    fn font_state(&self) -> Result<Value, String> {
        Ok(game_font::get_font_state(&self.font_paths()))
    }
    fn apply_font(&self, id: &Value) -> Result<Value, String> {
        game_font::apply_font(&self.font_paths(), Some(id))
    }
    fn shader_menu_state(&self) -> Result<Value, String> {
        shaders::shader_menu_state(&self.app_data).map_err(|e| e.to_string())
    }
    fn set_active_shader(&self, name: Option<&str>) -> Result<Value, String> {
        shaders::set_active_shader(&self.app_data, name).map_err(|e| e.to_string())
    }
    fn iris_key(&self, which: &str) -> Result<Value, String> {
        shaders::iris_key(&self.app_data, which).map_err(|e| e.to_string())
    }
    fn normalize_address(&self, address: &Value) -> Result<Value, String> {
        Ok(servers::normalize_address(Some(address)).map_or(Value::Null, |a| json!(a)))
    }
    fn save_last_server(&self, ip: &str) {
        let _ = servers::save_last_server(&self.app_data, Some(&json!(ip)));
    }
    fn load_last_server(&self) -> Result<Value, String> {
        Ok(servers::load_last_server(&self.app_data).map_or(Value::Null, |a| json!(a)))
    }
}

impl Host {
    fn font_paths(&self) -> game_font::FontPaths {
        game_font::FontPaths { app_data: self.app_data.clone(), electron_dir: self.electron.clone() }
    }
}

// ------------------------------------------------------------------ Video HUD

static VIDEO: OnceLock<Arc<VideoOverlay>> = OnceLock::new();

/// The Video HUD controller and the bridge to the game's video mod (started on first use).
pub fn video() -> Arc<VideoOverlay> {
    let (host, _) = global();
    VIDEO
        .get_or_init(|| {
            let v = VideoOverlay::new(&host.app_data, Arc::new(VideoHost(host.clone())));
            let _ = host.video.set(Arc::downgrade(&v));
            match Bridge::start(&host.app_data) {
                Ok((bridge, mut rx)) => {
                    let _ = host.bridge.set(bridge);
                    let vv = v.clone();
                    http::runtime().spawn(async move {
                        while let Some(ev) = rx.recv().await {
                            match ev {
                                BridgeEvent::Message(m) => vv.on_mod_message(&m),
                                BridgeEvent::Drain => vv.on_drain(),
                                BridgeEvent::Disconnect => vv.on_disconnect(),
                                BridgeEvent::Connect => {}
                            }
                        }
                    });
                }
                Err(e) => crate::applog::warn(&format!("video bridge did not start: {e}")),
            }
            v
        })
        .clone()
}

/// Play a link in the Video HUD (the card's Play button).
pub async fn play_video(url: &str) -> Value {
    let v = video();
    match v.play(&json!(url)).await {
        Ok(r) => r,
        Err(e) => json!({ "ok": false, "message": e }),
    }
}

pub fn stop_video() -> Value {
    match VIDEO.get() {
        Some(v) => v.stop(),
        None => json!({ "ok": true, "message": "Video HUD closed." }),
    }
}

impl Host {
    fn on_frame(&self, id: u64, v: &Value) {
        use base64::Engine;
        let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0) as usize;
        let (fw, fh, x, y, w, h) = (n("fw"), n("fh"), n("x"), n("y"), n("w"), n("h"));
        let Ok(patch) = base64::engine::general_purpose::STANDARD.decode(js::or_empty(v.get("b64"))) else { return };
        if patch.len() != w * h * 4 || x + w > fw || y + h > fh {
            return;
        }
        let full = {
            let mut g = self.vwins.lock().unwrap();
            let Some(win) = g.get_mut(&id) else { return };
            if win.size != (fw, fh) {
                win.size = (fw, fh);
                win.buf = vec![0; fw * fh * 4];
            }
            for r in 0..h {
                let dst = ((y + r) * fw + x) * 4;
                win.buf[dst..dst + w * 4].copy_from_slice(&patch[r * w * 4..(r + 1) * w * 4]);
            }
            win.buf.clone()
        };
        if let Some(video) = self.video.get().and_then(std::sync::Weak::upgrade) {
            video.on_paint(id, Rect { x: x as f64, y: y as f64, width: w as f64, height: h as f64 }, (fw as f64, fh as f64), &full);
        }
    }
}

struct VideoHost(Arc<Host>);

impl VideoHost {
    fn win(&self, w: WinId, f: impl FnOnce(&mut VWin)) {
        if let Some(x) = self.0.vwins.lock().unwrap().get_mut(&w) {
            f(x);
        }
    }
    fn exec(&self, w: WinId, code: &str) {
        self.0.cmd(json!({ "cmd": "exec", "id": w, "code": code }));
    }
}

fn monitor_rect(r: Rect) -> Rect {
    match monitor_at((r.x + r.width / 2.0) as i32, (r.y + r.height / 2.0) as i32) {
        Ok(m) => {
            let b = &m["bounds"];
            Rect { x: js::to_number(b.get("x")), y: js::to_number(b.get("y")), width: js::to_number(b.get("width")), height: js::to_number(b.get("height")) }
        }
        Err(_) => Rect { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 },
    }
}

impl xclient_core::video_overlay::OverlayHost for VideoHost {
    fn prepare_session(&self) {}
    fn create_window(&self, b: Rect, offscreen_scale: Option<f64>) -> WinId {
        let h = &self.0;
        let id = h.next.fetch_add(1, Ordering::SeqCst);
        h.vwins.lock().unwrap().insert(id, VWin { scale: offscreen_scale.unwrap_or(1.0), bounds: (b.x, b.y, b.width, b.height), ..Default::default() });
        if let Some((host, _)) = GLOBAL.get() {
            host.ensure_helper();
        }
        h.cmd(json!({
            "cmd": "create", "id": id, "kind": if offscreen_scale.is_some() { "video_mod" } else { "video" },
            "scale": offscreen_scale.unwrap_or(1.0), "root": js::path_join(&h.electron, "overlay"),
            "bounds": { "x": b.x, "y": b.y, "width": b.width, "height": b.height },
        }));
        id
    }
    fn load_page(&self, w: WinId) -> BoxFuture<Result<(), String>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.0.loaded.lock().unwrap().insert(w, tx);
        self.0.cmd(json!({ "cmd": "load", "id": w, "file": "http://xclient.localhost/video.html" }));
        Box::pin(async move {
            match tokio::time::timeout(std::time::Duration::from_secs(20), rx).await {
                Ok(Ok(())) => Ok(()),
                _ => Err("The video player did not load".to_string()),
            }
        })
    }
    fn is_destroyed(&self, w: WinId) -> bool {
        self.0.vwins.lock().unwrap().get(&w).is_none_or(|x| x.destroyed)
    }
    fn destroy(&self, w: WinId) {
        self.0.cmd(json!({ "cmd": "destroy", "id": w }));
        self.win(w, |x| x.destroyed = true);
    }
    fn send(&self, w: WinId, channel: &str, payload: Value) {
        self.0.cmd(json!({ "cmd": "send", "id": w, "channel": channel, "payload": payload }));
    }
    fn show_inactive(&self, w: WinId) {
        self.0.cmd(json!({ "cmd": "show_inactive", "id": w }));
    }
    fn set_ignore_mouse(&self, w: WinId, ignore: bool, forward: bool) {
        self.0.cmd(json!({ "cmd": "ignore_mouse", "id": w, "ignore": ignore, "forward": forward }));
    }
    fn assert_topmost(&self, w: WinId) -> Result<(), String> {
        self.0.cmd(json!({ "cmd": "topmost", "id": w }));
        Ok(())
    }
    fn set_always_on_top(&self, w: WinId) {
        self.0.cmd(json!({ "cmd": "topmost", "id": w }));
    }
    fn set_frame_rate(&self, _w: WinId, fps: u32) {
        self.0.cmd(json!({ "cmd": "frame_rate", "fps": fps.min(30) }));
    }
    fn get_bounds(&self, w: WinId) -> Rect {
        let b = self.0.vwins.lock().unwrap().get(&w).map_or((0.0, 0.0, 0.0, 0.0), |x| x.bounds);
        Rect { x: b.0, y: b.1, width: b.2, height: b.3 }
    }
    fn set_bounds(&self, w: WinId, r: Rect) {
        self.win(w, |x| x.bounds = (r.x, r.y, r.width, r.height));
        self.0.cmd(json!({ "cmd": "bounds", "id": w, "x": r.x, "y": r.y, "width": r.width, "height": r.height }));
    }
    fn set_size(&self, w: WinId, width: f64, height: f64) {
        let mut scale = 1.0;
        self.win(w, |x| {
            x.bounds.2 = width;
            x.bounds.3 = height;
            scale = x.scale;
        });
        self.0.cmd(json!({ "cmd": "bounds", "id": w, "width": width * scale, "height": height * scale }));
    }
    fn set_focusable(&self, w: WinId, on: bool) {
        self.0.cmd(json!({ "cmd": "focusable", "id": w, "on": on }));
    }
    fn focus(&self, w: WinId) {
        self.0.cmd(json!({ "cmd": "focus", "id": w }));
    }
    fn blur(&self, w: WinId) {
        self.0.cmd(json!({ "cmd": "blur", "id": w }));
    }
    fn focus_contents(&self, w: WinId) {
        self.0.cmd(json!({ "cmd": "focus", "id": w }));
    }
    fn input(&self, w: WinId, event: Value) {
        self.0.cmd(json!({ "cmd": "input", "id": w, "event": event }));
    }
    fn insert_text(&self, w: WinId, text: &str) {
        self.exec(w, &format!("(function(){{var e=document.activeElement;if(e)document.execCommand('insertText',false,{});}})()", json!(text)));
    }
    fn select_all(&self, w: WinId) {
        self.exec(w, "document.execCommand('selectAll')");
    }
    fn copy(&self, w: WinId) {
        self.exec(w, "document.execCommand('copy')");
    }
    fn cut(&self, w: WinId) {
        self.exec(w, "document.execCommand('cut')");
    }
    fn blur_active(&self, w: WinId) {
        self.exec(w, "document.activeElement&&document.activeElement.blur()");
    }
    fn invalidate(&self, w: WinId) {
        self.0.cmd(json!({ "cmd": "invalidate", "id": w }));
    }
    fn display_matching(&self, r: Rect) -> Rect {
        monitor_rect(r)
    }
    fn primary_display(&self) -> Rect {
        monitor_rect(Rect { x: 0.0, y: 0.0, width: 1.0, height: 1.0 })
    }
    fn primary_scale(&self) -> f64 {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, LOGPIXELSX, ReleaseDC};
            let dc = GetDC(0 as _);
            let dpi = GetDeviceCaps(dc, LOGPIXELSX as i32);
            ReleaseDC(0 as _, dc);
            if dpi > 0 { dpi as f64 / 96.0 } else { 0.0 }
        }
        #[cfg(not(windows))]
        0.0
    }
    fn cursor(&self) -> (f64, f64) {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::Foundation::POINT;
            use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            (p.x as f64, p.y as f64)
        }
        #[cfg(not(windows))]
        (0.0, 0.0)
    }
    fn game_display_bounds(&self) -> BoxFuture<Result<Rect, String>> {
        let pid = self.0.game_pid.load(Ordering::SeqCst);
        Box::pin(async move {
            let b = tokio::task::spawn_blocking(move || win32::get_main_window_bounds(pid)).await.map_err(|e| e.to_string())?;
            if b.is_null() {
                return Err("no game window".into());
            }
            Ok(monitor_rect(Rect { x: js::to_number(b.get("x")), y: js::to_number(b.get("y")), width: js::to_number(b.get("width")), height: js::to_number(b.get("height")) }))
        })
    }
    fn accent_color(&self) -> Value {
        let prefs = appearance::load_appearance(std::path::Path::new(&self.0.app_data));
        let p = appearance::accent_palette(Some(&prefs));
        p.get("accent").cloned().unwrap_or(Value::Null)
    }
    fn game_pid(&self) -> Option<u32> {
        let p = self.0.game_pid.load(Ordering::SeqCst);
        (p > 0).then_some(p)
    }
    fn focus_process(&self, pid: u32) {
        std::thread::spawn(move || {
            win32::focus_process(pid);
        });
    }
    fn bridge_connected(&self) -> bool {
        self.0.bridge.get().is_some_and(|b| b.is_connected())
    }
    fn bridge_send(&self, msg: Value) {
        if let Some(b) = self.0.bridge.get() {
            b.send(&msg);
        }
    }
    fn bridge_needs_full_frame(&self) {
        if let Some(b) = self.0.bridge.get() {
            b.needs_full_frame();
        }
    }
    fn bridge_send_frame(&self, bitmap: &[u8], fw: i64, fh: i64, rect: (i64, i64, i64, i64)) {
        if let Some(b) = self.0.bridge.get() {
            b.send_frame(bitmap, fw, fh, rect);
        }
    }
}

/// `--overlay-selftest`: start the helper, open an off-screen player on a throwaway page and check
/// that a frame with the page's colour comes back. Touches no game.
pub fn selftest() -> bool {
    use base64::Engine;
    let dir = std::env::temp_dir().join("xclient-overlay-selftest");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join("video.html"), "<!doctype html><body style='margin:0;background:#ff0000'><div style='width:100vw;height:100vh;background:#ff0000'></div></body>");
    let Ok(exe) = std::env::current_exe() else { return false };
    let Ok(mut child) = Command::new(exe).arg("--overlay-host").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::inherit()).spawn() else { return false };
    let mut tx = child.stdin.take().unwrap();
    let (etx, erx) = std::sync::mpsc::channel::<Value>();
    let out = child.stdout.take().unwrap();
    std::thread::spawn(move || {
        for l in BufReader::new(out).lines().map_while(Result::ok) {
            if let Ok(v) = serde_json::from_str::<Value>(&l) {
                let _ = etx.send(v);
            }
        }
    });
    let mut send = |v: Value| {
        let _ = writeln!(tx, "{v}");
        let _ = tx.flush();
    };
    send(json!({ "cmd": "create", "id": 1, "kind": "video_mod", "scale": 1.0, "root": dir.to_string_lossy(), "bounds": { "x": 0, "y": 0, "width": 320, "height": 180 } }));
    send(json!({ "cmd": "load", "id": 1, "file": "http://xclient.localhost/video.html" }));
    send(json!({ "cmd": "show_inactive", "id": 1 }));
    send(json!({ "cmd": "frame_rate", "fps": 30 }));
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(25);
    let (mut loaded, mut ok) = (false, false);
    while std::time::Instant::now() < deadline {
        let Ok(v) = erx.recv_timeout(std::time::Duration::from_millis(500)) else { continue };
        match v.get("ev").and_then(Value::as_str) {
            Some("loaded") => loaded = true,
            Some("frame") if loaded => {
                let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0) as usize;
                let patch = base64::engine::general_purpose::STANDARD.decode(js::or_empty(v.get("b64"))).unwrap_or_default();
                let reds = patch.chunks_exact(4).filter(|p| p[2] > 200 && p[1] < 60 && p[0] < 60).count();
                println!("frame {}x{} patch {}x{} red {}/{}", n("fw"), n("fh"), n("w"), n("h"), reds, patch.len() / 4);
                if reds * 2 > patch.len() / 4 && n("fw") >= 300 {
                    ok = true;
                    break;
                }
            }
            _ => {}
        }
    }
    send(json!({ "cmd": "quit" }));
    let _ = child.kill();
    println!("loaded={loaded} capture={}", if ok { "PASS" } else { "FAIL" });
    ok
}
