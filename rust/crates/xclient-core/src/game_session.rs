//! Port of launchGame.cjs, part 5: the running game. Tracking the main game's process (or the
//! official launcher until its Java appears), noticing it exit (exit events and a 2 s liveness
//! poll), crash reports in the log, playtime, closing and cancelling, hooks, the FPS Boost
//! priority once the game has loaded, and other accounts' games next to the main one (their
//! own mods folder, heap, the running-games file a restarted launcher picks up again).
//!
//! Everything outside this module (process liveness and killing, PowerShell process searches,
//! windows, FPS Boost's priority calls, the presence heartbeat, the mod menu, Discord) goes
//! through `Host`, which the app implements. Under a test clock no timers run: the harness ticks.

use crate::cape_sync::{exists, mkdir_p, read_text, write_file};
use crate::{clock, game_log, js, library_sync, playtime::Playtime};
use indexmap::{IndexMap, IndexSet};
use serde_json::{Map, Value, json};
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, LazyLock, Mutex};

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// The world outside the launcher's own state.
pub trait Host: Send + Sync {
    /// `process.kill(pid, 0)` succeeds.
    fn is_alive(&self, pid: u32) -> bool;
    /// `taskkill /PID <pid> /T /F`, detached. `Err` where spawning throws.
    fn kill_tree(&self, pid: u32) -> Result<(), String>;
    /// The Minecraft Java process under the official launcher (or using this folder).
    fn find_java_pid(&self, game_dir: &str, launcher_pid: Option<u32>) -> BoxFuture<Option<u32>>;
    /// Minecraft processes using this game folder.
    fn find_game_pids(&self, game_dir: &str) -> BoxFuture<Vec<u32>>;
    /// A pre-launch / post-exit hook (`shell: true`, detached). `Err` where spawning throws.
    fn run_hook(&self, command: &str) -> Result<(), String>;
    /// FPS Boost: raise the game's priority; the level it got.
    fn boost_game_priority(&self, pid: u32) -> Option<String>;
    /// FPS Boost: move the launcher to quiet cores; the cores, when it did.
    fn pin_launcher_to_quiet_cores(&self) -> BoxFuture<Option<Vec<u32>>>;
    fn idle_launcher_priority(&self);
    /// Minimize the launcher if FPS Boost says so (true when it did).
    fn minimize_launcher_if_boosted(&self) -> Result<bool, String>;
    fn keep_launcher_open(&self);
    fn restore_launcher(&self);
    fn unpin_launcher(&self);
    fn presence_start(&self, uuid: &str);
    fn presence_stop(&self, uuid: &str);
    fn mod_menu_started(&self);
    fn mod_menu_closed(&self);
    fn discord_in_game(&self, in_game: bool);
    /// A message to the app's windows (`game-state`, `games-changed`).
    fn send(&self, channel: &str, payload: Value);
}

#[derive(Clone, Default)]
struct ActiveGame {
    pid: Option<u32>,
    pending_launcher: bool,
    launcher_pid: Option<u32>,
}

#[derive(Clone)]
pub struct SecondGame {
    pub name: String,
    pub uuid: String,
    pub payload: Option<Value>,
    pub uses_main_mods: bool,
}

#[derive(Default)]
struct State {
    active: ActiveGame,
    post_exit_hook: String,
    watching: bool,
    java_resolve_in_flight: bool,
    intentional_close: bool,
    last_closed_pid: u32,
    launch_started_at: f64,
    last_game_dir: Option<String>,
    cancel_requested: bool,
    app_data: Option<String>,
    presence_uuid: String,
    profile_id: String,
    pending_boost: Option<u32>,
    second: IndexMap<u32, SecondGame>,
    launching_second: IndexSet<String>,
    games_snapshot: String,
    launch_setup: Option<Value>,
    main_account: (String, String),
    second_watch: bool,
    playtime: Playtime,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State { profile_id: "default".into(), ..Default::default() }));
static HOST: Mutex<Option<Arc<dyn Host>>> = Mutex::new(None);

fn st() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap()
}

fn host() -> Arc<dyn Host> {
    HOST.lock().unwrap().clone().expect("game_session host")
}

pub fn set_host(h: Arc<dyn Host>) {
    *HOST.lock().unwrap() = Some(h);
}

/// A fresh launcher session (tests).
pub fn reset() {
    *st() = State { profile_id: "default".into(), ..Default::default() };
}

fn log(text: &str, level: &str) {
    game_log::log(text, level);
}

// ---- the launch's own state, set by the launch flow ----

