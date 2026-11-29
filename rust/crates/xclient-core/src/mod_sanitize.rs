//! Port of electron/modSanitize.cjs: read each jar's fabric.mod.json (cached by name, size
//! and modified time, in memory and in `.xclient/cache/jar-meta.json`), and disable jars that
//! would crash Fabric on the launch Minecraft version: wrong-version builds, leftover 1.21.x
//! copies and duplicates of one mod.

use crate::js;
use indexmap::IndexMap;
use regex::Regex;
use serde_json::{Map, Value, json};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

fn re(p: &str) -> Regex {
    js::regex(p, false)
}
fn re_i(p: &str) -> Regex {
    js::regex(p, true)
}

static DISABLED_SUFFIX: LazyLock<Regex> = LazyLock::new(|| re_i(r"\.disabled$"));

fn strip_disabled(name: &str) -> &str {
    match DISABLED_SUFFIX.find(name) {
        Some(m) => &name[..m.start()],
        None => name,
    }
}

static PROTECTED: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    let mut v = vec![re_i(r"^cape-provider.*\.jar$")];
    for p in ["xclient-hud", "xclient-title", "xclient-viewmodel", "xclient-video", "armor-hud", "fps-hud", "crosshair-hud", "keystrokes-hud"] {
        v.push(re_i(&format!(r"^{p}-.*\.jar$")));
    }
    v
});

pub fn is_protected_jar(file_name: &str) -> bool {
    let n = strip_disabled(file_name);
    PROTECTED.iter().any(|r| r.is_match(n))
}

// ---------------------------------------------------------------------------------------
// fabric.mod.json reading + cache

const META_CACHE_VERSION: u64 = 3;

struct MetaCache {
    entries: IndexMap<String, Value>,
}

static META_CACHE: Mutex<Option<MetaCache>> = Mutex::new(None);
static SAVE_SCHEDULED: AtomicBool = AtomicBool::new(false);

pub fn meta_cache_file() -> PathBuf {
    let root = std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .unwrap_or_default();
    root.join(".xclient").join("cache").join("jar-meta.json")
}

fn load_meta_cache(slot: &mut Option<MetaCache>) -> &mut MetaCache {
    slot.get_or_insert_with(|| {
        let mut entries = IndexMap::new();
        let raw = std::fs::read(meta_cache_file()).ok().and_then(|b| crate::privacy::parse_utf8_json(&b));
        if let Some(raw) = raw {
            if raw.get("v").and_then(Value::as_f64) == Some(META_CACHE_VERSION as f64) {
                match raw.get("entries") {
                    Some(Value::Object(m)) => {
                        for k in js::object_keys(m) {
                            entries.insert(k.clone(), m[&k].clone());
                        }
                    }
                    Some(Value::Array(items)) => {
                        for (i, v) in items.iter().enumerate() {
                            entries.insert(i.to_string(), v.clone());
                        }
                    }
                    _ => {}
                }
            }
        }
        MetaCache { entries }
    })
}

/// Write the cache 1.5 s after the first change (the newest 1500 entries), off-thread.
fn save_meta_cache_soon() {
    if SAVE_SCHEDULED.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        SAVE_SCHEDULED.store(false, Ordering::SeqCst);
        flush_meta_cache();
    });
}

/// Write the cache file now.
pub fn flush_meta_cache() {
    let entries = {
        let guard = META_CACHE.lock().unwrap();
        let Some(cache) = guard.as_ref() else { return };
        let skip = cache.entries.len().saturating_sub(1500);
        let mut m = Map::new();
        for (k, v) in cache.entries.iter().skip(skip) {
            m.insert(k.clone(), v.clone());
        }
        m
    };
    let file = meta_cache_file();
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&file, js::stringify(&json!({ "v": META_CACHE_VERSION, "entries": entries }), 0));
}

/// Forget the in-memory cache (tests).
pub fn reset_meta_cache() {
    *META_CACHE.lock().unwrap() = None;
}

fn meta_cache_key(jar_path: &str) -> Option<String> {
    let st = std::fs::metadata(jar_path).ok()?;
    let name = strip_disabled(js::win32_basename(jar_path)).to_lowercase();
    let dir = js::dirname(&js::normalize_path(jar_path)).to_lowercase();
    Some(format!("{dir}|{name}|{}|{}", st.len(), js::number_to_string(js::round(js::mtime_ms(&st)))))
}

/// `String(s || '').toLowerCase().replace(/[^a-z0-9]/g, '')`
fn squash(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect()
}

