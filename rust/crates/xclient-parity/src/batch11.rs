//! Parity calls for discordPresence: the same recorded `discord-rpc` stub and virtual timers as
//! rust/parity/cases/discordPresence.cjs, the real privacy module on the fixture.

use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use xclient_core::discord_presence::{DiscordPresence, PresenceHost, RpcConn};
use xclient_core::js;
use xclient_core::mod_menu::{TimerFn, TimerId};
use xclient_core::video_overlay::BoxFuture;

pub fn handles(name: &str) -> bool {
    name.starts_with("discordPresence.") || name.starts_with("win32.")
}

/// rust/parity/live/win32.cjs: the Win32 helpers on this machine.
fn win32_call(name: &str, args: &[Value]) -> Result<Value, String> {
    use xclient_core::win32;
    let pid = args.first().and_then(Value::as_u64).unwrap_or(0) as u32;
    Ok(match name {
        "win32.foregroundPid" => json!(win32::get_foreground_pid()),
        "win32.queryGameFocus" => win32::query_game_focus(pid),
        "win32.mainWindowBounds" => win32::get_main_window_bounds(pid),
        other => return Err(format!("unknown call {other}")),
    })
}

const NOW: f64 = 1_760_000_000_000.0;

struct Timer {
    id: TimerId,
    at: f64,
    every: f64,
    f: TimerFn,
}

struct World {
    world: Arc<Mutex<Value>>,
    app_data: String,
    events: Arc<Mutex<Vec<Value>>>,
    now: Mutex<f64>,
    timers: Mutex<Vec<Timer>>,
    seq: Mutex<u64>,
    logins: Mutex<Vec<Value>>,
    clients: Mutex<u64>,
}

struct Conn {
    n: u64,
    events: Arc<Mutex<Vec<Value>>>,
    world: Arc<Mutex<Value>>,
}

impl RpcConn for Conn {
    fn set_activity(&self, payload: Value) -> BoxFuture<Result<(), String>> {
        self.events.lock().unwrap().push(json!(["setActivity", self.n, payload]));
        let fails = self.world.lock().unwrap().get("activityFails").filter(|v| js::truthy(Some(v))).map(js::to_string);
        let r = match fails {
            Some(m) => Err(m),
            None => Ok(()),
        };
        Box::pin(async move { r })
    }
    fn clear_activity(&self) -> BoxFuture<Result<(), String>> {
        self.events.lock().unwrap().push(json!(["clearActivity", self.n]));
        Box::pin(async { Ok(()) })
    }
    fn destroy(&self) {
        self.events.lock().unwrap().push(json!(["destroy", self.n]));
    }
}

