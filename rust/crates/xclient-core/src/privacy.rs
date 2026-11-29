//! Port of electron/privacy.cjs: the local-only privacy lock (`.xclient/privacy.json`).
//! `None` for the app data folder stands for "no Electron app available": defaults, no file.

use crate::js;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub fn privacy_path(app_data: &Path) -> PathBuf {
    app_data.join(".xclient").join("privacy.json")
}

fn defaults() -> Value {
    json!({ "localOnly": true })
}

pub fn load_privacy(app_data: Option<&Path>) -> Value {
    let Some(dir) = app_data else { return defaults() };
    let file = privacy_path(dir);
    if !file.exists() {
        return defaults();
    }
    let Some(raw) = std::fs::read(&file).ok().and_then(|b| parse_utf8_json(&b)) else { return defaults() };
    // `raw.localOnly` throws on null (caught: defaults); any other value just has no such field.
    if raw.is_null() {
        return defaults();
    }
    json!({ "localOnly": raw.get("localOnly") != Some(&Value::Bool(false)) })
}

pub fn is_local_only(app_data: Option<&Path>) -> bool {
    load_privacy(app_data)["localOnly"] != Value::Bool(false)
}

/// `Err` where Node throws: a `null` patch (`patch.localOnly` on null).
pub fn save_privacy(app_data: Option<&Path>, patch: Option<&Value>) -> Result<Value, String> {
    let mut next = load_privacy(app_data);
    match patch {
        Some(Value::Null) => return Err("TypeError".into()),
        Some(Value::Object(p)) => {
            if let Some(Value::Bool(b)) = p.get("localOnly") {
                next["localOnly"] = Value::Bool(*b);
            }
        }
        _ => {}
    }
    if let Some(dir) = app_data {
        let file = privacy_path(dir);
        if let Some(parent) = file.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(&file, js::stringify(&next, 2));
    }
    Ok(next)
}

/// `JSON.parse(fs.readFileSync(file, 'utf8'))`: invalid UTF-8 becomes U+FFFD, and a BOM is
/// not skipped (JSON.parse rejects it).
pub fn parse_utf8_json(bytes: &[u8]) -> Option<Value> {
    let text = String::from_utf8_lossy(bytes);
    // Same grammar and the same four whitespace characters as JSON.parse.
    serde_json::from_str(&text).ok()
}