fn minecraft_range(json: &Value) -> String {
    match json.get("depends").and_then(|d| d.get("minecraft")) {
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| if v.is_null() { String::new() } else { js::to_string(v) })
            .collect::<Vec<_>>()
            .join(" || "),
        v => js::or_empty(v),
    }
}

const META_DEPENDS: [&str; 6] = ["minecraft", "java", "fabricloader", "fabric-loader", "quilt_loader", "quilt-loader"];

fn dedupe(ids: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for id in ids {
        if !out.contains(&id) {
            out.push(id);
        }
    }
    out
}

fn provided_ids(json: &Value) -> Vec<String> {
    let mut ids: Vec<Value> = Vec::new();
    if js::truthy(json.get("id")) {
        ids.push(json["id"].clone());
    }
    match json.get("provides") {
        Some(Value::Array(items)) => {
            for item in items {
                match item {
                    Value::String(_) => ids.push(item.clone()),
                    Value::Object(_) | Value::Array(_) => {
                        if js::truthy(item.get("id")) {
                            ids.push(item["id"].clone());
                        } else if js::truthy(item.get("mod")) {
                            ids.push(item["mod"].clone());
                        }
                    }
                    _ => {}
                }
            }
        }
        Some(Value::String(_)) => ids.push(json["provides"].clone()),
        _ => {}
    }
    dedupe(ids.iter().map(|v| js::or_empty(Some(v)).to_lowercase()).filter(|s| !s.is_empty()).collect())
}

fn dependency_ids(json: &Value) -> Vec<String> {
    let mut ids: Vec<Value> = Vec::new();
    match json.get("depends") {
        Some(Value::Array(items)) => {
            for item in items {
                match item {
                    Value::String(_) => ids.push(item.clone()),
                    Value::Object(_) | Value::Array(_) => {
                        if js::truthy(item.get("mod")) {
                            ids.push(item["mod"].clone());
                        }
                    }
                    _ => {}
                }
            }
        }
        Some(Value::Object(m)) => ids.extend(js::object_keys(m).into_iter().map(Value::String)),
        _ => {}
    }
    dedupe(
        ids.iter()
            .map(|v| js::or_empty(Some(v)).to_lowercase())
            .filter(|id| !id.is_empty() && !META_DEPENDS.contains(&id.as_str()))
            .collect(),
    )
}

fn empty_info() -> Value {
    json!({ "id": "", "version": "", "minecraft": "", "name": "", "depends": [], "provides": [], "nested": [] })
}

