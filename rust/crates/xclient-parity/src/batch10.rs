//! Parity calls for modMenu: the same recorded windows, helpers and virtual timers as
//! rust/parity/cases/modMenu.cjs. Timers fire in (time, creation) order like the Node case's,
//! with every runnable task let run in between.

use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use xclient_core::js;
use xclient_core::mod_menu::{MenuHost, ModMenu, TimerFn, TimerId};
use xclient_core::video_overlay::{BoxFuture, WinId};

pub fn handles(name: &str) -> bool {
    name.starts_with("modMenu.")
}

const NOW: f64 = 1_760_000_000_000.0;

struct Win {
    destroyed: bool,
    visible: bool,
    b: Value,
    main: bool,
}

struct Timer {
    id: TimerId,
    at: f64,
    every: f64,
    seq: u64,
    f: TimerFn,
}

struct World {
    world: Mutex<Value>,
    events: Mutex<Vec<Value>>,
    wins: Mutex<HashMap<WinId, Win>>,
    order: Mutex<Vec<WinId>>,
    next: Mutex<WinId>,
    focused: Mutex<Option<WinId>>,
    now: Mutex<f64>,
    timers: Mutex<Vec<Timer>>,
    seq: Mutex<u64>,
    hook_started: Mutex<bool>,
    shortcuts: Mutex<usize>,
    probe: Mutex<bool>,
}

fn ready<T: Send + 'static>(v: T) -> BoxFuture<T> {
    Box::pin(async move { v })
}

impl World {
    fn ev(&self, e: Value) {
        self.events.lock().unwrap().push(e);
    }
    fn w(&self, k: &str) -> Option<Value> {
        self.world.lock().unwrap().get(k).cloned().filter(|v| !v.is_null())
    }
    fn flag(&self, k: &str) -> bool {
        js::truthy(self.w(k).as_ref())
    }
    fn displays(&self) -> Vec<Value> {
        self.w("displays").and_then(|d| d.as_array().cloned()).unwrap_or_else(|| {
            vec![json!({ "bounds": { "x": 0, "y": 0, "width": 1920, "height": 1080 }, "workArea": { "x": 0, "y": 0, "width": 1920, "height": 1040 } })]
        })
    }
    fn add_win(&self, main: bool, b: Value) -> WinId {
        let id = {
            let mut n = self.next.lock().unwrap();
            *n += 1;
            *n
        };
        self.wins.lock().unwrap().insert(id, Win { destroyed: false, visible: main, b, main });
        self.order.lock().unwrap().push(id);
        id
    }
    fn win<R>(&self, w: WinId, f: impl FnOnce(&mut Win) -> R) -> Option<R> {
        self.wins.lock().unwrap().get_mut(&w).map(f)
    }
    /// The earliest timer due by `end` (all of them when None), taken off the list (an
    /// interval goes back on at its next time).
    fn take_due(&self, end: Option<f64>) -> Option<TimerFn> {
        let mut ts = self.timers.lock().unwrap();
        let i = ts.iter().enumerate().min_by(|a, b| a.1.at.total_cmp(&b.1.at).then(a.1.seq.cmp(&b.1.seq))).map(|(i, _)| i)?;
        if end.is_some_and(|e| ts[i].at > e) {
            return None;
        }
        *self.now.lock().unwrap() = ts[i].at;
        let f = ts[i].f.clone();
        if ts[i].every > 0.0 {
            ts[i].at += ts[i].every;
        } else {
            ts.remove(i);
        }
        Some(f)
    }
}

