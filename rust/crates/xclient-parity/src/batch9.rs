//! Parity calls for videoOverlay: the same recorded windows, screen and mod socket as
//! rust/parity/cases/videoOverlay.cjs, with video_overlay run on a paused tokio clock so the
//! slide, cursor check and mod slide fire in time order, as the Node case's virtual timers do.

use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use xclient_core::js;
use xclient_core::video_overlay::{BoxFuture, OverlayHost, Rect, VideoOverlay, WinId, num};

pub fn handles(name: &str) -> bool {
    name.starts_with("videoOverlay.")
}

struct Win {
    b: Rect,
    destroyed: bool,
    offscreen: bool,
}

struct World {
    world: Value,
    events: Mutex<Vec<Value>>,
    wins: Mutex<HashMap<WinId, Win>>,
    next: Mutex<WinId>,
    displays: Vec<Rect>,
    cursor: Mutex<(f64, f64)>,
    connected: Mutex<bool>,
}

fn rect(v: &Value) -> Rect {
    let n = |k: &str| js::to_number(v.get(k));
    Rect { x: n("x"), y: n("y"), width: n("width"), height: n("height") }
}

impl World {
    fn ev(&self, e: Value) {
        self.events.lock().unwrap().push(e);
    }
    fn pick_display(&self, r: Rect) -> Rect {
        let cx = r.x + r.width / 2.0;
        let cy = r.y + r.height / 2.0;
        self.displays.iter().copied().find(|d| cx >= d.x && cx < d.x + d.width && cy >= d.y && cy < d.y + d.height).unwrap_or(self.displays[0])
    }
}