impl World {
    fn ev(&self, e: Value) {
        self.events.lock().unwrap().push(e);
    }
    fn take_due(&self, end: f64) -> Option<TimerFn> {
        let mut ts = self.timers.lock().unwrap();
        let i = ts.iter().enumerate().min_by(|a, b| a.1.at.total_cmp(&b.1.at).then(a.1.id.cmp(&b.1.id))).map(|(i, _)| i)?;
        if ts[i].at > end {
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

impl PresenceHost for World {
    fn now(&self) -> f64 {
        *self.now.lock().unwrap()
    }
    fn set_timer(&self, ms: u64, repeat: bool, f: TimerFn) -> TimerId {
        let id = {
            let mut s = self.seq.lock().unwrap();
            *s += 1;
            *s
        };
        let at = self.now() + ms as f64;
        self.timers.lock().unwrap().push(Timer { id, at, every: if repeat { ms as f64 } else { 0.0 }, f });
        id
    }
    fn clear_timer(&self, id: TimerId) {
        self.timers.lock().unwrap().retain(|t| t.id != id);
    }
    fn local_only(&self) -> bool {
        xclient_core::privacy::is_local_only(Some(std::path::Path::new(&self.app_data)))
    }
    fn register(&self, id: &str) {
        self.ev(json!(["register", id]));
    }
    fn connect(&self, client_id: &str) -> BoxFuture<Result<(u64, Arc<dyn RpcConn>), String>> {
        let n = {
            let mut c = self.clients.lock().unwrap();
            *c += 1;
            *c
        };
        self.ev(json!(["client", "ipc"]));
        self.ev(json!(["login", n, client_id]));
        let mode = {
            let mut l = self.logins.lock().unwrap();
            if l.is_empty() { self.world.lock().unwrap().get("login").cloned().unwrap_or(json!("ok")) } else { l.remove(0) }
        };
        let conn: Arc<dyn RpcConn> = Arc::new(Conn { n, events: self.events.clone(), world: self.world.clone() });
        match mode.as_str() {
            Some("ok") => Box::pin(async move { Ok((n, conn)) }),
            Some("hang") => Box::pin(std::future::pending()),
            _ => {
                let m = js::to_string(&mode);
                Box::pin(async move { Err(m) })
            }
        }
    }
    fn client_id(&self) -> String {
        xclient_core::discord_presence::BUILT_IN_CLIENT_ID.into()
    }
}

pub fn call(name: &str, args: &[Value]) -> Result<Value, String> {
    match name {
        "discordPresence.run" => run(args),
        other if other.starts_with("win32.") => win32_call(other, args),
        other => Err(format!("unknown call {other}")),
    }
}

fn run(args: &[Value]) -> Result<Value, String> {
    let dir = js::or_empty(args.first());
    let app_data = js::path_join(&dir, "appdata");
    let world0 = args.get(2).cloned().unwrap_or(json!({}));
    let host = Arc::new(World {
        world: Arc::new(Mutex::new(world0.clone())),
        app_data: app_data.clone(),
        events: Arc::new(Mutex::new(vec![])),
        now: Mutex::new(NOW),
        timers: Mutex::new(vec![]),
        seq: Mutex::new(0),
        logins: Mutex::new(world0.get("logins").and_then(Value::as_array).cloned().unwrap_or_default()),
        clients: Mutex::new(0),
    });
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    let settle = || {
        rt.block_on(async {
            for _ in 0..200 {
                tokio::task::yield_now().await;
            }
        })
    };
    let p = rt.block_on(async { DiscordPresence::new(&app_data, host.clone()) });
    let mut out = Vec::new();
    for st in args.get(1).and_then(Value::as_array).cloned().unwrap_or_default() {
        let g = |k: &str| st.get(k).cloned().unwrap_or(Value::Null);
        let r = rt.block_on(async {
            match st.get("op").and_then(Value::as_str).unwrap_or("") {
                "start" => {
                    p.start();
                    Ok(Value::Null)
                }
                "update" => {
                    p.update_activity(&g("partial"));
                    Ok(Value::Null)
                }
                "enable" => Ok(p.set_enabled(js::truthy(st.get("on")))),
                "status" => Ok(p.get_status()),
                "load" => Ok(p.load_settings()),
                "save" => Ok(p.save_settings(&g("patch"))),
                "stop" => {
                    p.stop();
                    Ok(Value::Null)
                }
                "disconnect" => {
                    let total = *host.clients.lock().unwrap();
                    let n = st.get("n").and_then(Value::as_u64).unwrap_or(total);
                    if n >= 1 && n <= total {
                        p.on_disconnected(n);
                    }
                    Ok(Value::Null)
                }
                "wait" | "set" | "privacy" => Ok(Value::Null),
                other => Err(format!("unknown op {other}")),
            }
        })?;
        match st.get("op").and_then(Value::as_str).unwrap_or("") {
            "wait" => {
                let end = host.now() + js::to_number(st.get("ms"));
                while let Some(f) = host.take_due(end) {
                    rt.block_on(async { f() });
                    settle();
                }
                *host.now.lock().unwrap() = end;
            }
            "set" => {
                let w = g("w");
                if let (Value::Object(cur), Value::Object(new)) = (&mut *host.world.lock().unwrap(), &w) {
                    for (k, v) in new {
                        cur.insert(k.clone(), v.clone());
                    }
                }
                if let Some(l) = w.get("logins").and_then(Value::as_array) {
                    *host.logins.lock().unwrap() = l.clone();
                }
            }
            "privacy" => {
                let d = js::path_join(&app_data, ".xclient");
                let _ = std::fs::create_dir_all(&d);
                let _ = std::fs::write(js::path_join(&d, "privacy.json"), json!({ "localOnly": g("localOnly") }).to_string());
            }
            _ => {}
        }
        settle();
        out.push(json!([r, std::mem::take(&mut *host.events.lock().unwrap())]));
    }
    rt.block_on(async { p.stop() });
    Ok(json!(out))
}