pub fn set_app(app_data: &str) {
    st().app_data = Some(app_data.into());
}
pub fn set_profile_id(id: &str) {
    st().profile_id = id.into();
}
pub fn set_presence_uuid(uuid: &str) {
    st().presence_uuid = uuid.into();
}
pub fn set_main_account(uuid: &str, name: &str) {
    st().main_account = (uuid.into(), name.into());
}
pub fn set_last_game_dir(dir: &str) {
    st().last_game_dir = Some(dir.into());
}
pub fn set_launch_started_at(ms: f64) {
    st().launch_started_at = ms;
}
pub fn set_post_exit_hook(hook: &str) {
    st().post_exit_hook = js::trim(hook).to_string();
}
pub fn set_launch_setup(setup: Option<Value>) {
    st().launch_setup = setup;
}
pub fn launch_setup() -> Option<Value> {
    st().launch_setup.clone()
}
pub fn reset_cancel() {
    st().cancel_requested = false;
}
pub fn playtime_mut<R>(f: impl FnOnce(&mut Playtime) -> R) -> R {
    f(&mut st().playtime)
}

// ---- cancelling ----

pub fn is_launch_cancelled() -> bool {
    st().cancel_requested
}

pub fn cancelled_launch_result(game_dir: Option<&str>, message: &str) -> Value {
    let dir = game_dir.map(String::from).or_else(|| st().last_game_dir.clone());
    json!({ "ok": false, "cancelled": true, "running": false, "gameDir": dir, "message": message })
}

/// Cancel the launch in progress (closing a game it already started).
pub fn cancel_launch() -> Value {
    st().cancel_requested = true;
    crate::http::abort_inflight();
    log("[X Client] Cancelling launch\u{2026}", "warn");
    if !st().launching_second.is_empty() {
        return json!({ "ok": true, "cancelled": true, "message": "Launch cancelled" });
    }
    if st().active.pid.is_some() {
        let closed = close_game();
        let message = if closed["ok"] == true { "Launch cancelled and Minecraft closed" } else { "Launch cancelled" };
        return json!({ "ok": true, "cancelled": true, "message": message });
    }
    json!({ "ok": true, "cancelled": true, "message": "Launch cancelled" })
}

// ---- windows ----

fn broadcast_game_state(running: bool, extra: Option<Map<String, Value>>) {
    broadcast_games();
    let h = host();
    h.discord_in_game(running);
    let mut payload = Map::new();
    payload.insert("running".into(), json!(running));
    payload.insert("pid".into(), json!(st().active.pid));
    if let Some(e) = extra {
        payload.extend(e);
    }
    h.send("game-state", Value::Object(payload));
}

/// Every Minecraft open from X Client, by account (the main one first).
pub fn list_games() -> Value {
    let s = st();
    let mut games: Vec<Value> = s.second.iter().map(|(pid, g)| json!({ "pid": pid, "uuid": g.uuid, "name": g.name, "main": false })).collect();
    if s.active.pid.is_some() || s.active.pending_launcher {
        games.insert(0, json!({ "pid": s.active.pid.unwrap_or(0), "uuid": s.main_account.0, "name": s.main_account.1, "main": true }));
    }
    Value::Array(games)
}

/// Tell the windows when the list of games changes, and keep `running-games.json` up to date so
/// a restarted launcher still knows them (no login tokens in it).
pub fn broadcast_games() {
    let games = list_games();
    let snap = js::stringify(&games, 0);
    {
        let mut s = st();
        if snap == s.games_snapshot {
            return;
        }
        s.games_snapshot = snap;
    }
    host().send("games-changed", games.clone());
    let (dir, setup, uses) = {
        let s = st();
        let dir = s.last_game_dir.clone().or_else(|| s.launch_setup.as_ref().and_then(|l| l.get("gameDir")).map(js::to_string));
        let uses: Vec<bool> = games.as_array().unwrap().iter().map(|g| g["main"] == true || s.second.get(&(g["pid"].as_u64().unwrap_or(0) as u32)).is_some_and(|x| x.uses_main_mods)).collect();
        (dir, s.launch_setup.clone(), uses)
    };
    let Some(dir) = dir else { return };
    let list: Vec<Value> = games
        .as_array()
        .unwrap()
        .iter()
        .zip(uses)
        .map(|(g, u)| {
            let mut m = g.as_object().unwrap().clone();
            m.insert("usesMainMods".into(), json!(u));
            Value::Object(m)
        })
        .collect();
    let mut body = Map::new();
    body.insert("setup".into(), setup.unwrap_or(Value::Null));
    body.insert("games".into(), Value::Array(list));
    let _ = write_file(&js::path_join(&dir, "running-games.json"), js::stringify(&Value::Object(body), 0).as_bytes());
}

// ---- the main game ----

pub fn get_game_pid() -> Option<u32> {
    st().active.pid
}

