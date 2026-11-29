//! Port of electron/launcherStore.cjs: the library/profiles snapshot in
//! `<appData>/.xclient/launcher-state.json`.

use crate::{clock, js};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub fn state_path(app_data: &Path) -> PathBuf {
    app_data.join(".xclient").join("launcher-state.json")
}

/// The saved state, or `None` when missing or unreadable.
pub fn load_launcher_state(app_data: &Path) -> Option<Value> {
    let bytes = fs::read(state_path(app_data)).ok()?;
    match serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes)).ok()? {
        // `typeof x === 'object'` is true for arrays too.
        v @ (Value::Object(_) | Value::Array(_)) => Some(v),
        _ => None,
    }
}

pub fn save_launcher_state(app_data: &Path, state: &Value) -> std::io::Result<Value> {
    let file = state_path(app_data);
    fs::create_dir_all(file.parent().unwrap())?;
    let list = |key: &str| match state.get(key) {
        Some(v @ Value::Array(_)) => v.clone(),
        _ => json!([]),
    };
    let payload = json!({
        "savedAt": clock::now_ms(),
        "library": list("library"),
        "profiles": list("profiles"),
        "activeProfileId": js::or_empty(state.get("activeProfileId")),
    });
    let tmp = file.with_extension("json.tmp");
    fs::write(&tmp, js::stringify(&payload, 2))?;
    js::node_rename(&tmp, &file)?;
    Ok(payload)
}
