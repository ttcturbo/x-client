//! The little view preferences the React app keeps in localStorage (the Logs filters). Electron's localStorage lives in Chromium's own database, out of reach here, so the
//! native app keeps its copy in `%APPDATA%\.xclient\native-ui.json`.

use crate::data;
use serde_json::{Map, Value};
use std::path::PathBuf;

pub const KILL_LOGS: &str = "killLogs";
pub const ERRORS_ONLY: &str = "logsErrorsOnly";

fn file() -> PathBuf {
    data::app_data().join(".xclient").join("native-ui.json")
}

fn load() -> Map<String, Value> {
    std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.as_object().cloned()).unwrap_or_default()
}

pub fn get_bool(key: &str) -> bool {
    load().get(key).and_then(Value::as_bool).unwrap_or(false)
}

pub fn set_bool(key: &str, value: bool) {
    let mut m = load();
    m.insert(key.into(), Value::Bool(value));
    let path = file();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(&path, Value::Object(m).to_string()) {
        crate::applog::warn(&format!("could not save {}: {e}", path.display()));
    }
}

pub fn get_str(key: &str) -> String {
    load().get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

pub fn set_str(key: &str, value: &str) {
    let mut m = load();
    m.insert(key.into(), Value::String(value.into()));
    let path = file();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(&path, Value::Object(m).to_string()) {
        crate::applog::warn(&format!("could not save {}: {e}", path.display()));
    }
}
