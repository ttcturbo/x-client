//! Parity calls for appUpdate: the same recorded PowerShell, frozen clock and progress
//! normalising as rust/parity/cases/appUpdate.cjs, the real feed and download from the mock
//! server.

use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use xclient_core::app_update::{AppUpdate, UpdateHost, is_newer};
use xclient_core::js;
use xclient_core::mod_menu::{TimerFn, TimerId};

pub fn handles(name: &str) -> bool {
    name.starts_with("appUpdate.")
}

const NOW: f64 = 1_760_000_000_000.0;

struct World {
    world: Value,
    dir: String,
    events: Mutex<Vec<Value>>,
    timers: Mutex<u64>,
    /// register() hands appUpdate the window's send; before that it tells no one.
    registered: std::sync::atomic::AtomicBool,
}

fn progress_of(v: &mut Value) {
    if let Some(p) = v.get_mut("progress") {
        *p = if p.as_f64() == Some(1.0) { json!(1) } else { json!("part") };
    }
}

impl World {
    fn ev(&self, e: Value) {
        let mut ev = self.events.lock().unwrap();
        if e[0] == json!("notify") && ev.last() == Some(&e) {
            return;
        }
        ev.push(e);
    }
}

impl UpdateHost for World {
    fn is_packaged(&self) -> bool {
        self.world.get("packaged") != Some(&json!(false))
    }
    fn exe_path(&self) -> String {
        js::or_empty(self.world.get("exe"))
    }
    fn version(&self) -> String {
        self.world.get("version").and_then(Value::as_str).unwrap_or("1.0.0").into()
    }
    fn app_data(&self) -> String {
        js::path_join(&self.dir, "appdata")
    }
    fn temp_dir(&self) -> String {
        js::path_join(&self.dir, "temp")
    }
    fn now(&self) -> f64 {
        NOW
    }
    fn pid(&self) -> u32 {
        4242
    }
    fn notify(&self, state: &Value) {
        if !self.registered.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        let mut s = state.clone();
        progress_of(&mut s);
        self.ev(json!(["notify", s]));
    }
    fn spawn_powershell(&self, args: &[String]) -> Result<(), String> {
        if js::truthy(self.world.get("spawnThrows")) {
            return Err("spawn EPERM".into());
        }
        let args: Vec<String> = args.iter().map(|a| a.replace("$pidWait = 4242", "$pidWait = PID")).collect();
        self.ev(json!(["spawn", "powershell.exe", args, true, true]));
        Ok(())
    }
    fn quit(&self) {
        self.ev(json!(["quit"]));
    }
    fn set_timer(&self, ms: u64, repeat: bool, _f: TimerFn) -> TimerId {
        self.ev(json!(["timer", ms, repeat]));
        let mut t = self.timers.lock().unwrap();
        *t += 1;
        *t
    }
    fn feed_override(&self) -> Option<String> {
        self.world.get("feed").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string)
    }
}

pub fn call(name: &str, args: &[Value]) -> Result<Value, String> {
    match name {
        "appUpdate.run" => run(args),
        other => Err(format!("unknown call {other}")),
    }
}

fn run(args: &[Value]) -> Result<Value, String> {
    let dir = js::or_empty(args.first());
    let host = Arc::new(World { world: args.get(2).cloned().unwrap_or(json!({})), dir, events: Mutex::new(vec![]), timers: Mutex::new(0), registered: Default::default() });
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    let u = AppUpdate::new(host.clone());
    let mut registered = 0;
    let mut out = Vec::new();
    for st in args.get(1).and_then(Value::as_array).cloned().unwrap_or_default() {
        let mut r = rt.block_on(async {
            Ok::<Value, String>(match st.get("op").and_then(Value::as_str).unwrap_or("") {
                "register" => {
                    registered += 1;
                    host.registered.store(true, std::sync::atomic::Ordering::SeqCst);
                    u.start();
                    Value::Null
                }
                "check" => u.check_for_update().await,
                "ipc" => {
                    if registered == 0 {
                        json!("no handler")
                    } else {
                        u.ipc(st.get("ch").and_then(Value::as_str).unwrap_or("")).await.unwrap_or(json!("no handler"))
                    }
                }
                "quit" => {
                    for _ in 0..registered {
                        u.before_quit();
                    }
                    Value::Null
                }
                "rm" => {
                    let _ = std::fs::remove_file(js::path_join(&host.dir, &js::or_empty(st.get("path"))));
                    Value::Null
                }
                "isNewer" => json!(is_newer(st.get("a").unwrap_or(&Value::Null), st.get("b").unwrap_or(&Value::Null))),
                other => return Err(format!("unknown op {other}")),
            })
        })?;
        rt.block_on(async {
            for _ in 0..20 {
                tokio::task::yield_now().await;
            }
        });
        progress_of(&mut r);
        out.push(json!([r, std::mem::take(&mut *host.events.lock().unwrap())]));
    }
    Ok(json!(out))
}
