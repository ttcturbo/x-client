//! Port of the file side of electron/recording.cjs: the recording state file the game reads,
//! start / stop / toggle commands from the in-game mod (`recording-command.json`, polled every
//! 400 ms), where recordings are saved, writing a finished recording (inside the recordings
//! folder only), and the order capture sources are offered in.
//!
//! Screen capture, IPC and opening the folder stay with the app: `broadcast` receives each
//! command (`{ action, ts }`) for the app's windows.

use crate::cape_sync::{exists, mkdir_p, read_text, write_file};
use crate::{clock, js};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Leftover start / toggle files from a previous session (or OneDrive touching them) are
/// ignored after this long.
const MAX_COMMAND_AGE_MS: f64 = 8000.0;

pub type Broadcast = Arc<dyn Fn(Value) + Send + Sync>;

static REGISTERED: AtomicBool = AtomicBool::new(false);
static LAST_TS: AtomicU64 = AtomicU64::new(0);
static LAST_MTIME: AtomicU64 = AtomicU64::new(0);
static WATCHER: Mutex<Option<tokio::task::JoinHandle<()>>> = Mutex::new(None);
/// Whether a watcher is running (a test clock runs polls only when asked).
static WATCHING: AtomicBool = AtomicBool::new(false);

fn get(a: &AtomicU64) -> f64 {
    f64::from_bits(a.load(Ordering::SeqCst))
}

fn set(a: &AtomicU64, v: f64) {
    a.store(v.to_bits(), Ordering::SeqCst);
}

fn xclient_dir(app_data: &str) -> String {
    js::path_join(app_data, ".xclient")
}

fn command_path(app_data: &str) -> String {
    js::path_join(&xclient_dir(app_data), "recording-command.json")
}

fn state_path(app_data: &str) -> String {
    js::path_join(&xclient_dir(app_data), "recording-state.json")
}

/// The recordings folder, created if needed. `Err` where Node throws.
pub fn recordings_dir(app_data: &str) -> Result<String, String> {
    let dir = js::path_join(&xclient_dir(app_data), "recordings");
    mkdir_p(&dir)?;
    Ok(dir)
}

fn field(v: &Value, key: &str) -> Option<Value> {
    match v {
        Value::Object(m) => m.get(key).cloned(),
        _ => None,
    }
}

/// Merge `partial` (`{ recording, source }`) into the state file the game reads.
pub fn write_recording_state(app_data: &str, partial: &Value) -> Value {
    let run = || -> Result<Value, String> {
        mkdir_p(&xclient_dir(app_data))?;
        let file = state_path(app_data);
        let prev = if exists(&file) {
            read_text(&file)
                .ok()
                .and_then(|t| serde_json::from_str::<Value>(&t).ok())
                .filter(|v| js::truthy(Some(v)))
                .unwrap_or(json!({}))
        } else {
            json!({})
        };
        let recording = match field(partial, "recording") {
            Some(v) if !v.is_null() => js::truthy(Some(&v)),
            _ => js::truthy(field(&prev, "recording").as_ref()),
        };
        let source = [field(partial, "source"), field(&prev, "source")].into_iter().flatten().find(|v| js::truthy(Some(v))).unwrap_or(json!("launcher"));
        let next = json!({ "recording": recording, "updatedAt": clock::now_ms(), "source": source });
        write_file(&file, js::stringify(&next, 2).as_bytes())?;
        Ok(next)
    };
    run().unwrap_or_else(|_| json!({ "recording": false, "updatedAt": clock::now_ms() }))
}

/// `Number(v) > 0` and finite, from a parsed command.
fn number(v: Option<&Value>) -> f64 {
    js::to_number(v)
}

/// Mark a command left from before as consumed, so launching doesn't start a recording.
fn adopt_existing_command_file(app_data: &str) {
    let file = command_path(app_data);
    if !exists(&file) {
        return;
    }
    let Ok(meta) = std::fs::metadata(&file) else {
        set(&LAST_TS, clock::now_ms());
        return;
    };
    let mtime = js::mtime_ms(&meta);
    set(&LAST_MTIME, mtime);
    let mut ts = mtime;
    if let Some(raw) = read_text(&file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        let parsed = if raw.is_null() { f64::NAN } else { number(field(&raw, "ts").as_ref()) };
        if parsed.is_finite() && parsed > 0.0 {
            ts = parsed;
        }
    }
    set(&LAST_TS, ts);
}

/// One look at the command file: a new, recent start / stop / toggle goes to `broadcast`.
pub fn poll_recording_command(app_data: &str, broadcast: &Broadcast) {
    let file = command_path(app_data);
    if !exists(&file) {
        return;
    }
    let Ok(meta) = std::fs::metadata(&file) else { return };
    let mtime = js::mtime_ms(&meta);
    if mtime == get(&LAST_MTIME) {
        return;
    }
    set(&LAST_MTIME, mtime);
    let Some(raw) = read_text(&file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return };
    let action = js::or_empty(field(&raw, "action").as_ref()).to_lowercase();
    let n = number(field(&raw, "ts").as_ref());
    let ts = if n != 0.0 && !n.is_nan() { n } else { mtime };
    if action.is_empty() || ts <= get(&LAST_TS) {
        return;
    }
    set(&LAST_TS, ts);
    if clock::now_ms() - ts > MAX_COMMAND_AGE_MS {
        return;
    }
    if matches!(action.as_str(), "start" | "stop" | "toggle") {
        let ts = if ts != 0.0 { ts } else { clock::now_ms() };
        broadcast(json!({ "action": action, "ts": ts }));
    }
}