/// Read the newest crash report and log tail for "incompatible mods" (null when none).
pub fn collect_incompatible(dir: Option<&str>) -> Value {
    let since = st().launch_started_at;
    let crash = dir.and_then(|d| game_log::read_newest_crash_report(d, Some(since)));
    let tail = dir.and_then(|d| game_log::read_latest_log_tail(d, 280));
    let text = |v: &Option<Value>| v.as_ref().and_then(|x| x.get("text")).and_then(Value::as_str).map(String::from);
    crate::incompatible_mods::parse_incompatible_mods(&[text(&crash), text(&tail)])
}

pub fn format_playtime_short(ms: f64) -> String {
    let sec = (ms / 1000.0).floor().max(0.0) as u64;
    let (h, m, s) = (sec / 3600, (sec % 3600) / 60, sec % 60);
    if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m {s}s")
    } else {
        format!("{s}s")
    }
}

/// End the playtime session; the time added.
pub fn finalize_playtime() -> f64 {
    let added = {
        let mut s = st();
        if !s.playtime.has_active_session() {
            return 0.0;
        }
        let app = s.app_data.clone().unwrap_or_default();
        s.playtime.end_session(Path::new(&app))
    };
    if added > 0.0 {
        log(&format!("[X Client] Saved playtime +{}", format_playtime_short(added)), "info");
    }
    added
}

fn stop_game_watch() {
    let mut s = st();
    s.watching = false;
    s.java_resolve_in_flight = false;
}

/// The game ended: crash details or the exit line in the log, playtime saved, hooks run, the
/// launcher restored, and the windows told. Does nothing twice.
pub fn handle_game_exit(code: Option<i64>, game_dir: Option<&str>) {
    let (dir, closed_on_purpose, since) = {
        let mut s = st();
        if s.active.pid.is_none() && !s.active.pending_launcher && !s.playtime.has_active_session() {
            return;
        }
        let dir = game_dir.map(String::from).or_else(|| s.last_game_dir.clone());
        let purpose = s.intentional_close;
        s.intentional_close = false;
        (dir, purpose, s.launch_started_at)
    };
    if let Some(d) = &dir {
        let mut logs = vec![];
        crate::options_vault::capture_options(Path::new(d), &mut logs);
    }
    let crashed = !closed_on_purpose && code.is_some_and(|c| c != 0);
    let crash = dir.as_deref().and_then(|d| game_log::read_newest_crash_report(d, Some(since)));
    let looks_like_crash = crashed || (crash.is_some() && !closed_on_purpose);
    let incompatible = collect_incompatible(dir.as_deref());
    let code_text = code.map_or("?".to_string(), |c| c.to_string());
    if looks_like_crash {
        let bar = "\u{2550}".repeat(38);
        log(&bar, "error");
        log(&format!("[X Client] Minecraft crashed (exit code {code_text}). Crash details below."), "error");
        let text = crash.as_ref().map(|c| js::or_empty(c.get("text"))).unwrap_or_default();
        if !text.is_empty() {
            log(&format!("[X Client] Crash report: {}", js::or_empty(crash.as_ref().unwrap().get("path"))), "error");
            log("----- BEGIN CRASH REPORT -----", "error");
            game_log::append_log(Some(&json!(text)), Some("error"));
            log("----- END CRASH REPORT -----", "error");
        } else {
            log("[X Client] No crash report found yet, showing the end of latest.log instead.", "warn");
        }
        if let Some(tail) = dir.as_deref().and_then(|d| game_log::read_latest_log_tail(d, 120)) {
            let t = js::or_empty(tail.get("text"));
            if !t.is_empty() {
                log(&format!("[X Client] Tail of {}:", js::or_empty(tail.get("path"))), "warn");
                game_log::append_log(Some(&json!(t)), Some("warn"));
            }
        }
        log(&bar, "error");
    } else {
        log(&format!("[X Client] Minecraft process exited (code {code_text})"), if code.is_some_and(|c| c != 0) { "warn" } else { "info" });
    }
    let (second_open, presence) = {
        let mut s = st();
        s.active = ActiveGame::default();
        s.watching = false;
        s.java_resolve_in_flight = false;
        s.pending_boost = None;
        (!s.second.is_empty(), s.presence_uuid.clone())
    };
    let h = host();
    h.restore_launcher();
    // Only when no other account's game is still open; that one still wants the cores.
    if st().app_data.is_some() && !second_open {
        h.unpin_launcher();
    }
    h.presence_stop(&presence);
    finalize_playtime();
    let hook = std::mem::take(&mut st().post_exit_hook);
    if !hook.is_empty() {
        run_hook_command(&hook, "Post-exit hook");
    }
    h.mod_menu_closed();
    let mut extra = Map::new();
    extra.insert("crashed".into(), json!(looks_like_crash));
    extra.insert("exitCode".into(), json!(code));
    extra.insert("crashReportPath".into(), crash.as_ref().and_then(|c| c.get("path")).cloned().unwrap_or(Value::Null));
    extra.insert("incompatible".into(), incompatible);
    broadcast_game_state(false, Some(extra));
}

