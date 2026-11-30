//! Port of launchGame.cjs, part 2: putting the launcher's library into the game folder.
//! Mod packs are installed first (their Minecraft version and loader win for later downloads),
//! then every mod and resource pack is found (on disk, in `library-files`, or downloaded from
//! Modrinth for this Minecraft version, with required dependencies), and one pass per file
//! enables or disables it (renaming to `.disabled`, never deleting). Also the "only these mods"
//! enforcement, uninstalling, the managed-files manifest and scanning the game folder.
//!
//! JS semantics kept on purpose: library rows are any JSON, read with `||` and `String()`;
//! Sets and Maps keep insertion order; sorting is V8's stable sort.

use crate::cape_sync::{exists, mkdir_p, read_text, write_file};
use crate::mod_download::{self, DlError, Target};
use crate::{game_log, http, js, mod_ops, mod_sanitize};
use indexmap::{IndexMap, IndexSet};
use serde_json::{Map, Value, json};
use std::path::Path;
use std::sync::LazyLock;

pub type Log<'a> = &'a (dyn Fn(String) + Sync);

/// What syncing throws: a cancelled launch, or any other error's message.
#[derive(Debug, Clone)]
pub enum SyncError {
    Cancelled,
    Other(String),
}

impl SyncError {
    pub fn message(&self) -> String {
        match self {
            SyncError::Cancelled => "Launch cancelled".into(),
            SyncError::Other(m) => m.clone(),
        }
    }
}

impl From<String> for SyncError {
    fn from(m: String) -> Self {
        SyncError::Other(m)
    }
}

type R<T> = Result<T, SyncError>;

fn re(p: &str) -> regex::Regex {
    js::regex(p, true)
}

/// `v?.[key]` on a JSON value.
fn get<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => m.get(key),
        _ => None,
    }
}

fn truthy(v: Option<&Value>) -> bool {
    js::truthy(v)
}

/// `String(a || b || '')`
fn str_or(vals: &[Option<&Value>]) -> String {
    vals.iter().find(|v| truthy(**v)).map_or(String::new(), |v| js::to_string(v.unwrap()))
}

/// `${a || b}`: an undefined fallback prints "undefined".
fn or_tpl(a: Option<&Value>, b: Option<&Value>) -> String {
    js::template(if truthy(a) { a } else { b })
}

fn basename(p: &str) -> String {
    js::win32_basename(p).to_string()
}

fn join(a: &str, b: &str) -> String {
    js::path_join(a, b)
}

