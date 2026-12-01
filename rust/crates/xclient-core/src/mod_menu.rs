//! Port of electron/modMenu.cjs: the Right Shift mod menu and the HUD overlay over Minecraft,
//! their live feature toggles and layout (mod-menu.json, shared with the in-game Fabric HUD),
//! focus tracking, pausing the game while the menu is open, the menu hotkey, keystrokes/CPS,
//! FPS and armor bridges.
//!
//! Windows, the screen, the keyboard hook, timers and the helper modules sit behind
//! [`MenuHost`]. JavaScript's timing is kept: an async step runs straight away up to its first
//! wait (`spawn_eager`), and every `await` gives other work a turn (`tick`), as a microtask does.
//!
//! One change from the Node original: the keyboard hook's listeners are attached once. Node
//! attached them again on every game launch, so after the second launch each key and click
//! was handled twice (double CPS, and a rebind could also toggle the menu).

use crate::js;
use crate::video_overlay::{BoxFuture, WinId, num};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, LazyLock, Mutex, Weak};

pub type TimerId = u64;
pub type TimerFn = Arc<dyn Fn() + Send + Sync>;

pub trait MenuHost: Send + Sync {
    /// `Date.now()`.
    fn now(&self) -> f64;
    /// setTimeout / setInterval; the callback runs on the app's runtime.
    fn set_timer(&self, ms: u64, repeat: bool, f: TimerFn) -> TimerId;
    fn clear_timer(&self, id: TimerId);
    /// `await new Promise((r) => setTimeout(r, ms))`.
    fn sleep(&self, ms: u64) -> BoxFuture<()> {
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let tx = Mutex::new(Some(tx));
        self.set_timer(
            ms,
            false,
            Arc::new(move || {
                if let Some(tx) = tx.lock().unwrap().take() {
                    let _ = tx.send(());
                }
            }),
        );
        Box::pin(async move {
            let _ = rx.await;
        })
    }

    // ---- windows
    /// A new overlay window: "hud" (click-through, never focused, at `bounds`) or "menu"
    /// (1000×680, shown later).
    fn create_window(&self, kind: &str, bounds: Option<&Value>) -> WinId;
    fn load_file(&self, w: WinId, file: &str);
    fn is_destroyed(&self, w: WinId) -> bool;
    fn is_visible(&self, w: WinId) -> bool;
    fn is_focused(&self, w: WinId) -> bool;
    /// `BrowserWindow.getFocusedWindow()`, any of the app's windows.
    fn focused_window(&self) -> Option<WinId>;
    /// The launcher's own windows (not the overlays or the video HUD).
    fn main_windows(&self) -> Vec<WinId>;
    fn set_closable(&self, w: WinId);
    fn destroy(&self, w: WinId);
    fn show(&self, w: WinId);
    fn show_inactive(&self, w: WinId);
    fn hide(&self, w: WinId);
    fn focus(&self, w: WinId);
    fn get_bounds(&self, w: WinId) -> Value;
    fn set_bounds(&self, w: WinId, b: Value);
    fn set_ignore_mouse(&self, w: WinId, ignore: bool, forward: bool);
    fn set_focusable(&self, w: WinId, on: bool);
    fn set_menu_bar_visibility(&self, w: WinId, on: bool);
    fn remove_menu(&self, w: WinId);
    fn set_auto_hide_menu_bar(&self, w: WinId, on: bool);
    fn set_always_on_top(&self, w: WinId, level: &str, relative: Option<i32>);
    fn set_visible_on_all_workspaces(&self, w: WinId);
    fn send(&self, w: WinId, channel: &str, payload: Value);
    fn exec_js(&self, w: WinId, code: &str);
    /// Send to the launcher's renderer and wait for its reply; None after 20 s.
    fn ask_renderer(&self, w: WinId, channel: &str, payload: Value) -> BoxFuture<Option<Value>>;

    // ---- screen
    fn primary_display(&self) -> Result<Value, String>;
    /// `screen.getDisplayNearestPoint`: `{ bounds, workArea }` or null.
    fn display_nearest(&self, x: f64, y: f64) -> Result<Value, String>;

    // ---- the game process
    fn game_pid(&self) -> Option<f64>;
    fn own_pid(&self) -> f64;
    fn query_game_focus(&self, pid: f64) -> BoxFuture<Result<Value, String>>;
    fn foreground_pid(&self) -> BoxFuture<Result<f64, String>>;
    fn focus_and_send_escape(&self, pid: f64) -> BoxFuture<Result<Value, String>>;
    fn focus_and_send_key(&self, pid: f64, vk: &Value) -> BoxFuture<Result<Value, String>>;
    fn main_window_bounds(&self, pid: f64) -> BoxFuture<Result<Value, String>>;
    fn start_fps_probe(&self, pid: f64);
    fn stop_fps_probe(&self);
    fn ps_host_stop(&self);

    // ---- keyboard
    fn hook_available(&self) -> bool;
    fn hook_start(&self) -> Result<(), String>;
    fn hook_stop(&self);
    fn register_shortcut(&self, accel: &str);
    fn unregister_all_shortcuts(&self);

    // ---- other modules
    fn sync_overlay_locks(&self, armor: bool, fps: bool);
    fn write_session_bridge(&self, start: &Value);
    fn read_armor_bridge(&self) -> Value;
    fn read_fps_bridge(&self) -> Value;
    fn fabric_hud_supported(&self, mc: &str, loader: &str) -> bool;
    fn load_appearance(&self) -> Result<Value, String>;
    fn accent_css(&self, prefs: &Value) -> String;
    fn font_state(&self) -> Result<Value, String>;
    fn apply_font(&self, id: &Value) -> Result<Value, String>;
    fn shader_menu_state(&self) -> Result<Value, String>;
    fn set_active_shader(&self, name: Option<&str>) -> Result<Value, String>;
    fn iris_key(&self, which: &str) -> Result<Value, String>;
    fn normalize_address(&self, address: &Value) -> Result<Value, String>;
    fn save_last_server(&self, ip: &str);
    fn load_last_server(&self) -> Result<Value, String>;
}

/// An `await`: let other work run first, as a resolved promise's continuation waits its turn.
pub async fn tick() {
    tokio::task::yield_now().await;
}

/// Start an async step the way JavaScript does: it runs now up to its first wait, then
/// carries on in the background.
pub fn spawn_eager(fut: impl Future<Output = ()> + Send + 'static) {
    let mut b = Box::pin(fut);
    let waker = std::task::Waker::noop();
    let mut cx = std::task::Context::from_waker(waker);
    if b.as_mut().poll(&mut cx).is_pending() {
        tokio::spawn(b);
    }
}

static FEATURES: LazyLock<Vec<Value>> = LazyLock::new(|| {
    let v: Value = serde_json::from_str(include_str!("mod_menu_features.json")).expect("features json");
    v["liveFeatures"].as_array().cloned().unwrap_or_default()
});

const OVERLAY_FEATURE_IDS: [&str; 13] = ["fps", "armor", "coords", "keystrokes", "compass", "ping", "potions", "crosshair", "direction", "clock", "session", "memory", "waypoints"];
const TIP_FEATURE_IDS: [&str; 7] = ["coords", "ping", "potions", "direction", "clock", "session", "memory"];
const ADJUSTABLE_IDS: [&str; 13] = ["fps", "armor", "keystrokes", "compass", "crosshair", "waypoints", "coords", "ping", "potions", "direction", "clock", "session", "memory"];
const SCALE_OPACITY_IDS: [&str; 11] = ["fps", "armor", "keystrokes", "compass", "coords", "ping", "potions", "direction", "clock", "session", "memory"];
const CROSSHAIR_STYLES: [&str; 8] = ["cross", "dot", "circle", "crossdot", "box", "arrow", "tshape", "xcross"];
const BOOLEAN_LIVE_KEYS: [&str; 30] = [
    "fps", "armor", "keystrokes", "compass", "clock", "session", "coords", "ping", "potions", "crosshair", "direction", "waypoints", "death_waypoints", "chat_keys",
    "fullbright", "slow_swing", "viewmodel", "motionBlur", "toggle_sprint", "hide_health", "hide_hunger", "always_day", "always_night", "crystal", "memory",
    "inventory_logo", "media_player", "crystal_optimizer", "anchor_optimizer", "glass_mode",
];
const DEFAULT_MENU_KEYCODE: f64 = 54.0;
const HOTKEY_DEBOUNCE_MS: f64 = 25.0;
const DEFAULT_TIP_OPACITY: f64 = 0.72;
const MENU_WIDTH: f64 = 1000.0;
const MENU_HEIGHT: f64 = 680.0;
const RELATED_PIDS_TTL_MS: f64 = 10000.0;
const ESCAPE: f64 = 1.0;

/// uiohook-napi's `UiohookKey`, in `Object.entries` order (number-like names first).
const UIOHOOK_KEYS: &[(&str, f64)] = &[
    ("0", 11.0), ("1", 2.0), ("2", 3.0), ("3", 4.0), ("4", 5.0), ("5", 6.0), ("6", 7.0), ("7", 8.0), ("8", 9.0), ("9", 10.0),
    ("Backspace", 14.0), ("Tab", 15.0), ("Enter", 28.0), ("CapsLock", 58.0), ("Escape", 1.0), ("Space", 57.0), ("PageUp", 3657.0), ("PageDown", 3665.0),
    ("End", 3663.0), ("Home", 3655.0), ("ArrowLeft", 57419.0), ("ArrowUp", 57416.0), ("ArrowRight", 57421.0), ("ArrowDown", 57424.0), ("Insert", 3666.0),
    ("Delete", 3667.0), ("A", 30.0), ("B", 48.0), ("C", 46.0), ("D", 32.0), ("E", 18.0), ("F", 33.0), ("G", 34.0), ("H", 35.0), ("I", 23.0), ("J", 36.0),
    ("K", 37.0), ("L", 38.0), ("M", 50.0), ("N", 49.0), ("O", 24.0), ("P", 25.0), ("Q", 16.0), ("R", 19.0), ("S", 31.0), ("T", 20.0), ("U", 22.0),
    ("V", 47.0), ("W", 17.0), ("X", 45.0), ("Y", 21.0), ("Z", 44.0), ("Numpad0", 82.0), ("Numpad1", 79.0), ("Numpad2", 80.0), ("Numpad3", 81.0),
    ("Numpad4", 75.0), ("Numpad5", 76.0), ("Numpad6", 77.0), ("Numpad7", 71.0), ("Numpad8", 72.0), ("Numpad9", 73.0), ("NumpadMultiply", 55.0),
    ("NumpadAdd", 78.0), ("NumpadSubtract", 74.0), ("NumpadDecimal", 83.0), ("NumpadDivide", 3637.0), ("NumpadEnter", 3612.0), ("NumpadEnd", 61007.0),
    ("NumpadArrowDown", 61008.0), ("NumpadPageDown", 61009.0), ("NumpadArrowLeft", 61003.0), ("NumpadArrowRight", 61005.0), ("NumpadHome", 60999.0),
    ("NumpadArrowUp", 61000.0), ("NumpadPageUp", 61001.0), ("NumpadInsert", 61010.0), ("NumpadDelete", 61011.0), ("F1", 59.0), ("F2", 60.0),
    ("F3", 61.0), ("F4", 62.0), ("F5", 63.0), ("F6", 64.0), ("F7", 65.0), ("F8", 66.0), ("F9", 67.0), ("F10", 68.0), ("F11", 87.0), ("F12", 88.0),
    ("F13", 91.0), ("F14", 92.0), ("F15", 93.0), ("F16", 99.0), ("F17", 100.0), ("F18", 101.0), ("F19", 102.0), ("F20", 103.0), ("F21", 104.0),
    ("F22", 105.0), ("F23", 106.0), ("F24", 107.0), ("Semicolon", 39.0), ("Equal", 13.0), ("Comma", 51.0), ("Minus", 12.0), ("Period", 52.0),
    ("Slash", 53.0), ("Backquote", 41.0), ("BracketLeft", 26.0), ("Backslash", 43.0), ("BracketRight", 27.0), ("Quote", 40.0), ("Ctrl", 29.0),
    ("CtrlRight", 3613.0), ("Alt", 56.0), ("AltRight", 3640.0), ("Shift", 42.0), ("ShiftRight", 54.0), ("Meta", 3675.0), ("MetaRight", 3676.0),
    ("NumLock", 69.0), ("ScrollLock", 70.0), ("PrintScreen", 3639.0),
];

fn default_opacity_for(id: &str) -> f64 {
    match id {
        "fps" => 0.9,
        "armor" => 0.35,
        "keystrokes" => 0.62,
        "compass" => 0.45,
        _ => DEFAULT_TIP_OPACITY,
    }
}

fn default_tip(id: &str) -> Option<(f64, f64)> {
    Some(match id {
        "coords" => (16.0, -1.0),
        "ping" => (16.0, -1.0),
        "potions" => (-1.0, 8.0),
        "direction" => (-1.0, 88.0),
        "clock" => (-1.0, 16.0),
        "session" => (-1.0, 52.0),
        "memory" => (-1.0, 124.0),
        _ => return None,
    })
}

fn clamp(n: f64, lo: f64, hi: f64) -> f64 {
    js::min(hi, js::max(lo, n))
}