/// A pre-launch / post-exit hook command, logged.
pub fn run_hook_command(command: &str, label: &str) {
    let cmd = js::trim(command);
    if cmd.is_empty() {
        return;
    }
    log(&format!("[X Client] {label}: {cmd}"), "info");
    if let Err(e) = host().run_hook(cmd) {
        log(&format!("[X Client] {label} failed: {e}"), "warn");
    }
}

fn begin_tracked_session(game_dir: Option<&str>) {
    let profile = {
        let mut s = st();
        s.intentional_close = false;
        s.launch_started_at = clock::now_ms();
        if let Some(d) = game_dir {
            s.last_game_dir = Some(d.into());
        }
        let profile = s.profile_id.clone();
        if let Some(app) = s.app_data.clone() {
            s.playtime.start_session(Path::new(&app), &profile);
        }
        profile
    };
    log(&format!("[X Client] Playtime tracking started ({profile})"), "info");
    start_game_watch();
    broadcast_game_state(true, None);
    let h = host();
    h.idle_launcher_priority();
    match h.minimize_launcher_if_boosted() {
        Ok(true) => log("[X Client] FPS Boost \u{b7} launcher minimized so Minecraft gets the GPU", "info"),
        Ok(false) | Err(_) => h.keep_launcher_open(),
    }
    h.mod_menu_started();
}

/// The FPS Boost priority is raised once the game has loaded ("Sound engine started" in the
/// log, or 90 s at the latest): raising it at launch starved the launcher window.
pub fn boost_game_when_loaded(pid: u32) {
    st().pending_boost = Some(pid);
    game_log::set_on_game_loaded(Some(Arc::new(apply_game_boost)));
    if !clock::is_test() {
        crate::http::runtime().spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(90)).await;
            if st().pending_boost == Some(pid) {
                apply_game_boost();
            }
        });
    }
}

/// The 90 s fallback, or the game's "loaded" line.
pub fn apply_game_boost() {
    let Some(pid) = st().pending_boost.take() else { return };
    let h = host();
    if let Some(level) = h.boost_game_priority(pid) {
        log(&format!("[X Client] FPS Boost \u{b7} Minecraft priority {level}"), "info");
    }
    if st().app_data.is_some() {
        let fut = h.pin_launcher_to_quiet_cores();
        start(async move {
            let cores = fut.await;
            then().await;
            if let Some(cores) = cores {
                let list = cores.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
                log(&format!("[X Client] FPS Boost \u{b7} launcher moved to core {list} at lowest priority"), "info");
            }
        });
    }
}

/// Start following a game we launched. Call `on_process_end` when its process exits.
pub fn track_process(pid: u32, game_dir: Option<&str>) -> u32 {
    st().active = ActiveGame { pid: Some(pid), pending_launcher: false, launcher_pid: None };
    begin_tracked_session(game_dir);
    boost_game_when_loaded(pid);
    let uuid = st().presence_uuid.clone();
    host().presence_start(&uuid);
    pid
}

/// A game started after its launch was cancelled, held only so `close_game` can close it.
pub fn set_active_pid(pid: u32) {
    st().active = ActiveGame { pid: Some(pid), pending_launcher: false, launcher_pid: None };
}

/// The tracked game's process ended (its exit / close event).
pub fn on_process_end(tracked_pid: u32, code: Option<i64>, game_dir: Option<&str>) {
    let current = st().active.pid;
    if current == Some(tracked_pid) || current.is_none() {
        let dir = game_dir.map(String::from).or_else(|| st().last_game_dir.clone());
        handle_game_exit(code, dir.as_deref());
    } else {
        finalize_playtime();
    }
}

/// The official launcher opened instead: its pid isn't the game's; overlays wait for Java.
pub fn track_official_launcher_fallback(launcher_pid: Option<u32>, game_dir: Option<&str>) {
    st().active = ActiveGame { pid: None, pending_launcher: true, launcher_pid };
    begin_tracked_session(game_dir);
    let shown = launcher_pid.map_or("?".to_string(), |p| p.to_string());
    log(&format!("[X Client] Official launcher opened (pid {shown}) , waiting for the Minecraft Java process for overlays"), "info");
    poll_pending_java_pid();
}

/// Run a future as a JS promise chain would: right away up to its first pause, then in the
/// background (tests drive it to the end with ready futures).
fn start(fut: impl Future<Output = ()> + Send + 'static) {
    let mut fut: Pin<Box<dyn Future<Output = ()> + Send>> = Box::pin(fut);
    let _rt = crate::http::runtime().enter();
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    if fut.as_mut().poll(&mut cx).is_pending() {
        if clock::is_test() {
            DEFERRED.lock().unwrap().push(fut);
        } else {
            crate::http::runtime().spawn(fut);
        }
    }
}

