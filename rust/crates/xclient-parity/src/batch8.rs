//! Parity calls for gameLaunch: the same recorded stubs as rust/parity/cases/gameLaunch.cjs,
//! with launch_flow run on a paused tokio clock so the 8 s timer and the 200 ms cancel check
//! fire in time order, as the Node case's virtual timers do.

use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use xclient_core::launch_flow::{BoxFuture, LaunchDeps, Log};
use xclient_core::library_sync::SyncError;
use xclient_core::{game_session as gs, js};

pub fn handles(name: &str) -> bool {
    name.starts_with("gameLaunch.")
}

type OnClose = Arc<dyn Fn(Option<i64>) + Send + Sync>;

struct World {
    world: Value,
    events: Arc<Mutex<Vec<Value>>>,
    launches: Mutex<std::collections::VecDeque<Value>>,
    auth_n: Mutex<usize>,
    /// minecraft-launcher-core's close listeners of main launches.
    main_closes: Mutex<Vec<OnClose>>,
    /// A second game's process end, by pid.
    second_ends: Mutex<HashMap<u32, OnClose>>,
    second_launch: Mutex<bool>,
}

fn copy(v: Option<&Value>) -> Value {
    v.cloned().unwrap_or(Value::Null)
}

impl World {
    fn ev(&self, e: Value) {
        self.events.lock().unwrap().push(e);
    }
    fn w(&self, k: &str) -> Value {
        self.world.get(k).cloned().unwrap_or(json!({}))
    }
    fn perf(&self, k: &str) -> Option<Value> {
        self.world.get("perf").and_then(|p| p.get(k)).cloned()
    }
    fn cancel_at(&self, name: &str) {
        if self.world.get("cancelAt").and_then(Value::as_str) == Some(name) {
            gs::cancel_launch();
        }
    }
    /// A stub step: record it, maybe cancel there, then throw or answer as the world says.
    fn step(&self, name: &str, args: Vec<Value>, spec: &Value) -> Result<Value, String> {
        let mut e = vec![json!(name)];
        e.extend(args);
        self.ev(Value::Array(e));
        self.cancel_at(name);
        if let Some(t) = spec.get("throw").filter(|t| js::truthy(Some(t))) {
            return Err(js::to_string(t));
        }
        Ok(copy(spec.get("result")))
    }
}

fn ready<T: Send + 'static>(v: T) -> BoxFuture<T> {
    Box::pin(async move { v })
}

/// `x.disabled` / `.message` on a missing answer reads like V8.
fn need_object(v: Value, key: &str) -> Result<Value, String> {
    if v.is_null() { Err(format!("Cannot read properties of undefined (reading '{key}')")) } else { Ok(v) }
}