fn or1(n: f64) -> f64 {
    if n == 0.0 || n.is_nan() { 1.0 } else { n }
}

fn clamp_scale(v: Option<&Value>) -> f64 {
    clamp(or1(js::to_number(v)), 0.5, 2.0)
}

fn clamp_opacity(v: Option<&Value>, fallback: f64) -> f64 {
    let n = js::to_number(v);
    if !n.is_finite() { fallback } else { clamp(n, 0.0, 1.0) }
}

/// `num(v, d)`: a number, keeping a real 0.
fn num_or(v: Option<&Value>, d: f64) -> f64 {
    let n = js::to_number(v);
    match v {
        None | Some(Value::Null) => d,
        Some(Value::String(s)) if s.is_empty() => d,
        _ if !n.is_finite() => d,
        _ => n,
    }
}

fn is_num(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Number(_)))
}

fn f(v: Option<&Value>) -> f64 {
    js::to_number(v)
}

fn is_object(v: Option<&Value>) -> bool {
    matches!(v, Some(Value::Object(_) | Value::Array(_)))
}

/// `{ ...v }` of a JSON value.
fn spread(v: Option<&Value>) -> Map<String, Value> {
    match v {
        Some(Value::Object(m)) => m.clone(),
        Some(Value::Array(a)) => a.iter().enumerate().map(|(i, x)| (i.to_string(), x.clone())).collect(),
        Some(Value::String(s)) => s.encode_utf16().enumerate().map(|(i, c)| (i.to_string(), json!(String::from_utf16_lossy(&[c])))).collect(),
        _ => Map::new(),
    }
}

fn hex_color(c: &str) -> Option<String> {
    static RE6: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new("^#[0-9a-f]{6}$").unwrap());
    static RE3: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new("^#[0-9a-f]{3}$").unwrap());
    if RE6.is_match(c) {
        return Some(c.to_string());
    }
    if RE3.is_match(c) {
        let b = c.as_bytes();
        let (r, g, bl) = (b[1] as char, b[2] as char, b[3] as char);
        return Some(format!("#{r}{r}{g}{g}{bl}{bl}"));
    }
    None
}

pub fn normalize_crosshair_prefs(raw: &Value) -> Value {
    let style_raw = raw.get("style").filter(|s| js::truthy(Some(s))).map_or(String::new(), js::to_string);
    let style = if CROSSHAIR_STYLES.contains(&style_raw.as_str()) { style_raw } else { "cross".into() };
    let mut color = "accent".to_string();
    if let Some(Value::String(c)) = raw.get("color") {
        let c = js::trim(c).to_lowercase();
        if c == "accent" {
            color = "accent".into();
        } else if let Some(h) = hex_color(&c) {
            color = h;
        }
    }
    json!({
        "style": style,
        "color": color,
        "size": num(clamp(js::round(num_or(raw.get("size"), 16.0)), 0.0, 48.0)),
        "gap": num(clamp(js::round(num_or(raw.get("gap"), 4.0)), 0.0, 24.0)),
        "thickness": num(clamp(js::round(num_or(raw.get("thickness"), 2.0)), 0.0, 8.0)),
        "outline": raw.get("outline") != Some(&json!(false)),
        "dot": raw.get("dot") == Some(&json!(true)),
        "showInF5": raw.get("showInF5") != Some(&json!(false)),
        "dynamic": raw.get("dynamic") != Some(&json!(false)),
    })
}

fn normalize_crystal_color(raw: &Value) -> String {
    let s = if js::truthy(Some(raw)) { js::to_string(raw) } else { String::new() };
    hex_color(&js::trim(&s).to_lowercase()).unwrap_or_else(|| "#ffffff".into())
}

/// `uiohook-napi` key name for a keycode, made readable.
pub fn key_label(keycode: f64, hook_available: bool) -> String {
    if !hook_available {
        return if keycode == DEFAULT_MENU_KEYCODE { "Right Shift".into() } else { format!("Key {}", js::number_to_string(keycode)) };
    }
    static CAMEL: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new("([a-z])([A-Z])").unwrap());
    for (name, code) in UIOHOOK_KEYS {
        if *code == keycode {
            let s = CAMEL.replace_all(name, "$1 $2").into_owned();
            let s = s.strip_prefix("Arrow ").map_or(s.clone(), str::to_string);
            return match s.as_str() {
                "Shift" => "Left Shift".into(),
                "Shift Right" => "Right Shift".into(),
                "Ctrl Right" => "Right Ctrl".into(),
                "Alt Right" => "Right Alt".into(),
                _ => s,
            };
        }
    }
    format!("Key {}", js::number_to_string(keycode))
}

/// A DOM `KeyboardEvent.code` as a uiohook keycode (0 when unknown).
pub fn keycode_from_dom_code(code: &Value) -> f64 {
    let raw = if js::truthy(Some(code)) { js::to_string(code) } else { String::new() };
    let table: &[(&str, f64)] = &[
        ("ShiftRight", 54.0), ("ShiftLeft", 42.0), ("ControlLeft", 29.0), ("ControlRight", 3613.0), ("AltLeft", 56.0), ("AltRight", 3640.0),
        ("Space", 57.0), ("Enter", 28.0), ("Backspace", 14.0), ("Tab", 15.0), ("CapsLock", 58.0), ("Minus", 12.0), ("Equal", 13.0),
        ("BracketLeft", 26.0), ("BracketRight", 27.0), ("Semicolon", 39.0), ("Quote", 40.0), ("Comma", 51.0), ("Period", 52.0), ("Slash", 53.0),
        ("Backslash", 43.0), ("Backquote", 41.0), ("Insert", 3666.0), ("Home", 3655.0), ("PageUp", 3657.0), ("Delete", 3667.0), ("End", 3663.0),
        ("PageDown", 3665.0), ("ArrowUp", 57416.0), ("ArrowLeft", 57419.0), ("ArrowRight", 57421.0), ("ArrowDown", 57424.0),
    ];
    if let Some((_, c)) = table.iter().find(|(n, _)| *n == raw) {
        return *c;
    }
    static DIGIT: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new("^Digit([0-9])$").unwrap());
    static KEY: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new("^Key([A-Z])$").unwrap());
    static FN: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new("^F([0-9]{1,2})$").unwrap());
    if let Some(c) = DIGIT.captures(&raw) {
        let n: f64 = c[1].parse().unwrap();
        return if n == 0.0 { 11.0 } else { n + 1.0 };
    }
    if let Some(c) = KEY.captures(&raw) {
        return UIOHOOK_KEYS.iter().find(|(n, _)| *n == &c[1]).map_or(0.0, |(_, v)| *v);
    }
    if let Some(c) = FN.captures(&raw) {
        let n: u32 = c[1].parse().unwrap();
        let t = [59.0, 60.0, 61.0, 62.0, 63.0, 64.0, 65.0, 66.0, 67.0, 68.0, 87.0, 88.0];
        return if (1..=12).contains(&n) { t[n as usize - 1] } else { 0.0 };
    }
    0.0
}

/// `n.toString(36)` for a whole number.
fn base36(n: f64) -> String {
    let mut n = n.abs() as u64;
    if n == 0 {
        return "0".into();
    }
    let digits = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    while n > 0 {
        out.push(digits[(n % 36) as usize]);
        n /= 36;
    }
    out.reverse();
    String::from_utf8(out).unwrap()
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Hud,
    Menu,
}

struct State {
    app: bool,
    menu: Option<WinId>,
    hud: Option<WinId>,
    kinds: HashMap<WinId, Kind>,
    registered: bool,
    handlers_bound: bool,
    hook_listeners: bool,
    hook_started: bool,
    hotkey_down: bool,
    last_toggle_at: f64,
    rebinding: bool,
    adjusting: Option<String>,
    fabric_hud: bool,
    cached_display: Option<Value>,
    cached_display_key: String,
    paused: bool,
    pause_in_flight: bool,
    last_hud_bounds_key: String,
    hud_bounds_in_flight: bool,
    keystrokes_timer: Option<TimerId>,
    bridge_poll_timer: Option<TimerId>,
    held: [bool; 4],
    left_clicks: Vec<f64>,
    right_clicks: Vec<f64>,
    snapshot_mods: Value,
    snapshot_running: bool,
    live: Map<String, Value>,
    last_toast: String,
    running: bool,
    focused: bool,
    focus_timer: Option<TimerId>,
    focus_in_flight: bool,
    related: Vec<f64>,
    related_at: f64,
    settings_cache: Option<(String, Value)>,
    pending_iris: Option<String>,
}

pub struct ModMenu {
    host: Arc<dyn MenuHost>,
    app_data: String,
    st: Mutex<State>,
    me: Weak<ModMenu>,
}

fn initial_live(now: f64) -> Map<String, Value> {
    let mut tip = Map::new();
    for id in TIP_FEATURE_IDS {
        let (x, y) = default_tip(id).unwrap();
        tip.insert(id.into(), json!({ "x": num(x), "y": num(y) }));
    }
    let mut v: Value = serde_json::from_str(r##"{
        "fps": false, "armor": false, "keystrokes": false, "compass": false, "clock": false, "session": false, "coords": false, "ping": false,
        "potions": false, "crosshair": false, "direction": false, "waypoints": false, "death_waypoints": false, "chat_keys": false, "fullbright": false,
        "fullbrightStrength": 10, "slow_swing": false, "viewmodel": false, "slowSwingSpeed": 10, "motionBlur": false, "motionBlurStrength": 5,
        "toggle_sprint": false, "hide_health": false, "hide_hunger": false, "always_day": false, "always_night": false, "crystal": false,
        "inventory_logo": true, "media_player": true, "crystalColor": "#ffffff", "crystalSound": "bubble", "crystalSoundFile": "", "memory": false,
        "sessionStart": 0, "hudProfiles": [{ "id": "main", "name": "Main" }], "activeHudProfileId": "main", "gameFontId": "minecraft",
        "menuKeycode": 54, "armorX": -1, "armorY": -1, "keystrokesX": 24, "keystrokesY": -1, "fpsX": 16, "fpsY": 16, "compassX": -1, "compassY": 8,
        "hudScale": 1, "hudBgOpacity": null, "armorScale": 1, "keystrokesScale": 1, "fpsScale": 1, "compassScale": 1, "coordsScale": 1, "pingScale": 1,
        "potionsScale": 1, "directionScale": 1, "clockScale": 1, "sessionScale": 1, "memoryScale": 1, "armorOpacity": 0.35, "keystrokesOpacity": 0.62,
        "fpsOpacity": 0.9, "compassOpacity": 0.45, "coordsOpacity": 0.72, "pingOpacity": 0.72, "potionsOpacity": 0.72, "directionOpacity": 0.72,
        "clockOpacity": 0.72, "sessionOpacity": 0.72, "memoryOpacity": 0.72, "tipPos": {}, "fpsValue": null, "armorEquipment": null,
        "pingValue": null,
        "crosshairPrefs": { "style": "cross", "color": "accent", "size": 16, "gap": 4, "thickness": 2, "outline": true, "dot": false, "showInF5": true, "dynamic": true }
    }"##)
    .expect("initial live state");
    v["sessionStart"] = num(now);
    v["tipPos"] = Value::Object(tip);
    v.as_object().unwrap().clone()
}

macro_rules! weak {
    ($s:expr) => {
        $s.me.upgrade().expect("mod menu alive")
    };
}

impl ModMenu {
    pub fn new(app_data: &str, host: Arc<dyn MenuHost>) -> Arc<Self> {
        let now = host.now();
        Arc::new_cyclic(|me| Self {
            host,
            app_data: app_data.to_string(),
            me: me.clone(),
            st: Mutex::new(State {
                app: false,
                menu: None,
                hud: None,
                kinds: HashMap::new(),
                registered: false,
                handlers_bound: false,
                hook_listeners: false,
                hook_started: false,
                hotkey_down: false,
                last_toggle_at: 0.0,
                rebinding: false,
                adjusting: None,
                fabric_hud: false,
                cached_display: None,
                cached_display_key: String::new(),
                paused: false,
                pause_in_flight: false,
                last_hud_bounds_key: String::new(),
                hud_bounds_in_flight: false,
                keystrokes_timer: None,
                bridge_poll_timer: None,
                held: [false; 4],
                left_clicks: vec![],
                right_clicks: vec![],
                snapshot_mods: json!([]),
                snapshot_running: false,
                live: initial_live(now),
                last_toast: String::new(),
                running: false,
                focused: false,
                focus_timer: None,
                focus_in_flight: false,
                related: vec![],
                related_at: 0.0,
                settings_cache: None,
                pending_iris: None,
            }),
        })
    }

