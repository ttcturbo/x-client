//! Port of electron/gameCommands.cjs: commands the in-game mod sends through
//! `.xclient/game-command.json` (`{ action: "restart", ts, pid, rejoin }`). The launcher answers in
//! `game-command-ack.json` so the mod knows someone is listening, waits for the game to close
//! (closing it after 45 s), and launches it again with the same settings, rejoining a server
//! when asked. A second account's game restarts on its own.
//!
//! launchGame isn't ported yet, so the game's state comes through `Launcher` and the relaunch
//! through `Hooks`, both implemented by the app.

use crate::cape_sync::{mkdir_p, read_text, write_file};
use crate::{clock, js};
use serde_json::{Map, Value, json};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Commands older than this are ignored (a file left over from before the launcher started).
const MAX_AGE_MS: f64 = 15000.0;
/// How long the game gets to save and quit on its own before it is closed.
const EXIT_WAIT_MS: f64 = 45000.0;

pub type BoxFuture = Pin<Box<dyn Future<Output = Result<Value, String>> + Send>>;

/// The parts of launchGame this needs.
pub trait Launcher: Send + Sync {
    fn is_game_running(&self) -> bool;
    fn close_game(&self);
    fn is_process_alive(&self, pid: &Value) -> bool;
    /// `{ name, payload }` of another account's game with this pid, if there is one.
    fn get_second_game(&self, pid: &Value) -> Option<Value>;
    fn list_second_games(&self);
}

/// What main.cjs hands in: the last launch, how to launch again, and the log.
pub trait Hooks: Send + Sync {
    fn get_last_launch(&self) -> Value;
    fn relaunch(&self, payload: Value) -> BoxFuture;
    fn relaunch_second(&self, payload: Value) -> BoxFuture;
    fn log(&self, line: &str, level: &str);
}

static LAST_TS: AtomicU64 = AtomicU64::new(0);
static RESTARTING: AtomicBool = AtomicBool::new(false);

fn last_ts() -> f64 {
    f64::from_bits(LAST_TS.load(Ordering::SeqCst))
}

fn set_last_ts(v: f64) {
    LAST_TS.store(v.to_bits(), Ordering::SeqCst);
}

/// Back to a fresh launcher session (tests).
pub fn reset_state() {
    set_last_ts(0.0);
    RESTARTING.store(false, Ordering::SeqCst);
}

fn dir_of(app_data: &str) -> String {
    js::path_join(app_data, ".xclient")
}

fn read_command(file: &str) -> Option<Value> {
    serde_json::from_str(&read_text(file).ok()?).ok()
}

fn ack(app_data: &str, ts: f64, busy: bool) {
    let mut m = Map::new();
    m.insert("ts".into(), json!(ts));
    m.insert("at".into(), json!(clock::now_ms()));
    if busy {
        m.insert("busy".into(), json!(true));
    }
    let _ = write_file(&js::path_join(&dir_of(app_data), "game-command-ack.json"), js::stringify(&Value::Object(m), 0).as_bytes());
}

/// A wait: real time, or the test clock moved on.
async fn sleep(ms: f64) {
    if clock::is_test() {
        clock::set_test_now(Some(clock::now_ms() + ms));
        tokio::task::yield_now().await;
    } else {
        tokio::time::sleep(Duration::from_millis(ms as u64)).await;
    }
}

async fn wait_for_exit(lg: &dyn Launcher, ms: f64) -> bool {
    let until = clock::now_ms() + ms;
    while clock::now_ms() < until {
        if !lg.is_game_running() {
            return true;
        }
        sleep(400.0).await;
    }
    !lg.is_game_running()
}

/// `{ ...v }` for a JSON value.
fn spread(v: &Value) -> Map<String, Value> {
    js::spread(Some(v))
}

fn result_ok(r: &Value) -> bool {
    js::truthy(r.get("ok"))
}

async fn restart_game(cmd: Value, lg: Arc<dyn Launcher>, hooks: Arc<dyn Hooks>) {
    let last = hooks.get_last_launch();
    if !js::truthy(Some(&last)) {
        hooks.log("[X Client] Restart asked for, but this launcher session has not launched a game yet", "warn");
        return;
    }
    RESTARTING.store(true, Ordering::SeqCst);
    let run = async {
        hooks.log("[X Client] Restarting Minecraft\u{2026}", "info");
        let exited = wait_for_exit(lg.as_ref(), EXIT_WAIT_MS).await;
        tick().await;
        if !exited {
            hooks.log("[X Client] Minecraft did not close in time, so closing it for the restart", "warn");
            lg.close_game();
            wait_for_exit(lg.as_ref(), 10000.0).await;
            tick().await;
        }
        // Give Windows a moment to release mod jars and the log file.
        sleep(1500.0).await;
        let mut payload = spread(&last);
        match cmd.get("rejoin").filter(|r| js::truthy(Some(r))) {
            Some(r) => {
                payload.insert("serverAddress".into(), json!(js::to_string(r)));
                payload.insert("serverName".into(), json!(js::to_string(r)));
            }
            None => {
                payload.shift_remove("serverAddress");
                payload.shift_remove("serverName");
            }
        }
        let result = hooks.relaunch(Value::Object(payload)).await?;
        let msg = result.get("message").filter(|m| js::truthy(Some(m))).map_or(String::new(), |m| format!(" \u{b7} {}", js::to_string(m)));
        let ok = result_ok(&result);
        hooks.log(&format!("[X Client] Restart {}{msg}", if ok { "done" } else { "failed" }), if ok { "info" } else { "error" });
        Ok::<(), String>(())
    };
    if let Err(e) = run.await {
        hooks.log(&format!("[X Client] Restart failed: {e}"), "error");
    }
    RESTARTING.store(false, Ordering::SeqCst);
}

