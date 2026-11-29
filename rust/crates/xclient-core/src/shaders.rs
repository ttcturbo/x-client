//! Port of electron/shaders.cjs: shader packs in `.xclient\shaderpacks`, the active pack in
//! Iris's own `config\iris.properties`, Modrinth downloads, and making sure a matching Iris and
//! Sodium are in mods whenever packs are there.
//!
//! Moving a pack to the Recycle Bin and the file pickers are Electron/OS calls and stay with
//! the GPUI app.

use crate::http::{self, NetError};
use crate::{js, mod_ops, mod_sanitize, modrinth_jar};
use serde_json::{Map, Value, json};
use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;

const UA: &str = "X-Client/1.0 (shaders)";
const LOADER_CACHE: &str = "shader-loader-cache";

fn api() -> String {
    std::env::var("XCLIENT_MODRINTH_API").unwrap_or_else(|_| "https://api.modrinth.com".into())
}

static PACK_RE: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.zip$", true));
static JAR_RE: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.jar$", true));
static DISABLED_RE: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.disabled$", true));

type Res<T> = Result<T, String>;

fn exists(p: &str) -> bool {
    Path::new(p).exists()
}

fn mkdir_p(dir: &str) -> Res<()> {
    std::fs::create_dir_all(dir).map_err(|e| js::fs_error_message(&e, "mkdir", dir))
}

/// launchGame's `ensureGameDirs(xClientDir(app))`.
pub fn game_root(app_data: &str) -> Res<String> {
    let root = js::path_join(app_data, ".xclient");
    for sub in ["mods", "resourcepacks", "shaderpacks", "saves", "config", "versions", "libraries", "assets"] {
        mkdir_p(&js::path_join(&root, sub))?;
    }
    Ok(root)
}

fn packs_dir(root: &str) -> Res<String> {
    let dir = js::path_join(root, "shaderpacks");
    mkdir_p(&dir)?;
    Ok(dir)
}

fn iris_props_path(root: &str) -> String {
    js::path_join(root, r"config\iris.properties")
}

/// `text.split(/\r?\n/)`.
fn split_lines(text: &str) -> Vec<&str> {
    text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect()
}

/// The key of a `key = value` line (`/^\s*([^#=\s][^=]*?)\s*=/`), and where the `=` is.
fn prop_key(line: &str) -> Option<(&str, usize)> {
    let start = line.len() - line.trim_start_matches(js::is_js_whitespace).len();
    let rest = &line[start..];
    let first = rest.chars().next()?;
    if first == '#' || first == '=' || js::is_js_whitespace(first) {
        return None;
    }
    let eq = rest.find('=')?;
    let key = rest[..eq].trim_end_matches(js::is_js_whitespace);
    Some((key, start + eq))
}

fn read_iris_props(root: &str) -> Map<String, Value> {
    static ESC: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\\(.)", false));
    let mut props = Map::new();
    let Ok(bytes) = std::fs::read(iris_props_path(root)) else { return props };
    let text = String::from_utf8_lossy(&bytes);
    for line in split_lines(&text) {
        let Some((key, eq)) = prop_key(line) else { continue };
        // `\s*=\s*(.*)$`: the value can't hold a line break (a lone \r,  …).
        let value = line[eq + 1..].trim_start_matches(js::is_js_whitespace);
        if value.contains(js::is_line_terminator) {
            continue;
        }
        if key == "__proto__" {
            continue; // `props.__proto__ = "…"` sets nothing
        }
        props.insert(key.to_string(), json!(ESC.replace_all(value, "$1").into_owned()));
    }
    props
}