impl OverlayHost for World {
    fn prepare_session(&self) {
        self.ev(json!(["session"]));
    }
    fn create_window(&self, bounds: Rect, offscreen_scale: Option<f64>) -> WinId {
        let id = {
            let mut n = self.next.lock().unwrap();
            *n += 1;
            *n
        };
        let off = offscreen_scale.is_some();
        let b = if off { Rect { x: 0.0, y: 0.0, ..bounds } } else { bounds };
        self.wins.lock().unwrap().insert(id, Win { b, destroyed: false, offscreen: off });
        let (x, y) = if off { (Value::Null, Value::Null) } else { (num(bounds.x), num(bounds.y)) };
        self.ev(json!(["new", id, { "x": x, "y": y, "width": num(bounds.width), "height": num(bounds.height), "focusable": off, "offscreen": offscreen_scale.map_or(Value::Null, num) }]));
        id
    }
    fn load_page(&self, w: WinId) -> BoxFuture<Result<(), String>> {
        self.ev(json!(["load", w]));
        let fail = self.world.get("loadFail").filter(|f| js::truthy(Some(f))).map(js::to_string);
        Box::pin(async move {
            match fail {
                Some(m) => Err(m),
                None => Ok(()),
            }
        })
    }
    fn is_destroyed(&self, w: WinId) -> bool {
        self.wins.lock().unwrap().get(&w).is_none_or(|x| x.destroyed)
    }
    fn destroy(&self, w: WinId) {
        if let Some(x) = self.wins.lock().unwrap().get_mut(&w) {
            x.destroyed = true;
        }
        self.ev(json!(["destroy", w]));
    }
    fn send(&self, w: WinId, channel: &str, payload: Value) {
        self.ev(json!(["send", w, channel, payload]));
    }
    fn show_inactive(&self, w: WinId) {
        self.ev(json!(["showInactive", w]));
    }
    fn set_ignore_mouse(&self, w: WinId, ignore: bool, forward: bool) {
        self.ev(json!(["ignoreMouse", w, ignore, forward]));
    }
    fn assert_topmost(&self, w: WinId) -> Result<(), String> {
        self.ev(json!(["topmost", w]));
        if js::truthy(self.world.get("topmostThrows")) { Err("no topmost".into()) } else { Ok(()) }
    }
    fn set_always_on_top(&self, w: WinId) {
        self.ev(json!(["alwaysOnTop", w]));
    }
    fn set_frame_rate(&self, w: WinId, fps: u32) {
        self.ev(json!(["frameRate", w, fps]));
    }
    fn get_bounds(&self, w: WinId) -> Rect {
        self.wins.lock().unwrap().get(&w).map_or(Rect { x: 0.0, y: 0.0, width: 0.0, height: 0.0 }, |x| x.b)
    }
    fn set_bounds(&self, w: WinId, r: Rect) {
        self.ev(json!(["setBounds", w, r.to_json()]));
        if let Some(x) = self.wins.lock().unwrap().get_mut(&w) {
            x.b = r;
        }
    }
    fn set_size(&self, w: WinId, width: f64, height: f64) {
        self.ev(json!(["setSize", w, num(width), num(height)]));
        if let Some(x) = self.wins.lock().unwrap().get_mut(&w) {
            x.b.width = width;
            x.b.height = height;
        }
    }
    fn set_focusable(&self, w: WinId, on: bool) {
        self.ev(json!(["focusable", w, on]));
    }
    fn focus(&self, w: WinId) {
        self.ev(json!(["focus", w]));
    }
    fn blur(&self, w: WinId) {
        self.ev(json!(["blur", w]));
    }
    fn focus_contents(&self, w: WinId) {
        self.ev(json!(["focusContents", w]));
    }
    fn input(&self, w: WinId, event: Value) {
        self.ev(json!(["input", w, event]));
    }
    fn insert_text(&self, w: WinId, text: &str) {
        self.ev(json!(["insertText", w, text]));
    }
    fn select_all(&self, w: WinId) {
        self.ev(json!(["selectAll", w]));
    }
    fn copy(&self, w: WinId) {
        self.ev(json!(["copy", w]));
    }
    fn cut(&self, w: WinId) {
        self.ev(json!(["cut", w]));
    }
    fn blur_active(&self, w: WinId) {
        self.ev(json!(["blurActive", w]));
    }
    fn invalidate(&self, w: WinId) {
        self.ev(json!(["invalidate", w]));
    }
    fn display_matching(&self, r: Rect) -> Rect {
        self.ev(json!(["displayMatching", r.to_json()]));
        self.pick_display(r)
    }
    fn primary_display(&self) -> Rect {
        self.displays[0]
    }
    fn primary_scale(&self) -> f64 {
        self.world.get("scale").filter(|s| !s.is_null()).map_or(1.0, |s| js::to_number(Some(s)))
    }
    fn cursor(&self) -> (f64, f64) {
        *self.cursor.lock().unwrap()
    }
    fn game_display_bounds(&self) -> BoxFuture<Result<Rect, String>> {
        self.ev(json!(["gameDisplay"]));
        let d = self.world.get("gameDisplay").filter(|d| js::truthy(Some(d))).map(rect);
        Box::pin(async move { d.ok_or_else(|| "no game window".to_string()) })
    }
    fn accent_color(&self) -> Value {
        self.world.get("accent").cloned().unwrap_or(Value::Null)
    }
    fn game_pid(&self) -> Option<u32> {
        self.world.get("gamePid").and_then(Value::as_u64).map(|p| p as u32)
    }
    fn focus_process(&self, pid: u32) {
        self.ev(json!(["focusProcess", pid]));
    }
    fn bridge_connected(&self) -> bool {
        *self.connected.lock().unwrap()
    }
    fn bridge_send(&self, msg: Value) {
        self.ev(json!(["bridge", msg]));
    }
    fn bridge_needs_full_frame(&self) {
        self.ev(json!(["fullFrame"]));
    }
    fn bridge_send_frame(&self, bitmap: &[u8], full_w: i64, full_h: i64, r: (i64, i64, i64, i64)) {
        self.ev(json!(["frame", bitmap.len(), full_w, full_h, { "x": r.0, "y": r.1, "width": r.2, "height": r.3 }]));
    }
}

pub fn call(name: &str, args: &[Value]) -> Result<Value, String> {
    match name {
        "videoOverlay.run" => run(args),
        other => Err(format!("unknown call {other}")),
    }
}