    fn s(&self) -> std::sync::MutexGuard<'_, State> {
        self.st.lock().unwrap()
    }

    fn lv(&self, k: &str) -> Value {
        self.s().live.get(k).cloned().unwrap_or(Value::Null)
    }

    fn lb(&self, k: &str) -> bool {
        js::truthy(self.s().live.get(k))
    }

    fn lset(&self, k: &str, v: Value) {
        self.s().live.insert(k.to_string(), v);
    }

    fn live_win(&self, w: Option<WinId>) -> Option<WinId> {
        w.filter(|w| !self.host.is_destroyed(*w))
    }

    fn menu(&self) -> Option<WinId> {
        let m = self.s().menu;
        self.live_win(m)
    }

    fn hud(&self) -> Option<WinId> {
        let h = self.s().hud;
        self.live_win(h)
    }

    fn settings_path(&self) -> String {
        js::path_join(&self.app_data, r".xclient\mod-menu.json")
    }

    fn hook_available(&self) -> bool {
        self.host.hook_available()
    }

    pub fn key_label(&self, code: f64) -> String {
        key_label(code, self.hook_available())
    }

    // ------------------------------------------------------------ prefs

    fn apply_crystal_prefs_from(&self, raw: &Value) -> bool {
        if !matches!(raw, Value::Object(_) | Value::Array(_)) {
            return false;
        }
        let mut changed = false;
        if let Some(c @ Value::String(_)) = raw.get("crystalColor") {
            let next = json!(normalize_crystal_color(c));
            if self.lv("crystalColor") != next {
                self.lset("crystalColor", next);
                changed = true;
            }
        }
        if let Some(Value::String(m)) = raw.get("crystalSound") {
            let m = js::trim(m).to_lowercase();
            let next = json!(if m == "vanilla" || m == "custom" || m == "bubble" { m.as_str() } else { "bubble" });
            if self.lv("crystalSound") != next {
                self.lset("crystalSound", next);
                changed = true;
            }
        }
        if let Some(f @ Value::String(_)) = raw.get("crystalSoundFile")
            && &self.lv("crystalSoundFile") != f
        {
            self.lset("crystalSoundFile", f.clone());
            changed = true;
        }
        changed
    }

    fn read_settings_cached(&self) -> Result<Value, String> {
        let file = self.settings_path();
        let meta = std::fs::metadata(&file).map_err(|e| e.to_string())?;
        let mtime = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
        let key = format!("{mtime}:{}", meta.len());
        if let Some((k, v)) = &self.s().settings_cache
            && *k == key
        {
            return Ok(v.clone());
        }
        let text = std::fs::read_to_string(&file).map_err(|e| e.to_string())?;
        let raw: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        self.s().settings_cache = Some((key, raw.clone()));
        Ok(raw)
    }

    fn apply_layout(&self, raw: &Value, with_bg: bool) {
        for k in ["armorX", "armorY", "keystrokesX", "keystrokesY", "fpsX", "fpsY", "compassX", "compassY"] {
            if is_num(raw.get(k)) {
                self.lset(k, raw[k].clone());
            }
        }
        if is_num(raw.get("hudScale")) {
            self.lset("hudScale", num(clamp_scale(raw.get("hudScale"))));
        }
        if with_bg && is_num(raw.get("hudBgOpacity")) {
            self.lset("hudBgOpacity", num(clamp_opacity(raw.get("hudBgOpacity"), DEFAULT_TIP_OPACITY)));
        }
        for id in SCALE_OPACITY_IDS {
            let sk = format!("{id}Scale");
            let ok = format!("{id}Opacity");
            if is_num(raw.get(&sk)) {
                self.lset(&sk, num(clamp_scale(raw.get(&sk))));
            }
            if is_num(raw.get(&ok)) {
                self.lset(&ok, num(clamp_opacity(raw.get(&ok), default_opacity_for(id))));
            }
        }
        if let Some(tp) = raw.get("tipPos").filter(|t| is_object(Some(t))) {
            for id in TIP_FEATURE_IDS {
                if let Some(p) = tp.get(id).filter(|p| js::truthy(Some(p)))
                    && is_num(p.get("x"))
                    && is_num(p.get("y"))
                {
                    self.s().live["tipPos"][id] = json!({ "x": num(js::round(f(p.get("x")))), "y": num(js::round(f(p.get("y")))) });
                }
            }
        }
    }

    pub fn load_live_prefs(&self) {
        let file = self.settings_path();
        if !std::path::Path::new(&file).exists() {
            return;
        }
        let Ok(text) = std::fs::read_to_string(&file) else { return };
        let Ok(mut raw) = serde_json::from_str::<Value>(&text) else { return };
        if raw.is_null() {
            return;
        }
        // One time: older builds turned chat key sounds and the crystal cage on for everyone.
        if raw.get("vanillaDefaults") != Some(&json!(1)) {
            if let Value::Object(m) = &mut raw {
                m.insert("chat_keys".into(), json!(false));
                m.insert("crystal".into(), json!(false));
                m.insert("vanillaDefaults".into(), json!(1));
            }
            let _ = std::fs::write(&file, js::stringify(&raw, 2));
        }
        for key in BOOLEAN_LIVE_KEYS {
            if let Some(b @ Value::Bool(_)) = raw.get(key) {
                self.lset(key, b.clone());
            }
        }
        if is_num(raw.get("menuKeycode")) && f(raw.get("menuKeycode")) > 0.0 {
            self.lset("menuKeycode", raw["menuKeycode"].clone());
        }
        self.apply_layout(&raw, true);
        // Legacy single coords coordsX/Y if present
        if is_num(raw.get("coordsX")) && is_num(raw.get("coordsY")) {
            self.s().live["tipPos"]["coords"] = json!({ "x": num(js::round(f(raw.get("coordsX")))), "y": num(js::round(f(raw.get("coordsY")))) });
        }
        if is_object(raw.get("crosshairPrefs")) {
            self.lset("crosshairPrefs", normalize_crosshair_prefs(&raw["crosshairPrefs"]));
        } else if is_object(raw.get("crosshair")) {
            self.lset("crosshairPrefs", normalize_crosshair_prefs(&raw["crosshair"]));
        }
        if let Some(Value::Array(ps)) = raw.get("hudProfiles")
            && !ps.is_empty()
        {
            let mut profiles: Vec<Value> = ps
                .iter()
                .filter(|p| js::truthy(Some(p)) && p.get("id").is_some_and(Value::is_string) && p.get("name").is_some_and(Value::is_string))
                .map(|p| {
                    let toggles = p.get("toggles").filter(|t| js::truthy(Some(t)) && is_object(Some(t))).cloned().unwrap_or(Value::Null);
                    json!({ "id": p["id"], "name": js::utf16_prefix(p["name"].as_str().unwrap(), 32), "toggles": toggles })
                })
                .collect();
            if profiles.is_empty() {
                profiles = vec![json!({ "id": "main", "name": "Main" })];
            }
            self.lset("hudProfiles", json!(profiles));
        }
        if let Some(v @ Value::String(_)) = raw.get("activeHudProfileId") {
            self.lset("activeHudProfileId", v.clone());
        }
        if let Some(v @ Value::String(_)) = raw.get("gameFontId") {
            self.lset("gameFontId", v.clone());
        }
        if let Some(v @ Value::Bool(_)) = raw.get("motionBlur") {
            self.lset("motionBlur", v.clone());
        }
        for (k, lo, hi) in [("motionBlurStrength", 1.0, 10.0), ("slowSwingSpeed", 1.0, 20.0), ("fullbrightStrength", 1.0, 20.0)] {
            if is_num(raw.get(k)) {
                self.lset(k, num(clamp(js::round(f(raw.get(k))), lo, hi)));
            }
        }
        self.apply_crystal_prefs_from(&raw);
    }

    fn merge_layout_from_disk(&self, from: Option<&Value>) {
        let raw = match from {
            Some(r) if js::truthy(Some(r)) => r.clone(),
            _ => match self.read_settings_cached() {
                Ok(r) => r,
                Err(_) => return,
            },
        };
        if !is_object(Some(&raw)) {
            return;
        }
        self.apply_layout(&raw, false);
    }

    /// While Minecraft runs, Fabric owns toggles and crosshairPrefs writes: pull them in.
    fn merge_toggles_from_disk(&self, from: Option<&Value>) -> bool {
        let raw = match from {
            Some(r) if js::truthy(Some(r)) => r.clone(),
            _ => match self.read_settings_cached() {
                Ok(r) => r,
                Err(_) => return false,
            },
        };
        if !is_object(Some(&raw)) {
            return false;
        }
        let mut changed = false;
        for key in BOOLEAN_LIVE_KEYS {
            if let Some(b @ Value::Bool(_)) = raw.get(key)
                && &self.lv(key) != b
            {
                self.lset(key, b.clone());
                changed = true;
            }
        }
        for (k, lo, hi) in [("motionBlurStrength", 1.0, 10.0), ("slowSwingSpeed", 1.0, 20.0), ("fullbrightStrength", 1.0, 20.0)] {
            if is_num(raw.get(k)) {
                let next = clamp(js::round(f(raw.get(k))), lo, hi);
                if f(Some(&self.lv(k))) != next {
                    self.lset(k, num(next));
                    changed = true;
                }
            }
        }
        if is_object(raw.get("crosshairPrefs")) {
            let next = normalize_crosshair_prefs(&raw["crosshairPrefs"]);
            if js::stringify(&next, 0) != js::stringify(&self.lv("crosshairPrefs"), 0) {
                self.lset("crosshairPrefs", next);
                changed = true;
            }
        }
        // Don't clobber an in-progress rebind (or a key we just wrote).
        let rebinding = self.s().rebinding;
        if !rebinding && is_num(raw.get("menuKeycode")) && f(raw.get("menuKeycode")) > 0.0 && f(Some(&self.lv("menuKeycode"))) != f(raw.get("menuKeycode")) {
            self.lset("menuKeycode", raw["menuKeycode"].clone());
            changed = true;
        }
        if self.apply_crystal_prefs_from(&raw) {
            changed = true;
        }
        changed
    }

    pub fn save_live_prefs(&self, extra: Value) {
        let file = self.settings_path();
        if std::fs::create_dir_all(js::dirname(&file)).is_err() {
            return;
        }
        let mut existing = json!({});
        if std::path::Path::new(&file).exists()
            && let Ok(text) = std::fs::read_to_string(&file)
            && let Ok(parsed) = serde_json::from_str::<Value>(&text)
            && is_object(Some(&parsed))
        {
            existing = parsed;
        }
        self.apply_crystal_prefs_from(&existing);
        // While Fabric owns Adjust / the in-game menu, pull its latest disk writes first.
        if self.s().adjusting.is_some() {
            self.merge_layout_from_disk(None);
        }
        let running = self.s().running;
        if running && !js::truthy(extra.get("__electronOwned")) {
            self.merge_toggles_from_disk(Some(&existing));
            self.merge_layout_from_disk(Some(&existing));
        } else if running && is_num(existing.get("hudScale")) {
            self.lset("hudScale", num(clamp_scale(existing.get("hudScale"))));
        }
        if is_num(extra.get("hudScale")) {
            self.lset("hudScale", num(clamp_scale(extra.get("hudScale"))));
        }
        let mut owned = spread(Some(&extra));
        owned.shift_remove("__electronOwned");
        owned.shift_remove("hudScale");
        let l = self.s().live.clone();
        let g = |k: &str| l.get(k).cloned().unwrap_or(Value::Null);
        let b = |k: &str| json!(js::truthy(l.get(k)));
        let or_n = |k: &str, d: f64| {
            let n = js::to_number(l.get(k));
            if n == 0.0 || n.is_nan() { d } else { n }
        };
        let or_s = |k: &str, d: &str| if js::truthy(l.get(k)) { g(k) } else { json!(d) };
        let mut data = spread(Some(&existing));
        let mut put = |k: &str, v: Value| {
            data.insert(k.to_string(), v);
        };
        for k in ["fps", "armor", "keystrokes", "compass", "clock", "session", "coords", "ping", "potions", "crosshair", "direction", "waypoints", "death_waypoints", "chat_keys"] {
            put(k, g(k));
        }
        put("fullbright", b("fullbright"));
        put("fullbrightStrength", num(clamp(js::round(or_n("fullbrightStrength", 10.0)), 1.0, 20.0)));
        put("slow_swing", b("slow_swing"));
        put("viewmodel", b("viewmodel"));
        put("slowSwingSpeed", num(clamp(js::round(or_n("slowSwingSpeed", 10.0)), 1.0, 20.0)));
        put("motionBlur", b("motionBlur"));
        put("motionBlurStrength", num(clamp(js::round(or_n("motionBlurStrength", 5.0)), 1.0, 10.0)));
        for k in ["toggle_sprint", "hide_health", "hide_hunger", "always_day", "always_night", "crystal", "memory"] {
            put(k, b(k));
        }
        put("inventory_logo", json!(l.get("inventory_logo") != Some(&json!(false))));
        put("media_player", json!(l.get("media_player") != Some(&json!(false))));
        put("crystalColor", or_s("crystalColor", "#ffffff"));
        put("crystalSound", or_s("crystalSound", "bubble"));
        put("crystalSoundFile", or_s("crystalSoundFile", ""));
        for k in ["hudProfiles", "activeHudProfileId", "gameFontId", "menuKeycode", "armorX", "armorY", "keystrokesX", "keystrokesY", "fpsX", "fpsY", "compassX", "compassY", "hudScale"] {
            put(k, g(k));
        }
        // Keep positions of tips only the in-game mod knows about (reach, combo, …).
        let mut tips = if is_object(existing.get("tipPos")) { spread(existing.get("tipPos")) } else { Map::new() };
        for (k, v) in spread(l.get("tipPos")) {
            tips.insert(k, v);
        }
        put("tipPos", Value::Object(tips));
        put("crosshairPrefs", g("crosshairPrefs"));
        let adjusting = self.s().adjusting.clone();
        put("adjusting", json!(adjusting.is_some()));
        put("adjustTarget", adjusting.map_or(Value::Null, Value::String));
        for (k, v) in owned {
            put(&k, v);
        }
        if is_num(l.get("hudBgOpacity")) {
            put("hudBgOpacity", g("hudBgOpacity"));
        }
        for id in SCALE_OPACITY_IDS {
            put(&format!("{id}Scale"), g(&format!("{id}Scale")));
            put(&format!("{id}Opacity"), g(&format!("{id}Opacity")));
        }
        if std::fs::write(&file, js::stringify(&Value::Object(data), 2)).is_err() {
            return;
        }
        if self.s().app {
            self.host.write_session_bridge(&g("sessionStart"));
        }
    }

    fn refresh_overlay_locks(&self) {
        if !self.s().app {
            return;
        }
        self.host.sync_overlay_locks(self.lb("armor"), self.lb("fps"));
    }

    fn bridge_fps(v: &Value) -> Option<f64> {
        (js::truthy(Some(v)) && !js::truthy(v.get("stale")) && js::truthy(v.get("data")) && is_num(v["data"].get("fps"))).then(|| f(v["data"].get("fps")))
    }

    fn poll_hud_bridges(&self) {
        let (app, running, focused) = {
            let s = self.s();
            (s.app, s.running, s.focused)
        };
        if !app || !running {
            return;
        }
        let mut changed = false;
        if self.lb("armor") {
            let armor = self.host.read_armor_bridge();
            if js::truthy(Some(&armor)) && !js::truthy(armor.get("stale")) && js::truthy(armor.get("data")) {
                let d = &armor["data"];
                let or_null = |k: &str| d.get(k).cloned().unwrap_or(Value::Null);
                let updated = if js::truthy(d.get("updatedAt")) { d["updatedAt"].clone() } else { num(self.host.now()) };
                let next = json!({ "helmet": or_null("helmet"), "chestplate": or_null("chestplate"), "leggings": or_null("leggings"), "boots": or_null("boots"), "updatedAt": updated });
                if js::stringify(&self.lv("armorEquipment"), 0) != js::stringify(&next, 0) {
                    self.lset("armorEquipment", next);
                    changed = true;
                }
            } else if js::truthy(Some(&armor)) && js::truthy(armor.get("stale")) && js::truthy(Some(&self.lv("armorEquipment"))) && f(armor.get("age")) > 8000.0 {
                // Keep last known equipment briefly; clear if stale too long
                self.lset("armorEquipment", json!({ "helmet": null, "chestplate": null, "leggings": null, "boots": null, "updatedAt": num(self.host.now()), "stale": true }));
                changed = true;
            }
        }
        if self.lb("fps") && focused {
            let b = self.host.read_fps_bridge();
            if let Some(fps) = Self::bridge_fps(&b) {
                let next = num(js::max(0.0, js::round(fps)));
                if self.lv("fpsValue") != next {
                    self.lset("fpsValue", next);
                    changed = true;
                }
            }
        }
        if changed {
            self.push_overlay_hud_state();
        }
    }

    fn poll_fabric_live_prefs(&self) {
        if !self.s().running {
            return;
        }
        let changed = self.merge_toggles_from_disk(None);
        self.merge_layout_from_disk(None);
        if changed {
            self.sync_hud_visibility();
            self.push_overlay_hud_state();
            self.push_menu_state();
            self.push_live_hud_state();
        }
    }

    fn sync_bridge_poll_timer(&self) {
        let (need, timer) = {
            let s = self.s();
            (s.running, s.bridge_poll_timer)
        };
        if need && timer.is_none() {
            let me = self.me.clone();
            let id = self.host.set_timer(
                300,
                true,
                Arc::new(move || {
                    if let Some(me) = me.upgrade() {
                        me.poll_hud_bridges();
                        me.poll_fabric_adjust_flag();
                        me.poll_fabric_live_prefs();
                    }
                }),
            );
            self.s().bridge_poll_timer = Some(id);
            self.poll_hud_bridges();
            self.poll_fabric_adjust_flag();
            self.poll_fabric_live_prefs();
        } else if !need && let Some(t) = timer {
            self.host.clear_timer(t);
            self.s().bridge_poll_timer = None;
        } else if need {
            self.poll_fabric_adjust_flag();
            self.poll_fabric_live_prefs();
        }
    }

    fn main_windows(&self) -> Vec<WinId> {
        let (menu, hud) = {
            let s = self.s();
            (s.menu, s.hud)
        };
        self.host.main_windows().into_iter().filter(|w| Some(*w) != menu && Some(*w) != hud && !self.host.is_destroyed(*w)).collect()
    }

    async fn ask_renderer(&self, channel: &str, payload: Value) -> Value {
        let wins = self.main_windows();
        let Some(w) = wins.first() else { return json!({ "ok": false, "message": "Launcher UI not ready" }) };
        match self.host.ask_renderer(*w, channel, payload).await {
            Some(r) if js::truthy(Some(&r)) => r,
            Some(_) => json!({ "ok": true }),
            None => json!({ "ok": false, "message": "Timed out" }),
        }
    }

    fn any_overlay_on(&self) -> bool {
        OVERLAY_FEATURE_IDS.iter().any(|id| self.lb(id))
    }

    fn prune(list: &mut Vec<f64>, now: f64) -> usize {
        let cutoff = now - 1000.0;
        while list.first().is_some_and(|t| *t < cutoff) {
            list.remove(0);
        }
        list.len()
    }

    fn keystrokes_snapshot(&self) -> (Value, usize, usize) {
        let now = self.host.now();
        let active = self.lb("keystrokes") && {
            let s = self.s();
            s.running && s.focused
        };
        if !active {
            return (json!({ "w": false, "a": false, "s": false, "d": false }), 0, 0);
        }
        let mut s = self.s();
        let h = s.held;
        let l = Self::prune(&mut s.left_clicks, now);
        let r = Self::prune(&mut s.right_clicks, now);
        (json!({ "w": h[0], "a": h[1], "s": h[2], "d": h[3] }), l, r)
    }

    fn reset_keystroke_input(&self) {
        let mut s = self.s();
        s.held = [false; 4];
        s.left_clicks.clear();
        s.right_clicks.clear();
    }

    fn sync_keystrokes_timer(&self) {
        let need = self.lb("keystrokes") && self.s().running;
        let timer = self.s().keystrokes_timer;
        if need && timer.is_none() {
            let me = self.me.clone();
            let id = self.host.set_timer(
                100,
                true,
                Arc::new(move || {
                    if let Some(me) = me.upgrade() {
                        // Skip while the HUD is hidden.
                        if me.lb("keystrokes") && me.hud().is_some_and(|h| me.host.is_visible(h)) {
                            me.push_overlay_hud_state();
                        }
                    }
                }),
            );
            self.s().keystrokes_timer = Some(id);
        } else if !need && let Some(t) = timer {
            self.host.clear_timer(t);
            self.s().keystrokes_timer = None;
        }
    }

    /// Fabric owns ping now; only clears an old value.
    fn poll_ping_latency(&self) {
        if !self.lv("pingValue").is_null() {
            self.lset("pingValue", Value::Null);
            self.push_overlay_hud_state();
        }
    }

    fn sync_ping_timer(&self) {
        if !self.lv("pingValue").is_null() {
            self.lset("pingValue", Value::Null);
        }
    }

    pub fn set_launch_context(&self, opts: &Value) {
        let s = |k: &str| opts.get(k).filter(|v| js::truthy(Some(v))).map_or(String::new(), js::to_string);
        let (mc, loader) = (s("mcVersion"), s("loader"));
        let fabric = match opts.get("fabricHud") {
            Some(Value::Bool(b)) => *b,
            _ => self.host.fabric_hud_supported(&mc, &loader),
        };
        self.s().fabric_hud = fabric;
        if self.s().registered {
            self.sync_uiohook_for_loader();
        }
        self.sync_hud_visibility();
        self.push_overlay_hud_state();
    }

    pub fn set_connected_server(&self, address: &Value) {
        match self.host.normalize_address(address) {
            Ok(ip) => {
                if self.s().app && js::truthy(Some(&ip)) {
                    self.host.save_last_server(&js::to_string(&ip));
                }
            }
            Err(_) => {}
        }
        if self.lb("ping") && self.s().running {
            self.poll_ping_latency();
        }
    }

    pub fn apply_crosshair_prefs(&self, patch: &Value) -> Value {
        let mut merged = spread(Some(&self.lv("crosshairPrefs")));
        if js::truthy(Some(patch)) {
            for (k, v) in spread(Some(patch)) {
                merged.insert(k, v);
            }
        }
        self.lset("crosshairPrefs", normalize_crosshair_prefs(&Value::Object(merged)));
        self.save_live_prefs(json!({ "__electronOwned": true, "crosshair": self.lv("crosshair"), "crosshairPrefs": self.lv("crosshairPrefs") }));
        self.push_overlay_hud_state();
        self.lv("crosshairPrefs")
    }

    fn tip_pos_payload(&self, out: &mut Map<String, Value>) {
        let tp = self.lv("tipPos");
        for id in TIP_FEATURE_IDS {
            let p = tp.get(id).filter(|p| js::truthy(Some(p))).cloned().unwrap_or_else(|| {
                let (x, y) = default_tip(id).unwrap_or((16.0, 16.0));
                json!({ "x": num(x), "y": num(y) })
            });
            out.insert(format!("{id}X"), p.get("x").cloned().unwrap_or(Value::Null));
            out.insert(format!("{id}Y"), p.get("y").cloned().unwrap_or(Value::Null));
        }
    }

    fn game_running_any(&self) -> bool {
        let s = self.s();
        s.running || s.snapshot_running
    }

    fn live_hud_payload(&self) -> Value {
        let mut m = Map::new();
        for k in ["fps", "armor", "keystrokes", "compass", "clock", "session", "coords", "ping", "potions", "crosshair", "direction", "waypoints", "sessionStart"] {
            m.insert(k.into(), self.lv(k));
        }
        m.insert("gameRunning".into(), json!(self.game_running_any()));
        Value::Object(m)
    }

    fn overlay_hud_payload(&self) -> Value {
        let (keys, lcps, rcps) = self.keystrokes_snapshot();
        let empty_armor = json!({ "helmet": null, "chestplate": null, "leggings": null, "boots": null });
        let (fabric, adjusting, focused) = {
            let s = self.s();
            (s.fabric_hud, s.adjusting.clone(), s.focused)
        };
        let on = |id: &str| json!(!fabric && self.lb(id));
        let military = self.host.load_appearance().map(|a| js::truthy(a.get("militaryTime"))).unwrap_or(false);
        let mut m = Map::new();
        m.insert("overlayMode".into(), json!(if fabric { "fabric" } else { "electron" }));
        for k in ["fps", "armor", "keystrokes", "clock", "session"] {
            m.insert(k.into(), on(k));
        }
        m.insert("sessionStart".into(), self.lv("sessionStart"));
        for k in ["coords", "ping", "potions", "direction", "compass", "crosshair"] {
            m.insert(k.into(), on(k));
        }
        m.insert("crosshairPrefs".into(), self.lv("crosshairPrefs"));
        m.insert("pingValue".into(), if fabric { Value::Null } else { self.lv("pingValue") });
        for k in ["armorX", "armorY", "keystrokesX", "keystrokesY", "fpsX", "fpsY", "compassX", "compassY"] {
            m.insert(k.into(), self.lv(k));
        }
        self.tip_pos_payload(&mut m);
        for k in ["hudScale", "armorScale", "keystrokesScale", "fpsScale", "compassScale", "armorOpacity", "keystrokesOpacity", "fpsOpacity", "compassOpacity"] {
            m.insert(k.into(), self.lv(k));
        }
        m.insert("adjusting".into(), json!(!fabric && adjusting.is_some()));
        m.insert("adjustTarget".into(), if fabric { Value::Null } else { adjusting.map_or(Value::Null, Value::String) });
        m.insert("fpsValue".into(), if fabric { Value::Null } else { self.lv("fpsValue") });
        let eq = self.lv("armorEquipment");
        m.insert("armorEquipment".into(), if fabric || !js::truthy(Some(&eq)) { empty_armor } else { eq });
        m.insert("keys".into(), keys);
        m.insert("lcps".into(), json!(lcps));
        m.insert("rcps".into(), json!(rcps));
        m.insert("militaryTime".into(), json!(military));
        m.insert("gameFocused".into(), json!(focused));
        m.insert("gameRunning".into(), json!(self.game_running_any()));
        Value::Object(m)
    }

    fn push_live_hud_state(&self) {
        let payload = self.live_hud_payload();
        for w in self.main_windows() {
            self.host.send(w, "live-hud-state", payload.clone());
        }
    }

    fn push_overlay_hud_state(&self) {
        if let Some(h) = self.hud() {
            let p = self.overlay_hud_payload();
            self.host.send(h, "mod-menu-hud", p);
        }
    }

    fn quick_addons() -> Vec<Value> {
        static SHOW: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^Show\s+", true));
        static HUD: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\s+HUD$", true));
        FEATURES
            .iter()
            .filter(|f| {
                let id = f["id"].as_str().unwrap_or("");
                OVERLAY_FEATURE_IDS.contains(&id) || id == "clock" || id == "session"
            })
            .map(|f| {
                let id = f["id"].as_str().unwrap_or("");
                let title = f["title"].as_str().unwrap_or("");
                let title = HUD.replace(&SHOW.replace(title, ""), "").into_owned();
                json!({ "id": format!("live:{id}"), "live": true, "liveId": id, "title": title, "description": "Works instantly." })
            })
            .collect()
    }

    fn font_menu_state(&self) -> Value {
        match self.host.font_state() {
            Ok(st) => {
                if js::truthy(st.get("id")) {
                    self.lset("gameFontId", st["id"].clone());
                }
                st
            }
            Err(_) => {
                let id = self.lv("gameFontId");
                json!({ "id": if js::truthy(Some(&id)) { id } else { json!("minecraft") }, "fonts": [] })
            }
        }
    }

    fn push_menu_state(&self) {
        let Some(menu) = self.menu() else { return };
        let mods = {
            let s = self.s();
            if s.snapshot_mods.is_array() { s.snapshot_mods.clone() } else { json!([]) }
        };
        let addons: Vec<Value> = Self::quick_addons()
            .into_iter()
            .map(|mut a| {
                let on = self.lb(a["liveId"].as_str().unwrap_or(""));
                a["installed"] = json!(on);
                a["enabled"] = json!(on);
                a
            })
            .collect();
        let live: Vec<Value> = FEATURES
            .iter()
            .map(|f| {
                let id = f["id"].as_str().unwrap_or("");
                let mut f = f.clone();
                f["enabled"] = json!(self.lb(id));
                f["overlay"] = json!(OVERLAY_FEATURE_IDS.contains(&id));
                f["adjustable"] = json!(ADJUSTABLE_IDS.contains(&id));
                f
            })
            .collect();
        let fonts = self.font_menu_state();
        let code = f(Some(&self.lv("menuKeycode")));
        let (toast, rebinding, adjusting) = {
            let s = self.s();
            (s.last_toast.clone(), s.rebinding, s.adjusting.clone())
        };
        let payload = json!({
            "mods": mods,
            "live": live,
            "addons": addons,
            "fonts": fonts,
            "hudProfiles": self.lv("hudProfiles"),
            "activeHudProfileId": self.lv("activeHudProfileId"),
            "gameRunning": self.game_running_any(),
            "toast": toast,
            "hudScale": self.lv("hudScale"),
            "menuKey": { "keycode": self.lv("menuKeycode"), "label": self.key_label(code), "rebinding": rebinding },
            "adjustingArmor": adjusting.is_some(),
            "adjustingTarget": adjusting.map_or(Value::Null, Value::String),
        });
        self.host.send(menu, "mod-menu-state", payload);
    }

    fn snapshot_toggles(&self) -> Value {
        let mut m = Map::new();
        for k in BOOLEAN_LIVE_KEYS {
            m.insert(k.into(), json!(self.lb(k)));
        }
        Value::Object(m)
    }

    fn apply_toggle_snapshot(&self, toggles: &Value) {
        if !is_object(Some(toggles)) {
            return;
        }
        for k in BOOLEAN_LIVE_KEYS {
            if let Some(b @ Value::Bool(_)) = toggles.get(k) {
                self.lset(k, b.clone());
            }
        }
    }

    // ------------------------------------------------------------ windows

    fn apply_chrome(&self, w: Option<WinId>) {
        let Some(w) = self.live_win(w) else { return };
        self.host.set_menu_bar_visibility(w, false);
        self.host.remove_menu(w);
        self.host.set_auto_hide_menu_bar(w, true);
    }

    /// Keep overlays above borderless-fullscreen Minecraft when the OS allows it.
    pub fn assert_overlay_topmost(&self, w: Option<WinId>) {
        let Some(w) = self.live_win(w) else { return };
        self.host.set_always_on_top(w, "screen-saver", None);
        self.host.set_visible_on_all_workspaces(w);
        self.host.set_always_on_top(w, "screen-saver", Some(1));
    }

    fn primary_display_bounds(&self) -> Value {
        match self.host.primary_display() {
            Ok(b) => b,
            Err(_) => json!({ "x": 0, "y": 0, "width": 1920, "height": 1080 }),
        }
    }

    fn rounded(b: &Value) -> Value {
        json!({ "x": num(js::round(f(b.get("x")))), "y": num(js::round(f(b.get("y")))), "width": num(js::round(f(b.get("width")))), "height": num(js::round(f(b.get("height")))) })
    }

    fn key_of(b: &Value) -> String {
        ["x", "y", "width", "height"].iter().map(|k| js::to_string(b.get(*k).unwrap_or(&Value::Null))).collect::<Vec<_>>().join(",")
    }

    fn remember_game_display(&self, bounds: &Value) {
        if !js::truthy(Some(bounds)) {
            return;
        }
        let next = Self::rounded(bounds);
        let key = Self::key_of(&next);
        let mut s = self.s();
        if key == s.cached_display_key {
            return;
        }
        s.cached_display = Some(next);
        s.cached_display_key = key;
    }

    fn apply_hud_window_bounds(&self, w: Option<WinId>, bounds: &Value) {
        let Some(w) = self.live_win(w) else { return };
        if !js::truthy(Some(bounds)) {
            return;
        }
        let next = Self::rounded(bounds);
        let key = Self::key_of(&next);
        if key == self.s().last_hud_bounds_key {
            return;
        }
        let cur = self.host.get_bounds(w);
        if ["x", "y", "width", "height"].iter().all(|k| cur.get(*k) == next.get(*k)) {
            self.s().last_hud_bounds_key = key;
            return;
        }
        self.host.set_bounds(w, next);
        self.s().last_hud_bounds_key = key;
    }

    /// The display that hosts the Minecraft window; never follows the cursor.
    pub async fn resolve_game_display_bounds(&self) -> Value {
        let mut candidates: Vec<f64> = vec![];
        if let Some(root) = self.host.game_pid() {
            candidates.push(root);
        }
        let related = self.s().related.clone();
        for p in related {
            if p != 0.0 && !candidates.contains(&p) {
                candidates.push(p);
            }
        }
        for pid in candidates {
            let r = self.host.main_window_bounds(pid).await;
            tick().await;
            let Ok(rect) = r else { continue };
            if !js::truthy(Some(&rect)) || !(f(rect.get("width")) > 32.0 && f(rect.get("height")) > 32.0) {
                continue;
            }
            let cx = js::round(f(rect.get("x")) + f(rect.get("width")) / 2.0);
            let cy = js::round(f(rect.get("y")) + f(rect.get("height")) / 2.0);
            let Ok(display) = self.host.display_nearest(cx, cy) else { continue };
            if let Some(b) = display.get("bounds").filter(|b| js::truthy(Some(b))) {
                self.remember_game_display(b);
                return b.clone();
            }
        }
        if let Some(c) = self.s().cached_display.clone() {
            return c;
        }
        self.primary_display_bounds()
    }

    async fn sync_hud_window_bounds(&self) {
        if self.hud().is_none() || self.s().hud_bounds_in_flight {
            return;
        }
        self.s().hud_bounds_in_flight = true;
        let bounds = self.resolve_game_display_bounds().await;
        tick().await;
        let h = self.s().hud;
        self.apply_hud_window_bounds(h, &bounds);
        self.s().hud_bounds_in_flight = false;
    }

    fn on_window_closed(&self, w: WinId) {
        let kind = self.s().kinds.get(&w).copied();
        let mut s = self.s();
        match kind {
            Some(Kind::Hud) => {
                s.hud = None;
                s.last_hud_bounds_key.clear();
            }
            Some(Kind::Menu) => s.menu = None,
            None => {}
        }
    }

    /// A window the user or the OS closed.
    pub fn on_closed(&self, w: WinId) {
        self.on_window_closed(w);
    }

    fn ensure_hud_window(&self) -> WinId {
        if let Some(h) = self.hud() {
            return h;
        }
        // Pin to last known game display (or primary), never the cursor monitor.
        let cached = self.s().cached_display.clone();
        let bounds = cached.unwrap_or_else(|| self.primary_display_bounds());
        let w = self.host.create_window("hud", Some(&bounds));
        {
            let mut s = self.s();
            s.hud = Some(w);
            s.kinds.insert(w, Kind::Hud);
            s.last_hud_bounds_key = Self::key_of(&bounds);
        }
        self.apply_chrome(Some(w));
        self.assert_overlay_topmost(Some(w));
        self.host.set_ignore_mouse(w, true, true);
        self.host.set_menu_bar_visibility(w, false);
        self.host.load_file(w, "hud.html");
        w
    }

    fn set_hud_click_through(&self, click_through: bool) {
        let Some(h) = self.hud() else { return };
        if click_through {
            self.host.set_ignore_mouse(h, true, true);
            self.host.set_focusable(h, false);
        } else {
            self.host.set_ignore_mouse(h, false, false);
            self.host.set_focusable(h, true);
        }
    }

    fn should_show_game_overlay(&self) -> bool {
        let s = self.s();
        if s.fabric_hud {
            return false;
        }
        let (r, fo) = (s.running, s.focused);
        drop(s);
        r && fo && self.any_overlay_on()
    }

    fn sync_hud_visibility(&self) {
        if !self.s().app {
            return;
        }
        if self.should_show_game_overlay() {
            let w = self.ensure_hud_window();
            self.apply_chrome(Some(w));
            self.assert_overlay_topmost(Some(w));
            let (fabric, adjusting) = {
                let s = self.s();
                (s.fabric_hud, s.adjusting.is_some())
            };
            self.set_hud_click_through(fabric || !adjusting);
            let me = weak!(self);
            spawn_eager(async move { me.sync_hud_window_bounds().await });
            if !self.host.is_visible(w) {
                self.host.show_inactive(w);
            }
            self.push_overlay_hud_state();
        } else if let Some(h) = self.hud() {
            self.host.hide(h);
        }
    }

    fn ensure_menu_window(&self) -> WinId {
        if let Some(m) = self.menu() {
            return m;
        }
        let w = self.host.create_window("menu", None);
        {
            let mut s = self.s();
            s.menu = Some(w);
            s.kinds.insert(w, Kind::Menu);
        }
        self.apply_chrome(Some(w));
        self.assert_overlay_topmost(Some(w));
        self.host.set_menu_bar_visibility(w, false);
        self.host.load_file(w, "mod-menu.html");
        w
    }

    fn center_menu_on_bounds(&self, w: WinId, display: &Value) {
        if self.host.is_destroyed(w) || !js::truthy(Some(display)) {
            return;
        }
        // Prefer workArea when we can resolve the display; else use raw bounds.
        let mut wa = display.clone();
        let x = js::round(f(display.get("x")) + f(display.get("width")) / 2.0);
        let y = js::round(f(display.get("y")) + f(display.get("height")) / 2.0);
        if let Ok(d) = self.host.display_nearest(x, y)
            && let Some(area) = d.get("workArea").filter(|a| js::truthy(Some(a)))
        {
            wa = area.clone();
        }
        let x = js::round(f(wa.get("x")) + (f(wa.get("width")) - MENU_WIDTH) / 2.0);
        let y = js::round(f(wa.get("y")) + (f(wa.get("height")) - MENU_HEIGHT) / 2.0);
        self.host.set_bounds(w, json!({ "x": num(x), "y": num(y), "width": MENU_WIDTH as i64, "height": MENU_HEIGHT as i64 }));
    }

    fn center_menu_on_display(&self, w: WinId) {
        let cached = self.s().cached_display.clone();
        let b = cached.unwrap_or_else(|| self.primary_display_bounds());
        self.center_menu_on_bounds(w, &b);
    }

    async fn center_menu_on_game_display(&self, w: WinId) {
        if self.host.is_destroyed(w) {
            return;
        }
        let bounds = self.resolve_game_display_bounds().await;
        tick().await;
        self.center_menu_on_bounds(w, &bounds);
    }

    fn is_menu_focused(&self) -> bool {
        let Some(m) = self.menu() else { return false };
        if !self.host.is_visible(m) {
            return false;
        }
        self.host.is_focused(m) || self.host.focused_window() == Some(m)
    }

    /// True when the launcher itself (not Minecraft or an overlay) has keyboard focus.
    fn is_launcher_chrome_focused(&self) -> bool {
        let Some(fw) = self.host.focused_window() else { return false };
        if self.host.is_destroyed(fw) {
            return false;
        }
        let (menu, hud) = {
            let s = self.s();
            (s.menu, s.hud)
        };
        if menu == Some(fw) || hud == Some(fw) {
            return false;
        }
        self.host.is_visible(fw)
    }

    fn should_keep_menu_open(&self) -> bool {
        let (running, focused, adjusting) = {
            let s = self.s();
            (s.running, s.focused, s.adjusting.is_some())
        };
        running && (focused || self.is_menu_focused() || adjusting)
    }

    async fn refresh_game_focus(&self) -> bool {
        if !self.s().running {
            let mut s = self.s();
            s.focused = false;
            s.related.clear();
            return false;
        }
        let Some(root) = self.host.game_pid() else {
            let mut s = self.s();
            s.focused = false;
            s.related.clear();
            return false;
        };
        let now = self.host.now();
        let stale = {
            let s = self.s();
            now - s.related_at > RELATED_PIDS_TTL_MS || s.related.is_empty()
        };
        if stale {
            let r = self.host.query_game_focus(root).await;
            tick().await;
            match r {
                Ok(result) => {
                    let related: Vec<f64> = result.get("relatedPids").and_then(Value::as_array).filter(|a| !a.is_empty()).map_or_else(|| vec![root], |a| a.iter().map(|v| f(Some(v))).collect());
                    let mut s = self.s();
                    s.related = related;
                    s.related_at = now;
                    s.focused = js::truthy(result.get("gameFocused"));
                }
                Err(_) => self.s().focused = false,
            }
        } else {
            let r = self.host.foreground_pid().await;
            tick().await;
            let mut s = self.s();
            s.focused = match r {
                Ok(fg) => fg > 0.0 && s.related.contains(&fg),
                Err(_) => false,
            };
        }
        self.s().focused
    }

    async fn pause_game_for_menu(&self) {
        {
            let s = self.s();
            if s.paused || s.pause_in_flight {
                return;
            }
        }
        let Some(pid) = self.host.game_pid() else { return };
        self.s().pause_in_flight = true;
        // Only mark pause ownership after a successful focus + Escape send.
        let r = self.host.focus_and_send_escape(pid).await;
        tick().await;
        let mut s = self.s();
        s.paused = matches!(r, Ok(v) if js::truthy(Some(&v)));
        s.pause_in_flight = false;
    }

    async fn unpause_game_from_menu(&self) {
        {
            let s = self.s();
            if !s.paused || s.pause_in_flight {
                return;
            }
        }
        let pid = self.host.game_pid();
        // Clear immediately so a second hide / Escape close cannot double-send.
        {
            let mut s = self.s();
            s.paused = false;
            s.pause_in_flight = true;
        }
        if let Some(pid) = pid
            && self.s().running
        {
            // Let the overlay's Escape keyup finish before sending Escape to resume.
            self.host.sleep(120).await;
            tick().await;
            let go = {
                let s = self.s();
                s.running && !s.paused
            };
            if go {
                let _ = self.host.focus_and_send_escape(pid).await;
                tick().await;
            }
        }
        let mut s = self.s();
        s.paused = false;
        s.pause_in_flight = false;
    }

    async fn tick_focus_watch(&self) {
        {
            let s = self.s();
            if s.focus_in_flight || !s.running {
                return;
            }
        }
        self.s().focus_in_flight = true;
        self.refresh_game_focus().await;
        tick().await;
        let rebinding = self.s().rebinding;
        if !self.should_keep_menu_open() && !rebinding {
            self.hide_menu(false, true).await;
            tick().await;
        }
        let (focused, adjusting) = {
            let s = self.s();
            (s.focused, s.adjusting.is_some())
        };
        // Don't leave the game overlay floating over browsers
        if !focused && !adjusting && !self.is_menu_focused() {
            if let Some(h) = self.hud()
                && self.host.is_visible(h)
            {
                self.host.hide(h);
            }
            if !self.s().focused {
                self.reset_keystroke_input();
            }
        } else {
            let (focused, adjusting) = {
                let s = self.s();
                (s.focused, s.adjusting.is_some())
            };
            if focused || adjusting {
                self.sync_hud_window_bounds().await;
                tick().await;
            }
            self.sync_hud_visibility();
        }
        if self.lb("fps") && self.s().running {
            self.sync_fps_probe_for_state();
        }
        self.s().focus_in_flight = false;
    }

    fn start_focus_watch(&self) {
        if self.s().focus_timer.is_some() {
            return;
        }
        let me = self.me.clone();
        let id = self.host.set_timer(
            750,
            true,
            Arc::new(move || {
                if let Some(me) = me.upgrade() {
                    spawn_eager(async move { me.tick_focus_watch().await });
                }
            }),
        );
        self.s().focus_timer = Some(id);
        let me = weak!(self);
        spawn_eager(async move { me.tick_focus_watch().await });
    }

    fn stop_focus_watch(&self) {
        let t = self.s().focus_timer.take();
        if let Some(t) = t {
            self.host.clear_timer(t);
        }
        {
            let mut s = self.s();
            s.focus_in_flight = false;
            s.focused = false;
            s.related.clear();
            s.related_at = 0.0;
        }
        self.host.stop_fps_probe();
        self.lset("fpsValue", Value::Null);
    }

    fn apply_accent(&self, w: Option<WinId>) {
        let Some(w) = self.live_win(w) else { return };
        if !self.s().app {
            return;
        }
        if let Ok(prefs) = self.host.load_appearance() {
            let code = self.host.accent_css(&prefs);
            self.host.exec_js(w, &code);
        }
    }

    pub fn refresh_overlay_appearance(&self) {
        let (m, h) = {
            let s = self.s();
            (s.menu, s.hud)
        };
        self.apply_accent(m);
        self.apply_accent(h);
    }

    fn open_menu_window(&self) {
        let w = self.ensure_menu_window();
        // Paint now from the cached game display; refine after.
        self.center_menu_on_display(w);
        self.assert_overlay_topmost(Some(w));
        if self.host.is_destroyed(w) {
            return;
        }
        self.apply_accent(Some(w));
        self.host.show(w);
        self.host.focus(w);
        self.s().last_toast = "Live features turn on and off instantly. Use Adjust to move HUD widgets.".into();
        self.push_menu_state();
        let me = weak!(self);
        spawn_eager(async move { me.center_menu_on_game_display(w).await });
        let me = weak!(self);
        spawn_eager(async move { me.pause_game_for_menu().await });
    }

    pub fn show_menu(&self) {
        let (running, focused) = {
            let s = self.s();
            (s.running, s.focused)
        };
        if !running || !focused {
            return;
        }
        self.open_menu_window();
    }

    pub async fn hide_menu(&self, keep_adjusting: bool, lost_focus: bool) {
        let menu = self.menu();
        let was_visible = menu.is_some_and(|m| self.host.is_visible(m));
        if let Some(m) = menu {
            self.host.hide(m);
        }
        if self.s().rebinding {
            self.s().rebinding = false;
            self.push_menu_state();
        }
        if self.s().adjusting.is_some() && !keep_adjusting {
            self.merge_layout_from_disk(None);
            self.s().adjusting = None;
            self.save_live_prefs(json!({}));
            self.set_hud_click_through(true);
            self.sync_hud_visibility();
        }
        // Leaving the menu (not entering Adjust): resume if we paused the game.
        if !keep_adjusting && (was_visible || self.s().paused) {
            self.unpause_game_from_menu().await;
            tick().await;
        }
        // Tabbed out: keep the shader change waiting rather than pressing keys into another app.
        let pending = if !keep_adjusting && !lost_focus { self.s().pending_iris.take() } else { None };
        if let Some(which) = pending {
            self.press_iris_key(&which).await;
            tick().await;
        }
    }

    /// Iris re-reads iris.properties on its reload key: press it once the menu has closed.
    async fn press_iris_key(&self, which: &str) -> bool {
        let Some(pid) = self.host.game_pid() else { return false };
        if !self.s().running {
            return false;
        }
        let Ok(k) = self.host.iris_key(which) else { return false };
        let vk = k.get("vk").cloned().unwrap_or(Value::Null);
        if !js::truthy(Some(&vk)) {
            return false;
        }
        self.host.sleep(180).await;
        tick().await;
        let r = self.host.focus_and_send_key(pid, &vk).await;
        tick().await;
        matches!(r, Ok(v) if js::truthy(Some(&v)))
    }

    fn shader_state(&self) -> Value {
        self.host.shader_menu_state().unwrap_or_else(|m| json!({ "packs": [], "active": null, "irisInstalled": false, "problem": m, "reloadKey": "R" }))
    }

    pub fn toggle_menu(&self) {
        if self.s().rebinding {
            return;
        }
        if self.menu().is_some_and(|m| self.host.is_visible(m)) {
            let me = weak!(self);
            spawn_eager(async move { me.hide_menu(false, false).await });
            return;
        }
        let (running, focused) = {
            let s = self.s();
            (s.running, s.focused)
        };
        if !running || !focused {
            return;
        }
        self.show_menu();
    }

    fn begin_rebind(&self) {
        {
            let mut s = self.s();
            s.rebinding = true;
            s.last_toast = "Press a key\u{2026} Escape cancels.".into();
        }
        self.push_menu_state();
        if let Some(m) = self.menu() {
            self.host.focus(m);
        }
    }

    fn cancel_rebind(&self) {
        {
            let mut s = self.s();
            s.rebinding = false;
            s.last_toast = "Keybind unchanged.".into();
        }
        self.push_menu_state();
    }

    fn apply_rebind(&self, code: f64) -> bool {
        if !code.is_finite() || code <= 0.0 {
            return false;
        }
        if self.hook_available() && code == ESCAPE {
            self.cancel_rebind();
            return false;
        }
        self.lset("menuKeycode", num(code));
        self.s().rebinding = false;
        self.save_live_prefs(json!({ "__electronOwned": true, "menuKeycode": num(code) }));
        self.s().last_toast = format!("Menu key set to {}.", self.key_label(code));
        self.push_menu_state();
        true
    }

    fn normalize_adjust_target(target: Option<&Value>) -> String {
        let id = target.filter(|t| js::truthy(Some(t))).map_or(String::new(), js::to_string);
        if ADJUSTABLE_IDS.contains(&id.as_str()) { id } else { "armor".into() }
    }

    async fn begin_hud_adjust(&self, target: Option<&Value>) {
        let id = Self::normalize_adjust_target(target);
        if !self.lb(&id) {
            self.lset(&id, json!(true));
            self.save_live_prefs(json!({}));
            self.refresh_overlay_locks();
            self.sync_bridge_poll_timer();
        }
        if id == "crosshair" {
            self.lset("crosshair", json!(true));
        }
        let fabric = self.s().fabric_hud;
        let toast = if id == "crosshair" {
            if fabric { "Crosshair settings opened in-game \u{b7} Esc to save." } else { "Adjust crosshair \u{b7} Esc / Done." }
        } else if fabric {
            "In-game HUD edit: drag \u{b7} corner handles resize \u{b7} Esc to save."
        } else {
            "Drag HUD widgets \u{b7} Esc / Done to save."
        };
        {
            let mut s = self.s();
            s.adjusting = Some(id);
            s.last_toast = toast.into();
        }
        if self.menu().is_some_and(|m| self.host.is_visible(m)) {
            self.hide_menu(true, false).await;
            tick().await;
        }
        self.unpause_game_from_menu().await;
        tick().await;
        self.save_live_prefs(json!({}));
        self.sync_hud_visibility();
        self.push_overlay_hud_state();
        self.push_menu_state();
        self.push_live_hud_state();
        let fabric = self.s().fabric_hud;
        self.set_hud_click_through(fabric);
        self.sync_bridge_poll_timer();
    }

    fn select_hud_adjust_target(&self, target: Option<&Value>) -> Option<String> {
        self.s().adjusting.as_ref()?;
        let id = Self::normalize_adjust_target(target);
        if !self.lb(&id) {
            return self.s().adjusting.clone();
        }
        self.s().adjusting = Some(id.clone());
        self.push_overlay_hud_state();
        self.push_menu_state();
        Some(id)
    }

    fn end_hud_adjust(&self) {
        if self.s().adjusting.is_none() {
            return;
        }
        // Pull Fabric's final layout before clearing the flag.
        self.merge_layout_from_disk(None);
        self.s().adjusting = None;
        self.save_live_prefs(json!({}));
        self.set_hud_click_through(true);
        self.s().last_toast = "HUD layout saved.".into();
        self.sync_hud_visibility();
        self.push_overlay_hud_state();
        self.push_menu_state();
    }

    /// Fabric clears `adjusting` in mod-menu.json when Esc saves.
    fn poll_fabric_adjust_flag(&self) {
        if self.s().adjusting.is_none() {
            return;
        }
        let Ok(raw) = self.read_settings_cached() else { return };
        if raw.get("adjusting") == Some(&json!(false)) {
            self.load_live_prefs();
            {
                let mut s = self.s();
                s.adjusting = None;
                s.last_toast = "HUD layout saved.".into();
            }
            self.set_hud_click_through(true);
            self.sync_hud_visibility();
            self.push_overlay_hud_state();
            self.push_menu_state();
            self.push_live_hud_state();
        } else if is_object(Some(&raw)) {
            self.merge_layout_from_disk(None);
        }
    }

    fn apply_global_hud_scale(&self, scale: Option<&Value>) -> Value {
        let next = num(clamp_scale(scale));
        self.lset("hudScale", next.clone());
        self.save_live_prefs(json!({ "hudScale": next }));
        self.push_overlay_hud_state();
        self.push_menu_state();
        next
    }

    fn apply_hud_scale(&self, target: &str, scale: Option<&Value>) -> Value {
        if !SCALE_OPACITY_IDS.contains(&target) {
            return json!(1);
        }
        let key = format!("{target}Scale");
        self.lset(&key, num(clamp_scale(scale)));
        self.save_live_prefs(json!({}));
        self.push_overlay_hud_state();
        self.lv(&key)
    }

    fn apply_hud_opacity(&self, target: &str, opacity: Option<&Value>) -> Value {
        if !SCALE_OPACITY_IDS.contains(&target) {
            return json!(1);
        }
        let key = format!("{target}Opacity");
        self.lset(&key, num(clamp_opacity(opacity, default_opacity_for(target))));
        self.save_live_prefs(json!({}));
        self.push_overlay_hud_state();
        self.lv(&key)
    }

    fn apply_tip_pos(&self, id: &str, x: Option<&Value>, y: Option<&Value>) -> bool {
        if !TIP_FEATURE_IDS.contains(&id) || !is_num(x) || !is_num(y) {
            return false;
        }
        self.s().live["tipPos"][id] = json!({ "x": num(js::round(f(x))), "y": num(js::round(f(y))) });
        self.save_live_prefs(json!({}));
        self.push_overlay_hud_state();
        true
    }

    /// The FPS probe's reading of the game window (startFpsProbe's onFps).
    pub fn on_probe_fps(&self, fps: &Value) {
        let fresh = if self.s().app { self.host.read_fps_bridge() } else { Value::Null };
        if let Some(v) = Self::bridge_fps(&fresh) {
            self.lset("fpsValue", num(js::max(0.0, js::round(v))));
        } else {
            let focused = self.s().focused;
            self.lset("fpsValue", if focused { fps.clone() } else { Value::Null });
        }
        self.push_overlay_hud_state();
    }

    fn sync_fps_probe_for_state(&self) {
        // Prefer Fabric hud-fps.json; the window probe is only a fallback.
        self.sync_bridge_poll_timer();
        // The in-game HUD draws FPS itself; never copy pixels out of the game window then.
        if self.s().fabric_hud {
            self.host.stop_fps_probe();
            self.lset("fpsValue", Value::Null);
            self.push_overlay_hud_state();
            return;
        }
        let (running, focused, app) = {
            let s = self.s();
            (s.running, s.focused, s.app)
        };
        if self.lb("fps") && running {
            self.poll_hud_bridges();
            let bridged = if app { self.host.read_fps_bridge() } else { Value::Null };
            if let Some(v) = Self::bridge_fps(&bridged) {
                self.host.stop_fps_probe();
                let focused = self.s().focused;
                self.lset("fpsValue", if focused { num(js::max(0.0, js::round(v))) } else { Value::Null });
                self.push_overlay_hud_state();
                return;
            }
            if let Some(pid) = self.host.game_pid()
                && focused
            {
                self.host.start_fps_probe(pid);
                return;
            }
        }
        self.host.stop_fps_probe();
        if !self.lb("fps") || !self.s().focused {
            self.lset("fpsValue", Value::Null);
        }
        self.push_overlay_hud_state();
    }

    // ------------------------------------------------------------ IPC

    /// The overlay windows' `ipcMain.handle` channels.
    pub async fn ipc(&self, channel: &str, payload: &Value) -> Value {
        let p = |k: &str| payload.get(k);
        match channel {
            "mod-menu-push-state" => {
                {
                    let mut s = self.s();
                    s.snapshot_mods = if p("mods").is_some_and(Value::is_array) { payload["mods"].clone() } else { json!([]) };
                    s.snapshot_running = js::truthy(p("gameRunning"));
                }
                if let Some(Value::Bool(next)) = p("gameRunning") {
                    let running = self.s().running;
                    if *next && !running {
                        self.s().running = true;
                        self.start_focus_watch();
                    } else if !*next && running {
                        self.s().running = false;
                        self.stop_focus_watch();
                        self.hide_menu(false, false).await;
                        tick().await;
                        if let Some(h) = self.hud() {
                            self.host.hide(h);
                        }
                    } else {
                        self.s().running = *next;
                    }
                    self.push_live_hud_state();
                    self.sync_hud_visibility();
                    self.sync_fps_probe_for_state();
                }
                self.push_menu_state();
                json!({ "ok": true })
            }
            "mod-menu-request-state" => {
                self.push_menu_state();
                json!({ "ok": true })
            }
            "mod-menu-hide" => {
                self.hide_menu(false, false).await;
                tick().await;
                json!({ "ok": true })
            }
            "mod-menu-toggle-live" => {
                let id = p("id").filter(|v| js::truthy(Some(v))).map_or(String::new(), js::to_string);
                let Some(feature) = FEATURES.iter().find(|f| f["id"] == json!(id)) else { return json!({ "ok": false }) };
                self.lset(&id, json!(js::truthy(p("enabled"))));
                if id == "always_day" && self.lb("always_day") {
                    self.lset("always_night", json!(false));
                }
                if id == "always_night" && self.lb("always_night") {
                    self.lset("always_day", json!(false));
                }
                if id == "crosshair" && self.lb("crosshair") {
                    self.lset("crosshairPrefs", normalize_crosshair_prefs(&self.lv("crosshairPrefs")));
                }
                let mut extra = Map::new();
                extra.insert("__electronOwned".into(), json!(true));
                extra.insert(id.clone(), self.lv(&id));
                self.save_live_prefs(Value::Object(extra));
                self.refresh_overlay_locks();
                let title = feature["title"].as_str().unwrap_or(&id).to_string();
                self.s().last_toast = if self.lb(&id) { format!("{title} enabled. Works instantly.") } else { format!("{title} disabled.") };
                match id.as_str() {
                    "fps" => self.sync_fps_probe_for_state(),
                    "armor" => {
                        if !self.lb("armor") {
                            self.lset("armorEquipment", Value::Null);
                        }
                        self.sync_bridge_poll_timer();
                        self.poll_hud_bridges();
                    }
                    "keystrokes" => {
                        if !self.lb("keystrokes") {
                            self.reset_keystroke_input();
                        }
                        self.sync_keystrokes_timer();
                    }
                    "ping" => {
                        if !self.lb("ping") {
                            self.lset("pingValue", Value::Null);
                        }
                        self.sync_ping_timer();
                    }
                    _ => {}
                }
                self.push_live_hud_state();
                self.sync_hud_visibility();
                self.push_overlay_hud_state();
                self.push_menu_state();
                json!({ "ok": true })
            }
            "mod-menu-toggle-mod" => {
                let id = p("id").filter(|v| js::truthy(Some(v))).map_or(String::new(), js::to_string);
                let result = self.ask_renderer("mod-menu-toggle-mod", json!({ "id": id, "enabled": js::truthy(p("enabled")) })).await;
                tick().await;
                let enabled = js::truthy(p("enabled"));
                let toast = if self.s().running {
                    if enabled { "Mod enabled on disk. Restart Minecraft to apply." } else { "Mod disabled on disk. Restart Minecraft to apply." }.to_string()
                } else if js::truthy(result.get("message")) {
                    js::to_string(&result["message"])
                } else if enabled {
                    "Mod enabled. Restart Minecraft to use it.".into()
                } else {
                    "Mod disabled. Restart Minecraft to apply.".into()
                };
                self.s().last_toast = toast.clone();
                self.push_menu_state();
                let mut out = Map::new();
                out.insert("ok".into(), json!(true));
                for (k, v) in spread(Some(&result)) {
                    out.insert(k, v);
                }
                out.insert("message".into(), json!(toast));
                Value::Object(out)
            }
            "mod-menu-add-addon" => {
                let id = p("id").filter(|v| js::truthy(Some(v))).map_or(String::new(), js::to_string);
                let Some(addon) = Self::quick_addons().into_iter().find(|a| a["id"] == json!(id)) else {
                    return json!({ "ok": false, "message": "Unknown addon" });
                };
                let live_id = addon["liveId"].as_str().unwrap_or("").to_string();
                self.lset(&live_id, json!(true));
                self.save_live_prefs(json!({}));
                self.refresh_overlay_locks();
                let toast = format!("{} enabled. Works instantly.", addon["title"].as_str().unwrap_or(""));
                self.s().last_toast = toast.clone();
                match live_id.as_str() {
                    "fps" => self.sync_fps_probe_for_state(),
                    "armor" => {
                        self.sync_bridge_poll_timer();
                        self.poll_hud_bridges();
                    }
                    "keystrokes" => self.sync_keystrokes_timer(),
                    "ping" => self.sync_ping_timer(),
                    _ => {}
                }
                self.push_live_hud_state();
                self.sync_hud_visibility();
                self.push_overlay_hud_state();
                self.push_menu_state();
                json!({ "ok": true, "message": toast })
            }
            "mod-menu-request-hud" => {
                self.push_live_hud_state();
                self.push_overlay_hud_state();
                json!({ "ok": true })
            }
            "mod-menu-begin-rebind" => {
                self.begin_rebind();
                json!({ "ok": true, "label": self.key_label(f(Some(&self.lv("menuKeycode")))) })
            }
            "mod-menu-cancel-rebind" => {
                self.cancel_rebind();
                json!({ "ok": true })
            }
            "mod-menu-apply-rebind" => {
                if !self.s().rebinding {
                    return json!({ "ok": false, "message": "Not listening" });
                }
                let mut code = or0(f(p("keycode")));
                if code == 0.0 && js::truthy(p("code")) {
                    code = keycode_from_dom_code(&payload["code"]);
                }
                if code == 0.0 {
                    self.s().last_toast = "Key not supported.".into();
                    self.push_menu_state();
                    return json!({ "ok": false, "message": "Key not supported." });
                }
                let ok = self.apply_rebind(code);
                json!({ "ok": ok, "label": self.key_label(f(Some(&self.lv("menuKeycode")))) })
            }
            "mod-menu-set-font" => match self.host.apply_font(p("id").unwrap_or(&Value::Null)) {
                Ok(result) => {
                    if js::truthy(result.get("ok")) {
                        let id = result.get("id").cloned().unwrap_or(Value::Null);
                        self.lset("gameFontId", id.clone());
                        self.save_live_prefs(json!({ "__electronOwned": true, "gameFontId": id }));
                        self.s().last_toast = if js::truthy(result.get("message")) { js::to_string(&result["message"]) } else { "Font updated.".into() };
                    } else {
                        self.s().last_toast = if js::truthy(result.get("message")) { js::to_string(&result["message"]) } else { "Could not apply that font.".into() };
                    }
                    self.push_menu_state();
                    result
                }
                Err(m) => {
                    self.s().last_toast = m.clone();
                    self.push_menu_state();
                    json!({ "ok": false, "message": m })
                }
            },
            "mod-menu-shaders" => self.shader_state(),
            "mod-menu-set-shader" => {
                let name = p("name").filter(|v| js::truthy(Some(v))).map(js::to_string);
                let result = self.host.set_active_shader(name.as_deref()).unwrap_or_else(|m| json!({ "ok": false, "message": m }));
                let st = self.shader_state();
                if !js::truthy(result.get("ok")) {
                    self.s().last_toast = if js::truthy(result.get("message")) { js::to_string(&result["message"]) } else { "Could not change shaders.".into() };
                } else if !js::truthy(st.get("irisInstalled")) {
                    let mut s = self.s();
                    s.pending_iris = None;
                    s.last_toast = if name.is_some() { "Iris loads on your next launch. Restart Minecraft to see shaders." } else { "Shaders off." }.into();
                } else {
                    // The Shaders tab shows its own "applies when you close the menu" banner.
                    self.s().pending_iris = Some("reload".into());
                }
                self.push_menu_state();
                let mut out = spread(Some(&result));
                out.insert("shaders".into(), st);
                out.insert("pending".into(), json!(self.s().pending_iris.is_some()));
                Value::Object(out)
            }
            "mod-menu-shader-options" => {
                // Iris's own pack screen holds each pack's settings.
                self.s().pending_iris = Some("packs".into());
                self.hide_menu(false, false).await;
                tick().await;
                json!({ "ok": true })
            }
            "mod-menu-save-hud-profile" => {
                let profiles = self.lv("hudProfiles");
                let n = profiles.as_array().map_or(0, Vec::len) + 1;
                let profile = json!({ "id": format!("p{}", base36(self.host.now())), "name": format!("Profile {n}"), "toggles": self.snapshot_toggles() });
                if let Some(Value::Array(a)) = self.s().live.get_mut("hudProfiles") {
                    a.push(profile.clone());
                }
                self.lset("activeHudProfileId", profile["id"].clone());
                self.save_live_prefs(json!({}));
                self.s().last_toast = format!("Saved Profile {n}.");
                self.push_menu_state();
                json!({ "ok": true, "profile": profile })
            }
            "mod-menu-load-hud-profile" => {
                let id = p("id").filter(|v| js::truthy(Some(v))).map_or(String::new(), js::to_string);
                let profiles = self.lv("hudProfiles");
                let Some(profile) = profiles.as_array().and_then(|a| a.iter().find(|x| x["id"] == json!(id))).cloned() else { return json!({ "ok": false }) };
                self.lset("activeHudProfileId", profile["id"].clone());
                if js::truthy(profile.get("toggles")) {
                    self.apply_toggle_snapshot(&profile["toggles"]);
                }
                self.save_live_prefs(json!({ "__electronOwned": true }));
                self.refresh_overlay_locks();
                self.s().last_toast = format!("Loaded {}.", js::to_string(&profile["name"]));
                self.push_menu_state();
                self.push_live_hud_state();
                json!({ "ok": true })
            }
            "mod-menu-armor-adjust" => {
                self.begin_hud_adjust(Some(&json!("armor"))).await;
                tick().await;
                json!({ "ok": true })
            }
            "mod-menu-hud-adjust" => {
                let target = json!(Self::normalize_adjust_target(p("target")));
                self.begin_hud_adjust(Some(&target)).await;
                tick().await;
                json!({ "ok": true })
            }
            "mod-menu-hud-select" => {
                let sel = self.select_hud_adjust_target(p("target"));
                json!({ "ok": sel.is_some(), "target": sel })
            }
            "mod-menu-armor-adjust-done" => {
                self.end_hud_adjust();
                json!({ "ok": true })
            }
            "mod-menu-set-armor-pos" | "mod-menu-set-keystrokes-pos" | "mod-menu-set-fps-pos" => {
                let prefix = channel.trim_start_matches("mod-menu-set-").trim_end_matches("-pos");
                if is_num(p("x")) {
                    self.lset(&format!("{prefix}X"), num(js::round(f(p("x")))));
                }
                if is_num(p("y")) {
                    self.lset(&format!("{prefix}Y"), num(js::round(f(p("y")))));
                }
                self.save_live_prefs(json!({}));
                self.push_overlay_hud_state();
                json!({ "ok": true })
            }
            "mod-menu-set-tip-pos" => {
                let id = p("id").filter(|v| js::truthy(Some(v))).map_or(String::new(), js::to_string);
                json!({ "ok": self.apply_tip_pos(&id, p("x"), p("y")) })
            }
            "mod-menu-get-hud-scale" => json!({ "ok": true, "scale": self.lv("hudScale") }),
            "mod-menu-set-global-hud-scale" => json!({ "ok": true, "scale": self.apply_global_hud_scale(p("scale")) }),
            "mod-menu-set-hud-scale" => {
                let t = p("target");
                if t.is_none_or(Value::is_null) || t == Some(&json!("")) || t == Some(&json!("hud")) {
                    return json!({ "ok": true, "scale": self.apply_global_hud_scale(p("scale")) });
                }
                let target = Self::normalize_adjust_target(t);
                json!({ "ok": true, "scale": self.apply_hud_scale(&target, p("scale")) })
            }
            "mod-menu-set-hud-opacity" => {
                let target = Self::normalize_adjust_target(p("target"));
                json!({ "ok": true, "opacity": self.apply_hud_opacity(&target, p("opacity")) })
            }
            "mod-menu-get-crosshair" => json!({ "ok": true, "enabled": self.lb("crosshair"), "prefs": self.lv("crosshairPrefs") }),
            "mod-menu-set-crosshair" => {
                let prefs = p("prefs").filter(|v| js::truthy(Some(v)) && is_object(Some(v)));
                if let Some(Value::Bool(b)) = p("enabled") {
                    self.lset("crosshair", json!(*b));
                } else if prefs.is_some() {
                    // Style/size tweaks from Settings turn the in-game crosshair on.
                    self.lset("crosshair", json!(true));
                }
                let mut merged = spread(Some(&self.lv("crosshairPrefs")));
                if let Some(prefs) = prefs {
                    for (k, v) in spread(Some(prefs)) {
                        merged.insert(k, v);
                    }
                    self.lset("crosshairPrefs", normalize_crosshair_prefs(&Value::Object(merged)));
                } else if js::truthy(Some(payload)) && is_object(Some(payload)) {
                    let mut rest = spread(Some(payload));
                    rest.shift_remove("enabled");
                    rest.shift_remove("prefs");
                    if !rest.is_empty() {
                        for (k, v) in rest {
                            merged.insert(k, v);
                        }
                        self.lset("crosshairPrefs", normalize_crosshair_prefs(&Value::Object(merged)));
                    }
                }
                // This write is the launcher's: don't re-merge older Fabric values over it.
                self.save_live_prefs(json!({ "__electronOwned": true, "crosshair": self.lv("crosshair"), "crosshairPrefs": self.lv("crosshairPrefs") }));
                self.sync_hud_visibility();
                self.push_overlay_hud_state();
                self.push_menu_state();
                self.push_live_hud_state();
                json!({ "ok": true, "enabled": self.lb("crosshair"), "prefs": self.lv("crosshairPrefs") })
            }
            _ => json!({ "threw": format!("No handler registered for '{channel}'") }),
        }
    }

    // ------------------------------------------------------------ hotkey

    fn try_toggle_from_hotkey(&self) {
        let now = self.host.now();
        {
            let mut s = self.s();
            if now - s.last_toggle_at < HOTKEY_DEBOUNCE_MS {
                return;
            }
            s.last_toggle_at = now;
            if !s.running {
                return;
            }
        }
        // Close is always instant: the overlay has focus, so a foreground check would fail.
        if self.menu().is_some_and(|m| self.host.is_visible(m)) {
            self.toggle_menu();
            return;
        }
        // Never open while the launcher (or any other app) is the focused window.
        if self.is_launcher_chrome_focused() {
            return;
        }
        let me = weak!(self);
        spawn_eager(async move {
            let r = me.host.foreground_pid().await;
            tick().await;
            let Ok(fg) = r else { return };
            if fg == 0.0 || fg.is_nan() || fg == me.host.own_pid() {
                return;
            }
            if me.is_launcher_chrome_focused() {
                return;
            }
            let mut focused = me.s().related.contains(&fg);
            if focused {
                me.s().focused = true;
            } else {
                focused = me.refresh_game_focus().await;
                tick().await;
            }
            if !focused || me.is_launcher_chrome_focused() {
                return;
            }
            me.toggle_menu();
        });
    }

    fn wasd(code: f64) -> Option<usize> {
        match code as i64 {
            17 if code == 17.0 => Some(0),
            30 if code == 30.0 => Some(1),
            31 if code == 31.0 => Some(2),
            32 if code == 32.0 => Some(3),
            _ => None,
        }
    }

    /// uiohook `keydown`.
    pub fn on_key_down(&self, code: f64) {
        if self.s().rebinding {
            if code == ESCAPE {
                self.cancel_rebind();
                return;
            }
            self.apply_rebind(code);
            return;
        }
        // Esc during Adjust is handled in-game by Fabric's edit screen.
        if self.s().adjusting.is_some() && code == ESCAPE {
            return;
        }
        let (running, focused) = {
            let s = self.s();
            (s.running, s.focused)
        };
        if let Some(i) = Self::wasd(code)
            && running
            && focused
            && !self.s().held[i]
        {
            self.s().held[i] = true;
            if self.lb("keystrokes") {
                self.push_overlay_hud_state();
            }
        }
        if code != f(Some(&self.lv("menuKeycode"))) {
            return;
        }
        // The in-game Fabric menu owns the hotkey when it's there.
        {
            let mut s = self.s();
            if s.fabric_hud || s.hotkey_down {
                return;
            }
            s.hotkey_down = true;
        }
        self.try_toggle_from_hotkey();
    }

    /// uiohook `keyup`.
    pub fn on_key_up(&self, code: f64) {
        if code == f(Some(&self.lv("menuKeycode"))) {
            self.s().hotkey_down = false;
        }
        if let Some(i) = Self::wasd(code)
            && self.s().held[i]
        {
            self.s().held[i] = false;
            if self.lb("keystrokes") {
                self.push_overlay_hud_state();
            }
        }
    }

    /// uiohook `mousedown`.
    pub fn on_mouse_down(&self, button: &Value) {
        let (running, focused) = {
            let s = self.s();
            (s.running, s.focused)
        };
        if !self.lb("keystrokes") || !running || !focused {
            return;
        }
        let now = self.host.now();
        let b = f(Some(button));
        if b == 1.0 || b == 2.0 {
            {
                let mut s = self.s();
                let list = if b == 1.0 { &mut s.left_clicks } else { &mut s.right_clicks };
                list.push(now);
                Self::prune(list, now);
            }
            self.push_overlay_hud_state();
        }
    }

    /// A fallback global shortcut (Shift+F8, Ctrl+Shift+M) fired.
    pub fn on_shortcut(&self) {
        let go = {
            let s = self.s();
            !s.rebinding && s.running && s.focused
        };
        if go {
            self.try_toggle_from_hotkey();
        }
    }

    fn start_uiohook(&self) -> bool {
        if !self.hook_available() || self.s().hook_started {
            return false;
        }
        // Listeners are attached once (the host delivers events to on_key_down & co.).
        self.s().hook_listeners = true;
        if self.host.hook_start().is_err() {
            return false;
        }
        self.s().hook_started = true;
        true
    }

    fn stop_uiohook(&self) {
        if !self.hook_available() || !self.s().hook_started {
            return;
        }
        self.host.hook_stop();
        let mut s = self.s();
        s.hook_started = false;
        s.hotkey_down = false;
    }

    /// Whether key and mouse events reach the menu (the hook has been started once).
    pub fn hook_listening(&self) -> bool {
        self.s().hook_listeners
    }

    fn register_hotkey(&self) {
        if self.s().registered {
            return;
        }
        self.sync_uiohook_for_loader();
        for accel in ["Shift+F8", "CommandOrControl+Shift+M"] {
            self.host.register_shortcut(accel);
        }
        self.s().registered = true;
    }

    /// The hook sends every mouse move through this process; only arm it when the Fabric HUD
    /// (which owns the menu key and draws keystrokes itself) isn't there.
    fn sync_uiohook_for_loader(&self) {
        if self.s().fabric_hud {
            self.stop_uiohook();
        } else {
            self.start_uiohook();
        }
    }

    fn unregister_hotkey(&self) {
        self.stop_uiohook();
        self.host.unregister_all_shortcuts();
        self.s().registered = false;
    }

    // ------------------------------------------------------------ lifecycle

    pub fn init(&self) {
        self.s().app = true;
        self.load_live_prefs();
        if let Ok(st) = self.host.font_state() {
            self.lset("gameFontId", st.get("id").cloned().unwrap_or(Value::Null));
        }
        let _ = self.host.load_last_server();
        self.refresh_overlay_locks();
        self.s().handlers_bound = true;
        let me = self.me.clone();
        self.host.set_timer(
            300,
            false,
            Arc::new(move || {
                if let Some(me) = me.upgrade() {
                    me.push_live_hud_state();
                }
            }),
        );
    }

    pub fn on_game_started(&self) {
        {
            let mut s = self.s();
            s.running = true;
            s.focused = false;
        }
        self.register_hotkey();
        self.lset("sessionStart", num(self.host.now()));
        self.s().paused = false;
        self.reset_keystroke_input();
        self.refresh_overlay_locks();
        if self.s().app {
            self.host.write_session_bridge(&self.lv("sessionStart"));
        }
        self.save_live_prefs(json!({}));
        let m = self.ensure_menu_window();
        self.host.hide(m);
        self.start_focus_watch();
        self.sync_keystrokes_timer();
        self.sync_bridge_poll_timer();
        self.sync_ping_timer();
        // Find the game's monitor early so the HUD never opens on the cursor display.
        let me = weak!(self);
        spawn_eager(async move {
            me.resolve_game_display_bounds().await;
        });
        self.push_live_hud_state();
        self.sync_hud_visibility();
        self.sync_fps_probe_for_state();
        self.poll_hud_bridges();
        self.poll_ping_latency();
    }

    fn destroy_overlay_window(&self, w: Option<WinId>) {
        let Some(w) = self.live_win(w) else { return };
        self.host.set_closable(w);
        self.host.destroy(w);
        self.on_window_closed(w);
    }

    pub fn on_game_closed(&self) {
        {
            let mut s = self.s();
            s.running = false;
            // A shader change queued in this session must not press keys into the next one.
            s.pending_iris = None;
        }
        self.merge_layout_from_disk(None);
        self.save_live_prefs(json!({}));
        // No global menu hotkey outside Minecraft.
        self.unregister_hotkey();
        {
            let mut s = self.s();
            s.paused = false;
            s.adjusting = None;
            s.rebinding = false;
            s.cached_display = None;
            s.cached_display_key.clear();
        }
        self.stop_focus_watch();
        self.host.stop_fps_probe();
        self.sync_keystrokes_timer();
        self.sync_bridge_poll_timer();
        self.sync_ping_timer();
        self.reset_keystroke_input();
        self.lset("fpsValue", Value::Null);
        self.lset("armorEquipment", Value::Null);
        self.lset("pingValue", Value::Null);
        // Free the overlay renderers between sessions.
        let (m, h) = {
            let s = self.s();
            (s.menu, s.hud)
        };
        self.destroy_overlay_window(m);
        self.destroy_overlay_window(h);
        {
            let mut s = self.s();
            s.menu = None;
            s.hud = None;
            s.last_hud_bounds_key.clear();
        }
        self.host.ps_host_stop();
        self.push_live_hud_state();
    }

    pub fn dispose(&self) {
        self.unregister_hotkey();
        self.stop_focus_watch();
        self.host.stop_fps_probe();
        for t in {
            let mut s = self.s();
            [s.keystrokes_timer.take(), s.bridge_poll_timer.take()]
        }
        .into_iter()
        .flatten()
        {
            self.host.clear_timer(t);
        }
        self.reset_keystroke_input();
        {
            let mut s = self.s();
            s.paused = false;
            s.rebinding = false;
            s.adjusting = None;
        }
        let (m, h) = {
            let s = self.s();
            (s.menu, s.hud)
        };
        self.destroy_overlay_window(m);
        self.destroy_overlay_window(h);
        let mut s = self.s();
        s.menu = None;
        s.hud = None;
    }
}

fn or0(n: f64) -> f64 {
    if n.is_nan() { 0.0 } else { n }
}