fn escape_prop(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars() {
        if matches!(c, '\\' | ':' | '=' | '#' | '!' | ' ') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Rewrite only the keys given; everything else Iris wrote stays.
fn write_iris_props(root: &str, updates: &[(&str, &str)]) -> Res<()> {
    let file = iris_props_path(root);
    mkdir_p(&js::dirname(&file))?;
    let text = std::fs::read(&file).map(|b| String::from_utf8_lossy(&b).into_owned()).ok();
    let mut pending: Vec<(&str, &str)> = updates.to_vec();
    let mut lines: Vec<String> = match &text {
        Some(t) => split_lines(t)
            .into_iter()
            .map(|line| {
                if let Some((key, _)) = prop_key(line) {
                    if let Some(i) = pending.iter().position(|(k, _)| *k == key) {
                        let (k, v) = pending.remove(i);
                        return format!("{k}={}", escape_prop(v));
                    }
                }
                line.to_string()
            })
            .collect(),
        None => Vec::new(),
    };
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    for (k, v) in pending {
        lines.push(format!("{k}={}", escape_prop(v)));
    }
    std::fs::write(&file, format!("{}\n", lines.join("\n"))).map_err(|e| js::fs_error_message(&e, "open", &file))
}

fn active_pack(root: &str) -> Res<Option<String>> {
    let props = read_iris_props(root);
    let pack = props.get("shaderPack").map(js::to_string).unwrap_or_default();
    if props.get("enableShaders").and_then(Value::as_str) != Some("true") || pack.is_empty() {
        return Ok(None);
    }
    Ok(exists(&js::path_join(&packs_dir(root)?, &pack)).then_some(pack))
}

fn has_packs(root: &str) -> bool {
    let Ok(dir) = packs_dir(root) else { return false };
    let Ok(rd) = std::fs::read_dir(&dir) else { return false };
    rd.filter_map(Result::ok).any(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        PACK_RE.is_match(&name) || exists(&js::path_join(&js::path_join(&dir, &name), "shaders"))
    })
}

fn resolve_pack(root: &str, name: &str) -> Res<Option<String>> {
    let base = js::win32_basename(name);
    if base.is_empty() || base != name {
        return Ok(None);
    }
    let full = js::path_join(&packs_dir(root)?, base);
    Ok(exists(&full).then_some(full))
}

fn list_mod_jars(mods_dir: &str) -> Vec<String> {
    static RE: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.jar(\.disabled)?$", true));
    let Ok(rd) = std::fs::read_dir(mods_dir) else { return Vec::new() };
    rd.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| RE.is_match(n)).collect()
}

/// fabric.mod.json of a jar (exact entry name), None for anything unreadable.
fn read_mod_json(jar: &str) -> Option<Value> {
    let file = std::fs::File::open(jar).ok()?;
    let mut zip = zip::ZipArchive::new(file).ok()?;
    let index = (0..zip.len()).rev().find(|i| zip.by_index_raw(*i).is_ok_and(|f| f.name_raw() == b"fabric.mod.json"))?;
    let mut data = Vec::new();
    zip.by_index(index).ok()?.read_to_end(&mut data).ok()?;
    let text = String::from_utf8_lossy(&data);
    serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(&text)).ok()
}

fn mod_id(json: Option<&Value>) -> String {
    js::or_empty(json.and_then(|j| j.get("id"))).to_lowercase()
}

struct LoaderJar {
    name: String,
    live: String,
    disabled: bool,
    version: String,
    json: Value,
}

/// Jars in mods whose real mod id is `id` (so sodium-extra is never taken for sodium).
fn loader_jars(mods_dir: &str, id: &str) -> Vec<LoaderJar> {
    static HINT: LazyLock<regex::Regex> = LazyLock::new(|| js::regex("^(sodium|iris)", true));
    let mut out = Vec::new();
    for name in list_mod_jars(mods_dir) {
        if !HINT.is_match(&name) {
            continue;
        }
        let json = read_mod_json(&js::path_join(mods_dir, &name));
        if mod_id(json.as_ref()) != id {
            continue;
        }
        let json = json.unwrap_or(Value::Null);
        out.push(LoaderJar {
            live: DISABLED_RE.replace(&name, "").into_owned(),
            disabled: DISABLED_RE.is_match(&name),
            version: js::or_empty(json.get("version")),
            json,
            name,
        });
    }
    out
}