fn run(args: &[Value]) -> Result<Value, String> {
    let dir = js::or_empty(args.first());
    let app_data = js::path_join(&dir, "appdata");
    let world = args.get(2).cloned().unwrap_or(json!({}));
    let displays: Vec<Rect> = world.get("displays").and_then(Value::as_array).map_or_else(|| vec![Rect { x: 0.0, y: 0.0, width: 1920.0, height: 1080.0 }], |a| a.iter().map(rect).collect());
    let cursor = world.get("cursor").map_or((0.0, 0.0), |c| (js::to_number(c.get("x")), js::to_number(c.get("y"))));
    let host = Arc::new(World {
        world: world.clone(),
        events: Mutex::new(Vec::new()),
        wins: Mutex::new(HashMap::new()),
        next: Mutex::new(0),
        displays,
        cursor: Mutex::new(cursor),
        connected: Mutex::new(js::truthy(world.get("connected"))),
    });
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().start_paused(true).build().map_err(|e| e.to_string())?;
    let ov = VideoOverlay::new(&app_data, host.clone());
    let settle = || async {
        for _ in 0..50 {
            tokio::task::yield_now().await;
        }
    };
    let mut out = Vec::new();
    for s in args.get(1).and_then(Value::as_array).cloned().unwrap_or_default() {
        let w = s.get("w").and_then(Value::as_u64).unwrap_or(0);
        let r = rt.block_on(async {
            let r = match s.get("op").and_then(Value::as_str).unwrap_or("") {
                "play" => match ov.play(s.get("url").unwrap_or(&Value::Null)).await {
                    Ok(v) => v,
                    Err(m) => json!({ "threw": m }),
                },
                "stop" => ov.stop(),
                "mod" => {
                    ov.on_mod_message(s.get("msg").unwrap_or(&Value::Null));
                    Value::Null
                }
                "drain" => {
                    ov.on_drain();
                    Value::Null
                }
                "disconnect" => {
                    ov.on_disconnect();
                    Value::Null
                }
                "interactive" => {
                    ov.ipc_interactive(w, js::truthy(s.get("on")));
                    Value::Null
                }
                "bounds" => {
                    ov.ipc_bounds(w, s.get("b").unwrap_or(&Value::Null));
                    Value::Null
                }
                "typing" => {
                    ov.ipc_typing(w, js::truthy(s.get("on")));
                    Value::Null
                }
                "dismiss" => {
                    ov.dismiss();
                    Value::Null
                }
                "paint" => {
                    // Only the off-screen (mod) player paints.
                    let off = host.wins.lock().unwrap().get(&w).is_some_and(|x| x.offscreen);
                    if off {
                        let size = s.get("size").cloned().unwrap_or(Value::Null);
                        let len = js::to_number(s.get("len")) as usize;
                        ov.on_paint(w, rect(&s["dirty"]), (js::to_number(size.get("width")), js::to_number(size.get("height"))), &vec![0u8; len]);
                    }
                    Value::Null
                }
                "close" => {
                    let alive = host.wins.lock().unwrap().get(&w).is_some_and(|x| !x.destroyed);
                    if alive {
                        host.destroy(w);
                        ov.on_closed(w);
                    }
                    Value::Null
                }
                "wait" => {
                    let ms = js::to_number(s.get("ms")) as u64;
                    let end = tokio::time::Instant::now() + Duration::from_millis(ms);
                    tokio::time::sleep_until(end).await;
                    Value::Null
                }
                "cursor" => {
                    *host.cursor.lock().unwrap() = (js::to_number(s.get("x")), js::to_number(s.get("y")));
                    Value::Null
                }
                "connected" => {
                    *host.connected.lock().unwrap() = js::truthy(s.get("on"));
                    Value::Null
                }
                other => return Err(format!("unknown op {other}")),
            };
            settle().await;
            Ok(r)
        })?;
        out.push(json!([r, std::mem::take(&mut *host.events.lock().unwrap())]));
    }
    Ok(json!(out))
}