impl MenuHost for World {
    fn now(&self) -> f64 {
        *self.now.lock().unwrap()
    }
    fn set_timer(&self, ms: u64, repeat: bool, f: TimerFn) -> TimerId {
        let seq = {
            let mut s = self.seq.lock().unwrap();
            *s += 1;
            *s
        };
        let at = self.now() + ms as f64;
        self.timers.lock().unwrap().push(Timer { id: seq, at, every: if repeat { ms as f64 } else { 0.0 }, seq, f });
        seq
    }
    fn clear_timer(&self, id: TimerId) {
        self.timers.lock().unwrap().retain(|t| t.id != id);
    }
    fn create_window(&self, kind: &str, bounds: Option<&Value>) -> WinId {
        let (b, rec) = match bounds {
            Some(b) => (b.clone(), json!({ "kind": kind, "x": b["x"], "y": b["y"], "width": b["width"], "height": b["height"] })),
            None => (json!({ "x": 0, "y": 0, "width": 1000, "height": 680 }), json!({ "kind": kind, "x": null, "y": null, "width": 1000, "height": 680 })),
        };
        let id = self.add_win(false, json!({ "x": b["x"], "y": b["y"], "width": b["width"], "height": b["height"] }));
        self.ev(json!(["new", id, rec]));
        id
    }
    fn load_file(&self, w: WinId, file: &str) {
        self.ev(json!(["load", w, file]));
    }
    fn is_destroyed(&self, w: WinId) -> bool {
        self.win(w, |x| x.destroyed).unwrap_or(true)
    }
    fn is_visible(&self, w: WinId) -> bool {
        self.win(w, |x| x.visible).unwrap_or(false)
    }
    fn is_focused(&self, w: WinId) -> bool {
        *self.focused.lock().unwrap() == Some(w)
    }
    fn focused_window(&self) -> Option<WinId> {
        let f = (*self.focused.lock().unwrap())?;
        self.wins.lock().unwrap().contains_key(&f).then_some(f)
    }
    fn main_windows(&self) -> Vec<WinId> {
        let order = self.order.lock().unwrap().clone();
        order.into_iter().filter(|w| self.win(*w, |x| x.main && !x.destroyed).unwrap_or(false)).collect()
    }
    fn set_closable(&self, w: WinId) {
        self.ev(json!(["closable", w]));
    }
    fn destroy(&self, w: WinId) {
        self.win(w, |x| x.destroyed = true);
        self.ev(json!(["destroy", w]));
    }
    fn show(&self, w: WinId) {
        self.win(w, |x| x.visible = true);
        self.ev(json!(["show", w]));
    }
    fn show_inactive(&self, w: WinId) {
        self.win(w, |x| x.visible = true);
        self.ev(json!(["showInactive", w]));
    }
    fn hide(&self, w: WinId) {
        self.win(w, |x| x.visible = false);
        self.ev(json!(["hide", w]));
    }
    fn focus(&self, w: WinId) {
        *self.focused.lock().unwrap() = Some(w);
        self.ev(json!(["focus", w]));
    }
    fn get_bounds(&self, w: WinId) -> Value {
        self.win(w, |x| x.b.clone()).unwrap_or(Value::Null)
    }
    fn set_bounds(&self, w: WinId, b: Value) {
        self.ev(json!(["setBounds", w, b]));
        self.win(w, |x| x.b = b);
    }
    fn set_ignore_mouse(&self, w: WinId, ignore: bool, forward: bool) {
        self.ev(json!(["ignoreMouse", w, ignore, forward]));
    }
    fn set_focusable(&self, w: WinId, on: bool) {
        self.ev(json!(["focusable", w, on]));
    }
    fn set_menu_bar_visibility(&self, w: WinId, on: bool) {
        self.ev(json!(["menuBar", w, on]));
    }
    fn remove_menu(&self, w: WinId) {
        self.ev(json!(["removeMenu", w]));
    }
    fn set_auto_hide_menu_bar(&self, w: WinId, on: bool) {
        self.ev(json!(["autoHide", w, on]));
    }
    fn set_always_on_top(&self, w: WinId, level: &str, relative: Option<i32>) {
        self.ev(json!(["onTop", w, level, relative]));
    }
    fn set_visible_on_all_workspaces(&self, w: WinId) {
        self.ev(json!(["allWorkspaces", w]));
    }
    fn send(&self, w: WinId, channel: &str, payload: Value) {
        self.ev(json!(["send", w, channel, payload]));
    }
    fn exec_js(&self, w: WinId, code: &str) {
        self.ev(json!(["exec", w, code]));
    }
    fn ask_renderer(&self, w: WinId, channel: &str, payload: Value) -> BoxFuture<Option<Value>> {
        self.ev(json!(["send", w, channel, payload]));
        let reply = self.world.lock().unwrap().get("rendererReply").cloned().unwrap_or(Value::Null);
        if reply == json!("timeout") {
            let sleep = self.sleep(20000);
            return Box::pin(async move {
                sleep.await;
                None
            });
        }
        ready(Some(reply))
    }
    fn primary_display(&self) -> Result<Value, String> {
        if self.flag("noPrimary") {
            return Err("no display".into());
        }
        Ok(self.displays()[0]["bounds"].clone())
    }
    fn display_nearest(&self, x: f64, y: f64) -> Result<Value, String> {
        self.ev(json!(["nearest", { "x": xclient_core::video_overlay::num(x), "y": xclient_core::video_overlay::num(y) }]));
        let ds = self.displays();
        let n = |d: &Value, k: &str| js::to_number(d["bounds"].get(k));
        Ok(ds.iter().find(|d| x >= n(d, "x") && x < n(d, "x") + n(d, "width") && y >= n(d, "y") && y < n(d, "y") + n(d, "height")).cloned().unwrap_or_else(|| ds[0].clone()))
    }
    fn game_pid(&self) -> Option<f64> {
        self.w("gamePid").map(|p| js::to_number(Some(&p))).filter(|p| *p != 0.0)
    }
    fn own_pid(&self) -> f64 {
        -1.0
    }
    fn query_game_focus(&self, pid: f64) -> BoxFuture<Result<Value, String>> {
        self.ev(json!(["queryFocus", pid as i64]));
        if self.flag("focusThrows") {
            return ready(Err("no focus".into()));
        }
        ready(Ok(json!({ "relatedPids": self.w("related").unwrap_or(json!([])), "gameFocused": self.w("gameFocused").unwrap_or(json!(false)) })))
    }
    fn foreground_pid(&self) -> BoxFuture<Result<f64, String>> {
        self.ev(json!(["foreground"]));
        if self.flag("fgThrows") {
            return ready(Err("no fg".into()));
        }
        ready(Ok(self.w("fg").map_or(0.0, |v| js::to_number(Some(&v)))))
    }
    fn focus_and_send_escape(&self, pid: f64) -> BoxFuture<Result<Value, String>> {
        self.ev(json!(["escape", pid as i64]));
        if self.flag("escapeThrows") {
            return ready(Err("no escape".into()));
        }
        ready(Ok(self.world.lock().unwrap().get("escapeOk").cloned().filter(|v| !v.is_null()).unwrap_or(json!(true))))
    }
    fn focus_and_send_key(&self, pid: f64, vk: &Value) -> BoxFuture<Result<Value, String>> {
        self.ev(json!(["sendKey", pid as i64, vk]));
        ready(Ok(json!(true)))
    }
    fn main_window_bounds(&self, pid: f64) -> BoxFuture<Result<Value, String>> {
        self.ev(json!(["mainBounds", pid as i64]));
        ready(Ok(self.w("gameRect").unwrap_or(Value::Null)))
    }
    fn start_fps_probe(&self, pid: f64) {
        self.ev(json!(["probeStart", pid as i64]));
        *self.probe.lock().unwrap() = true;
    }
    fn stop_fps_probe(&self) {
        self.ev(json!(["probeStop"]));
        *self.probe.lock().unwrap() = false;
    }
    fn ps_host_stop(&self) {
        self.ev(json!(["psStop"]));
    }
    fn hook_available(&self) -> bool {
        !self.flag("noHook")
    }
    fn hook_start(&self) -> Result<(), String> {
        self.ev(json!(["hookStart"]));
        if self.flag("hookThrows") {
            return Err("hook failed".into());
        }
        *self.hook_started.lock().unwrap() = true;
        Ok(())
    }
    fn hook_stop(&self) {
        self.ev(json!(["hookStop"]));
        *self.hook_started.lock().unwrap() = false;
    }
    fn register_shortcut(&self, accel: &str) {
        self.ev(json!(["shortcut", accel]));
        *self.shortcuts.lock().unwrap() += 1;
    }
    fn unregister_all_shortcuts(&self) {
        self.ev(json!(["unregisterAll"]));
        *self.shortcuts.lock().unwrap() = 0;
    }
    fn sync_overlay_locks(&self, armor: bool, fps: bool) {
        self.ev(json!(["locks", armor, fps]));
    }
    fn write_session_bridge(&self, start: &Value) {
        self.ev(json!(["sessionBridge", start]));
    }
    fn read_armor_bridge(&self) -> Value {
        self.w("armor").unwrap_or(Value::Null)
    }
    fn read_fps_bridge(&self) -> Value {
        self.w("fpsBridge").unwrap_or(Value::Null)
    }
    fn fabric_hud_supported(&self, mc: &str, loader: &str) -> bool {
        self.ev(json!(["fabricSupported", mc, loader]));
        self.flag("fabricSupported")
    }
    fn load_appearance(&self) -> Result<Value, String> {
        if self.flag("appearanceThrows") {
            return Err("bad appearance".into());
        }
        Ok(json!({ "militaryTime": self.w("military").unwrap_or(json!(false)), "accent": "violet" }))
    }
    fn accent_css(&self, prefs: &Value) -> String {
        format!("css:{}", js::to_string(&prefs["accent"]))
    }
    fn font_state(&self) -> Result<Value, String> {
        if self.flag("fontThrows") {
            return Err("fonts gone".into());
        }
        Ok(json!({ "id": self.w("fontId").unwrap_or(json!("minecraft")), "fonts": ["minecraft", "inter"] }))
    }
    fn apply_font(&self, id: &Value) -> Result<Value, String> {
        self.ev(json!(["applyFont", id]));
        if self.flag("applyFontThrows") {
            return Err("font broke".into());
        }
        let s = if id.is_null() { "undefined".to_string() } else { js::to_string(id) };
        Ok(self.w("fontResult").unwrap_or_else(|| json!({ "ok": true, "id": s, "message": format!("Font {s}") })))
    }
    fn shader_menu_state(&self) -> Result<Value, String> {
        if self.flag("shaderStateThrows") {
            return Err("shaderpacks unreadable".into());
        }
        Ok(json!({ "packs": ["A.zip"], "active": null, "irisInstalled": self.w("iris").unwrap_or(json!(true)), "reloadKey": "R" }))
    }
    fn set_active_shader(&self, name: Option<&str>) -> Result<Value, String> {
        self.ev(json!(["setShader", name]));
        if self.flag("setShaderThrows") {
            return Err("iris.properties locked".into());
        }
        Ok(self.w("shaderResult").unwrap_or(json!({ "ok": true })))
    }
    fn iris_key(&self, which: &str) -> Result<Value, String> {
        self.ev(json!(["irisKey", which]));
        let vk = match self.world.lock().unwrap().get("irisVk") {
            None => json!(82),
            Some(v) => v.clone(),
        };
        Ok(json!({ "vk": vk }))
    }
    fn normalize_address(&self, address: &Value) -> Result<Value, String> {
        if self.flag("serversThrow") {
            return Err("servers broke".into());
        }
        Ok(match address {
            Value::String(s) => json!(js::trim(s).to_lowercase()),
            _ => json!(""),
        })
    }
    fn save_last_server(&self, ip: &str) {
        self.ev(json!(["saveServer", ip]));
    }
    fn load_last_server(&self) -> Result<Value, String> {
        Ok(self.w("lastServer").unwrap_or(Value::Null))
    }
}