/// Under a test clock, work left after its first pause waits here (like JS microtasks).
static DEFERRED: Mutex<Vec<Pin<Box<dyn Future<Output = ()> + Send>>>> = Mutex::new(Vec::new());

/// Finish the deferred work (the harness calls this after each step, as Node drains microtasks).
pub fn run_deferred() {
    loop {
        let next = {
            let mut d = DEFERRED.lock().unwrap();
            if d.is_empty() {
                break;
            }
            d.remove(0)
        };
        crate::http::runtime().block_on(next);
    }
}

/// `run_deferred` from inside async code (the launch flow under a test clock).
pub async fn drain_deferred() {
    loop {
        let next = {
            let mut d = DEFERRED.lock().unwrap();
            if d.is_empty() {
                break;
            }
            d.remove(0)
        };
        next.await;
    }
}

/// One `.then`: JS handles a settled promise on a later microtask, not right away.
async fn then() {
    tokio::task::yield_now().await;
}

fn poll_pending_java_pid() {
    let (dir, launcher) = {
        let mut s = st();
        if !s.active.pending_launcher || s.active.pid.is_some() || s.java_resolve_in_flight {
            return;
        }
        s.java_resolve_in_flight = true;
        (s.last_game_dir.clone().unwrap_or_default(), s.active.launcher_pid)
    };
    let fut = host().find_java_pid(&dir, launcher);
    start(async move {
        let pid = fut.await;
        then().await;
        {
            let mut s = st();
            s.java_resolve_in_flight = false;
            if !s.active.pending_launcher || s.active.pid.is_some() {
                return;
            }
        }
        let Some(pid) = pid.filter(|p| *p > 0 && !is_second_game_pid(*p)) else { return };
        {
            let mut s = st();
            s.active.pid = Some(pid);
            s.active.pending_launcher = false;
        }
        log(&format!("[X Client] Attached to Minecraft Java process (pid {pid})"), "info");
        boost_game_when_loaded(pid);
        let uuid = st().presence_uuid.clone();
        host().presence_start(&uuid);
        broadcast_game_state(true, None);
    });
}

fn start_game_watch() {
    stop_game_watch();
    st().watching = true;
    if !clock::is_test() {
        crate::http::runtime().spawn(async {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                if !st().watching {
                    break;
                }
                watch_tick();
            }
        });
    }
    let pending = {
        let s = st();
        s.active.pending_launcher && s.active.pid.is_none()
    };
    if pending {
        poll_pending_java_pid();
    }
}

/// One 2 s check of the game (the harness calls it under a test clock).
pub fn watch_tick() {
    if !st().watching {
        return;
    }
    let pending = {
        let s = st();
        s.active.pending_launcher && s.active.pid.is_none()
    };
    if pending {
        poll_pending_java_pid();
    }
    is_game_running();
}

/// Whether the main game (or the official launcher waiting for it) is still running; noticing
/// it gone ends the session.
pub fn is_game_running() -> bool {
    let h = host();
    let active = st().active.clone();
    if active.pending_launcher && active.pid.is_none() {
        if active.launcher_pid.is_some_and(|p| h.is_alive(p)) {
            poll_pending_java_pid();
            return true;
        }
        let ends = st().playtime.has_active_session() || st().active.pending_launcher;
        if ends {
            let dir = st().last_game_dir.clone();
            handle_game_exit(None, dir.as_deref());
        } else {
            st().active = ActiveGame::default();
            stop_game_watch();
        }
        return false;
    }
    let Some(pid) = active.pid else { return false };
    if h.is_alive(pid) {
        return true;
    }
    let dir = st().last_game_dir.clone();
    handle_game_exit(None, dir.as_deref());
    false
}

/// Close the main game (its process tree, and the official launcher if still there).
pub fn close_game() -> Value {
    let (pid, launcher, pending) = {
        let s = st();
        (s.active.pid.or(s.active.launcher_pid), s.active.launcher_pid, s.active.pending_launcher)
    };
    let h = host();
    let Some(pid) = pid else {
        if pending {
            st().intentional_close = true;
            let dir = st().last_game_dir.clone();
            handle_game_exit(Some(0), dir.as_deref());
            return json!({ "ok": true, "message": "Closed Minecraft launch session" });
        }
        finalize_playtime();
        h.mod_menu_closed();
        broadcast_game_state(false, None);
        return json!({ "ok": false, "message": "Minecraft is not running" });
    };
    {
        let mut s = st();
        s.intentional_close = true;
        s.last_closed_pid = pid;
    }
    let mut targets = vec![pid];
    if let Some(l) = launcher.filter(|l| *l != pid) {
        targets.push(l);
    }
    for t in targets {
        if let Err(e) = h.kill_tree(t) {
            st().intentional_close = false;
            return json!({ "ok": false, "message": e });
        }
    }
    let dir = st().last_game_dir.clone();
    handle_game_exit(Some(0), dir.as_deref());
    json!({ "ok": true, "message": "Closed Minecraft" })
}