impl LaunchDeps for World {
    fn restore_options(&self, _game_dir: &str) -> Vec<String> {
        self.world.get("restore").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(js::to_string).collect()
    }
    fn perf_flags(&self) -> (bool, bool, bool) {
        (js::truthy(self.perf("enabled").as_ref()), js::truthy(self.perf("installMods").as_ref()), self.perf("applyVideo") == Some(json!(true)))
    }
    fn boosted_max_memory(&self, chosen: &str) -> String {
        self.ev(json!(["boostedMax", chosen]));
        self.perf("max").filter(|v| !v.is_null()).map_or(chosen.to_string(), |v| js::to_string(&v))
    }
    fn boosted_min_memory(&self, max: &str, min: &str) -> String {
        self.ev(json!(["boostedMin", max, min]));
        self.perf("min").filter(|v| !v.is_null()).map_or(min.to_string(), |v| js::to_string(&v))
    }
    fn apply_pending_mod_ops(&self, _game_dir: &str) -> Vec<String> {
        self.world.get("pendingOps").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(js::to_string).collect()
    }
    fn sync_library(&self, game_dir: &str, library: &Value, mc: &str, loader: &str, log: Log) -> BoxFuture<Result<Value, SyncError>> {
        self.ev(json!(["sync", library, mc, loader]));
        let sync = self.w("sync");
        // A jar the sync downloads into a folder that had none.
        for j in sync.get("writes").and_then(Value::as_array).cloned().unwrap_or_default() {
            let mods = js::path_join(game_dir, "mods");
            let _ = std::fs::create_dir_all(&mods);
            let _ = std::fs::write(js::path_join(&mods, &js::to_string(&j)), "x");
        }
        for l in sync.get("log").and_then(Value::as_array).cloned().unwrap_or_default() {
            log(js::to_string(&l));
        }
        self.cancel_at("sync");
        let r = if js::truthy(sync.get("cancel")) {
            gs::cancel_launch();
            Err(SyncError::Cancelled)
        } else if js::truthy(sync.get("throw")) {
            Err(SyncError::Other(js::to_string(&sync["throw"])))
        } else {
            Ok(sync.get("result").cloned().unwrap_or(json!({ "resourcePacks": 0, "packsInstalled": 0, "copied": 0, "wantedMods": [] })))
        };
        ready(r)
    }
    fn get_launch_auth(&self, account_id: Option<Value>) -> BoxFuture<Value> {
        let n = {
            let mut a = self.auth_n.lock().unwrap();
            *a += 1;
            *a - 1
        };
        let answer = self.world.get("auths").and_then(|a| a.get(n)).cloned().unwrap_or_else(|| copy(self.world.get("auth")));
        let r = self.step("auth", vec![copy(account_id.as_ref())], &json!({ "result": answer })).unwrap_or(Value::Null);
        ready(r)
    }
    fn ensure_cape_provider(&self, game_dir: &str, mc: &str, _log: Log) -> BoxFuture<Result<(), String>> {
        ready(self.step("capeProvider", vec![json!(game_dir), json!(mc)], &self.w("cape")).map(|_| ()))
    }
    fn republish_active_cape(&self, uuid: &str, game_dir: &str, player: Option<Value>) -> BoxFuture<Result<Value, String>> {
        ready(self.step("publish", vec![json!(uuid), json!(game_dir), copy(player.as_ref())], &self.w("publish")))
    }
    fn ensure_totem_pack(&self, game_dir: &str) -> Result<Value, String> {
        self.step("totem", vec![json!(game_dir)], &self.w("totem"))
    }
    fn ensure_disc_pack(&self, game_dir: &str) -> BoxFuture<Result<Value, String>> {
        ready(self.step("discs", vec![json!(game_dir)], &self.w("discs")))
    }
    fn ensure_hud_bridge_mods(&self, game_dir: &str, mc: &str, loader: &str, _log: Log) -> Result<Value, String> {
        self.step("hud", vec![json!(game_dir), json!(mc), json!(loader)], &self.w("hud"))
    }
    fn set_launch_context(&self, mc: &str, loader: &str, fabric_hud: bool) {
        self.ev(json!(["launchContext", mc, loader, fabric_hud]));
    }
    fn sanitize_mods(&self, mods_dir: &str, mc: &str, _log: Log) -> Result<(u32, u32), String> {
        let r = need_object(self.step("sanitize", vec![json!(mods_dir), json!(mc)], &self.w("sanitize"))?, "disabled")?;
        Ok((js::to_number(r.get("disabled")) as u32, js::to_number(r.get("enabled")) as u32))
    }
    fn sync_performance_mods(&self, game_dir: &str, mc: &str, loader: &str, wanted: &Value, enabled: bool, _log: Log) -> BoxFuture<Result<Value, String>> {
        ready(self.step("perfMods", vec![json!(game_dir), json!(mc), json!(loader), wanted.clone(), json!(enabled)], &self.w("perfMods")))
    }
    fn ensure_shader_loader(&self, game_dir: &str, mc: &str, loader: &str, _log: Log) -> BoxFuture<Result<Value, String>> {
        let r = self.step("shaders", vec![json!(game_dir), json!(mc), json!(loader)], &self.w("shaders")).and_then(|v| need_object(v, "message"));
        ready(r)
    }
    fn ensure_fabric_api(&self, game_dir: &str, mc: &str, loader: &str, _log: Log) -> BoxFuture<Result<Value, String>> {
        ready(self.step("fabricApi", vec![json!(game_dir), json!(mc), json!(loader)], &self.w("fabricApi")))
    }
    fn required_java_major(&self, mc: &str) -> i64 {
        self.ev(json!(["requiredJava", mc]));
        self.world.get("javaMajor").and_then(Value::as_i64).unwrap_or(21)
    }
    fn ensure_temurin25(&self, _log: Log) -> BoxFuture<()> {
        let _ = self.step("temurin", vec![], &json!({}));
        ready(())
    }
    fn java_requirement(&self, mc: &str) -> Value {
        self.step("javaReq", vec![json!(mc)], &json!({ "result": self.world.get("javaReq").cloned().unwrap_or(json!({})) })).unwrap_or(Value::Null)
    }
    fn find_java(&self, major: i64) -> Option<String> {
        self.ev(json!(["findJavaPath", major]));
        self.world.get("javaPath").filter(|v| !v.is_null()).map(js::to_string)
    }
    fn java_major_version(&self, path: &str) -> u32 {
        self.ev(json!(["javaVersion", path]));
        self.world.get("javaVersion").and_then(Value::as_u64).unwrap_or(21) as u32
    }
    fn ensure_fabric_profile(&self, game_dir: &str, mc: &str) -> BoxFuture<Result<Value, String>> {
        ready(self.step("fabricProfile", vec![json!(game_dir), json!(mc)], &self.w("fabric")))
    }
    fn normalize_address(&self, address: Option<&Value>) -> Option<String> {
        address.and_then(Value::as_str).map(|a| js::trim(a).to_lowercase()).filter(|a| !a.is_empty())
    }
    fn ensure_server_listed(&self, address: &str, name: &Value) -> BoxFuture<Result<(), String>> {
        ready(self.step("serverListed", vec![json!(address), name.clone()], &self.w("server")).map(|_| ()))
    }
    fn save_last_server(&self, address: &str) {
        self.ev(json!(["saveServer", address]));
    }
    fn set_connected_server(&self, address: Option<&str>) {
        self.ev(json!(["connectedServer", address]));
    }
    fn quick_play_for_version(&self, mc: &str, address: &str) -> Option<Value> {
        self.ev(json!(["quickPlay", mc, address]));
        self.world.get("quickPlay").filter(|q| js::truthy(Some(q))).cloned()
    }
    fn merge_jvm_args(&self, args: &[String], enabled: bool, java_major: u32) -> Vec<Value> {
        self.ev(json!(["mergeJvm", args, enabled, java_major]));
        let mut out: Vec<Value> = args.iter().map(|a| json!(a)).collect();
        if enabled {
            out.push(json!("-XX:+UseZGC"));
            out.push(json!("-XX:+AlwaysPreTouch"));
        }
        out.extend(self.perf("extraArgs").and_then(|v| v.as_array().cloned()).unwrap_or_default());
        out
    }
    fn boost_env(&self, env: &Value, enabled: bool) -> Value {
        self.ev(json!(["boostEnv", env, enabled]));
        let mut e = env.clone();
        if enabled {
            e["__GL_THREADED_OPTIMIZATIONS"] = json!("0");
        }
        e
    }
    fn apply_video_options(&self, game_dir: &str) -> Result<(), String> {
        self.step("video", vec![json!(game_dir)], &self.w("video")).map(|_| ())
    }
    fn apply_camera_stutter_fixes(&self, game_dir: &str) -> Result<Value, String> {
        self.step("stutter", vec![json!(game_dir)], &self.w("stutter"))
    }
    fn launch(&self, opts: Value, on_debug: Log, on_close: OnClose) -> BoxFuture<Result<Option<u32>, String>> {
        let spec = self.launches.lock().unwrap().pop_front().unwrap_or(json!({ "mode": "hang" }));
        self.ev(json!(["launch", opts]));
        for d in spec.get("debug").and_then(Value::as_array).cloned().unwrap_or_default() {
            on_debug(js::to_string(&d));
        }
        if js::truthy(spec.get("cancel")) {
            gs::cancel_launch();
        }
        let second = *self.second_launch.lock().unwrap();
        if let Some(c) = spec.get("close").and_then(Value::as_i64)
            && !second
        {
            on_close(Some(c));
        }
        let mode = js::or_empty(spec.get("mode"));
        let pid = spec.get("pid").and_then(Value::as_u64).map(|p| p as u32);
        if second {
            if let (Some(p), "pid") = (pid, mode.as_str()) {
                self.second_ends.lock().unwrap().insert(p, on_close);
            }
        } else {
            self.main_closes.lock().unwrap().push(on_close);
        }
        let msg = spec.get("msg").map_or("boom".to_string(), js::to_string);
        let delay = spec.get("delay").and_then(Value::as_u64).unwrap_or(0);
        Box::pin(async move {
            match mode.as_str() {
                "hang" => std::future::pending().await,
                _ if delay > 0 => tokio::time::sleep(Duration::from_millis(delay)).await,
                _ => {}
            }
            match mode.as_str() {
                "pid" => Ok(pid),
                "reject" => Err(msg),
                _ => Ok(None),
            }
        })
    }
    fn find_official_launcher(&self) -> Option<String> {
        self.ev(json!(["findOfficial"]));
        self.world.get("official").filter(|v| !v.is_null()).map(js::to_string)
    }
    fn spawn_official_launcher(&self, path: &str, game_dir: &str) -> Option<u32> {
        self.ev(json!(["spawnOfficial", path, game_dir]));
        self.world.get("officialPid").and_then(Value::as_u64).map(|p| p as u32)
    }
    fn exists(&self, path: &str) -> bool {
        std::path::Path::new(path).exists()
    }
    fn free_memory(&self) -> f64 {
        self.world.get("freemem").and_then(Value::as_f64).unwrap_or(8.0 * 1024f64.powi(3))
    }
    fn kill(&self, pid: u32) {
        self.ev(json!(["term", pid]));
    }
}

