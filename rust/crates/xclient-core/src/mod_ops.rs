//! Port of electron/modOps.cjs.
//!
//! - Pending disable/delete for jars a running Minecraft has locked; applied on the next
//!   launch after the game closes (`pending-mod-ops.json`).
//! - The "removed mods" blocklist (`removed-mods.json`), so a mod the player removed doesn't
//!   come back on the next library sync.

use crate::js;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

fn pending_path(game_dir: &Path) -> PathBuf {
    game_dir.join("pending-mod-ops.json")
}

fn read_json(path: &Path) -> Option<Value> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_str(&String::from_utf8_lossy(&bytes)).ok()
}

/// Pending ops as stored (each has truthy `fileName` and `op`).
pub fn load_pending(game_dir: &Path) -> Vec<Value> {
    match read_json(&pending_path(game_dir)) {
        Some(Value::Array(items)) => items
            .into_iter()
            .filter(|op| js::truthy(Some(op)) && js::truthy(op.get("fileName")) && js::truthy(op.get("op")))
            .collect(),
        _ => Vec::new(),
    }
}

fn save_pending(game_dir: &Path, ops: &[Value]) -> std::io::Result<()> {
    let file = pending_path(game_dir);
    if ops.is_empty() {
        if file.exists() {
            let _ = fs::remove_file(&file);
        }
        return Ok(());
    }
    fs::write(file, js::stringify(&Value::Array(ops.to_vec()), 2))
}

fn op_key(op: &Value) -> String {
    let kind = if js::truthy(op.get("kind")) { js::to_string(&op["kind"]) } else { "mod".into() };
    format!("{}:{kind}:{}", js::template(op.get("op")), js::or_empty(op.get("fileName")).to_lowercase())
}

fn strip_disabled(s: &str) -> &str {
    let n = s.len();
    if n >= 9 && s.is_char_boundary(n - 9) && s[n - 9..].eq_ignore_ascii_case(".disabled") { &s[..n - 9] } else { s }
}

fn ends_with_ci(s: &str, suffix: &str) -> bool {
    s.len() >= suffix.len() && s.is_char_boundary(s.len() - suffix.len()) && s[s.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
}

/// Queue an op (`{ op: 'disable'|'delete', fileName, kind? }`) unless the same one is queued.
pub fn enqueue_pending(game_dir: &Path, op: &Value) -> std::io::Result<()> {
    if !js::truthy(op.get("fileName")) || !js::truthy(op.get("op")) {
        return Ok(());
    }
    let mut next = load_pending(game_dir);
    let key = op_key(op);
    if next.iter().any(|row| op_key(row) == key) {
        return Ok(());
    }
    let kind = if op.get("kind").and_then(Value::as_str) == Some("resourcepack") { "resourcepack" } else { "mod" };
    next.push(json!({
        "op": op["op"],
        "fileName": js::win32_basename(&js::to_string(&op["fileName"])),
        "kind": kind,
    }));
    save_pending(game_dir, &next)
}

pub fn is_pending_delete(game_dir: &Path, file_name: &str) -> bool {
    let base = strip_disabled(js::win32_basename(file_name)).to_lowercase();
    if base.is_empty() {
        return false;
    }
    load_pending(game_dir).iter().any(|op| {
        op.get("op").and_then(Value::as_str) == Some("delete")
            && strip_disabled(&js::or_empty(op.get("fileName"))).to_lowercase() == base
    })
}

/// Delete a file; true when it's gone (or was never there).
pub fn try_unlink(path: &Path) -> bool {
    if !path.exists() {
        return true;
    }
    fs::remove_file(path).is_ok() && !path.exists()
}

/// Rename over `dest`; true on success or when `src` is already gone.
pub fn try_rename(src: &Path, dest: &Path) -> bool {
    if !src.exists() {
        return true;
    }
    if dest.exists() {
        let _ = fs::remove_file(dest); // dest locked: the rename may still fail
    }
    js::node_rename(src, dest).is_ok()
}

fn apply_one(game_dir: &Path, op: &Value) -> bool {
    let dir = game_dir.join(if op.get("kind").and_then(Value::as_str) == Some("resourcepack") { "resourcepacks" } else { "mods" });
    let file_name = js::or_empty(op.get("fileName"));
    let base = strip_disabled(js::win32_basename(&file_name));
    if base.is_empty() {
        return true;
    }
    let active = dir.join(base);
    let disabled = dir.join(format!("{base}.disabled"));
    match op.get("op").and_then(Value::as_str) {
        Some("delete") => try_unlink(&active) && try_unlink(&disabled),
        Some("disable") => !active.exists() || try_rename(&active, &disabled),
        _ => true,
    }
}

/// Apply queued ops; ops that still fail (file locked) stay queued.
/// Returns (applied, remaining, log lines).
pub fn apply_pending_mod_ops(game_dir: &Path) -> (usize, usize, Vec<String>) {
    let pending = load_pending(game_dir);
    let mut logs = Vec::new();
    if pending.is_empty() {
        return (0, 0, logs);
    }
    let mut leftover = Vec::new();
    let mut applied = 0;
    for op in pending {
        if apply_one(game_dir, &op) {
            applied += 1;
            let verb = if op.get("op").and_then(Value::as_str) == Some("delete") { "Removed" } else { "Disabled" };
            logs.push(format!(
                "[X Client] {verb} pending {} · {}",
                js::template(op.get("kind")),
                js::template(op.get("fileName"))
            ));
        } else {
            leftover.push(op);
        }
    }
    let _ = save_pending(game_dir, &leftover);
    (applied, leftover.len(), logs)
}

/// Jar/zip names from `{ fileName, filePath, fileNames }`, without `.disabled`.
pub fn collect_file_names(raw: &Value) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let mut add = |v: Option<&Value>| {
        let full = js::or_empty(v);
        let base = strip_disabled(js::win32_basename(&full));
        if !base.is_empty() && (ends_with_ci(base, ".jar") || ends_with_ci(base, ".zip")) && !names.iter().any(|n| n == base) {
            names.push(base.to_string());
        }
    };
    add(raw.get("fileName"));
    add(raw.get("filePath"));
    if let Some(Value::Array(list)) = raw.get("fileNames") {
        for n in list {
            add(Some(n));
        }
    }
    names
}