// ---------------------------------------------------------------------------------------
// Fabric version ranges

fn parse_version(v: &str) -> (Vec<f64>, String) {
    let core = v.split('+').next().unwrap_or("");
    let (main, pre) = match core.find('-') {
        Some(d) => (&core[..d], core[d + 1..].to_string()),
        None => (core, String::new()),
    };
    let nums = main.split('.').map(|n| {
        let x = js::parse_int(n);
        if x.is_nan() || x == 0.0 { 0.0 } else { x }
    });
    (nums.collect(), pre)
}

/// -1, 0 or 1, like the Node compareVersions.
pub fn compare_versions(a: &str, b: &str) -> i32 {
    let (x, xp) = parse_version(a);
    let (y, yp) = parse_version(b);
    for i in 0..x.len().max(y.len()) {
        let d = x.get(i).copied().unwrap_or(0.0) - y.get(i).copied().unwrap_or(0.0);
        if d != 0.0 {
            return if d < 0.0 { -1 } else { 1 };
        }
    }
    if xp == yp {
        0
    } else if xp.is_empty() {
        1
    } else if yp.is_empty() {
        -1
    } else if js::utf16_cmp(&xp, &yp).is_lt() {
        -1
    } else {
        1
    }
}

fn match_predicate(version: &str, pred: &str) -> bool {
    static OP: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^(>=|<=|>|<|=|~|\^)?(.+)$", false));
    static WILD: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"(^|\.)[xX*](\.|$)", false));
    if pred == "*" {
        return true;
    }
    let Some(m) = OP.captures(pred) else { return true };
    let op = m.get(1).map_or("", |x| x.as_str());
    let target = &m[2];
    if WILD.is_match(target) {
        let mut want = Vec::new();
        for part in target.split('.') {
            if matches!(part, "x" | "X" | "*") {
                break;
            }
            let n = js::parse_int(part);
            want.push(if n.is_nan() { 0.0 } else { n });
        }
        let have = parse_version(version).0;
        return want.iter().enumerate().all(|(i, n)| have.get(i).copied().unwrap_or(0.0) == *n);
    }
    let c = compare_versions(version, target);
    let t = parse_version(target).0;
    let t0 = t.first().copied().unwrap_or(f64::NAN);
    match op {
        ">=" => c >= 0,
        "<=" => c <= 0,
        ">" => c > 0,
        "<" => c < 0,
        "~" => {
            let next = format!("{}.{}", js::number_to_string(t0), js::number_to_string(t.get(1).copied().unwrap_or(0.0) + 1.0));
            c >= 0 && compare_versions(version, &next) < 0
        }
        "^" => c >= 0 && compare_versions(version, &js::number_to_string(t0 + 1.0)) < 0,
        _ => c == 0,
    }
}

/// A Fabric dependency range: space-separated predicates, or an array of alternatives.
pub fn satisfies(version: &str, range: Option<&Value>) -> bool {
    let alts: Vec<Value> = match range {
        None | Some(Value::Null) => return true,
        Some(Value::String(s)) if s.is_empty() => return true,
        Some(Value::Array(a)) => a.clone(),
        Some(other) => vec![other.clone()],
    };
    alts.iter().any(|alt| {
        let text = js::to_string(alt);
        js::trim(&text).split(js::is_js_whitespace).filter(|p| !p.is_empty()).all(|p| match_predicate(version, p))
    })
}

// ---------------------------------------------------------------------------------------
// The Shaders tab

fn loader_status(root: &str) -> Value {
    let mods = js::path_join(root, "mods");
    let live = |id: &str| loader_jars(&mods, id).into_iter().find(|j| !j.disabled).map(|j| j.name);
    json!({ "iris": live("iris"), "sodium": live("sodium") })
}

fn loader_problem_path(root: &str) -> String {
    js::path_join(root, &format!(r"{LOADER_CACHE}\status.json"))
}