/// `JSON.parse(buf.toString('utf8').replace(/^﻿/, ''))`
fn parse_mod_json(bytes: &[u8]) -> Option<Value> {
    let text = String::from_utf8_lossy(bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    serde_json::from_str(text).ok()
}

fn read_entry<R: Read + std::io::Seek>(zip: &mut zip::ZipArchive<R>, name: &str) -> Option<Vec<u8>> {
    let mut f = zip.by_name(name).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    Some(buf)
}

static NESTED_JAR: LazyLock<Regex> = LazyLock::new(|| re_i(r"^META-INF\/jars\/[^/]+\.jar$"));

fn nested_mods<R: Read + std::io::Seek>(zip: &mut zip::ZipArchive<R>, depends: &[String]) -> Vec<Value> {
    let mut out = Vec::new();
    if !depends.iter().any(|d| !d.is_empty() && !squash(d).starts_with("fabric")) {
        return out;
    }
    let names: Vec<String> = (0..zip.len()).filter_map(|i| zip.name_for_index(i).and_then(|r| r.ok()).map(|n| n.to_string())).collect();
    for name in names {
        if !NESTED_JAR.is_match(&name) {
            continue;
        }
        let rest: String = name.chars().skip("META-INF/jars/".len()).collect();
        if squash(&rest).starts_with("fabric") {
            continue;
        }
        let Some(bytes) = read_entry(zip, &name) else { continue };
        let Ok(mut inner) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else { continue };
        let Some(data) = read_entry(&mut inner, "fabric.mod.json") else { continue };
        let Some(json) = parse_mod_json(&data) else { continue };
        if json.is_null() {
            continue;
        }
        out.push(json!({
            "id": js::or_empty(json.get("id")).to_lowercase(),
            "version": js::or_empty(json.get("version")),
            "minecraft": minecraft_range(&json),
        }));
    }
    out
}

fn read_fabric_mod_uncached(jar_path: &str) -> Value {
    let Ok(file) = std::fs::File::open(jar_path) else { return empty_info() };
    let Ok(mut zip) = zip::ZipArchive::new(std::io::BufReader::new(file)) else { return empty_info() };
    let Some(data) = read_entry(&mut zip, "fabric.mod.json") else {
        // A missing entry and an unreadable one both give the empty info.
        return empty_info();
    };
    let Some(json) = parse_mod_json(&data) else { return empty_info() };
    if json.is_null() {
        return empty_info();
    }
    let depends = dependency_ids(&json);
    let name = if js::truthy(json.get("name")) { json.get("name") } else { json.get("id") };
    json!({
        "id": js::or_empty(json.get("id")).to_lowercase(),
        "version": js::or_empty(json.get("version")),
        "minecraft": minecraft_range(&json),
        "name": js::or_empty(name),
        "depends": depends,
        "provides": provided_ids(&json),
        "nested": nested_mods(&mut zip, &depends),
    })
}

/// `readFabricMod(jarPath)`: the jar's id, version, Minecraft range, dependencies, provided
/// ids and packed mods.
pub fn read_fabric_mod(jar_path: &str) -> Value {
    let key = meta_cache_key(jar_path);
    {
        let mut guard = META_CACHE.lock().unwrap();
        let cache = load_meta_cache(&mut guard);
        if let Some(k) = &key {
            if let Some(hit) = cache.entries.shift_remove(k) {
                cache.entries.insert(k.clone(), hit.clone());
                return hit;
            }
        }
    }
    let info = read_fabric_mod_uncached(jar_path);
    if let Some(k) = key {
        let mut guard = META_CACHE.lock().unwrap();
        let cache = load_meta_cache(&mut guard);
        cache.entries.shift_remove(&k);
        cache.entries.insert(k, info.clone());
        drop(guard);
        save_meta_cache_soon();
    }
    info
}

// ---------------------------------------------------------------------------------------
// Version judgement

/// `versionScore(ver)`: the first four digit runs as one comparable number.
pub fn version_score(ver: &str) -> f64 {
    let parts: Vec<f64> = ver
        .split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| {
            let n = js::string_to_number(s);
            if n.is_nan() { 0.0 } else { n }
        })
        .collect();
    let mut n = 0.0;
    for i in 0..4 {
        n = n * 1000.0 + parts.get(i).copied().unwrap_or(0.0);
    }
    n
}

static MENTIONS_26: LazyLock<Regex> = LazyLock::new(|| re(r"26[._-]\d"));
fn mentions_26(text: &str) -> bool {
    MENTIONS_26.is_match(text)
}

static MINOR_26: LazyLock<Regex> = LazyLock::new(|| re(r"^26\.(\d+)"));
fn parse_26_minor(mc: &str) -> Option<f64> {
    MINOR_26.captures(mc).map(|c| js::string_to_number(&c[1]))
}

static C_26X: LazyLock<Regex> = LazyLock::new(|| re(r"\b26\.x\b"));
static C_UPPER: LazyLock<Regex> = LazyLock::new(|| re(r"<\s*=\s*26\.(\d+)|<\s*26\.(\d+)"));
static C_TILDE: LazyLock<Regex> = LazyLock::new(|| re(r"~\s*26\.(\d+)"));
static C_DOTX: LazyLock<Regex> = LazyLock::new(|| re(r"26\.(\d+)\.x\b"));
static C_GTE: LazyLock<Regex> = LazyLock::new(|| re(r"^>=\s*26\.(\d+)"));
static C_HARDCAP: LazyLock<Regex> = LazyLock::new(|| re(r"<\s*26\.(\d+)"));
static C_PIN: LazyLock<Regex> = LazyLock::new(|| re(r"\b26\.(\d+)\b"));

fn clause_accepts_26_minor(clause: &str, target: f64) -> bool {
    let c = js::trim(clause).to_lowercase();
    if c.is_empty() || c == "*" {
        return true;
    }
    if C_26X.is_match(&c) {
        return true;
    }
    if let Some(m) = C_UPPER.captures(&c) {
        let g = m.get(1).or_else(|| m.get(2)).map_or("", |g| g.as_str());
        let cap = js::string_to_number(g);
        if cap.is_finite() && target > cap {
            return false;
        }
    }
    if let Some(m) = C_TILDE.captures(&c) {
        return js::string_to_number(&m[1]) == target;
    }
    if let Some(m) = C_DOTX.captures(&c) {
        return js::string_to_number(&m[1]) == target;
    }
    if let Some(m) = C_GTE.captures(&c) {
        if js::string_to_number(&m[1]) <= target {
            if let Some(h) = C_HARDCAP.captures(&c) {
                if target >= js::string_to_number(&h[1]) {
                    return false;
                }
            }
            return true;
        }
    }
    // `matchAll` with a trailing \b: the regex engine walks the same non-overlapping matches.
    C_PIN.captures_iter(&c).any(|m| js::string_to_number(&m[1]) == target)
}