fn blocklist_path(game_dir: &Path) -> PathBuf {
    game_dir.join("removed-mods.json")
}

#[derive(Clone, Default)]
pub struct Blocklist {
    pub files: Vec<String>,
    pub ids: Vec<String>,
}

/// isBlocked runs once per mod on every library sync, so the parsed file is cached and only
/// re-read when its mtime or size changes.
static BLOCKLIST_CACHE: LazyLock<Mutex<HashMap<PathBuf, (String, Blocklist)>>> = LazyLock::new(Default::default);

pub fn load_blocklist(game_dir: &Path) -> Blocklist {
    let file = blocklist_path(game_dir);
    let mut cache = BLOCKLIST_CACHE.lock().unwrap();
    let Ok(meta) = fs::metadata(&file) else {
        cache.remove(&file);
        return Blocklist::default();
    };
    let stamp = format!("{:?}:{}", meta.modified().ok(), meta.len());
    if let Some((s, list)) = cache.get(&file) {
        if *s == stamp {
            return list.clone();
        }
    }
    let lower = |raw: &Value, key: &str| -> Vec<String> {
        match raw.get(key) {
            Some(Value::Array(items)) => items.iter().map(|n| js::to_string(n).to_lowercase()).collect(),
            _ => Vec::new(),
        }
    };
    let list = match read_json(&file) {
        // JSON null makes `raw.files` throw in Node, which ends in the empty catch branch.
        Some(raw) if !raw.is_null() => Blocklist { files: lower(&raw, "files"), ids: lower(&raw, "ids") },
        _ => Blocklist::default(),
    };
    cache.insert(file, (stamp, list.clone()));
    list
}