pub fn call(name: &str, args: &[Value]) -> Result<Value, String> {
    if name != "gameLaunch.run" {
        return Err(format!("unknown fn {name}"));
    }
    xclient_core::clock::set_test_now(Some(1_760_000_000_000.0));
    let dir = js::or_empty(args.first());
    let app_data = js::path_join(&dir, "appdata");
    let world = args.get(2).cloned().unwrap_or(json!({}));
    let events: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    // The game-session side (process checks, presence, windows) is gameSession's recorded host.
    let host = crate::batch7::session_world(world.clone(), events.clone());
    gs::reset();
    gs::set_host(host);
    xclient_core::game_log::set_broadcast(None);
    xclient_core::game_log::clear_logs();
    xclient_core::game_log::set_on_game_loaded(None);
    xclient_core::game_log::set_test_id_suffix(Some("i".into()));
    let ev = events.clone();
    xclient_core::game_log::set_broadcast(Some(Arc::new(move |ch: &str, p: Value| match ch {
        "game-log" => ev.lock().unwrap().push(json!(["log", p["text"], p["level"]])),
        "launch-progress" => ev.lock().unwrap().push(json!(["progress", copy(p.get("percent")), copy(p.get("message"))])),
        _ => ev.lock().unwrap().push(json!(["send", ch, p])),
    })));
    let deps = Arc::new(World {
        world: world.clone(),
        events: events.clone(),
        launches: Mutex::new(world.get("launches").and_then(Value::as_array).cloned().unwrap_or_default().into_iter().collect()),
        auth_n: Mutex::new(0),
        main_closes: Mutex::new(vec![]),
        second_ends: Mutex::new(HashMap::new()),
        second_launch: Mutex::new(false),
    });
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().start_paused(true).build().map_err(|e| e.to_string())?;
    // Run a call, then let anything it left running (a late answer from the launcher) finish.
    let drive = |fut: BoxFuture<Value>| -> Value {
        rt.block_on(async {
            let start = tokio::time::Instant::now();
            let v = fut.await;
            // When the call settled, in virtual ms: the button must unstick at the right moment.
            let ms = start.elapsed().as_millis() as u64;
            tokio::time::sleep(Duration::from_secs(600)).await;
            json!({ "r": v, "ms": ms })
        })
    };
    let mut handled: HashMap<u32, bool> = HashMap::new();
    let mut out = Vec::new();
    for s in args.get(1).and_then(Value::as_array).cloned().unwrap_or_default() {
        let payload = s.get("payload").cloned().unwrap_or(json!({}));
        let pid = s.get("pid").and_then(Value::as_u64).map(|p| p as u32).unwrap_or(0);
        let code = s.get("code").and_then(Value::as_i64);
        let r = match s.get("op").and_then(Value::as_str).unwrap_or("") {
            "main" => {
                *deps.second_launch.lock().unwrap() = false;
                let (a, d) = (app_data.clone(), deps.clone() as Arc<dyn LaunchDeps>);
                drive(Box::pin(async move { xclient_core::launch_flow::launch_x_client_game(&a, &payload, d).await.unwrap_or_else(|m| json!({ "threw": m })) }))
            }
            "second" => {
                *deps.second_launch.lock().unwrap() = true;
                let (a, d) = (app_data.clone(), deps.clone() as Arc<dyn LaunchDeps>);
                drive(Box::pin(async move { xclient_core::launch_flow::launch_second_instance(&a, &payload, d).await }))
            }
            "exit" => {
                if let Some(end) = deps.second_ends.lock().unwrap().get(&pid).cloned() {
                    if !handled.contains_key(&pid) {
                        handled.insert(pid, true);
                        end(code);
                    }
                } else if handled.get(&pid) == Some(&false) {
                    handled.insert(pid, true);
                    gs::on_process_end(pid, code, Some(&js::path_join(&app_data, ".xclient")));
                }
                Value::Null
            }
            "launcherClose" => {
                let closes = deps.main_closes.lock().unwrap().clone();
                for c in closes {
                    c(code);
                }
                Value::Null
            }
            "set" => {
                if js::truthy(s.get("o").and_then(|o| o.get("app"))) {
                    gs::set_app(&app_data);
                }
                Value::Null
            }
            "cancel" => gs::cancel_launch(),
            "close" => gs::close_game(),
            "games" => gs::list_games(),
            "running" => json!(gs::is_game_running()),
            "mods" => {
                let d = js::path_join(&app_data, r".xclient\mods");
                match std::fs::read_dir(&d) {
                    Ok(rd) => {
                        let mut v: Vec<String> = rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
                        v.sort();
                        json!(v)
                    }
                    Err(_) => Value::Null,
                }
            }
            other => return Err(format!("unknown op {other}")),
        };
        gs::run_deferred();
        // A main game Java is now running for is followed until its process ends.
        if let Some(p) = gs::get_game_pid() {
            handled.entry(p).or_insert(false);
        }
        out.push(json!([r, std::mem::take(&mut *events.lock().unwrap())]));
    }
    xclient_core::game_log::set_broadcast(None);
    xclient_core::game_log::set_on_game_loaded(None);
    xclient_core::game_log::clear_logs();
    Ok(Value::Array(out))
}