/// "4" → "4G", "4096m" → "4096M"; anything else falls back.
pub fn normalize_memory(value: Option<&Value>, fallback: &str) -> String {
    let raw = match value {
        None | Some(Value::Null) => return fallback.into(),
        Some(Value::String(s)) if s.is_empty() => return fallback.into(),
        Some(v) => js::trim(&js::to_string(v)).to_uppercase(),
    };
    static RE: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"^\d+(\.\d+)?[GM]$").unwrap());
    if RE.is_match(&raw) {
        return raw;
    }
    if !raw.is_empty() && raw.bytes().all(|b| b.is_ascii_digit()) {
        return format!("{raw}G");
    }
    fallback.into()
}

/// A game this launcher was asked to close may need a moment to go away; any other game using
/// the folder is reported (never closed to make room). Its pid, or None.
pub async fn wait_for_leftover_minecraft(game_dir: &str) -> Option<u32> {
    let h = host();
    let last_closed = st().last_closed_pid;
    for _ in 0..6 {
        let own: Vec<u32> = h.find_game_pids(game_dir).await.into_iter().filter(|p| !is_second_game_pid(*p)).collect();
        let Some(first) = own.first().copied() else { return None };
        if !own.contains(&last_closed) {
            return Some(first);
        }
        sleep_ms(900.0).await;
    }
    Some(last_closed).filter(|p| *p != 0)
}

async fn sleep_ms(ms: f64) {
    if clock::is_test() {
        clock::set_test_now(Some(clock::now_ms() + ms));
        tokio::task::yield_now().await;
    } else {
        tokio::time::sleep(std::time::Duration::from_millis(ms as u64)).await;
    }
}

// ---- other accounts' games ----

pub fn plain_uuid(id: Option<&Value>) -> String {
    js::or_empty(id).replace('-', "").to_lowercase()
}

pub fn is_second_game_pid(pid: u32) -> bool {
    pid != 0 && st().second.contains_key(&pid)
}

/// Forget other accounts' games that have closed.
pub fn prune_second_games() {
    let h = host();
    let list: Vec<(u32, String)> = st().second.iter().map(|(p, g)| (*p, g.name.clone())).collect();
    for (pid, name) in list {
        if h.is_alive(pid) {
            continue;
        }
        st().second.shift_remove(&pid);
        log(&format!("[X Client \u{b7} {name}] Closed"), "info");
        broadcast_games();
    }
    let mut s = st();
    if s.second.is_empty() {
        s.second_watch = false;
    }
}

pub fn list_second_games() -> Value {
    prune_second_games();
    json!(st().second.iter().map(|(pid, g)| json!({ "pid": pid, "name": g.name })).collect::<Vec<_>>())
}

pub fn get_second_game(pid: u32) -> Option<SecondGame> {
    st().second.get(&pid).cloned()
}

/// Some game has the main mods folder open.
pub fn main_mods_busy() -> bool {
    if is_game_running() {
        return true;
    }
    prune_second_games();
    st().second.values().any(|g| g.uses_main_mods)
}

fn watch_second_games() {
    let start_timer = {
        let mut s = st();
        let was = s.second_watch;
        s.second_watch = true;
        !was && !clock::is_test()
    };
    if start_timer {
        crate::http::runtime().spawn(async {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                if !st().second_watch {
                    break;
                }
                prune_second_games();
            }
        });
    }
}

/// One 2 s check of other accounts' games (the harness calls it under a test clock).
pub fn second_watch_tick() {
    if st().second_watch {
        prune_second_games();
    }
}

/// A second game started: follow it until `on_second_end`.
pub fn register_second_game(pid: u32, game: SecondGame) {
    st().second.insert(pid, game);
    watch_second_games();
    broadcast_games();
}

/// Its process ended.
pub fn on_second_end(pid: u32, code: Option<i64>, tag: &str) {
    if st().second.shift_remove(&pid).is_none() {
        return;
    }
    let c = code.filter(|c| *c != 0);
    log(&format!("{tag} Closed{}", c.map_or(String::new(), |c| format!(" (code {c})"))), if c.is_some() { "warn" } else { "info" });
    broadcast_games();
}

pub fn launching_second(account: &str, on: bool) -> bool {
    let mut s = st();
    if on { s.launching_second.insert(account.into()) } else { s.launching_second.shift_remove(account) }
}

