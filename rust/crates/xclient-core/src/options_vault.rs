//! Port of electron/optionsVault.cjs: keeps keybinds and settings across Minecraft versions.
//!
//! Every version shares one options.txt, but Minecraft rewrites it with only the options it
//! knows, so launching a version without a mod's keybind deletes it. The vault remembers every
//! option ever seen (latest value wins) and puts back missing ones before a launch. Options
//! already in options.txt are never overwritten.

use crate::{clock, js};
use indexmap::IndexMap;
use serde_json::{Map, Value, json};
use std::fs;
use std::path::Path;

const VAULT_FILE: &str = "options-vault.json";
/// Per-file bookkeeping that must come from the version that wrote it.
const SKIP_KEYS: [&str; 1] = ["version"];

/// `key:value` lines in order; a repeated key keeps its first position and its last value.
pub fn parse_options(text: &str) -> IndexMap<String, String> {
    let mut map = IndexMap::new();
    for line in js::split_crlf(text) {
        match line.find(':') {
            Some(i) if i > 0 => {
                map.insert(line[..i].to_string(), line[i + 1..].to_string());
            }
            _ => {}
        }
    }
    map
}

fn read_vault(game_dir: &Path) -> Map<String, Value> {
    let Ok(bytes) = fs::read(game_dir.join(VAULT_FILE)) else { return Map::new() };
    match serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes)) {
        Ok(Value::Object(mut raw)) => match raw.remove("options") {
            Some(Value::Object(options)) => options,
            _ => Map::new(),
        },
        _ => Map::new(),
    }
}

fn write_vault(game_dir: &Path, options: Map<String, Value>) -> std::io::Result<()> {
    let file = game_dir.join(VAULT_FILE);
    let tmp = game_dir.join(format!("{VAULT_FILE}.tmp"));
    let body = json!({ "savedAt": clock::now_ms(), "options": Value::Object(options) });
    fs::write(&tmp, js::stringify(&body, 1))?;
    js::node_rename(&tmp, &file)
}

/// Merge the current options.txt into the vault. Call after the game closes.
pub fn capture_options(game_dir: &Path, logs: &mut Vec<String>) {
    let file = game_dir.join("options.txt");
    if !file.exists() {
        return;
    }
    let result = (|| -> std::io::Result<()> {
        let current = parse_options(&String::from_utf8_lossy(&fs::read(&file)?));
        if current.is_empty() {
            return Ok(());
        }
        let mut vault = read_vault(game_dir);
        for (key, value) in current {
            // A plain JS object ignores `obj.__proto__ = "string"`, unless JSON.parse already
            // gave it an own "__proto__" key, which then gets updated like any other.
            let settable = key != "__proto__" || vault.contains_key("__proto__");
            if !SKIP_KEYS.contains(&key.as_str()) && settable {
                vault.insert(key, Value::String(value));
            }
        }
        write_vault(game_dir, vault)
    })();
    if let Err(err) = result {
        logs.push(format!("[X Client] Could not back up settings: {err}"));
    }
}

/// Put back options (keybinds, mod keys, newer settings) a different version dropped.
/// Call before launch.
pub fn restore_options(game_dir: &Path, logs: &mut Vec<String>) {
    let file = game_dir.join("options.txt");
    if !file.exists() {
        return;
    }
    // Capture first so changes from a session whose exit we missed (crash) are kept.
    capture_options(game_dir, logs);
    let result = (|| -> std::io::Result<()> {
        let text = String::from_utf8_lossy(&fs::read(&file)?).into_owned();
        let current = parse_options(&text);
        let vault = read_vault(game_dir);
        let missing: Vec<String> = js::object_keys(&vault)
            .into_iter()
            .filter(|k| !SKIP_KEYS.contains(&k.as_str()) && !current.contains_key(k))
            .collect();
        if missing.is_empty() {
            return Ok(());
        }
        let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let body = if text.ends_with('\n') || text.is_empty() { text.clone() } else { format!("{text}{eol}") };
        let lines: Vec<String> = missing.iter().map(|k| format!("{k}:{}", js::template(vault.get(k)))).collect();
        fs::write(&file, format!("{body}{}{eol}", lines.join(eol)))?;
        let keys = missing.iter().filter(|k| k.starts_with("key_")).count();
        let extra = if keys > 0 { format!(", including {keys} keybind(s)") } else { String::new() };
        logs.push(format!("[X Client] Restored {} saved setting(s){extra}", missing.len()));
        Ok(())
    })();
    if let Err(err) = result {
        logs.push(format!("[X Client] Could not restore settings: {err}"));
    }
}