static HAS_26_DIGIT: LazyLock<Regex> = LazyLock::new(|| re(r"26\.\d"));

pub fn minecraft_dep_wrong_for(mc: &str, range: &str) -> bool {
    let Some(target) = parse_26_minor(mc) else { return false };
    let raw = js::trim(range);
    if raw.is_empty() || raw == "*" || !HAS_26_DIGIT.is_match(raw) {
        return false;
    }
    let clauses: Vec<&str> = raw.split("||").map(js::trim).filter(|s| !s.is_empty()).collect();
    let list = if clauses.is_empty() { vec![raw] } else { clauses };
    !list.iter().any(|c| clause_accepts_26_minor(c, target))
}

static PIN_RANGE: LazyLock<Regex> = LazyLock::new(|| re(r"\+(?:mc)?(26\.\d+)(?:\.\d+)?-(26\.\d+)"));
static PIN_PLUS: LazyLock<Regex> = LazyLock::new(|| re(r"\+(?:mc)?(26\.\d+(?:\.\d+)?)"));

fn filename_pin_wrong_for(mc: &str, file_name: &str) -> bool {
    let Some(target) = parse_26_minor(mc) else { return false };
    let n = file_name.to_lowercase();
    if let Some(r) = PIN_RANGE.captures(&n) {
        if let (Some(lo), Some(hi)) = (parse_26_minor(&r[1]), parse_26_minor(&r[2])) {
            return target < lo || target > hi;
        }
    }
    if let Some(p) = PIN_PLUS.captures(&n) {
        if let Some(pin) = parse_26_minor(&p[1]) {
            if pin != target {
                return true;
            }
        }
    }
    false
}

static STARTS_26: LazyLock<Regex> = LazyLock::new(|| re(r"^26\.\d"));
static F_26X: LazyLock<Regex> = LazyLock::new(|| re(r"26[._-]x"));
static F_26PLUS: LazyLock<Regex> = LazyLock::new(|| re(r"26\.\+"));
static F_12111: LazyLock<Regex> = LazyLock::new(|| re(r"1[._-]21[._-]11"));

/// `/1[._-]21[._-]1(?!\d)/` (Rust's regex has no lookahead).
fn mentions_1_21_1(n: &str) -> bool {
    let b = n.as_bytes();
    let sep = |c: u8| matches!(c, b'.' | b'_' | b'-');
    (0..b.len()).any(|i| {
        b.len() >= i + 6
            && b[i] == b'1'
            && sep(b[i + 1])
            && b[i + 2] == b'2'
            && b[i + 3] == b'1'
            && sep(b[i + 4])
            && b[i + 5] == b'1'
            && !b.get(i + 6).is_some_and(u8::is_ascii_digit)
    })
}

pub fn filename_wrong_for(mc: &str, file_name: &str) -> bool {
    let n = file_name.to_lowercase();
    if !STARTS_26.is_match(mc) {
        return false;
    }
    if filename_pin_wrong_for(mc, file_name) {
        return true;
    }
    if mentions_26(&n) || F_26X.is_match(&n) || F_26PLUS.is_match(&n) {
        return false;
    }
    F_12111.is_match(&n) || mentions_1_21_1(&n)
}

static R_TILDE121: LazyLock<Regex> = LazyLock::new(|| re(r"~1\.21"));
static R_121X: LazyLock<Regex> = LazyLock::new(|| re(r"1\.21\.x"));
static R_121N: LazyLock<Regex> = LazyLock::new(|| re(r"1\.21\.\d+"));

fn is_1_21_range(r: &str) -> bool {
    R_TILDE121.is_match(r) || R_121X.is_match(r) || R_121N.is_match(r)
}

pub fn range_wrong_for(mc: &str, range: &str) -> bool {
    let r = range.to_lowercase();
    if r.is_empty() || r == "*" {
        return false;
    }
    if STARTS_26.is_match(mc) {
        if minecraft_dep_wrong_for(mc, range) {
            return true;
        }
        return !mentions_26(&r) && is_1_21_range(&r);
    }
    !mentions_26(&r) && is_1_21_range(&r)
}