/// Games still open from before the launcher restarted (from `running-games.json`).
pub async fn adopt_running_games(app_data: &str) {
    let game_dir = library_sync::x_client_dir(app_data);
    let Some(saved) = read_text(&js::path_join(&game_dir, "running-games.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return };
    let games = saved.get("games").and_then(Value::as_array).cloned().unwrap_or_default();
    if games.is_empty() {
        return;
    }
    let alive = host().find_game_pids(&game_dir).await;
    for g in &games {
        let pid = g.get("pid").and_then(Value::as_f64).filter(|p| p.fract() == 0.0 && *p >= 0.0).map(|p| p as u32);
        let Some(pid) = pid.filter(|p| alive.contains(p)) else { continue };
        if st().active.pid == Some(pid) || st().second.contains_key(&pid) {
            continue;
        }
        let name = g.get("name").filter(|n| js::truthy(Some(n))).map_or("Minecraft".to_string(), js::to_string);
        st().second.insert(pid, SecondGame { name: name.clone(), uuid: plain_uuid(g.get("uuid")), payload: None, uses_main_mods: js::truthy(g.get("usesMainMods")) });
        log(&format!("[X Client \u{b7} {name}] Still running (pid {pid})"), "info");
    }
    if !st().second.is_empty() {
        {
            let mut s = st();
            if s.launch_setup.is_none() {
                s.launch_setup = saved.get("setup").filter(|v| !v.is_null()).cloned();
            }
        }
        watch_second_games();
    }
    broadcast_games();
}

/// Where a Play press for this account goes: "running" (already playing), "second" (next to
/// an open game) or "main".
pub fn route_launch(uuid: Option<&Value>) -> &'static str {
    let id = plain_uuid(uuid);
    let main = is_game_running();
    prune_second_games();
    let mine = {
        let s = st();
        (main && (s.main_account.0.is_empty() || s.main_account.0 == id)) || s.second.values().any(|g| g.uuid == id)
    };
    if mine {
        return "running";
    }
    if main_mods_busy() { "second" } else { "main" }
}

/// Close one account's game; without an account, the main game.
pub fn close_account_game(uuid: Option<&Value>) -> Value {
    let id = plain_uuid(uuid);
    if !id.is_empty() {
        let found = st().second.iter().find(|(_, g)| g.uuid == id).map(|(p, g)| (*p, g.name.clone()));
        if let Some((pid, name)) = found {
            if let Err(e) = host().kill_tree(pid) {
                return json!({ "ok": false, "message": e });
            }
            watch_second_games();
            return json!({ "ok": true, "message": format!("Closing Minecraft ({name})") });
        }
        let main = st().main_account.0.clone();
        if !main.is_empty() && main != id {
            return json!({ "ok": false, "message": "That account is not playing." });
        }
    }
    close_game()
}

/// This account's own mods folder: the main game's mods minus ones now off or removed, plus
/// ones turned on or added since. The running game's jars are only read. `{ dir, count }`.
pub fn prepare_account_mods(setup: &Value, uuid: &str, payload: &Value, app_data: &str, log_line: library_sync::Log) -> Result<Value, String> {
    let game_dir = js::or_empty(setup.get("gameDir"));
    let src = js::path_join(&game_dir, "mods");
    let dest = js::path_join(&js::path_join(&game_dir, "account-mods"), uuid);
    let root = Path::new(&game_dir);
    mkdir_p(&dest)?;
    let items: Vec<Value> = payload.get("library").and_then(Value::as_array).cloned().unwrap_or_default();
    let library: Vec<&Value> = items.iter().filter(|i| i.get("kind") == Some(&json!("mod"))).collect();
    let modpack = items.iter().any(|i| i.get("kind") == Some(&json!("modpack")) && i.get("enabled") != Some(&Value::Bool(false)));
    let read_names = |d: &str| -> Vec<String> {
        std::fs::read_dir(d).map(|it| it.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default()
    };
    let on = if exists(&src) { read_names(&src) } else { vec![] };
    let mut off: IndexSet<String> = IndexSet::new();
    let mut wanted: IndexSet<String> = IndexSet::new();
    let mut extra: Vec<(String, String)> = vec![];
    static DISABLED_JAR: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.jar\.disabled$", true));
    static JAR: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.jar$", true));
    for item in library {
        let names = library_sync::find_disk_jars_for_item(&src, item);
        if item.get("enabled") == Some(&Value::Bool(false)) {
            off.extend(names);
            continue;
        }
        wanted.extend(names.iter().cloned());
        if names.iter().any(|n| on.iter().any(|f| f.to_lowercase() == *n)) {
            continue;
        }
        let mut spares: Vec<(String, f64)> = on
            .iter()
            .filter(|f| names.contains(&f.to_lowercase().trim_end_matches(".disabled").to_string()) && DISABLED_JAR.is_match(f))
            .map(|f| (f.clone(), std::fs::metadata(js::path_join(&src, f)).map(|m| js::mtime_ms(&m)).unwrap_or(0.0)))
            .collect();
        js::v8_sort(&mut spares, |a, b| b.1 - a.1);
        if let Some((f, _)) = spares.first() {
            extra.push((js::path_join(&src, f), js::regex(r"\.disabled$", true).replacen(f, 1, "").into_owned()));
        } else if let Some(Value::String(fp)) = item.get("filePath")
            && JAR.is_match(fp)
            && exists(fp)
        {
            extra.push((fp.clone(), js::win32_basename(fp).to_string()));
        }
    }
    let mut copies: IndexMap<String, (String, String)> = IndexMap::new();
    for f in &on {
        if !JAR.is_match(f) {
            continue;
        }
        if !library_sync::is_protected_game_mod(f, app_data) {
            let key = f.to_lowercase();
            if off.contains(&key) && !wanted.contains(&key) {
                continue;
            }
            if crate::mod_ops::is_pending_delete(root, f) || crate::mod_ops::is_blocked(root, &json!({ "fileName": f })) {
                continue;
            }
        }
        copies.insert(f.to_lowercase(), (js::path_join(&src, f), f.clone()));
    }
    let id_of = |p: &str| crate::mod_sanitize::read_fabric_mod(p).get("id").filter(|i| js::truthy(Some(i))).map(js::to_string);
    let mut ids: IndexSet<String> = copies.values().filter_map(|(from, _)| id_of(from)).collect();
    for (from, name) in extra {
        let id = id_of(&from);
        if id.as_ref().is_some_and(|i| ids.contains(i)) {
            continue;
        }
        if let Some(i) = id {
            ids.insert(i);
        }
        wanted.insert(name.to_lowercase());
        copies.insert(name.to_lowercase(), (from, name));
    }
    for f in read_names(&dest) {
        if !copies.contains_key(&f.to_lowercase()) {
            let p = js::path_join(&dest, &f);
            let _ = std::fs::remove_dir_all(&p).or_else(|_| std::fs::remove_file(&p));
        }
    }
    for (from, name) in copies.values() {
        let to = js::path_join(&dest, name);
        if skip_copy(from, &to) {
            continue;
        }
        std::fs::copy(from, &to).map_err(|e| js::fs_error_message(&e, "copyfile", from))?;
        if let Ok(meta) = std::fs::metadata(from)
            && let Ok(f) = std::fs::File::options().write(true).open(&to)
        {
            let _ = f.set_times(std::fs::FileTimes::new().set_accessed(meta.accessed().unwrap_or(std::time::SystemTime::now())).set_modified(meta.modified().unwrap_or(std::time::SystemTime::now())));
        }
    }
    let other_profile = js::truthy(payload.get("profileId")) && js::truthy(setup.get("profileId")) && payload.get("profileId") != setup.get("profileId");
    if other_profile && !modpack {
        for (_, name) in copies.values() {
            if crate::shaders::keeps_shader_loader(&game_dir, name) {
                wanted.insert(name.to_lowercase());
            }
        }
        let wanted_v: Vec<Value> = wanted.iter().map(|w| json!(w)).collect();
        library_sync::disable_unlisted_mod_jars(&dest, &wanted_v, None, app_data, log_line);
    }
    let count = read_names(&dest).iter().filter(|f| JAR.is_match(f)).count();
    Ok(json!({ "dir": dest, "count": count }))
}

/// launchGame's `shouldSkipCopy`.
fn skip_copy(src: &str, dest: &str) -> bool {
    if src.is_empty() || !exists(src) {
        return true;
    }
    if js::resolve(src).to_lowercase() == js::resolve(dest).to_lowercase() {
        return true;
    }
    if !exists(dest) {
        return false;
    }
    match (std::fs::metadata(src), std::fs::metadata(dest)) {
        (Ok(s), Ok(d)) => s.is_file() && d.is_file() && s.len() == d.len() && (js::mtime_ms(&s) - js::mtime_ms(&d)).abs() < 2.0,
        _ => false,
    }
}

/// The heap for a second game that still fits next to the first one (`free_bytes`: free RAM).
pub fn second_heap(setup: &Value, free_bytes: f64) -> Value {
    static RE: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^(\d+(?:\.\d+)?)([GM])$", true));
    let raw = js::or_empty(setup.get("maxMem"));
    let gb = RE.captures(&raw).map_or(4.0, |c| c[1].parse::<f64>().unwrap_or(4.0) / if c[2].eq_ignore_ascii_case("M") { 1024.0 } else { 1.0 });
    let free = free_bytes / 1024f64.powi(3);
    let max = js::round(gb.min((free - 1.5).max(2.0)) * 1024.0);
    let shown = js::number_to_string(max);
    json!({ "max": format!("{shown}M"), "min": format!("{}M", js::number_to_string(max.min(1024.0))) })
}
