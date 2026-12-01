//! Port of electron/videoOverlay.cjs: the video HUD, a small player over Minecraft (YouTube or a
//! direct video URL).
//!
//! Two ways to show it:
//!  - Mod mode (X Client Video mod connected): the player page renders off-screen and its frames
//!    stream to the mod, which draws them inside the game and sends the mouse/keyboard back.
//!  - Window mode (everything else): an always-on-top window that clicks straight through until
//!    the cursor is free (chat / inventory open) and hovers it.
//!
//! The windows, the screen and the mod socket sit behind [`OverlayHost`]. The controller keeps
//! Node's order of calls; the host reports a window closing on its own (the user, the OS) with
//! [`VideoOverlay::on_closed`]. Windows the controller destroys run that handler right away, as
//! Electron's `closed` does, so the host must not report those again.

use crate::js;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type WinId = u64;

const MIN_WIDTH: f64 = 240.0;
const DEFAULT_WIDTH: f64 = 480.0;
const MARGIN: f64 = 16.0;
const SLIDE_MS: u64 = 300;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// A JS number as JSON: whole numbers without a fraction, NaN / Infinity as null.
pub fn num(x: f64) -> Value {
    if !x.is_finite() {
        Value::Null
    } else if x.fract() == 0.0 && x.abs() < 9.0e15 {
        json!(x as i64)
    } else {
        json!(x)
    }
}

impl Rect {
    pub fn to_json(&self) -> Value {
        json!({ "x": num(self.x), "y": num(self.y), "width": num(self.width), "height": num(self.height) })
    }
}

pub trait OverlayHost: Send + Sync {
    /// The player's browser session (YouTube gets a Referer), once.
    fn prepare_session(&self);
    /// A new frameless, transparent, never-focused player window at `bounds`; with
    /// `offscreen_scale` it renders off-screen at that device scale for the mod instead.
    fn create_window(&self, bounds: Rect, offscreen_scale: Option<f64>) -> WinId;
    /// Load overlay/video.html; resolves once it has finished loading.
    fn load_page(&self, w: WinId) -> BoxFuture<Result<(), String>>;
    fn is_destroyed(&self, w: WinId) -> bool;
    fn destroy(&self, w: WinId);
    fn send(&self, w: WinId, channel: &str, payload: Value);
    fn show_inactive(&self, w: WinId);
    fn set_ignore_mouse(&self, w: WinId, ignore: bool, forward: bool);
    /// modMenu's assertOverlayTopmost; on error the window just goes always-on-top.
    fn assert_topmost(&self, w: WinId) -> Result<(), String>;
    fn set_always_on_top(&self, w: WinId);
    fn set_frame_rate(&self, w: WinId, fps: u32);
    fn get_bounds(&self, w: WinId) -> Rect;
    fn set_bounds(&self, w: WinId, r: Rect);
    fn set_size(&self, w: WinId, width: f64, height: f64);
    fn set_focusable(&self, w: WinId, on: bool);
    fn focus(&self, w: WinId);
    fn blur(&self, w: WinId);
    fn focus_contents(&self, w: WinId);
    /// webContents.sendInputEvent.
    fn input(&self, w: WinId, event: Value);
    fn insert_text(&self, w: WinId, text: &str);
    fn select_all(&self, w: WinId);
    fn copy(&self, w: WinId);
    fn cut(&self, w: WinId);
    /// `document.activeElement.blur()` in the page.
    fn blur_active(&self, w: WinId);
    fn invalidate(&self, w: WinId);
    fn display_matching(&self, r: Rect) -> Rect;
    fn primary_display(&self) -> Rect;
    /// The primary display's scale factor (0 when unknown).
    fn primary_scale(&self) -> f64;
    fn cursor(&self) -> (f64, f64);
    /// modMenu's resolveGameDisplayBounds.
    fn game_display_bounds(&self) -> BoxFuture<Result<Rect, String>>;
    /// appearance's accent color, or null.
    fn accent_color(&self) -> Value;
    fn game_pid(&self) -> Option<u32>;
    /// winInput's focusProcess (fire and forget).
    fn focus_process(&self, pid: u32);
    fn bridge_connected(&self) -> bool;
    fn bridge_send(&self, msg: Value);
    fn bridge_needs_full_frame(&self);
    fn bridge_send_frame(&self, bitmap: &[u8], full_w: i64, full_h: i64, rect: (i64, i64, i64, i64));
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Window,
    Mod,
}

