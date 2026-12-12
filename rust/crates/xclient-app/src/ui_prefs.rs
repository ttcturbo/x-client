//! The little view preferences the React app keeps in localStorage (the Logs filters). Electron's localStorage lives in Chromium's own database, out of reach here, so the
//! native app keeps its copy in `%APPDATA%\.xclient\native-ui.json`.
//!
//! Read from disk once and kept in memory: the skin views ask for the equipped skin and cape
//! every frame, and a file read per ask (with an antivirus scanning each one) made them crawl.

use crate::data;
use serde_json::{Map, Value};
use std::path::PathBuf;
use std::sync::Mutex;

pub const KILL_LOGS: &str = "killLogs";
pub const ERRORS_ONLY: &str = "logsErrorsOnly";

/// The prefs file and its contents, by path (tests point the app data elsewhere).
static CACHE: Mutex<Option<(PathBuf, Map<String, Value>)>> = Mutex::new(None);

fn file() -> PathBuf {
    data::app_data().join(".xclient").join("native-ui.json")
}

fn read(path: &PathBuf) -> Map<String, Value> {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

/// The value of `key`, from memory once the file has been read.
fn get(key: &str) -> Option<Value> {
    let path = file();
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if g.as_ref().is_none_or(|(p, _)| *p != path) {
        let m = read(&path);
        *g = Some((path, m));
    }
    g.as_ref().and_then(|(_, m)| m.get(key).cloned())
}

fn set(key: &str, value: Value) {
    let path = file();
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if g.as_ref().is_none_or(|(p, _)| *p != path) {
        let m = read(&path);
        *g = Some((path.clone(), m));
    }
    let Some((_, m)) = g.as_mut() else { return };
    m.insert(key.into(), value);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(&path, Value::Object(m.clone()).to_string()) {
        crate::applog::warn(&format!("could not save {}: {e}", path.display()));
    }
}

pub fn get_bool(key: &str) -> bool {
    get(key).and_then(|v| v.as_bool()).unwrap_or(false)
}

pub fn set_bool(key: &str, value: bool) {
    set(key, Value::Bool(value));
}

pub fn get_str(key: &str) -> String {
    get(key).and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

pub fn set_str(key: &str, value: &str) {
    set(key, Value::String(value.into()));
}