fn write_loader_problem(root: &str, mc_version: &str, message: Option<&str>) {
    let file = loader_problem_path(root);
    match message.filter(|m| !m.is_empty()) {
        None => {
            if !Path::new(&file).is_dir() {
                let _ = std::fs::remove_file(&file);
            }
        }
        Some(m) => {
            if mkdir_p(&js::dirname(&file)).is_ok() {
                let _ = std::fs::write(&file, js::stringify(&json!({ "mcVersion": mc_version, "message": m }), 0));
            }
        }
    }
}

fn read_loader_problem(root: &str) -> Value {
    let data = std::fs::read(loader_problem_path(root)).ok().and_then(|b| crate::privacy::parse_utf8_json(&b));
    match data {
        Some(d) if js::truthy(d.get("message")) => {
            json!({ "mcVersion": js::or_empty(d.get("mcVersion")), "message": js::to_string(&d["message"]) })
        }
        _ => Value::Null,
    }
}

pub fn list_shaders(app_data: &str) -> Res<Value> {
    let root = game_root(app_data)?;
    let dir = packs_dir(&root)?;
    let rd = std::fs::read_dir(&dir).map_err(|e| js::fs_error_message(&e, "scandir", &dir))?;
    let mut packs: Vec<(String, Value)> = Vec::new();
    for ent in rd.filter_map(Result::ok) {
        let name = ent.file_name().to_string_lossy().into_owned();
        let full = js::path_join(&dir, &name);
        let Ok(st) = std::fs::metadata(&full) else { continue };
        let folder = st.is_dir() && exists(&js::path_join(&full, "shaders"));
        if !folder && !(st.is_file() && PACK_RE.is_match(&name)) {
            continue;
        }
        let pack = json!({ "name": name, "size": if folder { 0 } else { st.len() }, "folder": folder, "addedAt": js::mtime_ms(&st) });
        packs.push((name, pack));
    }
    packs.sort_by(|a, b| js::locale_compare_base(&a.0, &b.0));
    Ok(json!({
        "dir": dir,
        "packs": packs.into_iter().map(|(_, p)| p).collect::<Vec<_>>(),
        "active": active_pack(&root)?,
        "loader": loader_status(&root),
        "loaderProblem": read_loader_problem(&root),
    }))
}

/// Turn a pack on (by its name in shaderpacks) or shaders off (None).
pub fn set_active_shader(app_data: &str, name: Option<&str>) -> Res<Value> {
    let root = game_root(app_data)?;
    let Some(name) = name.filter(|n| !n.is_empty()) else {
        write_iris_props(&root, &[("enableShaders", "false")])?;
        return Ok(json!({ "ok": true, "message": "Shaders off" }));
    };
    if resolve_pack(&root, name)?.is_none() {
        return Ok(json!({ "ok": false, "message": "Shader pack not found" }));
    }
    write_iris_props(&root, &[("shaderPack", name), ("enableShaders", "true")])?;
    Ok(json!({ "ok": true, "message": format!("{name} will load next time you launch") }))
}

/// Copy .zip packs into shaderpacks; the names added.
pub fn add_shader_files(app_data: &str, files: &[Value]) -> Res<Vec<String>> {
    let dir = packs_dir(&game_root(app_data)?)?;
    let mut added = Vec::new();
    for src in files {
        let src_text = js::or_empty(Some(src));
        let base = js::win32_basename(&src_text).to_string();
        if !PACK_RE.is_match(&base) || !src.is_string() || !exists(&src_text) {
            continue;
        }
        let dest = js::path_join(&dir, &base);
        if js::resolve(&src_text) != js::resolve(&dest) {
            std::fs::copy(&src_text, &dest).map_err(|e| js::fs_error_message(&e, "copyfile", &src_text))?;
        }
        added.push(base);
    }
    Ok(added)
}

fn ua() -> Vec<(String, String)> {
    vec![("User-Agent".into(), UA.into())]
}