fn read_dir_names(dir: &str) -> Result<Vec<String>, String> {
    std::fs::read_dir(dir)
        .map(|it| it.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .map_err(|e| js::fs_error_message(&e, "scandir", dir))
}

/// `item.filePath` when it is a string naming something that exists.
fn existing_path(item: &Value) -> Option<String> {
    match get(item, "filePath") {
        Some(Value::String(s)) if exists(s) => Some(s.clone()),
        _ => None,
    }
}

/// `{ ...item, k: v }`, an `undefined` value leaving the key out (as JSON would).
fn with(item: &Value, set: &[(&str, Option<Value>)]) -> Value {
    let mut m = js::spread(Some(item));
    for (k, v) in set {
        match v {
            Some(v) => {
                m.insert(k.to_string(), v.clone());
            }
            None => {
                if m.contains_key(*k) {
                    m.insert(k.to_string(), Value::Null);
                    m.shift_remove(*k);
                }
            }
        }
    }
    Value::Object(m)
}

/// The folders Minecraft expects in a game directory.
pub fn ensure_game_dirs(root: &str) -> Result<String, String> {
    for sub in ["mods", "resourcepacks", "shaderpacks", "saves", "config", "versions", "libraries", "assets"] {
        mkdir_p(&join(root, sub))?;
    }
    Ok(root.to_string())
}

pub fn x_client_dir(app_data: &str) -> String {
    join(app_data, ".xclient")
}

fn manifest_path(root: &str) -> String {
    join(root, "xclient-managed.json")
}

/// `xclient-managed.json`: the mods and packs the launcher last enabled.
pub fn load_managed_manifest(root: &str) -> (Vec<String>, Vec<String>) {
    let file = manifest_path(root);
    if !exists(&file) {
        return (vec![], vec![]);
    }
    let Some(raw) = read_text(&file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).filter(|v| !v.is_null()) else {
        return (vec![], vec![]);
    };
    let list = |k: &str| match get(&raw, k) {
        Some(Value::Array(a)) => a.iter().map(js::to_string).collect(),
        _ => vec![],
    };
    (list("mods"), list("resourcepacks"))
}

pub fn save_managed_manifest(root: &str, mods: &[String], packs: &[String]) -> Result<(), String> {
    let sorted = |list: &[String]| {
        let mut v: Vec<String> = list.iter().cloned().collect::<IndexSet<_>>().into_iter().collect();
        v.sort_by(|a, b| js::utf16_cmp(a, b));
        v
    };
    let text = js::stringify(&json!({ "mods": sorted(mods), "resourcepacks": sorted(packs) }), 2);
    write_file(&manifest_path(root), text.as_bytes())
}

/// Jars launch installs itself (Fabric API, Cape Provider, X Client's HUD mods) and FPS Boost's
/// mods while it's on: never pruned mid-session.
pub fn is_protected_game_mod(file_name: &str, app_data: &str) -> bool {
    static RES: LazyLock<Vec<regex::Regex>> = LazyLock::new(|| {
        [
            r"^fabric-api.*\.jar$",
            r"^cape-provider.*\.jar$",
            r"^xclient-hud-.*\.jar$",
            r"^xclient-title-.*\.jar$",
            r"^xclient-viewmodel-.*\.jar$",
            r"^xclient-video-.*\.jar$",
            r"^armor-hud-.*\.jar$",
            r"^fps-hud-.*\.jar$",
            r"^crosshair-hud-.*\.jar$",
            r"^keystrokes-hud-.*\.jar$",
        ]
        .iter()
        .map(|p| re(p))
        .collect()
    });
    if RES.iter().any(|r| r.is_match(file_name)) {
        return true;
    }
    // Node calls performance.isEnabled() without the app, so FPS Boost's setting comes from
    // %APPDATA% (the same folder as `app_data` in the app).
    let _ = app_data;
    let appdata = std::env::var("APPDATA").unwrap_or_else(|_| std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default());
    crate::performance::is_performance_mod_jar(file_name) && crate::performance::load_settings(&appdata).get("enabled") != Some(&Value::Bool(false))
}

fn remove_game_file(p: &str) -> bool {
    if !exists(p) {
        return true;
    }
    std::fs::remove_file(p).is_ok()
}

fn paths_equal(a: &str, b: &str) -> bool {
    !a.is_empty() && !b.is_empty() && js::resolve(a).to_lowercase() == js::resolve(b).to_lowercase()
}

/// Skip a copy when the destination is the same file or already matches it.
fn should_skip_copy(src: &str, dest: &str) -> bool {
    if src.is_empty() || !exists(src) {
        return true;
    }
    if paths_equal(src, dest) {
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

fn copy_file(src: &str, dest: &str) -> Result<(), String> {
    std::fs::copy(src, dest).map(|_| ()).map_err(|e| js::fs_error_message(&e, "copyfile", src))
}

/// The jars in `mods_dir` that belong to a library item: its file names, plus jars whose Fabric
/// id matches the item's own jar, its slug or its title (renamed builds).
pub fn find_disk_jars_for_item(mods_dir: &str, raw: &Value) -> Vec<String> {
    let mut names: IndexSet<String> = mod_ops::collect_file_names(raw).iter().map(|n| n.to_lowercase()).collect();
    let squash = |s: &str| s.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect::<String>();
    let title = js::trim(&str_or(&[get(raw, "title")])).to_lowercase();
    static PREFIXES: LazyLock<[regex::Regex; 3]> = LazyLock::new(|| [js::regex("^mr(rp)?-", false), js::regex("^cf-", false), js::regex("^disk-mod-", false)]);
    let mut slug = str_or(&[get(raw, "id"), get(raw, "projectId")]);
    for p in PREFIXES.iter() {
        slug = p.replacen(&slug, 1, "").into_owned();
    }
    let slug = slug.to_lowercase();
    let mut own_ids: IndexSet<String> = IndexSet::new();
    let mut paths: Vec<String> = vec![js::or_empty(get(raw, "filePath"))];
    if !truthy(get(raw, "filePath")) {
        paths[0].clear();
    }
    paths.extend(mod_ops::collect_file_names(raw).iter().map(|n| join(mods_dir, n)));
    for p in paths {
        if p.is_empty() || !re(r"\.jar$").is_match(&p) || !exists(&p) {
            continue;
        }
        let info = mod_sanitize::read_fabric_mod(&p);
        let mut ids = vec![info.get("id").cloned().unwrap_or(Value::Null)];
        if let Some(Value::Array(pr)) = info.get("provides") {
            ids.extend(pr.iter().cloned());
        }
        for id in ids {
            if js::truthy(Some(&id)) {
                own_ids.insert(js::to_string(&id).to_lowercase());
            }
        }
    }
    if !exists(mods_dir) {
        return names.into_iter().collect();
    }
    for name in read_dir_names(mods_dir).unwrap_or_default() {
        let base = re(r"\.disabled$").replacen(&name, 1, "").into_owned();
        if !re(r"\.jar$").is_match(&base) {
            continue;
        }
        let lower = base.to_lowercase();
        if names.contains(&lower) {
            continue;
        }
        let info = mod_sanitize::read_fabric_mod(&join(mods_dir, &name));
        let id = str_or(&[info.get("id")]).to_lowercase();
        let fname = str_or(&[info.get("name")]).to_lowercase();
        let same_mod = !id.is_empty() && own_ids.contains(&id);
        let by_title = !title.is_empty() && (id == title || fname == title || (!squash(&title).is_empty() && (squash(&id) == squash(&title) || squash(&fname) == squash(&title))));
        if !id.is_empty() && (same_mod || id == slug || by_title) {
            names.insert(lower);
        }
    }
    names.into_iter().collect()
}

/// Disable every jar in `mods_dir` that isn't wanted, protected, or a required dependency of a
/// kept jar. A locked jar is queued for the next launch. `{ disabled }`.
pub fn disable_unlisted_mod_jars(mods_dir: &str, wanted_names: &[Value], game_dir: Option<&str>, app_data: &str, log: Log) -> Value {
    let wanted: IndexSet<String> = wanted_names.iter().map(|n| re(r"\.disabled$").replacen(&js::to_string(n).to_lowercase(), 1, "").into_owned()).collect();
    if mods_dir.is_empty() || !exists(mods_dir) {
        return json!({ "disabled": 0 });
    }
    struct Row {
        base: String,
        disabled: bool,
        ids: Vec<Value>,
        version: String,
        depends: Vec<Value>,
    }
    let mut rows = Vec::new();
    for name in read_dir_names(mods_dir).unwrap_or_default() {
        if !re(r"\.jar(\.disabled)?$").is_match(&name) {
            continue;
        }
        let disabled = re(r"\.disabled$").is_match(&name);
        let base = if disabled { name[..name.len() - ".disabled".len()].to_string() } else { name.clone() };
        let info = mod_sanitize::read_fabric_mod(&join(mods_dir, &name));
        let provides = info.get("provides").and_then(Value::as_array).cloned().unwrap_or_default();
        let id = info.get("id").cloned().unwrap_or(Value::Null);
        let ids = if !provides.is_empty() { provides } else if js::truthy(Some(&id)) { vec![id] } else { vec![] };
        rows.push(Row {
            base,
            disabled,
            ids,
            version: js::or_empty(info.get("version")),
            depends: info.get("depends").and_then(Value::as_array).cloned().unwrap_or_default(),
        });
    }
    let mut keep: IndexSet<String> = IndexSet::new();
    for row in &rows {
        if !row.disabled && (is_protected_game_mod(&row.base, app_data) || wanted.contains(&row.base.to_lowercase())) {
            keep.insert(row.base.to_lowercase());
        }
    }
    let mut grew = true;
    while grew {
        grew = false;
        let mut needed: Vec<Value> = Vec::new();
        for row in &rows {
            if row.disabled || !keep.contains(&row.base.to_lowercase()) {
                continue;
            }
            for dep in &row.depends {
                if !needed.contains(dep) {
                    needed.push(dep.clone());
                }
            }
        }
        for dep in needed {
            let mut providers: Vec<&Row> = rows.iter().filter(|r| r.ids.contains(&dep)).collect();
            js::v8_sort(&mut providers, |a, b| {
                let d = mod_sanitize::version_score(&b.version) - mod_sanitize::version_score(&a.version);
                if d != 0.0 { d } else { js::locale_compare(&a.base, &b.base) as i32 as f64 }
            });
            let Some(best) = providers.first() else { continue };
            if best.disabled {
                continue;
            }
            let key = best.base.to_lowercase();
            if keep.insert(key) {
                grew = true;
                log(format!("[X Client] Kept required dependency \u{b7} {}", best.base));
            }
        }
    }
    let mut disabled = 0;
    for name in read_dir_names(mods_dir).unwrap_or_default() {
        if !name.to_lowercase().ends_with(".jar") || is_protected_game_mod(&name, app_data) {
            continue;
        }
        let blocked = game_dir.is_some_and(|g| mod_ops::is_blocked(Path::new(g), &json!({ "fileName": name })));
        let lower = name.to_lowercase();
        if !blocked && (wanted.contains(&lower) || keep.contains(&lower)) {
            continue;
        }
        let src = join(mods_dir, &name);
        if mod_ops::try_rename(Path::new(&src), Path::new(&format!("{src}.disabled"))) {
            disabled += 1;
            log(format!("[X Client] Left out of this profile \u{b7} disabled {name}"));
        } else if let Some(g) = game_dir {
            let _ = mod_ops::enqueue_pending(Path::new(g), &json!({ "op": "disable", "fileName": name, "kind": "mod" }));
            log(format!("[X Client] {name} is in use, will disable it on the next launch"));
        }
    }
    json!({ "disabled": disabled })
}

/// Put one library file in place (enabled) or rename it to `.disabled`. 1 when it ends up there.
fn sync_single_file(dest_dir: &str, base: &str, file_path: Option<&str>, mut enabled: bool) -> R<u32> {
    mkdir_p(dest_dir)?;
    let is_packs = re(r"resourcepacks$").is_match(dest_dir);
    // X Client's own mods are installed at launch for this Minecraft version; a copy in a
    // profile is some other build.
    if !is_packs && crate::hud_bridge::is_hud_bridge_mod(Some(&json!(base))) {
        return Ok(u32::from(exists(&join(dest_dir, base))));
    }
    let dest = join(dest_dir, base);
    let disabled_dest = format!("{dest}.disabled");
    let game_root = js::dirname(dest_dir);
    let root = Path::new(&game_root);
    let forgot = if enabled { mod_ops::forget_removed(root, &json!({ "fileName": base })).is_ok() } else { true };
    if forgot && (mod_ops::is_blocked(root, &json!({ "fileName": base })) || mod_ops::is_pending_delete(root, base)) {
        enabled = false;
    }
    if !enabled {
        let result = if exists(&dest) && !exists(&disabled_dest) {
            js::node_rename(&dest, &disabled_dest).map_err(|_| ())
        } else {
            if exists(&dest) && exists(&disabled_dest) {
                remove_game_file(&dest);
            }
            Ok(())
        };
        if result.is_err() {
            game_log::log(&format!("[X Client] Could not disable {base} (file in use). Will retry on the next launch"), "warn");
            let kind = if is_packs { "resourcepack" } else { "mod" };
            let _ = mod_ops::enqueue_pending(root, &json!({ "op": "disable", "fileName": base, "kind": kind }));
        }
        return Ok(0);
    }
    let kind = if is_packs { "resourcepack" } else { "mod" };
    let _ = mod_ops::forget_removed(root, &json!({ "fileName": base, "kind": kind }));
    if exists(&disabled_dest) && !exists(&dest) {
        let _ = js::node_rename(&disabled_dest, &dest);
    }
    let Some(src) = file_path.filter(|p| !p.is_empty() && exists(p)) else {
        return Ok(u32::from(exists(&dest)));
    };
    let attempt = || -> Result<u32, ()> {
        let meta = std::fs::metadata(src).map_err(|_| ())?;
        if !meta.is_file() {
            return Ok(u32::from(exists(&dest)));
        }
        if !should_skip_copy(src, &dest) {
            copy_file(src, &dest).map_err(|_| ())?;
        }
        if exists(&disabled_dest) {
            remove_game_file(&disabled_dest);
        }
        Ok(1)
    };
    Ok(attempt().unwrap_or_else(|()| u32::from(exists(&dest))))
}

/// A `.zip` (not `.mrpack`) or a row marked as a resource pack.
pub fn looks_like_resource_pack(item: &Value, base: Option<&Value>) -> bool {
    if get(item, "kind") == Some(&json!("resourcepack")) {
        return true;
    }
    let name = str_or(&[base, get(item, "fileName"), get(item, "filePath")]);
    if re(r"\.mrpack$").is_match(&name) {
        return false;
    }
    re(r"\.zip$").is_match(&name)
}

/// "Sodium-Extra-0.6.1+mc1.21.jar" -> "sodium-extra": the name without version or loader.
pub fn file_stem(name: &str) -> String {
    static EXT: LazyLock<regex::Regex> = LazyLock::new(|| re(r"\.(jar|zip|mrpack)$"));
    static VER: LazyLock<regex::Regex> = LazyLock::new(|| re(r"[-_+]?v?(\d+\.)+\d+.*$"));
    static LOADER: LazyLock<regex::Regex> = LazyLock::new(|| re(r"[-_+](fabric|forge|neoforge|quilt)\b.*$"));
    let s = EXT.replacen(name, 1, "");
    let s = VER.replacen(&s, 1, "");
    let s = LOADER.replacen(&s, 1, "");
    js::trim(&s).to_lowercase()
}

/// The file name has exactly this Minecraft version ("1.21" doesn't match "1.21.1"). Versions
/// are matched literally (Node builds a regex escaping only the dots).
pub fn name_has_mc_version(name: &str, mc: &str) -> bool {
    if mc.is_empty() {
        return false;
    }
    let units: Vec<char> = name.chars().collect();
    let pat: Vec<char> = mc.chars().collect();
    let digit = |c: Option<&char>| c.is_some_and(|c| c.is_ascii_digit());
    for i in 0..units.len() {
        if units.len() - i < pat.len() || units[i..i + pat.len()] != pat[..] {
            continue;
        }
        let before_ok = i == 0 || !(units[i - 1].is_ascii_digit() || units[i - 1] == '.');
        let after = i + pat.len();
        let next = units.get(after);
        let after_ok = !digit(next) && !(next == Some(&'.') && digit(units.get(after + 1)));
        if before_ok && after_ok {
            return true;
        }
    }
    false
}

/// A copy in `.xclient\library-files` when the saved path is gone: the exact name, then the same
/// mod (equal stems), preferring names with the item's Minecraft version, then longer names.
pub fn find_cached_library_file(app_data: &str, item: &Value, base: Option<&Value>) -> Option<String> {
    let cache_dir = join(&x_client_dir(app_data), "library-files");
    if !exists(&cache_dir) {
        return None;
    }
    let want = str_or(&[base, get(item, "fileName")]).to_lowercase();
    if !want.is_empty() {
        let exact = join(&cache_dir, &basename(&str_or(&[base, get(item, "fileName")])));
        if exists(&exact) {
            return Some(exact);
        }
    }
    let files: Vec<String> = read_dir_names(&cache_dir).ok()?.into_iter().filter(|n| re(r"\.(jar|zip|mrpack)$").is_match(n)).collect();
    if !want.is_empty()
        && let Some(hit) = files.iter().find(|n| n.to_lowercase() == want)
    {
        return Some(join(&cache_dir, hit));
    }
    let stem = file_stem(&if want.is_empty() { str_or(&[get(item, "title")]) } else { want.clone() });
    if js::utf16_len(&stem) >= 3 {
        let mc = js::trim(&str_or(&[get(item, "version"), get(item, "mcVersion")])).to_string();
        let mut family: Vec<&String> = files.iter().filter(|n| file_stem(n) == stem).collect();
        js::v8_sort(&mut family, |a, b| {
            let am = if name_has_mc_version(a, &mc) { 0.0 } else { 1.0 };
            let bm = if name_has_mc_version(b, &mc) { 0.0 } else { 1.0 };
            if am != bm { am - bm } else { js::utf16_len(b) as f64 - js::utf16_len(a) as f64 }
        });
        if let Some(first) = family.first() {
            return Some(join(&cache_dir, first));
        }
    }
    None
}

/// Copy one resource pack into `<root>\resourcepacks` and track it in the manifest.
pub fn install_resource_pack_to_game(root: &str, file_path: Option<&str>, file_name: Option<&str>, enabled: bool) -> R<Value> {
    let packs_dir = join(&ensure_game_dirs(root)?, "resourcepacks");
    let base = file_name.filter(|s| !s.is_empty()).map(String::from).or_else(|| file_path.filter(|s| !s.is_empty()).map(basename));
    let (Some(base), Some(src)) = (base.filter(|b| !b.is_empty()), file_path.filter(|p| !p.is_empty() && exists(p))) else {
        return Ok(json!({ "ok": false, "message": "Resource pack file not found" }));
    };
    let _ = mod_ops::forget_removed(Path::new(root), &json!({ "fileName": base, "kind": "resourcepack" }));
    sync_single_file(&packs_dir, &base, Some(src), enabled)?;
    let dest = join(&packs_dir, &base);
    crate::resource_packs::ensure_pack_meta_compatible(Path::new(&dest));
    let (mods, mut packs) = load_managed_manifest(root);
    if enabled {
        if !packs.contains(&base) {
            packs.push(base.clone());
        }
    } else {
        packs.retain(|p| *p != base);
    }
    save_managed_manifest(root, &mods, &packs)?;
    Ok(json!({ "ok": true, "filePath": dest, "fileName": base, "gameDir": root, "message": format!("Resource pack ready \u{b7} {base}") }))
}

/// The Modrinth project behind a library row.
fn project_id_of(item: &Value) -> Option<Value> {
    if truthy(get(item, "projectId")) {
        return get(item, "projectId").cloned();
    }
    let from_id = mod_download::project_id_from_library_id(&match get(item, "id") {
        None => String::new(),
        Some(v) => js::to_string(v),
    });
    if !from_id.is_empty() {
        return Some(json!(from_id));
    }
    if get(item, "source") == Some(&json!("modrinth")) {
        let s = js::regex("^mr(rp)?-", false).replacen(&str_or(&[get(item, "id")]), 1, "").into_owned();
        if !s.is_empty() {
            return Some(json!(s));
        }
    }
    None
}

fn label(item: &Value) -> String {
    js::template(if truthy(get(item, "title")) { get(item, "title") } else { get(item, "id") })
}

fn item_kind(item: &Value, rp: bool) -> Value {
    if rp { json!("resourcepack") } else { get(item, "kind").filter(|k| truthy(Some(k))).cloned().unwrap_or(json!("mod")) }
}

/// A library row's file for this Minecraft version: the saved one, a cached one, or a fresh
/// Modrinth download (with `_depFiles`, its downloaded dependencies).
#[allow(clippy::too_many_arguments)]
async fn resolve_library_item_file(app_data: &str, item: &Value, mc_version: &str, loader: &str, kind: Option<&str>, seen: &mut Vec<String>, log: Log<'_>) -> R<Value> {
    let project_id = project_id_of(item);
    let rp = kind == Some("resourcepack") || get(item, "kind") == Some(&json!("resourcepack"));
    let file = existing_path(item);
    let has_file = file.is_some();
    let item_version = js::trim(&str_or(&[get(item, "version"), get(item, "mcVersion")])).to_string();
    let target = js::trim(mc_version).to_string();
    let file_name_or_base = |p: &str| if truthy(get(item, "fileName")) { js::to_string(&item["fileName"]) } else { basename(p) };
    let jar_mismatch = !rp && !target.is_empty() && file.as_ref().is_some_and(|p| mod_sanitize::jar_wrong_for_mc_version(p, &target, &file_name_or_base(p)));
    let version_mismatch = !rp && project_id.is_some() && !target.is_empty() && (jar_mismatch || (!item_version.is_empty() && item_version != target));
    if let Some(p) = &file
        && !version_mismatch
    {
        return Ok(with(item, &[("kind", Some(item_kind(item, rp))), ("fileName", Some(json!(file_name_or_base(p))))]));
    }
    if jar_mismatch && let Some(p) = &file {
        log(format!(
            "[X Client] {} targets the wrong Minecraft version for {target}, fetching a matching build\u{2026}",
            str_or(&[get(item, "title"), get(item, "id"), Some(&json!(basename(p)))])
        ));
    }
    if !has_file || version_mismatch {
        let base = if truthy(get(item, "fileName")) {
            get(item, "fileName").cloned()
        } else {
            Some(json!(file.as_deref().map(basename).unwrap_or_default()))
        };
        if let Some(cached) = find_cached_library_file(app_data, item, base.as_ref()).filter(|c| exists(c)) {
            let name = basename(&cached);
            let ok = !mod_sanitize::jar_wrong_for_mc_version(&cached, &target, &name) && (!version_mismatch || !has_file || name_has_mc_version(&name, &target));
            if ok {
                log(format!("[X Client] Using cached {name}"));
                let version = if target.is_empty() { get(item, "version").cloned() } else { Some(json!(target)) };
                return Ok(with(item, &[("kind", Some(item_kind(item, rp))), ("filePath", Some(json!(cached))), ("fileName", Some(json!(name))), ("version", version)]));
            }
        }
    }
    let Some(project_id) = project_id else { return Ok(item.clone()) };
    if version_mismatch {
        log(format!("[X Client] Updating {} for MC {target} (was {item_version})\u{2026}", label(item)));
    } else {
        log(format!("[X Client] Downloading {} for MC {target}\u{2026}", label(item)));
    }
    let loader_v = if truthy(get(item, "loader")) {
        get(item, "loader").cloned().unwrap()
    } else if !loader.is_empty() {
        json!(loader)
    } else {
        json!("fabric")
    };
    let t = Target { mc_version: Some(json!(target)), loader: Some(loader_v), kind: Some(json!(if rp { "resourcepack" } else { "mod" })) };
    let mut logs = |l: String| log(l);
    let dl = mod_download::download_modrinth_with_deps(app_data, &js::to_string(&project_id), &t, seen, 0, &mut logs).await.map_err(dl_error)?;
    if !truthy(dl.get("ok")) {
        if !truthy(dl.get("offline")) {
            log(format!("[X Client] Could not download {}: {}", label(item), js::template(dl.get("message"))));
        }
        return Ok(item.clone());
    }
    log(format!("[X Client] Ready \u{b7} {}", js::template(dl.get("fileName"))));
    let deps: Vec<Value> = if rp {
        vec![]
    } else {
        dl.get("files").and_then(Value::as_array).cloned().unwrap_or_default().into_iter().filter(|f| truthy(get(f, "isDependency"))).collect()
    };
    let version = if target.is_empty() { get(item, "version").cloned() } else { Some(json!(target)) };
    Ok(with(
        item,
        &[
            ("kind", Some(item_kind(item, rp))),
            ("filePath", dl.get("filePath").cloned()),
            ("fileName", dl.get("fileName").cloned()),
            ("version", version),
            ("_depFiles", Some(json!(deps))),
        ],
    ))
}

/// Download errors as sync errors; going offline is reported to the caller as `Offline`.
fn dl_error(e: DlError) -> SyncError {
    match e {
        DlError::Cancelled => SyncError::Cancelled,
        DlError::Offline => SyncError::Other("\u{0}offline".into()),
        DlError::Other(m) => SyncError::Other(m),
    }
}

fn is_offline_error(e: &SyncError) -> bool {
    matches!(e, SyncError::Other(m) if m == "\u{0}offline")
}

fn library_item_base_name(item: &Value) -> R<String> {
    if item.is_null() {
        return Err(SyncError::Other("Cannot read properties of null (reading 'fileName')".into()));
    }
    if truthy(get(item, "fileName")) {
        return Ok(js::to_string(&item["fileName"]));
    }
    Ok(match get(item, "filePath") {
        Some(p) if truthy(Some(p)) => basename(&js::to_string(p)),
        _ => String::new(),
    })
}

#[derive(Clone)]
struct PlanEntry {
    enabled: bool,
    base: String,
    file_path: Option<Value>,
    is_pack: bool,
}

fn plan_key(is_pack: bool, base: &str) -> String {
    format!("{}:{}", if is_pack { "pack" } else { "mod" }, base.to_lowercase())
}

/// One entry per file on disk, enabled if any library row with it is.
fn build_file_enable_map(library: &[Value]) -> R<IndexMap<String, PlanEntry>> {
    let mut map: IndexMap<String, PlanEntry> = IndexMap::new();
    for item in library {
        let base = library_item_base_name(item)?;
        if base.is_empty() {
            continue;
        }
        let is_pack = looks_like_resource_pack(item, Some(&json!(base)));
        let key = plan_key(is_pack, &base);
        let on = get(item, "enabled") != Some(&Value::Bool(false));
        let fp = get(item, "filePath").filter(|p| truthy(Some(p))).cloned();
        if on {
            let prev = map.get(&key).and_then(|p| p.file_path.clone());
            map.insert(key, PlanEntry { enabled: true, base, file_path: fp.or(prev), is_pack });
        } else if !map.contains_key(&key) {
            map.insert(key, PlanEntry { enabled: false, base, file_path: get(item, "filePath").cloned(), is_pack });
        }
    }
    Ok(map)
}

/// Resource packs selected in Minecraft's own screen (options.txt `resourcePacks`): they stay on.
pub fn selected_resource_packs(root: &str) -> IndexSet<String> {
    static LINE: LazyLock<regex::Regex> = LazyLock::new(|| regex::Regex::new(r"(?m)^resourcePacks:([^\n\r\u{2028}\u{2029}]*)$").unwrap());
    let mut out = IndexSet::new();
    let Ok(text) = read_text(&join(root, "options.txt")) else { return out };
    let Some(m) = LINE.captures(&text) else { return out };
    let Ok(Value::Array(list)) = serde_json::from_str::<Value>(&m[1]) else { return out };
    for entry in list {
        let s = js::to_string(&entry);
        if let Some(rest) = s.strip_prefix("file/") {
            out.insert(rest.to_lowercase());
        }
    }
    out
}

/// An ordered Set of names, as JS keeps them.
type Names = IndexSet<String>;

#[allow(clippy::too_many_arguments)]
fn apply_library_file_plan(
    map: &IndexMap<String, PlanEntry>,
    mods_dir: &str,
    packs_dir: &str,
    log: Log,
    wanted_mods: &mut Names,
    wanted_packs: &mut Names,
    sync_logged: &mut Names,
    selected: &IndexSet<String>,
) -> R<(u32, u32)> {
    let (mut copied, mut packs) = (0, 0);
    for entry in map.values() {
        let PlanEntry { base, enabled, file_path, is_pack } = entry;
        let log_key = plan_key(*is_pack, base);
        let dest_dir = if *is_pack { packs_dir } else { mods_dir };
        if !is_pack && re(r"\.(mrpack|zip)$").is_match(base) {
            continue;
        }
        let keep = *enabled || (*is_pack && selected.contains(&base.to_lowercase()));
        if !keep && !is_pack && crate::shaders::keeps_shader_loader(&js::dirname(mods_dir), base) {
            if exists(&join(mods_dir, base)) {
                wanted_mods.insert(base.clone());
            }
            continue;
        }
        let fp = file_path.as_ref().filter(|p| truthy(Some(p))).map(js::to_string);
        let n = sync_single_file(dest_dir, base, fp.as_deref(), keep)?;
        copied += n;
        if keep {
            if *is_pack {
                wanted_packs.insert(base.clone());
                if n > 0 && sync_logged.insert(log_key) {
                    packs += 1;
                    log(format!("[X Client] Resource pack synced \u{b7} {base}"));
                }
            } else {
                wanted_mods.insert(base.clone());
            }
        } else {
            let lower = base.to_lowercase();
            wanted_mods.retain(|n| n.to_lowercase() != lower);
            if sync_logged.insert(log_key) {
                log(format!("[X Client] {} disabled \u{b7} renamed to .disabled \u{b7} {base}", if *is_pack { "Resource pack" } else { "Mod" }));
            }
        }
    }
    Ok((copied, packs))
}

/// Mods the player turned off: dependency installs must not bring them back (by Modrinth
/// project, Fabric mod id or file name).
struct UserOff {
    projects: IndexSet<String>,
    mod_ids: Vec<Value>,
    files: IndexSet<String>,
}

impl UserOff {
    fn new(library: &[Value]) -> Self {
        let mut s = UserOff { projects: IndexSet::new(), mod_ids: vec![], files: IndexSet::new() };
        for item in library {
            if !js::truthy(Some(item)) || get(item, "kind") != Some(&json!("mod")) || !truthy(get(item, "owned")) || get(item, "enabled") != Some(&Value::Bool(false)) {
                continue;
            }
            let mut pid = js::trim(&str_or(&[get(item, "projectId")])).to_string();
            let id = str_or(&[get(item, "id")]);
            if pid.is_empty() && id.starts_with("mr-") {
                pid = id[3..].to_string();
            }
            if !pid.is_empty() {
                s.projects.insert(pid.to_lowercase());
            }
            if truthy(get(item, "fileName")) {
                s.files.insert(js::to_string(&item["fileName"]).to_lowercase());
            }
            if let Some(p) = existing_path(item) {
                let info = mod_sanitize::read_fabric_mod(&p);
                if let Some(id) = info.get("id").filter(|i| js::truthy(Some(i))) {
                    if !s.mod_ids.contains(id) {
                        s.mod_ids.push(id.clone());
                    }
                }
            }
        }
        s
    }

    fn has(&self, file: &Value) -> bool {
        if !js::truthy(Some(file)) {
            return false;
        }
        if truthy(get(file, "projectId")) && self.projects.contains(&js::to_string(&file["projectId"]).to_lowercase()) {
            return true;
        }
        if truthy(get(file, "fileName")) && self.files.contains(&js::to_string(&file["fileName"]).to_lowercase()) {
            return true;
        }
        if !self.mod_ids.is_empty()
            && let Some(p) = existing_path(file)
        {
            let info = mod_sanitize::read_fabric_mod(&p);
            if let Some(id) = info.get("id").filter(|i| js::truthy(Some(i))) {
                return self.mod_ids.contains(id);
            }
        }
        false
    }
}

fn mods_in(dir: &str, pred: impl Fn(&str) -> bool) -> IndexSet<String> {
    if !exists(dir) {
        return IndexSet::new();
    }
    read_dir_names(dir).unwrap_or_default().into_iter().filter(|f| pred(f)).collect()
}

const OFFLINE: &str = "[X Client] Modrinth is not responding, launching with the mods already installed";

/// Copy mods and resource packs into the game folder and install enabled mod packs.
/// `{ copied, packsInstalled, resourcePacks, downloaded, depsInstalled, removed, packMinecraft,
/// packLoader, wantedMods, wantedPacks }`.
#[allow(clippy::too_many_arguments)]
pub async fn sync_library_files(
    app_data: &str,
    root: &str,
    library: &Value,
    mc_version: Option<&Value>,
    loader: Option<&Value>,
    log: Log<'_>,
    is_cancelled: &(dyn Fn() -> bool + Sync),
) -> R<Value> {
    let mods_dir = join(root, "mods");
    let packs_dir = join(root, "resourcepacks");
    mkdir_p(&mods_dir)?;
    mkdir_p(&packs_dir)?;
    let (mut copied, mut packs_installed, mut resource_packs, mut downloaded, mut deps_installed) = (0u32, 0u32, 0u32, 0u32, 0u32);
    let (mut pack_minecraft, mut pack_loader) = (Value::Null, Value::Null);
    let mut resolve_mc = js::trim(&str_or(&[mc_version])).to_string();
    let mut resolve_loader = js::trim(&str_or(&[loader, Some(&json!("fabric"))])).to_string();
    if resolve_loader.is_empty() {
        resolve_loader = "fabric".into();
    }
    http::reset_net_state();
    let empty = vec![];
    let items: &Vec<Value> = library.as_array().unwrap_or(&empty);
    let mut dep_seen: Vec<String> = vec![];
    let mut project_ids: Vec<Value> = vec![];
    let mut pending_deps: Vec<Value> = vec![];
    let mut wanted_mods = Names::new();
    let mut wanted_packs = Names::new();
    let mut map = build_file_enable_map(items)?;
    let user_off = UserOff::new(items);
    let mut sync_logged = Names::new();
    let cancelled = || -> R<()> { if is_cancelled() { Err(SyncError::Cancelled) } else { Ok(()) } };

    let (_, _, pending_logs) = mod_ops::apply_pending_mod_ops(Path::new(root));
    for l in pending_logs {
        log(l);
    }

    // Pass 1: mod packs, so later downloads use the pack's Minecraft version and loader.
    for raw in items.iter().filter(|i| get(i, "kind") == Some(&json!("modpack"))) {
        cancelled()?;
        if get(raw, "enabled") == Some(&Value::Bool(false)) {
            continue;
        }
        let attempt = async {
            let mut pack_path = existing_path(raw);
            if pack_path.is_none() {
                let base = if truthy(get(raw, "fileName")) { get(raw, "fileName") } else { get(raw, "title") };
                if let Some(cached) = find_cached_library_file(app_data, raw, base) {
                    log(format!("[X Client] Mod pack recovered from library cache \u{b7} {}", basename(&cached)));
                    pack_path = Some(cached);
                }
            }
            let Some(mut pack_path) = pack_path.filter(|p| exists(p)) else {
                log(format!("[X Client] Mod pack skipped (missing file path): {}", or_tpl(get(raw, "fileName"), get(raw, "id"))));
                return Ok::<(), SyncError>(());
            };
            let name = if truthy(get(raw, "fileName")) { js::to_string(&raw["fileName"]) } else { basename(&pack_path) };
            if let Ok(p) = crate::modpacks::persist_modpack_archive(app_data, &pack_path, &name)
                && truthy(p.get("ok"))
                && truthy(p.get("filePath"))
            {
                pack_path = js::to_string(&p["filePath"]);
            }
            let before_mods = mods_in(&mods_dir, |f| f.to_lowercase().ends_with(".jar"));
            let before_packs = mods_in(&packs_dir, |f| re(r"\.zip$").is_match(f) && !re(r"\.disabled$").is_match(f));
            let result = crate::modpacks::install_modpack(&pack_path, root, log).await.map_err(SyncError::Other)?;
            packs_installed += 1;
            let num = |k: &str| js::to_number(result.get(k)).max(0.0);
            copied += (num("downloaded") + num("overrides")) as u32;
            if truthy(result.get("minecraft")) {
                pack_minecraft = result["minecraft"].clone();
                resolve_mc = js::trim(&js::to_string(&result["minecraft"])).to_string();
                log(format!("[X Client] Pack uses Minecraft {resolve_mc}, using it for the remaining mod downloads"));
            }
            if truthy(result.get("loader")) {
                pack_loader = result["loader"].clone();
                let l = js::trim(&js::to_string(&result["loader"])).to_string();
                if !l.is_empty() {
                    resolve_loader = l;
                }
            }
            for f in mods_in(&mods_dir, |f| f.to_lowercase().ends_with(".jar")) {
                if !before_mods.contains(&f) {
                    wanted_mods.insert(f);
                }
            }
            for f in mods_in(&packs_dir, |f| re(r"\.zip$").is_match(f) && !re(r"\.disabled$").is_match(f)) {
                if !before_packs.contains(&f) {
                    wanted_packs.insert(f);
                    resource_packs += 1;
                }
            }
            log(format!(
                "[X Client] Mod pack ready \u{b7} {} \u{b7} {} download(s), {} override(s)",
                js::template(result.get("name")),
                js::number_to_string(num("downloaded")),
                js::number_to_string(num("overrides"))
            ));
            Ok(())
        };
        match attempt.await {
            Ok(()) => {}
            Err(SyncError::Cancelled) => return Err(SyncError::Cancelled),
            Err(e) => log(format!("[X Client] Failed to sync mod pack {}: {}", or_tpl(get(raw, "fileName"), get(raw, "id")), e.message())),
        }
    }

    for raw in items.iter().filter(|i| get(i, "kind") != Some(&json!("modpack"))) {
        cancelled()?;
        let mut item = raw.clone();
        let enabled = get(raw, "enabled") != Some(&Value::Bool(false));
        let res: R<bool> = async {
            let project_id = project_id_of(&item);
            let is_rp = looks_like_resource_pack(&item, None);
            let item_version = js::trim(&str_or(&[get(&item, "version"), get(&item, "mcVersion")])).to_string();
            let on_disk = existing_path(&item);
            let jar_mismatch = enabled
                && !is_rp
                && !resolve_mc.is_empty()
                && on_disk.as_ref().is_some_and(|p| {
                    let name = if truthy(get(&item, "fileName")) { js::to_string(&item["fileName"]) } else { basename(p) };
                    mod_sanitize::jar_wrong_for_mc_version(p, &resolve_mc, &name)
                });
            let needs_resolve = enabled
                && project_id.is_some()
                && (on_disk.is_none() || (!is_rp && (jar_mismatch || (!item_version.is_empty() && !resolve_mc.is_empty() && item_version != js::trim(&resolve_mc)))));
            if enabled && !is_rp && let Some(p) = &project_id {
                project_ids.push(p.clone());
            }
            if needs_resolve {
                let before = get(&item, "filePath").cloned();
                let kind = if is_rp { Some("resourcepack".to_string()) } else { get(&item, "kind").map(js::to_string) };
                item = resolve_library_item_file(app_data, &item, &resolve_mc, &resolve_loader, kind.as_deref(), &mut dep_seen, log).await?;
                if truthy(get(&item, "filePath")) && get(&item, "filePath") != before.as_ref() {
                    downloaded += 1;
                }
                if !is_rp && let Some(Value::Array(deps)) = get(&item, "_depFiles") {
                    pending_deps.extend(deps.iter().cloned());
                }
            } else if enabled && on_disk.is_none() {
                let base = if truthy(get(&item, "fileName")) {
                    get(&item, "fileName").cloned()
                } else {
                    Some(json!(get(&item, "filePath").filter(|p| truthy(Some(p))).map(|p| basename(&js::to_string(p))).unwrap_or_default()))
                };
                if let Some(cached) = find_cached_library_file(app_data, &item, base.as_ref()) {
                    log(format!("[X Client] Restored from cache \u{b7} {}", basename(&cached)));
                    item = with(&item, &[("filePath", Some(json!(cached))), ("fileName", Some(json!(basename(&cached))))]);
                }
            }
            if library_item_base_name(&item)?.is_empty() {
                if !enabled {
                    return Ok(true);
                }
                match find_cached_library_file(app_data, &item, Some(&json!(""))) {
                    Some(cached) => item = with(&item, &[("filePath", Some(json!(cached))), ("fileName", Some(json!(basename(&cached))))]),
                    None => {
                        log(format!("[X Client] Skipped {} (no file on disk, re-import or reinstall it)", label(&item)));
                        return Ok(true);
                    }
                }
            }
            let resolved = library_item_base_name(&item)?;
            if resolved.is_empty() {
                return Ok(true);
            }
            if enabled {
                let mut hints = Map::new();
                for k in ["id", "title"] {
                    if let Some(v) = get(&item, k) {
                        hints.insert(k.into(), v.clone());
                    }
                }
                hints.insert("fileName".into(), json!(resolved));
                if let Some(p) = &project_id {
                    hints.insert("projectId".into(), p.clone());
                } else {
                    hints.insert("projectId".into(), json!(""));
                }
                let _ = mod_ops::forget_removed(Path::new(root), &Value::Object(hints));
            }
            let is_pack = looks_like_resource_pack(&item, Some(&json!(resolved)));
            let key = plan_key(is_pack, &resolved);
            let original = library_item_base_name(raw)?;
            if !original.is_empty() && original.to_lowercase() != resolved.to_lowercase() {
                map.shift_remove(&plan_key(is_pack, &original));
            }
            let prev = map.get(&key).cloned();
            let fp = get(&item, "filePath").filter(|p| truthy(Some(p))).cloned().or(prev.as_ref().and_then(|p| p.file_path.clone()));
            map.insert(key, PlanEntry { enabled: enabled || prev.is_some_and(|p| p.enabled), base: resolved, file_path: fp, is_pack });
            Ok(true)
        }
        .await;
        match res {
            Ok(_) => {}
            Err(SyncError::Cancelled) => return Err(SyncError::Cancelled),
            Err(e) if is_offline_error(&e) || http::is_modrinth_offline() => {
                if http::take_offline_notice() {
                    log(OFFLINE.into());
                }
                break;
            }
            Err(e) => log(format!("[X Client] Failed to sync {}: {}", or_tpl(get(&item, "fileName"), get(&item, "id")), e.message())),
        }
    }

    // Dependency jars found while downloading missing library mods.
    let root_path = Path::new(root);
    for dep in &pending_deps {
        let (Some(fp), true) = (existing_path(dep), truthy(get(dep, "fileName"))) else { continue };
        let name = js::to_string(&dep["fileName"]);
        if user_off.has(dep) {
            log(format!("[X Client] Left dependency off (you turned it off) \u{b7} {name}"));
            continue;
        }
        let dest = join(&mods_dir, &name);
        if exists(&format!("{dest}.disabled")) && !exists(&dest) {
            log(format!("[X Client] Left dependency disabled \u{b7} {name}"));
            continue;
        }
        let hints = json!({ "fileName": dep["fileName"], "projectId": dep.get("projectId"), "title": dep.get("title") });
        if mod_ops::is_blocked(root_path, &hints) {
            log(format!("[X Client] Skipped blocked dependency \u{b7} {name}"));
            continue;
        }
        let existed = exists(&dest) && std::fs::metadata(&dest).map_err(|e| js::fs_error_message(&e, "stat", &dest))?.len() > 64;
        if !should_skip_copy(&fp, &dest) {
            copy_file(&fp, &dest)?;
        }
        wanted_mods.insert(name.clone());
        if !existed {
            deps_installed += 1;
            log(format!("[X Client] Installed dependency \u{b7} {name}"));
        }
    }

    // Required dependencies of every enabled Modrinth mod (covers jars whose dependency is gone).
    let mut remaining: Vec<Value> = vec![];
    for id in &project_ids {
        let seen = matches!(id, Value::String(s) if dep_seen.contains(s));
        if !seen && !remaining.iter().any(|r| r == id) {
            remaining.push(id.clone());
        }
    }
    if !remaining.is_empty() && !http::is_modrinth_offline() {
        log(format!("[X Client] Checking required dependencies for {} mod(s)\u{2026}", remaining.len()));
        let t = Target { mc_version: Some(json!(resolve_mc)), loader: Some(json!(resolve_loader)), kind: None };
        let skip = |f: &Value| user_off.has(f);
        let mut logs = |l: String| log(l);
        match mod_download::ensure_required_dependencies(app_data, &remaining, &t, &mods_dir, &mut dep_seen, &skip, &mut logs).await {
            Ok(deps) => {
                deps_installed += js::to_number(deps.get("downloaded")).max(0.0) as u32;
                for file in deps.get("installed").and_then(Value::as_array).cloned().unwrap_or_default() {
                    if !truthy(get(&file, "fileName")) {
                        continue;
                    }
                    let hints = json!({ "fileName": file["fileName"], "projectId": file.get("projectId"), "title": file.get("title") });
                    if mod_ops::is_blocked(root_path, &hints) {
                        log(format!("[X Client] Skipped blocked dependency \u{b7} {}", js::to_string(&file["fileName"])));
                        continue;
                    }
                    wanted_mods.insert(js::to_string(&file["fileName"]));
                }
                if http::is_modrinth_offline() && http::take_offline_notice() {
                    log(OFFLINE.into());
                }
            }
            Err(DlError::Cancelled) => return Err(SyncError::Cancelled),
            Err(e) => {
                if matches!(e, DlError::Offline) || http::is_modrinth_offline() {
                    if http::take_offline_notice() {
                        log(OFFLINE.into());
                    }
                } else {
                    log(format!("[X Client] Dependency install skipped: {}", e.message()));
                }
            }
        }
    } else if http::is_modrinth_offline() && http::take_offline_notice() {
        log(OFFLINE.into());
    }

    let selected = selected_resource_packs(root);
    let (c, p) = apply_library_file_plan(&map, &mods_dir, &packs_dir, log, &mut wanted_mods, &mut wanted_packs, &mut sync_logged, &selected)?;
    copied += c;
    resource_packs += p;
    for f in mods_in(&mods_dir, |f| is_protected_game_mod(f, app_data)) {
        wanted_mods.insert(f);
    }
    let mods: Vec<String> = wanted_mods.iter().cloned().collect();
    let packs: Vec<String> = wanted_packs.iter().cloned().collect();
    save_managed_manifest(root, &mods, &packs)?;
    let (_, logs) = crate::resource_packs::ensure_resource_packs_ready(root_path, &packs);
    for l in logs {
        log(l);
    }
    Ok(json!({
        "copied": copied,
        "packsInstalled": packs_installed,
        "resourcePacks": resource_packs,
        "downloaded": downloaded,
        "depsInstalled": deps_installed,
        "removed": 0,
        "packMinecraft": pack_minecraft,
        "packLoader": pack_loader,
        "wantedMods": mods,
        "wantedPacks": packs,
    }))
}

pub fn count_mods(root: &str) -> usize {
    mods_in(&join(root, "mods"), |f| f.to_lowercase().ends_with(".jar")).len()
}

/// The library has enabled client mods (not resource packs only).
pub fn library_has_enabled_mods(library: &[Value]) -> bool {
    library.iter().any(|item| {
        if get(item, "enabled") == Some(&Value::Bool(false)) || get(item, "kind") == Some(&json!("resourcepack")) {
            return false;
        }
        if matches!(get(item, "kind"), Some(Value::String(k)) if k == "modpack" || k == "mod") {
            return true;
        }
        let name = str_or(&[get(item, "fileName"), get(item, "title"), get(item, "id")]).to_lowercase();
        if re(r"\.(zip|mrpack)$").is_match(&name) {
            return true;
        }
        truthy(get(item, "filePath")) || truthy(get(item, "fileName"))
    })
}

/// Vanilla can't load Fabric jars: a vanilla launch with mods becomes Fabric.
pub fn resolve_launch_loader(loader: Option<&Value>, library: &[Value], mods_on_disk: usize) -> String {
    let requested = str_or(&[loader, Some(&json!("fabric"))]).to_lowercase();
    let has_mods = library_has_enabled_mods(library) || mods_on_disk > 0;
    if has_mods && (requested == "vanilla" || requested.is_empty()) {
        return "fabric".into();
    }
    if ["fabric", "forge", "neoforge", "quilt", "vanilla"].contains(&requested.as_str()) {
        return requested;
    }
    "fabric".into()
}

/// `.xclient\mods` and `resourcepacks` as library rows (`.disabled` ones as disabled), leaving
/// out X Client's own jars, Fabric API, blocked / pending-delete files and tiny files.
pub fn scan_game_library_files(app_data: &str) -> Result<Value, String> {
    let root = ensure_game_dirs(&x_client_dir(app_data))?;
    let mods_dir = join(&root, "mods");
    let packs_dir = join(&root, "resourcepacks");
    let mut items = vec![];
    for (dir, kind, ext) in [(&mods_dir, "mod", ".jar"), (&packs_dir, "resourcepack", ".zip")] {
        if !exists(dir) {
            continue;
        }
        for name in read_dir_names(dir)? {
            let (file_name, enabled) = if name.to_lowercase().ends_with(".disabled") { (name[..name.len() - 9].to_string(), false) } else { (name.clone(), true) };
            if !file_name.to_lowercase().ends_with(ext) {
                continue;
            }
            if kind == "mod" && is_protected_game_mod(&file_name, app_data) {
                continue;
            }
            let r = Path::new(&root);
            if mod_ops::is_pending_delete(r, &file_name) || mod_ops::is_blocked(r, &json!({ "fileName": file_name })) {
                continue;
            }
            if kind == "mod" && re(r"^fabric-api[-_].*\.jar$").is_match(&file_name) {
                continue;
            }
            let full = join(dir, &name);
            let Ok(meta) = std::fs::metadata(&full) else { continue };
            let size = meta.len();
            if size < 32 {
                continue;
            }
            items.push(json!({ "fileName": file_name, "filePath": join(dir, &file_name), "diskPath": full, "kind": kind, "enabled": enabled, "size": size }));
        }
    }
    let n = items.len();
    Ok(json!({ "ok": true, "gameDir": root, "modsDir": mods_dir, "packsDir": packs_dir, "items": items, "message": format!("Scanned {n} file(s) on disk") }))
}

/// The Library page's "sync to game folder": sync, then disable jars no enabled row wants.
/// `game_running` skips it (files are in use).
pub async fn sync_game_library(app_data: &str, payload: &Value, game_running: bool) -> R<Value> {
    let game_dir = ensure_game_dirs(&x_client_dir(app_data))?;
    if game_running {
        game_log::log("[X Client] Library sync skipped because Minecraft is running", "info");
        return Ok(json!({ "ok": true, "skipped": true, "gameDir": game_dir, "message": "Minecraft is running, so library sync was skipped" }));
    }
    let log = |l: String| game_log::log(&l, "info");
    let empty = json!([]);
    let library = get(payload, "library").filter(|l| truthy(Some(l))).unwrap_or(&empty);
    let loader = get(payload, "loader").filter(|l| truthy(Some(l))).cloned().unwrap_or(json!("fabric"));
    let result = sync_library_files(app_data, &game_dir, library, get(payload, "mcVersion"), Some(&loader), &log, &|| false).await?;
    let mut wanted: Vec<Value> = result["wantedMods"].as_array().cloned().unwrap_or_default();
    let mods_now = join(&game_dir, "mods");
    if exists(&mods_now) {
        for f in read_dir_names(&mods_now).unwrap_or_default() {
            if (is_protected_game_mod(&f, app_data) || crate::shaders::keeps_shader_loader(&game_dir, &f)) && f.to_lowercase().ends_with(".jar") && !wanted.contains(&json!(f)) {
                wanted.push(json!(f));
            }
        }
    }
    let enforced = disable_unlisted_mod_jars(&mods_now, &wanted, Some(&game_dir), app_data, &log);
    let n = js::to_number(enforced.get("disabled"));
    if n > 0.0 {
        game_log::log(&format!("[X Client] {} jar(s) disabled, only enabled library mods will load", js::number_to_string(n)), "info");
    }
    let mut out = Map::new();
    out.insert("ok".into(), json!(true));
    out.insert("gameDir".into(), json!(game_dir));
    for (k, v) in result.as_object().unwrap() {
        out.insert(k.clone(), v.clone());
    }
    let packs = js::to_number(result.get("resourcePacks"));
    out.insert(
        "message".into(),
        json!(if packs > 0.0 { format!("Synced library \u{b7} {} resource pack(s) in resourcepacks", js::number_to_string(packs)) } else { "Synced library to game folder".into() }),
    );
    Ok(Value::Object(out))
}

/// Uninstall only: delete library files from mods / resourcepacks (locked ones are queued).
pub fn remove_game_library_files(app_data: &str, payload: &Value) -> Result<Value, String> {
    let game_dir = ensure_game_dirs(&x_client_dir(app_data))?;
    let mods_dir = join(&game_dir, "mods");
    let packs_dir = join(&game_dir, "resourcepacks");
    let (managed_mods, managed_packs) = load_managed_manifest(&game_dir);
    let files = get(payload, "files").and_then(Value::as_array).cloned().unwrap_or_default();
    let root = Path::new(&game_dir);
    let (mut removed, mut pending) = (0, 0);
    let mut drop: IndexSet<String> = IndexSet::new();
    for raw in &files {
        let _ = mod_ops::remember_removed(root, raw);
        let hint = if truthy(get(raw, "fileName")) { get(raw, "fileName") } else { get(raw, "filePath") };
        let names = if looks_like_resource_pack(raw, hint) { mod_ops::collect_file_names(raw) } else { find_disk_jars_for_item(&mods_dir, raw) };
        for base in names {
            if is_protected_game_mod(&base, app_data) {
                continue;
            }
            let as_pack = looks_like_resource_pack(raw, Some(&json!(base)));
            let dirs = if as_pack { [&packs_dir, &mods_dir] } else { [&mods_dir, &packs_dir] };
            let (mut did, mut still) = (false, false);
            for d in dirs {
                let dest = join(d, &base);
                let disabled = format!("{dest}.disabled");
                if exists(&dest) || exists(&disabled) {
                    let gone = mod_ops::try_unlink(Path::new(&dest)) && mod_ops::try_unlink(Path::new(&disabled));
                    if gone {
                        did = true;
                    } else if exists(&dest) || exists(&disabled) {
                        still = true;
                    }
                }
            }
            let kind = if as_pack { "resourcepack" } else { "mod" };
            if did {
                removed += 1;
                game_log::log(&format!("[X Client] Uninstalled {kind} from game \u{b7} {base}"), "info");
            }
            if still {
                let _ = mod_ops::enqueue_pending(root, &json!({ "op": "delete", "fileName": base, "kind": kind }));
                pending += 1;
                game_log::log(&format!("[X Client] {base} is in use, will remove it the next time Minecraft launches"), "warn");
            }
            drop.insert(base.to_lowercase());
        }
    }
    let keep = |list: Vec<String>| list.into_iter().filter(|n| !drop.contains(&n.to_lowercase())).collect::<Vec<_>>();
    save_managed_manifest(&game_dir, &keep(managed_mods), &keep(managed_packs))?;
    let message = if pending > 0 {
        format!("Queued {pending} file(s) to remove on next launch{}", if removed > 0 { format!(" \u{b7} {removed} already deleted") } else { String::new() })
    } else if removed > 0 {
        format!("Removed {removed} file(s) from the game folder")
    } else {
        "Nothing to remove from the game folder".into()
    };
    Ok(json!({ "ok": true, "gameDir": game_dir, "removed": removed, "pending": pending, "message": message }))
}

pub fn forget_removed_mods(app_data: &str, hints: &Value) -> Result<Value, String> {
    let game_dir = ensure_game_dirs(&x_client_dir(app_data))?;
    mod_ops::forget_removed(Path::new(&game_dir), hints).map_err(|e| e.to_string())?;
    Ok(json!({ "ok": true }))
}

/// This launch only: the loader becomes Fabric when a vanilla launch has mods.
pub fn normalize_launch_payload(app_data: &str, payload: &Value) -> Result<Value, String> {
    let game_dir = ensure_game_dirs(&x_client_dir(app_data))?;
    let empty = vec![];
    let library = get(payload, "library").and_then(Value::as_array).unwrap_or(&empty);
    let loader = get(payload, "loader").filter(|l| truthy(Some(l))).cloned().unwrap_or(json!("fabric"));
    let effective = resolve_launch_loader(Some(&loader), library, count_mods(&game_dir));
    Ok(with(payload, &[("loader", Some(json!(effective)))]))
}