pub fn call(name: &str, args: &[Value]) -> Result<Value, String> {
    match name {
        "modMenu.run" => run(args),
        other => Err(format!("unknown call {other}")),
    }
}

fn run(args: &[Value]) -> Result<Value, String> {
    let dir = js::or_empty(args.first());
    let app_data = js::path_join(&dir, "appdata");
    let world0 = args.get(2).cloned().unwrap_or(json!({}));
    let host = Arc::new(World {
        world: Mutex::new(world0.clone()),
        events: Mutex::new(vec![]),
        wins: Mutex::new(HashMap::new()),
        order: Mutex::new(vec![]),
        next: Mutex::new(0),
        focused: Mutex::new(world0.get("focusWin").and_then(Value::as_u64)),
        now: Mutex::new(NOW),
        timers: Mutex::new(vec![]),
        seq: Mutex::new(0),
        hook_started: Mutex::new(false),
        shortcuts: Mutex::new(0),
        probe: Mutex::new(false),
    });
    let mains = world0.get("mains").and_then(Value::as_u64).unwrap_or(1);
    for _ in 0..mains {
        host.add_win(true, json!({ "x": 0, "y": 0, "width": 1280, "height": 800 }));
    }
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    let m = ModMenu::new(&app_data, host.clone());
    let settle = || {
        rt.block_on(async {
            for _ in 0..200 {
                tokio::task::yield_now().await;
            }
        })
    };
    let fire = |end: Option<f64>| -> bool {
        match host.take_due(end) {
            Some(f) => {
                rt.block_on(async { f() });
                settle();
                true
            }
            None => false,
        }
    };
    // Run an async call to the end, firing timers in order while it waits.
    let drive = |fut: BoxFuture<Value>| -> Value {
        let slot: Arc<Mutex<Option<Value>>> = Arc::new(Mutex::new(None));
        let s2 = slot.clone();
        rt.block_on(async move {
            xclient_core::mod_menu::spawn_eager(async move {
                let v = fut.await;
                *s2.lock().unwrap() = Some(v);
            });
        });
        for _ in 0..400 {
            settle();
            if slot.lock().unwrap().is_some() || !fire(None) {
                break;
            }
        }
        settle();
        slot.lock().unwrap().take().unwrap_or(json!({ "pending": true }))
    };
    let take = |r: Value| json!([r, std::mem::take(&mut *host.events.lock().unwrap())]);
    let mut out = Vec::new();
    rt.block_on(async { m.init() });
    settle();
    out.push(take(Value::Null));
    let file = js::path_join(&app_data, r".xclient\mod-menu.json");
    for st in args.get(1).and_then(Value::as_array).cloned().unwrap_or_default() {
        let g = |k: &str| st.get(k).cloned().unwrap_or(Value::Null);
        let op = st.get("op").and_then(Value::as_str).unwrap_or("").to_string();
        let mm = m.clone();
        let r = match op.as_str() {
            "ipc" => {
                let (ch, payload) = (js::to_string(&g("ch")), g("payload"));
                drive(Box::pin(async move { mm.ipc(&ch, &payload).await }))
            }
            "started" => {
                rt.block_on(async { m.on_game_started() });
                Value::Null
            }
            "closed" => {
                rt.block_on(async { m.on_game_closed() });
                Value::Null
            }
            "show" => {
                rt.block_on(async { m.show_menu() });
                Value::Null
            }
            "hide" => {
                let o = g("opts");
                drive(Box::pin(async move {
                    mm.hide_menu(js::truthy(o.get("keepAdjusting")), js::truthy(o.get("lostFocus"))).await;
                    Value::Null
                }))
            }
            "toggle" => {
                rt.block_on(async { m.toggle_menu() });
                Value::Null
            }
            "appearance" => {
                m.refresh_overlay_appearance();
                Value::Null
            }
            "server" => {
                m.set_connected_server(&g("address"));
                Value::Null
            }
            "context" => {
                rt.block_on(async { m.set_launch_context(&g("opts")) });
                Value::Null
            }
            "crosshair" => rt.block_on(async { m.apply_crosshair_prefs(&g("patch")) }),
            "keyLabel" => json!(m.key_label(js::to_number(st.get("code")))),
            "resolve" => drive(Box::pin(async move { mm.resolve_game_display_bounds().await })),
            "dispose" => {
                m.dispose();
                Value::Null
            }
            "key" | "keyup" | "mouse" => {
                if *host.hook_started.lock().unwrap() && m.hook_listening() {
                    rt.block_on(async {
                        match op.as_str() {
                            "key" => m.on_key_down(js::to_number(st.get("code"))),
                            "keyup" => m.on_key_up(js::to_number(st.get("code"))),
                            _ => m.on_mouse_down(&g("button")),
                        }
                    });
                }
                Value::Null
            }
            "shortcut" => {
                let i = st.get("i").and_then(Value::as_u64).unwrap_or(0) as usize;
                if i < *host.shortcuts.lock().unwrap() {
                    rt.block_on(async { m.on_shortcut() });
                }
                Value::Null
            }
            "fps" => {
                if *host.probe.lock().unwrap() {
                    m.on_probe_fps(&g("value"));
                }
                Value::Null
            }
            "wait" => {
                let end = host.now() + js::to_number(st.get("ms"));
                while fire(Some(end)) {}
                *host.now.lock().unwrap() = end;
                Value::Null
            }
            "set" => {
                let w = g("w");
                if let (Value::Object(cur), Value::Object(new)) = (&mut *host.world.lock().unwrap(), &w) {
                    for (k, v) in new {
                        cur.insert(k.clone(), v.clone());
                    }
                }
                if let Some(f) = w.get("focusWin") {
                    *host.focused.lock().unwrap() = f.as_u64();
                }
                Value::Null
            }
            "close" => {
                let w = st.get("w").and_then(Value::as_u64).unwrap_or(0);
                if host.win(w, |x| !x.destroyed).unwrap_or(false) {
                    host.destroy(w);
                    m.on_closed(w);
                }
                Value::Null
            }
            "file" => {
                let _ = std::fs::create_dir_all(js::dirname(&file));
                let t = g("text");
                let text = match &t {
                    Value::String(s) => s.clone(),
                    other => js::stringify(other, 2),
                };
                let _ = std::fs::write(&file, text);
                Value::Null
            }
            other => return Err(format!("unknown op {other}")),
        };
        settle();
        out.push(take(r));
    }
    m.dispose();
    let _: Map<String, Value> = Map::new();
    Ok(json!(out))
}