/// Downloads through `<dest>.part`, so an interrupted download never looks finished.
async fn download_via(url: &str, dest: &str) -> Result<(), NetError> {
    let tmp = format!("{dest}.part");
    let r = http::download_file(url, Path::new(&tmp), &ua(), http::DOWNLOAD_IDLE).await;
    let r = r.and_then(|_| std::fs::rename(&tmp, dest).map_err(|e| NetError::Transport(e.to_string())));
    if r.is_err() && !Path::new(&tmp).is_dir() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

/// The newest Iris-compatible zip of a Modrinth shader project, into shaderpacks.
pub async fn download_shader(app_data: &str, project_id: &str) -> Result<Value, String> {
    let url = format!(
        "{}/v2/project/{}/version?loaders={}",
        api(),
        modrinth_jar::encode_uri_component(project_id),
        modrinth_jar::form_encode(r#"["iris"]"#)
    );
    let versions = http::request_json(&url, &ua(), http::JSON_TIMEOUT).await.map_err(|e| e.to_string())?;
    for ver in versions.as_array().cloned().unwrap_or_default() {
        let files = ver.get("files").and_then(Value::as_array).cloned().unwrap_or_default();
        let Some(file) = files.iter().find(|f| js::truthy(f.get("primary"))).or(files.first()) else { continue };
        if !js::truthy(file.get("url")) || !PACK_RE.is_match(&js::or_empty(file.get("filename"))) {
            continue;
        }
        let name = js::win32_basename(&js::to_string(&file["filename"])).to_string();
        let dest = js::path_join(&packs_dir(&game_root(app_data)?)?, &name);
        if !exists(&dest) {
            download_via(&js::to_string(&file["url"]), &dest).await.map_err(|e| e.to_string())?;
        }
        return Ok(json!({ "ok": true, "name": name, "message": format!("Downloaded {name}") }));
    }
    Ok(json!({ "ok": false, "message": "No Iris version of this shader pack on Modrinth" }))
}

fn version_candidates(mc: &str) -> Vec<String> {
    let v = js::trim(mc).to_string();
    let parts: Vec<&str> = v.split('.').collect();
    let second = if parts.len() >= 3 { parts[..2].join(".") } else { String::new() };
    let mut out = Vec::new();
    for c in [v.clone(), second] {
        if !c.is_empty() && !out.contains(&c) {
            out.push(c);
        }
    }
    out
}

type Accept<'a> = &'a dyn Fn(&str, Option<&Value>) -> bool;

/// The newest Fabric build of `slug` for this version whose mod version `accept`s, cached.
async fn fetch_loader_jar(slug: &str, mc: &str, cache_dir: &str, accept: Option<Accept<'_>>) -> Result<Option<(String, Value)>, NetError> {
    static TOKENS: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\d+\.\d+(?:\.\d+)?", false));
    let games = version_candidates(mc);
    for game in &games {
        let url = format!(
            "{}/v2/project/{slug}/version?loaders={}&game_versions={}",
            api(),
            modrinth_jar::form_encode(r#"["fabric"]"#),
            modrinth_jar::form_encode(&js::stringify_strings(std::slice::from_ref(game)))
        );
        let versions = http::request_json(&url, &ua(), http::JSON_TIMEOUT).await?;
        let mut ordered: Vec<Value> = versions.as_array().map(|a| a.iter().take(15).cloned().collect()).unwrap_or_default();
        // Stable releases first (a Sodium beta broke Iris); the sort is stable.
        ordered.sort_by_key(|v| v.get("version_type").and_then(Value::as_str) != Some("release"));
        for ver in ordered {
            if let Some(accept) = accept {
                let vn = js::or_empty(ver.get("version_number"));
                let tokens: Vec<&str> = TOKENS.find_iter(&vn).map(|m| m.as_str()).filter(|t| !games.iter().any(|g| g == t)).collect();
                if !tokens.is_empty() && !tokens.iter().any(|t| accept(t, None)) {
                    continue;
                }
            }
            let files = ver.get("files").and_then(Value::as_array).cloned().unwrap_or_default();
            let Some(file) = files.iter().find(|f| js::truthy(f.get("primary"))).or(files.first()) else { continue };
            if !js::truthy(file.get("url")) || !JAR_RE.is_match(&js::or_empty(file.get("filename"))) {
                continue;
            }
            let dest = js::path_join(cache_dir, js::win32_basename(&js::to_string(&file["filename"])));
            let mut json = read_mod_json(&dest);
            if mod_id(json.as_ref()) != slug {
                let _ = std::fs::create_dir_all(cache_dir);
                download_via(&js::to_string(&file["url"]), &dest).await?;
                json = read_mod_json(&dest);
                if mod_id(json.as_ref()) != slug {
                    let _ = std::fs::remove_file(&dest);
                    continue;
                }
            }
            let json = json.unwrap_or(Value::Null);
            if let Some(accept) = accept {
                if !accept(&js::or_empty(json.get("version")), Some(&json)) {
                    continue;
                }
            }
            return Ok(Some((dest, json)));
        }
    }
    Ok(None)
}

fn rename(from: &str, to: &str) -> Res<()> {
    std::fs::rename(from, to).map_err(|e| js::fs_error_message(&e, "rename", from))
}

fn copy(from: &str, to: &str) -> Res<()> {
    std::fs::copy(from, to).map(|_| ()).map_err(|e| js::fs_error_message(&e, "copyfile", from))
}

pub enum LoaderError {
    Cancelled,
    Fs(String),
}

impl From<String> for LoaderError {
    fn from(e: String) -> Self {
        LoaderError::Fs(e)
    }
}

/// Launch step: with packs present (or `force`), make sure a matching Iris and Sodium are
/// loaded. Iris first, so Sodium is picked to fit the range that Iris asks for.
pub async fn ensure_shader_loader(
    game_dir: &str,
    mc_version: Option<&Value>,
    loader: Option<&Value>,
    force: bool,
    log: &mut dyn FnMut(String),
) -> Result<Value, LoaderError> {
    let mc = js::or_empty(mc_version);
    if !force && active_pack(game_dir)?.is_none() && !has_packs(game_dir) {
        write_loader_problem(game_dir, &mc, None);
        return Ok(json!({ "ok": true, "skipped": true, "installed": [] }));
    }
    let fail = |message: String| {
        write_loader_problem(game_dir, &mc, Some(&message));
        Ok(json!({ "ok": false, "installed": [], "message": message }))
    };
    let l = js::or_empty(loader).to_lowercase();
    if l != "fabric" && l != "quilt" {
        let shown = if js::truthy(loader) { js::to_string(loader.unwrap()) } else { "this loader".into() };
        return fail(format!("Shaders need a Fabric profile. {shown} can't load Iris"));
    }
    let mods_dir = js::path_join(game_dir, "mods");
    mkdir_p(&mods_dir)?;
    let cache_dir = js::path_join(game_dir, LOADER_CACHE);
    let mut installed: Vec<String> = Vec::new();
    let mut sodium_range: Option<Value> = None;
    let mut iris_version: Option<String> = None;

    for id in ["iris", "sodium"] {
        let label = if id == "iris" { "Iris" } else { "Sodium" };
        let range = sodium_range.clone();
        let iris_v = iris_version.clone();
        // Sodium must be in Iris's range and must not list this Iris in its own `breaks`.
        let accept_fn = move |v: &str, json: Option<&Value>| {
            satisfies(v, range.as_ref())
                && !(json.is_some_and(|j| js::truthy(Some(j)))
                    && iris_v.is_some()
                    && json.and_then(|j| j.get("breaks")).and_then(|b| b.get("iris")).is_some_and(|r| js::truthy(Some(r)))
                    && satisfies(iris_v.as_deref().unwrap(), json.and_then(|j| j.get("breaks")).and_then(|b| b.get("iris"))))
        };
        let accept: Option<Accept> = if id == "sodium" { Some(&accept_fn) } else { None };
        let mut best: Vec<LoaderJar> = loader_jars(&mods_dir, id)
            .into_iter()
            .filter(|j| !mod_sanitize::jar_wrong_for_mc_version(&js::path_join(&mods_dir, &j.name), &mc, &j.live))
            .filter(|j| accept.is_none_or(|a| a(&j.version, Some(&j.json))))
            .collect();
        best.sort_by(|a, b| (a.disabled as i32 - b.disabled as i32).cmp(&0).then_with(|| compare_versions(&b.version, &a.version).cmp(&0)));
        let best = best.into_iter().next();

        let mut keep = best.as_ref().map(|b| b.live.clone());
        let mut json = best.as_ref().map(|b| b.json.clone());
        // A jar already in mods is upgraded when Modrinth has a newer Iris (render fixes).
        if id == "iris" {
            if let Some(b) = &best {
                match fetch_loader_jar(id, &mc, &cache_dir, None).await {
                    Ok(Some((path, newer))) if compare_versions(&js::or_empty(newer.get("version")), &b.version) > 0 => {
                        log(format!("[X Client] Shaders · updating {label} {} → {}", b.version, js::template(newer.get("version"))));
                        // Node sets the new name, then copies inside the same try: a failed copy
                        // is swallowed and the new name stays.
                        let name = js::win32_basename(&path).to_string();
                        keep = Some(name.clone());
                        json = Some(newer);
                        let _ = copy(&path, &js::path_join(&mods_dir, &name));
                    }
                    Err(NetError::Cancelled) => return Err(LoaderError::Cancelled),
                    _ => {}
                }
            }
        }
        if let Some(b) = &best {
            if b.disabled && keep.as_deref() == Some(b.live.as_str()) {
                rename(&js::path_join(&mods_dir, &b.name), &js::path_join(&mods_dir, &b.live))?;
            }
        }
        if keep.is_none() {
            log(format!("[X Client] Shaders · downloading {label} for {}", js::template(mc_version)));
            let got = match fetch_loader_jar(id, &mc, &cache_dir, accept).await {
                Ok(g) => g,
                Err(NetError::Cancelled) => return Err(LoaderError::Cancelled),
                Err(e) => return fail(format!("Couldn't download {label} ({e}), so shaders are off this launch")),
            };
            let Some((path, j)) = got else {
                return fail(format!("{label} isn't out for {} yet, so shaders can't load on this version", js::template(mc_version)));
            };
            let name = js::win32_basename(&path).to_string();
            copy(&path, &js::path_join(&mods_dir, &name))?;
            keep = Some(name);
            json = Some(j);
        }
        let keep = keep.unwrap();
        for j in loader_jars(&mods_dir, id) {
            if !j.disabled && j.name != keep {
                rename(&js::path_join(&mods_dir, &j.name), &js::path_join(&mods_dir, &format!("{}.disabled", j.name)))?;
            }
        }
        mod_ops::forget_removed(Path::new(game_dir), &json!({ "fileName": keep })).map_err(|e| e.to_string())?;
        installed.push(keep);
        if id == "iris" {
            let j = json.unwrap_or(Value::Null);
            sodium_range = j.get("depends").and_then(|d| d.get("sodium")).cloned().filter(|v| !v.is_null());
            iris_version = Some(js::or_empty(j.get("version"))).filter(|v| !v.is_empty());
        }
    }
    write_loader_problem(game_dir, &mc, None);
    let pack = active_pack(game_dir)?;
    let state = match pack {
        Some(p) => format!("on · {p}"),
        None => "ready (pick a pack in-game)".into(),
    };
    log(format!("[X Client] Shaders {state} ({})", installed.join(", ")));
    Ok(json!({ "ok": true, "installed": installed }))
}

/// Minecraft key name → Win32 virtual-key code (letters, digits, F1–F24).
pub fn key_name_to_vk(name: &str) -> u32 {
    let Some(k) = name.strip_prefix("key.keyboard.").filter(|k| !k.is_empty() && !k.contains(js::is_line_terminator)) else { return 0 };
    let b = k.as_bytes();
    if b.len() == 1 && b[0].is_ascii_lowercase() {
        return b[0].to_ascii_uppercase() as u32;
    }
    if b.len() == 1 && b[0].is_ascii_digit() {
        return b[0] as u32;
    }
    if let Some(n) = k.strip_prefix('f').filter(|n| (1..=2).contains(&n.len()) && n.bytes().all(|c| c.is_ascii_digit())) {
        let n: u32 = n.parse().unwrap();
        if (1..=24).contains(&n) {
            return 0x6f + n;
        }
    }
    0
}

/// `{ vk, label }` for Iris's "reload" or "packs" keybind, from options.txt or Iris's default.
pub fn iris_key(app_data: &str, which: &str) -> Res<Value> {
    let (option, fallback) = match which {
        "reload" => ("key_iris.keybind.reload", "key.keyboard.r"),
        _ => ("key_iris.keybind.shaderPackSelection", "key.keyboard.o"),
    };
    let mut name = fallback.to_string();
    // Node finds the game folder inside its try: any failure means Iris's default key.
    let file = game_root(app_data).map(|root| js::path_join(&root, "options.txt")).unwrap_or_default();
    if let Ok(bytes) = std::fs::read(&file).map_err(|_| ()).and_then(|b| if file.is_empty() { Err(()) } else { Ok(b) }) {
        let text = String::from_utf8_lossy(&bytes);
        let prefix = format!("{option}:");
        if let Some(line) = split_lines(&text).into_iter().find(|l| l.starts_with(&prefix)) {
            name = js::trim(&line[prefix.len()..]).to_string();
        }
    }
    let label = name.strip_prefix("key.keyboard.").unwrap_or(&name).to_uppercase();
    Ok(json!({ "vk": key_name_to_vk(&name), "label": label }))
}

/// What the in-game mod menu shows.
pub fn shader_menu_state(app_data: &str) -> Res<Value> {
    let list = list_shaders(app_data)?;
    let packs: Vec<Value> = list["packs"].as_array().unwrap().iter().map(|p| json!({ "name": p["name"], "folder": p["folder"], "size": p["size"] })).collect();
    Ok(json!({
        "packs": packs,
        "active": list["active"],
        "irisInstalled": js::truthy(list["loader"].get("iris")) && js::truthy(list["loader"].get("sodium")),
        "problem": list["loaderProblem"].get("message").cloned().unwrap_or(json!("")),
        "reloadKey": iris_key(app_data, "reload")?["label"],
    }))
}

/// Iris and Sodium belong to the shader system while there are packs: library sync leaves them.
pub fn keeps_shader_loader(game_dir: &str, file_name: &str) -> bool {
    static RE: LazyLock<regex::Regex> = LazyLock::new(|| js::regex("^(iris|sodium)[-_]", true));
    RE.is_match(file_name) && (active_pack(game_dir).ok().flatten().is_some() || has_packs(game_dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges() {
        assert!(satisfies("0.6.13", Some(&json!(">=0.6.0 <0.7"))));
        assert!(!satisfies("0.7.0", Some(&json!(">=0.6.0 <0.7"))));
        assert!(satisfies("0.6.3", Some(&json!("0.6.x"))));
        assert!(satisfies("1.2.9", Some(&json!("~1.2"))));
        assert!(!satisfies("1.3.0", Some(&json!("~1.2"))));
        assert!(satisfies("0.9.0-beta.2", Some(&json!(["0.8.x", ">=0.9.0-beta.1"]))));
        assert_eq!(compare_versions("1.0.0-beta", "1.0.0"), -1);
        assert_eq!(key_name_to_vk("key.keyboard.f12"), 0x7b);
        assert_eq!(key_name_to_vk("key.keyboard.r"), 'R' as u32);
    }
}