#[derive(Clone, Copy)]
struct Game {
    w: f64,
    h: f64,
    scale: f64,
}

#[derive(Default)]
struct State {
    win: Option<WinId>,
    kinds: HashMap<WinId, Kind>,
    pending_url: Option<String>,
    session_ready: bool,
    sliding: bool,
    mod_mode: bool,
    game: Option<Game>,
    mod_bounds: Option<Rect>,
    typing: bool,
    cursor_timer: Option<tokio::task::AbortHandle>,
}

pub struct VideoOverlay {
    host: Arc<dyn OverlayHost>,
    app_data: String,
    st: Mutex<State>,
}

fn finite(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64).filter(|n| n.is_finite())
}

impl VideoOverlay {
    pub fn new(app_data: &str, host: Arc<dyn OverlayHost>) -> Arc<Self> {
        Arc::new(Self { host, app_data: app_data.to_string(), st: Mutex::new(State::default()) })
    }

    fn s(&self) -> std::sync::MutexGuard<'_, State> {
        self.st.lock().unwrap()
    }

    /// The current window, when it is still alive.
    fn live(&self) -> Option<WinId> {
        let w = self.s().win?;
        (!self.host.is_destroyed(w)).then_some(w)
    }

    fn prefs_path(&self) -> String {
        js::path_join(&self.app_data, r".xclient\video-overlay.json")
    }

    fn mod_prefs_path(&self) -> String {
        js::path_join(&self.app_data, r".xclient\video-mod.json")
    }

    fn read_json(path: &str) -> Option<Value> {
        let text = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&text).ok()
    }

    fn load_saved_bounds(&self) -> Option<Rect> {
        let b = Self::read_json(&self.prefs_path())?;
        Some(Rect { x: finite(b.get("x"))?, y: finite(b.get("y"))?, width: finite(b.get("width"))?, height: finite(b.get("height"))? })
    }

    fn save_bounds(&self, b: Rect) {
        let _ = std::fs::write(self.prefs_path(), b.to_json().to_string());
    }

    fn prepare_session(&self) {
        let first = {
            let mut s = self.s();
            !std::mem::replace(&mut s.session_ready, true)
        };
        if first {
            self.host.prepare_session();
        }
    }

    fn clamp_to_display(&self, b: Rect) -> Rect {
        let display = self.host.display_matching(Rect {
            x: js::round(b.x),
            y: js::round(b.y),
            width: js::max(1.0, js::round(b.width)),
            height: js::max(1.0, js::round(b.height)),
        });
        let width = js::round(js::max(MIN_WIDTH, js::min(b.width, display.width * 0.9)));
        let height = js::round(width * 9.0 / 16.0);
        let x = js::round(js::min(js::max(b.x, display.x), display.x + display.width - width));
        let y = js::round(js::min(js::max(b.y, display.y), display.y + display.height - height));
        Rect { x, y, width, height }
    }

    async fn initial_bounds(&self) -> Rect {
        if let Some(saved) = self.load_saved_bounds() {
            return self.clamp_to_display(saved);
        }
        let display = match self.host.game_display_bounds().await {
            Ok(d) => d,
            Err(_) => self.host.primary_display(),
        };
        let width = DEFAULT_WIDTH;
        let height = js::round(width * 9.0 / 16.0);
        // Top-right of the game's screen.
        Rect { x: display.x + display.width - width - MARGIN, y: display.y + MARGIN, width, height }
    }

    /// The `closed` handler of a window: the user or the OS closed it, or it was destroyed.
    pub fn on_closed(&self, w: WinId) {
        let kind = self.s().kinds.get(&w).copied();
        match kind {
            Some(Kind::Window) => {
                self.stop_watching_cursor();
                let mut s = self.s();
                s.typing = false;
                s.win = None;
                s.sliding = false;
            }
            Some(Kind::Mod) => {
                let mine = {
                    let mut s = self.s();
                    if s.win == Some(w) {
                        s.win = None;
                        s.mod_mode = false;
                        s.sliding = false;
                        s.typing = false;
                        true
                    } else {
                        false
                    }
                };
                if mine {
                    self.host.bridge_send(json!({ "t": "hide" }));
                }
            }
            None => {}
        }
    }

    fn destroy(&self, w: WinId) {
        if self.host.is_destroyed(w) {
            return;
        }
        self.host.destroy(w);
        self.on_closed(w);
    }

    async fn ensure_window(&self) -> Result<WinId, String> {
        if let Some(w) = self.live() {
            return Ok(w);
        }
        self.prepare_session();
        let bounds = self.initial_bounds().await;
        let w = self.host.create_window(bounds, None);
        {
            let mut s = self.s();
            s.win = Some(w);
            s.kinds.insert(w, Kind::Window);
        }
        self.host.set_ignore_mouse(w, true, true);
        if self.host.assert_topmost(w).is_err() {
            self.host.set_always_on_top(w);
        }
        self.host.load_page(w).await?;
        // did-finish-load
        let pending = self.s().pending_url.clone();
        if let (Some(url), Some(cur)) = (pending, self.live()) {
            self.host.send(cur, "video-ov-load", json!({ "url": url, "accent": self.host.accent_color() }));
            self.s().pending_url = None;
        }
        if let Some(cur) = self.s().win {
            self.host.show_inactive(cur);
        }
        Ok(w)
    }

    pub async fn play(self: &Arc<Self>, url: &Value) -> Result<Value, String> {
        let raw = if js::truthy(Some(url)) { js::to_string(url) } else { String::new() };
        let mut clean = js::trim(&raw).to_string();
        // Accept links pasted without a scheme, e.g. "youtube.com/watch?v=…" or "youtu.be/…".
        static RES: std::sync::LazyLock<[regex::Regex; 4]> = std::sync::LazyLock::new(|| {
            [js::regex(r"^[a-z][a-z\d+.-]*:", true), js::regex(r"^[\w-]+(\.[\w-]+)+", false), js::regex(r"^/+", false), js::regex(r"^https?://[^\s]+$", true)]
        });
        if !clean.is_empty() && !RES[0].is_match(&clean) && RES[1].is_match(&clean) {
            clean = format!("https://{}", RES[2].replace(&clean, ""));
        }
        if !RES[3].is_match(&clean) {
            return Ok(json!({ "ok": false, "message": "Paste a full video link (https://\u{2026})." }));
        }
        // Mid slide-out: drop that window now, or the new video would load into it and vanish.
        let sliding = self.s().sliding;
        if sliding && let Some(w) = self.live() {
            self.destroy(w);
            let mut s = self.s();
            s.win = None;
            s.sliding = false;
        }
        let existing = self.live();
        let has_game = self.s().game.is_some();
        if existing.is_none() && self.host.bridge_connected() && has_game {
            self.open_mod_player(&clean).await?;
            return Ok(json!({ "ok": true, "message": "Playing in Minecraft (top right). Open chat and hover it for controls." }));
        }
        if let Some(w) = existing {
            self.host.send(w, "video-ov-load", json!({ "url": clean, "accent": self.host.accent_color() }));
            let (mod_mode, mb) = {
                let s = self.s();
                (s.mod_mode, s.mod_bounds)
            };
            if mod_mode {
                self.host.bridge_send(self.show_msg("show", mb));
            } else {
                self.host.show_inactive(w);
            }
        } else {
            self.s().pending_url = Some(clean);
            self.ensure_window().await?;
        }
        Ok(json!({ "ok": true, "message": "Playing in the video HUD (top right). Open chat and hover it for controls." }))
    }

    pub fn stop(&self) -> Value {
        if let Some(w) = self.live() {
            self.destroy(w);
        }
        if self.s().mod_mode {
            self.host.bridge_send(json!({ "t": "hide" }));
        }
        self.s().win = None;
        json!({ "ok": true, "message": "Video HUD closed." })
    }

    /// Slide out through whichever screen edge the player is closest to, then close.
    pub fn dismiss(self: &Arc<Self>) {
        let Some(w) = self.live() else { return };
        if self.s().sliding {
            return;
        }
        if self.s().mod_mode {
            self.dismiss_mod();
            return;
        }
        if self.s().typing {
            self.set_typing(w, false);
        }
        self.s().sliding = true;
        self.host.send(w, "video-ov-sliding", Value::Null);
        self.host.set_ignore_mouse(w, true, false);
        let start = self.host.get_bounds(w);
        let d = self.host.display_matching(start);
        let gaps = [
            (-(start.x + start.width - d.x), 0.0, start.x - d.x),
            (d.x + d.width - start.x, 0.0, d.x + d.width - (start.x + start.width)),
            (0.0, -(start.y + start.height - d.y), start.y - d.y),
            (0.0, d.y + d.height - start.y, d.y + d.height - (start.y + start.height)),
        ];
        let edge = gaps.iter().copied().reduce(|a, b| if b.2 < a.2 { b } else { a }).unwrap();
        let me = self.clone();
        let t0 = tokio::time::Instant::now();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval_at(t0 + Duration::from_millis(16), Duration::from_millis(16));
            loop {
                tick.tick().await;
                if me.host.is_destroyed(w) {
                    return;
                }
                let p = (t0.elapsed().as_millis() as f64 / SLIDE_MS as f64).min(1.0);
                let e = p * p; // ease in: starts gently, leaves quickly
                me.host.set_bounds(w, Rect { x: js::round(start.x + edge.0 * e), y: js::round(start.y + edge.1 * e), width: start.width, height: start.height });
                if p >= 1.0 {
                    me.destroy(w);
                    return;
                }
            }
        });
    }

    /// Take keyboard focus while a link is being typed, then hand it straight back to Minecraft.
    fn set_typing(&self, w: WinId, on: bool) {
        let mod_mode = {
            let mut s = self.s();
            if on == s.typing {
                return;
            }
            s.typing = on;
            s.mod_mode
        };
        if mod_mode {
            // The mod opens a screen that sends its keys here; the game keeps window focus.
            self.host.bridge_send(json!({ "t": "typing", "on": on }));
            if on && !self.host.is_destroyed(w) {
                self.host.focus_contents(w);
            }
            return;
        }
        if on {
            self.host.set_focusable(w, true);
            self.host.focus(w);
            self.host.focus_contents(w);
            return;
        }
        if !self.host.is_destroyed(w) {
            self.host.set_focusable(w, false);
            self.host.blur(w);
        }
        if let Some(pid) = self.host.game_pid() {
            self.host.focus_process(pid);
        }
    }

    /// Chromium misses mouseleave when Minecraft re-grabs the cursor, so check the real cursor.
    fn watch_cursor(self: &Arc<Self>, w: WinId) {
        self.stop_watching_cursor();
        let me = self.clone();
        let handle = tokio::spawn(async move {
            let start = tokio::time::Instant::now() + Duration::from_millis(150);
            let mut tick = tokio::time::interval_at(start, Duration::from_millis(150));
            loop {
                tick.tick().await;
                if me.host.is_destroyed(w) {
                    me.s().cursor_timer = None;
                    return;
                }
                let (px, py) = me.host.cursor();
                let b = me.host.get_bounds(w);
                let inside = px >= b.x && px < b.x + b.width && py >= b.y && py < b.y + b.height;
                if !inside {
                    me.s().cursor_timer = None;
                    me.host.send(w, "video-ov-leave", Value::Null);
                    return;
                }
            }
        });
        self.s().cursor_timer = Some(handle.abort_handle());
    }

    fn stop_watching_cursor(&self) {
        if let Some(h) = self.s().cursor_timer.take() {
            h.abort();
        }
    }

    // ------------------------------------------------------------ mod mode

    /// The game window in CSS px (the player page's own units).
    fn game_area(&self) -> (f64, f64, f64) {
        let g = self.s().game;
        let scale = g.map_or(1.0, |g| if g.scale > 0.0 { g.scale } else { 1.0 });
        let w = g.map(|g| g.w).filter(|w| *w != 0.0 && !w.is_nan()).unwrap_or(1920.0);
        let h = g.map(|g| g.h).filter(|h| *h != 0.0 && !h.is_nan()).unwrap_or(1080.0);
        (w / scale, h / scale, scale)
    }

    fn clamp_mod(&self, x: f64, y: f64, width: f64) -> Rect {
        let (aw, ah, _) = self.game_area();
        let max_width = js::max(MIN_WIDTH, aw * 0.9);
        let width = js::round(js::max(MIN_WIDTH, js::min(width, max_width)));
        let height = js::round(width * 9.0 / 16.0);
        let x = js::round(js::min(js::max(x, 0.0), js::max(0.0, aw - width)));
        let y = js::round(js::min(js::max(y, 0.0), js::max(0.0, ah - height)));
        Rect { x, y, width, height }
    }

    fn initial_mod_bounds(&self) -> Rect {
        if let Some(b) = Self::read_json(&self.mod_prefs_path())
            && let (Some(x), Some(y), Some(w)) = (finite(b.get("x")), finite(b.get("y")), finite(b.get("width")))
        {
            return self.clamp_mod(x, y, w);
        }
        let (aw, _, _) = self.game_area();
        // Top-right of the game, like the window player.
        self.clamp_mod(aw - DEFAULT_WIDTH - MARGIN, MARGIN, DEFAULT_WIDTH)
    }

    /// `{ t, ...toModLayout(b) }`: layout in CSS px plus the CSS px -> game pixel scale.
    fn show_msg(&self, t: &str, b: Option<Rect>) -> Value {
        let (_, _, s) = self.game_area();
        match b {
            Some(b) => json!({ "t": t, "x": num(b.x), "y": num(b.y), "w": num(b.width), "h": num(b.height), "s": num(s) }),
            // `...toModLayout(null)` throws in Node; the mod mode always has bounds.
            None => json!({ "t": t, "s": num(s) }),
        }
    }

    /// Where the page sits "on screen": drag math in video.html uses it like window.screenX/Y.
    fn send_origin(&self) {
        let mb = self.s().mod_bounds;
        if let (Some(w), Some(b)) = (self.live(), mb) {
            self.host.send(w, "video-ov-origin", json!({ "x": num(b.x), "y": num(b.y) }));
        }
    }

    fn set_mod_bounds(&self, x: f64, y: f64, width: f64, save: bool) {
        let next = self.clamp_mod(x, y, width);
        let resized = {
            let mut s = self.s();
            let resized = s.mod_bounds.is_none_or(|m| next.width != m.width || next.height != m.height);
            s.mod_bounds = Some(next);
            resized
        };
        if resized && let Some(w) = self.live() {
            self.host.set_size(w, next.width, next.height);
        }
        self.host.bridge_send(self.show_msg("bounds", Some(next)));
        self.send_origin();
        if save {
            let _ = std::fs::write(self.mod_prefs_path(), next.to_json().to_string());
        }
    }

    async fn open_mod_player(self: &Arc<Self>, url: &str) -> Result<(), String> {
        self.prepare_session();
        let mb = self.initial_mod_bounds();
        {
            let mut s = self.s();
            s.mod_bounds = Some(mb);
            s.mod_mode = true;
        }
        let (_, _, scale) = self.game_area();
        // Render at the game's DPI so text and video stay sharp in-game.
        let target = self.host.create_window(Rect { x: 0.0, y: 0.0, width: mb.width, height: mb.height }, Some(js::min(2.0, scale)));
        {
            let mut s = self.s();
            s.win = Some(target);
            s.kinds.insert(target, Kind::Mod);
        }
        self.host.set_frame_rate(target, 60);
        self.host.load_page(target).await?;
        // did-finish-load
        if self.host.is_destroyed(target) {
            return Ok(());
        }
        self.send_origin();
        self.host.send(target, "video-ov-load", json!({ "url": url, "accent": self.host.accent_color() }));
        self.host.bridge_needs_full_frame();
        self.host.invalidate(target);
        let mb = self.s().mod_bounds;
        self.host.bridge_send(self.show_msg("show", mb));
        Ok(())
    }

    /// A painted frame of the off-screen player: `size` and `dirty` in DIPs, the bitmap in
    /// device pixels (BGRA).
    pub fn on_paint(&self, w: WinId, dirty: Rect, size: (f64, f64), bitmap: &[u8]) {
        if self.s().win != Some(w) || !self.host.bridge_connected() {
            return;
        }
        let (sw, sh) = size;
        if sw == 0.0 || sh == 0.0 || sw.is_nan() || sh.is_nan() || bitmap.is_empty() {
            return;
        }
        let len = bitmap.len() as f64;
        let sf = (len / 4.0 / (sw * sh)).sqrt();
        let sf = if sf == 0.0 || sf.is_nan() { 1.0 } else { sf };
        let full_w = js::round(sw * sf);
        let full_h = js::round(len / 4.0 / full_w);
        let x0 = (dirty.x * sf).floor();
        let y0 = (dirty.y * sf).floor();
        let rect = (x0 as i64, y0 as i64, ((dirty.x + dirty.width) * sf).ceil() as i64 - x0 as i64, ((dirty.y + dirty.height) * sf).ceil() as i64 - y0 as i64);
        self.host.bridge_send_frame(bitmap, full_w as i64, full_h as i64, rect);
    }

    /// Slide out through the nearest edge of the game window (the mod animates it), then close.
    fn dismiss_mod(self: &Arc<Self>) {
        let Some(w) = self.s().win else { return };
        if self.s().typing {
            self.set_typing(w, false);
        }
        self.s().sliding = true;
        self.host.send(w, "video-ov-sliding", Value::Null);
        let (aw, ah, _) = self.game_area();
        let Some(b) = self.s().mod_bounds else { return };
        let gaps = [
            (-(b.x + b.width), 0.0, b.x),
            (aw - b.x, 0.0, aw - (b.x + b.width)),
            (0.0, -(b.y + b.height), b.y),
            (0.0, ah - b.y, ah - (b.y + b.height)),
        ];
        let edge = gaps.iter().copied().reduce(|a, c| if c.2 < a.2 { c } else { a }).unwrap();
        self.host.bridge_send(json!({ "t": "slide", "dx": num(edge.0), "dy": num(edge.1), "ms": SLIDE_MS }));
        let me = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(SLIDE_MS)).await;
            me.destroy(w);
        });
    }

    /// A message from the mod (`videoModBridge`'s `message` event).
    pub fn on_mod_message(self: &Arc<Self>, msg: &Value) {
        let t = msg.get("t");
        let is = |name: &str| t == Some(&json!(name));
        if is("size") {
            // The HUD's Media Player sends scale 0 on 26.3 (no GLFW in the game): use the display's own scale.
            let mut scale = js::to_number(msg.get("scale"));
            if !(scale > 0.0) {
                let s = self.host.primary_scale();
                scale = if s == 0.0 || s.is_nan() { 1.0 } else { s };
            }
            let or0 = |v: f64| if v.is_nan() { 0.0 } else { v };
            self.s().game = Some(Game { w: or0(js::to_number(msg.get("w"))), h: or0(js::to_number(msg.get("h"))), scale });
            let (mod_mode, mb) = {
                let s = self.s();
                (s.mod_mode, s.mod_bounds)
            };
            if mod_mode && let Some(b) = mb {
                self.set_mod_bounds(b.x, b.y, b.width, false);
            }
            return;
        }
        // Media Player in the HUD menu: play / stop from inside the game, answered with a status line.
        if is("play") {
            let me = self.clone();
            let url = msg.get("url").cloned().unwrap_or(Value::Null);
            tokio::spawn(async move {
                let message = match me.play(&url).await {
                    Ok(r) => r.get("message").filter(|m| js::truthy(Some(m))).cloned().unwrap_or(json!("")),
                    Err(e) => json!(e),
                };
                me.host.bridge_send(json!({ "t": "status", "message": message }));
            });
            return;
        }
        if is("stop") {
            if self.live().is_some() {
                self.dismiss();
            } else {
                self.stop();
            }
            self.host.bridge_send(json!({ "t": "status", "message": "Stopped." }));
            return;
        }
        let (mod_mode, sliding, mb) = {
            let s = self.s();
            (s.mod_mode, s.sliding, s.mod_bounds)
        };
        let Some(w) = self.live() else { return };
        if !mod_mode || sliding {
            return;
        }
        let (_, _, scale) = self.game_area();
        let mb = mb.unwrap_or(Rect { x: f64::NAN, y: f64::NAN, width: 0.0, height: 0.0 });
        // Game framebuffer px → page CSS px (global = relative to the game, like screenX).
        let point = || {
            let gx = js::to_number(msg.get("x")) / scale;
            let gy = js::to_number(msg.get("y")) / scale;
            (num(js::round(gx - mb.x)), num(js::round(gy - mb.y)), num(gx), num(gy))
        };
        let t = t.and_then(Value::as_str).unwrap_or("");
        match t {
            "mouse" => {
                let kind = msg.get("kind").and_then(Value::as_str);
                let ty = match kind {
                    Some("down") => "mouseDown",
                    Some("up") => "mouseUp",
                    _ => "mouseMove",
                };
                let button = match msg.get("button").and_then(Value::as_str) {
                    Some(b @ ("left" | "right" | "middle")) => b,
                    _ => "left",
                };
                let (x, y, gx, gy) = point();
                self.host.input(w, json!({ "type": ty, "x": x, "y": y, "globalX": gx, "globalY": gy, "button": button, "clickCount": if ty == "mouseMove" { 0 } else { 1 } }));
            }
            "wheel" => {
                let dy = js::to_number(msg.get("dy"));
                let dy = if dy.is_nan() { 0.0 } else { dy };
                let (x, y, gx, gy) = point();
                self.host.input(w, json!({ "type": "mouseWheel", "x": x, "y": y, "globalX": gx, "globalY": gy, "deltaX": 0, "deltaY": num(dy * 120.0), "wheelTicksY": num(dy), "canScroll": true }));
            }
            "leave" => {
                self.host.input(w, json!({ "type": "mouseLeave", "x": -1, "y": -1 }));
                self.host.send(w, "video-ov-leave", Value::Null);
            }
            "key" => {
                let modifiers: Vec<Value> = msg
                    .get("modifiers")
                    .and_then(Value::as_array)
                    .map(|a| a.iter().filter(|m| matches!(m.as_str(), Some("shift" | "control" | "alt" | "meta"))).cloned().collect())
                    .unwrap_or_default();
                let key = msg.get("key").map_or("undefined".to_string(), js::to_string);
                self.host.input(w, json!({ "type": "keyDown", "keyCode": key, "modifiers": modifiers }));
                self.host.input(w, json!({ "type": "keyUp", "keyCode": key, "modifiers": modifiers }));
            }
            "char" => {
                if let Some(c) = msg.get("c").and_then(Value::as_str).filter(|c| !c.is_empty()) {
                    self.host.input(w, json!({ "type": "char", "keyCode": c }));
                }
            }
            "paste" => {
                if let Some(text) = msg.get("text").and_then(Value::as_str).filter(|c| !c.is_empty()) {
                    static NL: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| js::regex(r"[\r\n]+", false));
                    self.host.insert_text(w, js::trim(&NL.replace_all(text, " ")));
                }
            }
            "selectAll" => self.host.select_all(w),
            "copy" => self.host.copy(w),
            "cut" => self.host.cut(w),
            // Clicked away from the player while typing: drop focus so the page ends typing itself.
            "blur" => self.host.blur_active(w),
            _ => {}
        }
    }

    /// The mod caught up on frames: repaint.
    pub fn on_drain(&self) {
        if self.s().mod_mode && let Some(w) = self.live() {
            self.host.invalidate(w);
        }
    }

    /// The game closed (or relogged): the in-game player goes with it.
    pub fn on_disconnect(&self) {
        self.s().game = None;
        if self.s().mod_mode && let Some(w) = self.live() {
            self.destroy(w);
        }
    }

    /// The sender window of an IPC message, as `BrowserWindow.fromWebContents` finds it.
    fn sender(&self, w: WinId) -> Option<WinId> {
        (self.s().kinds.contains_key(&w) && !self.host.is_destroyed(w)).then_some(w)
    }

    /// `video-ov-interactive`: the page wants the mouse (hovered with the cursor free) or not.
    pub fn ipc_interactive(self: &Arc<Self>, sender: WinId, on: bool) {
        let Some(w) = self.sender(sender) else { return };
        let (sliding, mod_mode, win) = {
            let s = self.s();
            (s.sliding, s.mod_mode, s.win)
        };
        if sliding || (mod_mode && Some(w) == win) {
            return;
        }
        if on {
            self.host.set_ignore_mouse(w, false, false);
            self.watch_cursor(w);
        } else {
            self.host.set_ignore_mouse(w, true, true);
            self.stop_watching_cursor();
        }
    }

    /// `video-ov-bounds`: the page dragged or resized the player.
    pub fn ipc_bounds(&self, sender: WinId, b: &Value) {
        let Some(w) = self.sender(sender) else { return };
        let (sliding, mod_mode, win) = {
            let s = self.s();
            (s.sliding, s.mod_mode, s.win)
        };
        if sliding {
            return;
        }
        let (Some(x), Some(y), Some(width)) = (finite(b.get("x")), finite(b.get("y")), finite(b.get("width"))) else { return };
        if mod_mode && Some(w) == win {
            self.set_mod_bounds(x, y, width, true);
            return;
        }
        let next = self.clamp_to_display(Rect { x, y, width, height: width * 9.0 / 16.0 });
        self.host.set_bounds(w, next);
        self.save_bounds(next);
    }

    /// `video-ov-typing`: a link is being typed into the player.
    pub fn ipc_typing(&self, sender: WinId, on: bool) {
        if let Some(w) = self.sender(sender) {
            self.set_typing(w, on);
        }
    }
}