fn field_str(info: &Value, k: &str) -> String {
    js::or_empty(info.get(k))
}

fn str_list(v: Option<&Value>) -> Vec<Value> {
    match v {
        Some(Value::Array(items)) => items.clone(),
        _ => Vec::new(),
    }
}

static JAR_SUFFIX: LazyLock<Regex> = LazyLock::new(|| re_i(r"\.jar$"));

fn read_dir_names(dir: &str) -> std::io::Result<Vec<String>> {
    Ok(std::fs::read_dir(dir)?.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
}

fn provided_elsewhere(jar_path: &str, id: &str, mc: &str) -> bool {
    let dir = js::dirname(jar_path);
    let me = strip_disabled(js::win32_basename(jar_path)).to_lowercase();
    let Ok(names) = read_dir_names(&dir) else { return false };
    for n in names.iter().filter(|n| JAR_SUFFIX.is_match(n) && n.to_lowercase() != me) {
        let other = read_fabric_mod(&js::path_join(&dir, n));
        if !str_list(other.get("provides")).iter().any(|p| p.as_str() == Some(id)) {
            continue;
        }
        let range = field_str(&other, "minecraft");
        if range.is_empty() || !range_wrong_for(mc, &range) {
            return true;
        }
    }
    false
}

/// `jarWrongForMcVersion(jarPath, mcVersion, fileName)`.
pub fn jar_wrong_for_mc_version(jar_path: &str, mc: &str, file_name: &str) -> bool {
    let base = if !file_name.is_empty() {
        file_name.to_string()
    } else if !jar_path.is_empty() {
        js::win32_basename(jar_path).to_string()
    } else {
        String::new()
    };
    if filename_wrong_for(mc, &base) {
        return true;
    }
    if jar_path.is_empty() || !Path::new(jar_path).exists() {
        return false;
    }
    let info = read_fabric_mod(jar_path);
    let range = field_str(&info, "minecraft");
    if !range.is_empty() && range_wrong_for(mc, &range) {
        return true;
    }
    let own: Vec<String> = str_list(info.get("depends")).iter().map(|v| js::or_empty(Some(v))).collect();
    let mut newest: IndexMap<String, Value> = IndexMap::new();
    for n in str_list(info.get("nested")) {
        let id = field_str(&n, "id");
        let better = match newest.get(&id) {
            None => true,
            Some(prev) => version_score(&field_str(&n, "version")) > version_score(&field_str(prev, "version")),
        };
        if better {
            newest.insert(id, n);
        }
    }
    for n in newest.values() {
        let id = field_str(n, "id");
        if id.is_empty() || !own.contains(&id) || id.starts_with("fabric") {
            continue;
        }
        let range = field_str(n, "minecraft");
        if !range.is_empty() && range_wrong_for(mc, &range) && !provided_elsewhere(jar_path, &id, mc) {
            return true;
        }
    }
    false
}

static SHIFT_FILL: LazyLock<Regex> = LazyLock::new(|| re(r"^shift[-_]fill[-_]first"));
static ESSENTIAL: LazyLock<Regex> = LazyLock::new(|| re(r"^essential[_-]"));

fn is_broken_shift_click_mod(id: &str, file_name: &str) -> bool {
    let i = id.to_lowercase();
    i == "shiftfillfirst" || i == "shift-fill-first" || SHIFT_FILL.is_match(&file_name.to_lowercase())
}

fn is_essential_mod(id: &str, file_name: &str) -> bool {
    let i = id.to_lowercase();
    matches!(i.as_str(), "essential" | "essential-container" | "essential-loader") || ESSENTIAL.is_match(&file_name.to_lowercase())
}

/// Rename, deleting a leftover destination first; retried with growing pauses while the
/// file is locked (8 tries, about 4 s in all).
fn try_rename(src: &str, dest: &str) -> bool {
    for attempt in 0..8u64 {
        if Path::new(dest).exists() && src != dest {
            let _ = std::fs::remove_file(dest);
        }
        if js::node_rename(src, dest).is_ok() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(120 * (attempt + 1)));
    }
    false
}