/// Watch for commands from the game (every 400 ms). Under a test clock no timer runs; the
/// harness polls by hand.
pub fn start_command_watcher(app_data: &str, broadcast: Broadcast) {
    if WATCHING.swap(true, Ordering::SeqCst) {
        return;
    }
    let _ = mkdir_p(&xclient_dir(app_data));
    adopt_existing_command_file(app_data);
    if clock::is_test() {
        return;
    }
    let app_data = app_data.to_string();
    let task = crate::http::runtime().spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(400)).await;
            poll_recording_command(&app_data, &broadcast);
        }
    });
    *WATCHER.lock().unwrap() = Some(task);
}

/// What `registerRecordingIpc` does besides registering handlers: reset the state file and
/// start watching. Only the first call does anything.
pub fn register(app_data: &str, broadcast: Broadcast) {
    if REGISTERED.swap(true, Ordering::SeqCst) {
        return;
    }
    write_recording_state(app_data, &json!({ "recording": false, "source": "launcher" }));
    start_command_watcher(app_data, broadcast);
}

/// Whether `register` ran (the app's IPC handlers exist only after it).
pub fn is_registered() -> bool {
    REGISTERED.load(Ordering::SeqCst)
}

pub fn is_watching() -> bool {
    WATCHING.load(Ordering::SeqCst)
}

/// Stop watching and forget the last command.
pub fn dispose() {
    if let Some(t) = WATCHER.lock().unwrap().take() {
        t.abort();
    }
    WATCHING.store(false, Ordering::SeqCst);
    set(&LAST_TS, 0.0);
    set(&LAST_MTIME, 0.0);
}

/// A fresh launcher session (tests).
pub fn reset_for_tests() {
    dispose();
    REGISTERED.store(false, Ordering::SeqCst);
}

/// `recording-save-path`: a new file name stamped with the current UTC time.
pub fn save_path(app_data: &str, payload: &Value) -> Result<Value, String> {
    let dir = recordings_dir(app_data)?;
    let stamp = chrono::DateTime::from_timestamp_millis(clock::now_ms() as i64).unwrap_or_default().format("%Y-%m-%d_%H-%M-%S");
    let ext = if field(payload, "ext") == Some(json!("mp4")) { "mp4" } else { "webm" };
    let path = js::path_join(&dir, &format!("xclient-{stamp}.{ext}"));
    Ok(json!({ "ok": true, "path": path, "dir": dir }))
}

/// Node's `path.win32.isAbsolute`.
fn is_absolute(p: &str) -> bool {
    let b = p.as_bytes();
    matches!(b.first(), Some(b'\\' | b'/')) || (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/'))
}

/// `recording-write-file`: save a finished recording, only inside the recordings folder.
pub fn write_recording(app_data: &str, path: Option<&Value>, data: Option<&[u8]>) -> Value {
    let run = || -> Result<Value, String> {
        let file_path = js::or_empty(path);
        if file_path.is_empty() || !is_absolute(&file_path) {
            return Ok(json!({ "ok": false, "message": "Invalid path" }));
        }
        let root = js::resolve(&recordings_dir(app_data)?);
        let resolved = js::resolve(&file_path);
        if !resolved.starts_with(&format!("{root}\\")) && resolved != root {
            return Ok(json!({ "ok": false, "message": "Path outside recordings folder" }));
        }
        let Some(data) = data else { return Ok(json!({ "ok": false, "message": "No data" })) };
        mkdir_p(&js::dirname(&resolved))?;
        write_file(&resolved, data)?;
        Ok(json!({ "ok": true, "path": resolved }))
    };
    run().unwrap_or_else(|message| json!({ "ok": false, "message": message }))
}

/// `recording-write-command`: what the overlay's button sends, handled right away.
pub fn write_command(app_data: &str, payload: &Value, broadcast: &Broadcast) -> Value {
    let run = || -> Result<Value, String> {
        let action = field(payload, "action").filter(|a| js::truthy(Some(a))).map_or("toggle".to_string(), |a| js::to_string(&a)).to_lowercase();
        mkdir_p(&xclient_dir(app_data))?;
        let ts = clock::now_ms();
        let source = field(payload, "source").filter(|s| js::truthy(Some(s))).unwrap_or(json!("overlay"));
        let body = json!({ "action": action, "ts": ts, "source": source });
        write_file(&command_path(app_data), js::stringify(&body, 2).as_bytes())?;
        set(&LAST_MTIME, 0.0);
        poll_recording_command(app_data, broadcast);
        Ok(json!({ "ok": true, "action": action, "ts": ts }))
    };
    run().unwrap_or_else(|message| json!({ "ok": false, "message": message }))
}

/// `recording-get-state`
pub fn get_state(app_data: &str) -> Value {
    let file = state_path(app_data);
    if !exists(&file) {
        return json!({ "ok": true, "recording": false });
    }
    let recording = read_text(&file)
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(|v| !v.is_null())
        .is_some_and(|v| js::truthy(field(&v, "recording").as_ref()));
    json!({ "ok": true, "recording": recording })
}

/// Capture sources with Minecraft's window first, then X Client's, then the rest by name.
pub fn sort_sources(sources: &mut [Value]) {
    let score = |v: &Value| {
        let lower = js::or_empty(v.get("name")).to_lowercase();
        if lower.contains("minecraft") {
            0
        } else if lower.contains("x client") {
            1
        } else {
            2
        }
    };
    sources.sort_by(|a, b| score(a).cmp(&score(b)).then_with(|| js::locale_compare(&js::template(a.get("name")), &js::template(b.get("name")))));
}