fn dedupe_nonempty(items: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in items.iter().map(|s| s.to_lowercase()) {
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

fn save_blocklist(game_dir: &Path, list: &Blocklist) -> std::io::Result<()> {
    let files = dedupe_nonempty(&list.files);
    let ids = dedupe_nonempty(&list.ids);
    let dest = blocklist_path(game_dir);
    BLOCKLIST_CACHE.lock().unwrap().remove(&dest);
    if files.is_empty() && ids.is_empty() {
        if dest.exists() {
            let _ = fs::remove_file(&dest);
        }
        return Ok(());
    }
    fs::write(dest, js::stringify(&json!({ "files": files, "ids": ids }), 2))
}

/// Lowercase, without `.disabled`/`.jar` and Modrinth/CurseForge id prefixes.
pub fn normalize_hint(v: Option<&Value>) -> String {
    let s = js::or_empty(v).to_lowercase();
    let s = s.strip_suffix(".disabled").unwrap_or(&s);
    let s = s.strip_suffix(".jar").unwrap_or(s);
    let s = s.strip_prefix("mrrp-").or_else(|| s.strip_prefix("mr-")).unwrap_or(s);
    let s = s.strip_prefix("cf-").unwrap_or(s);
    js::trim(s).to_string()
}

fn id_hints(hints: &Value) -> [Option<&Value>; 4] {
    [hints.get("id"), hints.get("title"), hints.get("modId"), hints.get("projectId")]
}

pub fn remember_removed(game_dir: &Path, hints: &Value) -> std::io::Result<()> {
    let mut list = load_blocklist(game_dir);
    for name in collect_file_names(hints) {
        let base = js::win32_basename(&name).to_lowercase();
        list.files.push(name.to_lowercase());
        list.files.push(base.clone());
        // The stem, so a later build of the same jar is still recognized as removed until the
        // player re-adds it (forget_removed clears it).
        let stem = normalize_hint(Some(&Value::String(base)));
        if js::utf16_len(&stem) >= 3 {
            list.ids.push(stem);
        }
    }
    for key in id_hints(hints) {
        let n = normalize_hint(key);
        if js::utf16_len(&n) >= 3 {
            list.ids.push(n);
        }
    }
    save_blocklist(game_dir, &list)
}

pub fn forget_removed(game_dir: &Path, hints: &Value) -> std::io::Result<()> {
    let list = load_blocklist(game_dir);
    let mut drop_files: Vec<String> = Vec::new();
    for n in collect_file_names(hints) {
        let n = n.to_lowercase();
        if !drop_files.contains(&n) {
            drop_files.push(n);
        }
    }
    for name in drop_files.clone() {
        let b = js::win32_basename(&name).to_lowercase();
        if !drop_files.contains(&b) {
            drop_files.push(b);
        }
    }
    let mut drop_ids: Vec<String> = id_hints(hints)
        .into_iter()
        .chain([hints.get("fileName")])
        .map(normalize_hint)
        .filter(|s| !s.is_empty())
        .collect();
    for name in &drop_files {
        let stem = normalize_hint(Some(&Value::String(name.clone())));
        if !stem.is_empty() {
            drop_ids.push(stem);
        }
    }
    let norm = |s: &String| normalize_hint(Some(&Value::String(s.clone())));
    let files = list
        .files
        .into_iter()
        .filter(|n| {
            !drop_files.contains(n) && !drop_files.contains(&js::win32_basename(n).to_lowercase()) && !drop_ids.contains(&norm(n))
        })
        .collect();
    let ids = list.ids.into_iter().filter(|n| !drop_ids.contains(n) && !drop_ids.contains(&norm(n))).collect();
    save_blocklist(game_dir, &Blocklist { files, ids })
}

pub fn is_blocked(game_dir: &Path, hints: &Value) -> bool {
    let list = load_blocklist(game_dir);
    let files: Vec<String> = collect_file_names(hints).into_iter().map(|n| n.to_lowercase()).collect();
    if files.iter().any(|n| list.files.contains(n) || list.files.contains(&js::win32_basename(n).to_lowercase())) {
        return true;
    }
    // Library identity only (id / title / project): fileName stems would block re-added jars.
    id_hints(hints).into_iter().map(normalize_hint).any(|n| !n.is_empty() && list.ids.contains(&n))
}

pub fn blocklist_json(list: &Blocklist) -> Value {
    let mut m = Map::new();
    m.insert("files".into(), json!(list.files));
    m.insert("ids".into(), json!(list.ids));
    Value::Object(m)
}