fn disable_file(mods_dir: &str, base: &str, log: &mut dyn FnMut(String), reason: &str) -> bool {
    let src = js::path_join(mods_dir, base);
    if !Path::new(&src).exists() {
        return false;
    }
    if DISABLED_SUFFIX.is_match(base) {
        return true;
    }
    let dest = format!("{src}.disabled");
    if try_rename(&src, &dest) {
        log(format!("[X Client] Mod disabled · {base} · {reason}"));
        return true;
    }
    log(format!("[X Client] Could not disable {base} (file in use) · {reason}"));
    false
}

fn list_mod_files(mods_dir: &str) -> Vec<String> {
    if mods_dir.is_empty() || !Path::new(mods_dir).exists() {
        return Vec::new();
    }
    read_dir_names(mods_dir)
        .unwrap_or_default()
        .into_iter()
        .filter(|n| {
            let l = n.to_lowercase();
            l.ends_with(".jar") || l.ends_with(".jar.disabled")
        })
        .collect()
}

struct Row {
    base: String,
    disabled: bool,
    id: String,
    version: String,
    minecraft: String,
    wrong: bool,
    essential: bool,
    ghost_cursor: bool,
    protected: bool,
}

/// `sanitizeModsForVersion(modsDir, mcVersion, { onLog })` → `(disabled, enabled)`.
/// `mc_template` is `${mcVersion}` as the log line shows it ("undefined" when missing).
pub fn sanitize_mods_for_version(mods_dir: &str, mc: &str, mc_template: &str, log: &mut dyn FnMut(String)) -> (u32, u32) {
    let files = list_mod_files(mods_dir);
    if files.is_empty() {
        return (0, 0);
    }
    let mut rows = Vec::new();
    for name in &files {
        let disabled = DISABLED_SUFFIX.is_match(name);
        let base = if disabled { name[..name.len() - ".disabled".len()].to_string() } else { name.clone() };
        let info = read_fabric_mod(&js::path_join(mods_dir, name));
        let id = field_str(&info, "id");
        let minecraft = field_str(&info, "minecraft");
        let essential = is_essential_mod(&id, &base);
        let ghost_cursor = is_broken_shift_click_mod(&id, &base);
        let wrong = ghost_cursor || filename_wrong_for(mc, &base) || range_wrong_for(mc, &minecraft);
        rows.push(Row {
            id: if id.is_empty() { format!("file:{}", base.to_lowercase()) } else { id },
            version: field_str(&info, "version"),
            minecraft,
            disabled,
            wrong,
            essential,
            ghost_cursor,
            protected: is_protected_jar(&base),
            base,
        });
    }

    let mut groups: IndexMap<String, Vec<&Row>> = IndexMap::new();
    for row in &rows {
        groups.entry(row.id.clone()).or_default().push(row);
    }

    let mut disabled_count = 0;
    for group in groups.values() {
        let mut keepable: Vec<&Row> = group.iter().copied().filter(|r| !r.wrong || r.protected).collect();
        let enabled_keepable: Vec<&Row> = keepable.iter().copied().filter(|r| !r.disabled).collect();
        if !enabled_keepable.is_empty() {
            keepable = enabled_keepable;
        }
        let winner = {
            let mut sorted = keepable.clone();
            sorted.sort_by(|a, b| {
                let is26 = |r: &Row| mentions_26(&r.minecraft) || mentions_26(&r.base);
                let (a26, b26) = (is26(a), is26(b));
                if a26 != b26 {
                    return if b26 { std::cmp::Ordering::Greater } else { std::cmp::Ordering::Less };
                }
                let ver = version_score(&b.version) - version_score(&a.version);
                if ver != 0.0 && !ver.is_nan() {
                    return if ver > 0.0 { std::cmp::Ordering::Greater } else { std::cmp::Ordering::Less };
                }
                js::locale_compare(&a.base, &b.base)
            });
            sorted.first().copied()
        };
        for row in group {
            if row.protected {
                continue;
            }
            if winner.is_some_and(|w| row.base.to_lowercase() == w.base.to_lowercase()) {
                continue;
            }
            if row.disabled {
                continue;
            }
            let reason = if row.wrong {
                if row.ghost_cursor {
                    "Shift-click leaves the item on the cursor after it already moved".to_string()
                } else if row.essential {
                    format!("Essential build is for the wrong Minecraft version ({mc_template})")
                } else {
                    format!("wrong Minecraft version for {mc_template}")
                }
            } else {
                format!("duplicate of {}", winner.map_or(row.id.as_str(), |w| w.base.as_str()))
            };
            if disable_file(mods_dir, &row.base, log, &reason) {
                disabled_count += 1;
            }
        }
    }
    (disabled_count, 0)
}