/// Restart from the Esc menu of another account's game: only that game restarts.
async fn restart_second(cmd: Value, game: Value, lg: Arc<dyn Launcher>, hooks: Arc<dyn Hooks>) {
    RESTARTING.store(true, Ordering::SeqCst);
    let pid = cmd.get("pid").cloned().unwrap_or(Value::Null);
    let run = async {
        let until = clock::now_ms() + EXIT_WAIT_MS;
        while lg.is_process_alive(&pid) && clock::now_ms() < until {
            sleep(400.0).await;
        }
        if lg.is_process_alive(&pid) {
            return Ok(());
        }
        lg.list_second_games();
        sleep(1500.0).await;
        let mut payload = spread(game.get("payload").unwrap_or(&Value::Null));
        match cmd.get("rejoin").filter(|r| js::truthy(Some(r))) {
            Some(r) => {
                payload.insert("serverAddress".into(), json!(js::to_string(r)));
            }
            None => {
                payload.shift_remove("serverAddress");
            }
        }
        let result = hooks.relaunch_second(Value::Object(payload)).await?;
        let ok = result_ok(&result);
        let msg = result.get("message").filter(|m| js::truthy(Some(m))).map_or(String::new(), js::to_string);
        hooks.log(
            &format!("[X Client \u{b7} {}] Restart {} \u{b7} {msg}", js::template(game.get("name")), if ok { "done" } else { "failed" }),
            if ok { "info" } else { "error" },
        );
        Ok::<(), String>(())
    };
    if let Err(e) = run.await {
        hooks.log(&format!("[X Client] Restart failed: {e}"), "error");
    }
    RESTARTING.store(false, Ordering::SeqCst);
}

/// The rest of a restart after its first pause: the caller runs it in the background.
pub type Restart = Pin<Box<dyn Future<Output = ()> + Send>>;

/// Read the command file and act on a new, recent command. A restart starts right away (up to
/// its first pause, as a JS async call would) and the rest is returned to run in the background.
pub fn handle(app_data: &str, file: &str, lg: Arc<dyn Launcher>, hooks: Arc<dyn Hooks>) -> Option<Restart> {
    let cmd = read_command(file).filter(|c| js::truthy(Some(c)))?;
    let ts = match cmd.get("ts") {
        Some(Value::Number(n)) if !cmd.is_array() => n.as_f64().unwrap_or(f64::NAN),
        _ => return None,
    };
    if ts.is_nan() || ts <= last_ts() {
        return None;
    }
    set_last_ts(ts);
    if clock::now_ms() - ts > MAX_AGE_MS {
        return None;
    }
    if cmd.get("action") != Some(&json!("restart")) {
        return None;
    }
    if RESTARTING.load(Ordering::SeqCst) {
        ack(app_data, ts, true);
        return None;
    }
    let pid = cmd.get("pid").cloned().unwrap_or(Value::Null);
    if let Some(second) = lg.get_second_game(&pid).filter(|g| js::truthy(Some(g))) {
        // Found again after X Client restarted: how it was launched isn't known, so it stays open.
        if !js::truthy(second.get("payload")) {
            return None;
        }
        ack(app_data, ts, false);
        return start(restart_second(cmd, second, lg, hooks));
    }
    ack(app_data, ts, false);
    start(restart_game(cmd, lg, hooks))
}

/// Like calling an async function in JS without awaiting it: it runs right away up to its first
/// pause (so a second command a moment later already sees "restarting"), then in the background.
fn start(fut: impl Future<Output = ()> + Send + 'static) -> Option<Restart> {
    let mut fut = Box::pin(fut);
    let _rt = crate::http::runtime().enter();
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    match fut.as_mut().poll(&mut cx) {
        std::task::Poll::Ready(()) => None,
        std::task::Poll::Pending => Some(fut),
    }
}

/// One `await` of something already done: JS still lets other work run first.
async fn tick() {
    tokio::task::yield_now().await;
}

static WATCH: Mutex<Option<tokio::task::JoinHandle<()>>> = Mutex::new(None);

/// Skip whatever command is already there, then check the file every 400 ms (like
/// `fs.watchFile`) and handle it when it changes. `Err` where Node throws (no `.xclient`).
pub fn register(app_data: &str, lg: Arc<dyn Launcher>, hooks: Arc<dyn Hooks>) -> Result<(), String> {
    let dir = dir_of(app_data);
    mkdir_p(&dir)?;
    let file = js::path_join(&dir, "game-command.json");
    if let Some(prior) = read_command(&file).filter(|c| js::truthy(Some(c)))
        && let Some(Value::Number(n)) = prior.get("ts").filter(|_| !prior.is_array())
    {
        set_last_ts(n.as_f64().unwrap_or(0.0));
    }
    let app_data = app_data.to_string();
    let stamp = |f: &str| std::fs::metadata(f).ok().map(|m| (m.modified().ok(), m.len()));
    let task = crate::http::runtime().spawn(async move {
        let mut prev = stamp(&file);
        loop {
            tokio::time::sleep(Duration::from_millis(400)).await;
            let now = stamp(&file);
            if now != prev {
                prev = now;
                if let Some(rest) = handle(&app_data, &file, lg.clone(), hooks.clone()) {
                    tokio::spawn(rest);
                }
            }
        }
    });
    if let Some(old) = WATCH.lock().unwrap().replace(task) {
        old.abort();
    }
    Ok(())
}

/// Stop watching the command file (`fs.unwatchFile`).
pub fn stop_watching() {
    if let Some(task) = WATCH.lock().unwrap().take() {
        task.abort();
    }
}
