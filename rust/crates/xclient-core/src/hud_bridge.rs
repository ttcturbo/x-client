//! Port of electron/hudBridgeInject.cjs: install the X Client HUD / title / video Fabric mods
//! that match the launch Minecraft version, remove the ones that would crash it, and the small
//! JSON bridges the HUD mods write.
//!
//! `electron_dir` is what `__dirname` was in the Electron app (the folder holding
//! `assets/mods`); the dev fallbacks (`custom minecraft pack/<mod>/build/libs`) are found
//! relative to it the same way. Paths are kept as strings joined like Node's `path.join`, so
//! log lines and error messages read the same.

use crate::{clock, js};
use crate::privacy::parse_utf8_json;
use regex::Regex;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::LazyLock;

struct BridgeMod {
    id: &'static str,
    pattern: Regex,
    project_rel: &'static str,
}

fn re(p: &str) -> Regex {
    js::regex(p, true)
}

static BRIDGE_MODS: LazyLock<Vec<BridgeMod>> = LazyLock::new(|| {
    vec![
        BridgeMod { id: "xclient-hud", pattern: re(r"^xclient-hud-.*\.jar$"), project_rel: r"custom minecraft pack\xclient-hud\build\libs" },
        BridgeMod { id: "xclient-title", pattern: re(r"^xclient-title-.*\.jar$"), project_rel: r"electron\assets\mods" },
        BridgeMod { id: "armor-hud", pattern: re(r"^armor-hud-.*\.jar$"), project_rel: r"custom minecraft pack\armor-hud\build\libs" },
        BridgeMod { id: "fps-hud", pattern: re(r"^fps-hud-.*\.jar$"), project_rel: r"custom minecraft pack\fps-hud\build\libs" },
    ]
});

static VIDEO_MOD: LazyLock<BridgeMod> = LazyLock::new(|| BridgeMod {
    id: "xclient-video",
    pattern: re(r"^xclient-video-.*\.jar$"),
    project_rel: r"electron\assets\mods",
});

static NOT_RELEASE: LazyLock<Regex> = LazyLock::new(|| re("sources|dev|javadoc"));
// Unescaped dots as in the original (they match any character).
static OLD_VIEWMODEL: LazyLock<Regex> = LazyLock::new(|| re(r"^xclient-viewmodel-.*.jar(.disabled)?$"));
static MOD_VERSION: LazyLock<Regex> = LazyLock::new(|| re(r"-(\d+(?:\.\d+)*)\.jar$"));
static MC_MINOR: LazyLock<Regex> = LazyLock::new(|| re(r"^(\d+)\.(\d+)"));
static HUD_VERSION: LazyLock<Regex> = LazyLock::new(|| js::regex(r"^26\.[23]($|[-._])", false));
static VIDEO_VERSION: LazyLock<Regex> = LazyLock::new(|| js::regex(r"^1\.21\.11($|[-._])", false));

const VERSIONED_BUILDS: [&str; 1] = ["26.3"];
const BUILD_MARKER: &str = ".xclient-mods-built-for";

/// What a thrown error became: the message Node would show.
type Res<T> = Result<T, String>;

pub fn bundled_mods_dir(electron_dir: &str) -> String {
    js::path_join(electron_dir, r"assets\mods")
}

struct Jar {
    full: String,
}

fn read_dir_names(dir: &str) -> Res<Vec<String>> {
    let rd = std::fs::read_dir(dir).map_err(|e| js::fs_error_message(&e, "scandir", dir))?;
    Ok(rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
}

fn pick_newest_jar(dir: Option<&str>, pattern: &Regex) -> Res<Option<Jar>> {
    let Some(dir) = dir.filter(|d| !d.is_empty() && Path::new(d).exists()) else { return Ok(None) };
    let mut jars: Vec<(String, f64)> = Vec::new();
    for n in read_dir_names(dir)? {
        if !pattern.is_match(&n) || NOT_RELEASE.is_match(&n) {
            continue;
        }
        let full = js::path_join(dir, &n);
        if let Ok(meta) = std::fs::metadata(&full) {
            jars.push((full, js::mtime_ms(&meta)));
        }
    }
    jars.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    Ok(jars.into_iter().next().map(|(full, _)| Jar { full }))
}

fn str_or_empty(v: Option<&Value>) -> String {
    js::or_empty(v)
}

pub fn mc_minor(mc_version: Option<&Value>) -> String {
    let s = str_or_empty(mc_version);
    match MC_MINOR.captures(js::trim(&s)) {
        Some(c) => format!("{}.{}", &c[1], &c[2]),
        None => String::new(),
    }
}

fn versioned_mods_dir(electron_dir: &str, mc_version: Option<&Value>) -> Option<String> {
    let minor = mc_minor(mc_version);
    VERSIONED_BUILDS.contains(&minor.as_str()).then(|| js::path_join(&bundled_mods_dir(electron_dir), &minor))
}

fn resolve_bridge_jar(electron_dir: &str, entry: &BridgeMod, mc_version: Option<&Value>) -> Res<Option<Jar>> {
    if let Some(versioned) = versioned_mods_dir(electron_dir, mc_version) {
        return pick_newest_jar(Some(&versioned), &entry.pattern);
    }
    if let Some(j) = pick_newest_jar(Some(&bundled_mods_dir(electron_dir)), &entry.pattern)? {
        return Ok(Some(j));
    }
    let repo_root = js::path_join(electron_dir, r"..\..");
    let alt_root = js::path_join(electron_dir, "..");
    for root in [repo_root, alt_root] {
        let libs = js::path_join(&root, entry.project_rel);
        if let Some(j) = pick_newest_jar(Some(&libs), &entry.pattern)? {
            return Ok(Some(j));
        }
    }
    let sibling = js::path_join(electron_dir, &format!(r"..\..\custom minecraft pack\{}\build\libs", entry.id));
    pick_newest_jar(Some(&sibling), &entry.pattern)
}

fn parse_mod_version(file_name: &str) -> Option<Vec<f64>> {
    let c = MOD_VERSION.captures(file_name)?;
    Some(c[1].split('.').map(|p| { let n = js::string_to_number(p); if n.is_nan() { 0.0 } else { n } }).collect())
}

/// `versionCmp(a, b)`: positive when `a` is newer, 0 when either has no version.
fn version_cmp(a: &str, b: &str) -> f64 {
    let (Some(na), Some(nb)) = (parse_mod_version(a), parse_mod_version(b)) else { return 0.0 };
    for i in 0..na.len().max(nb.len()) {
        let d = na.get(i).copied().unwrap_or(0.0) - nb.get(i).copied().unwrap_or(0.0);
        if d != 0.0 && !d.is_nan() {
            return d;
        }
    }
    0.0
}

fn same_file(a: &str, b: &str) -> bool {
    let (Ok(sa), Ok(sb)) = (std::fs::metadata(a), std::fs::metadata(b)) else { return false };
    if sa.len() != sb.len() {
        return false;
    }
    match (std::fs::read(a), std::fs::read(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

fn mkdir_p(dir: &str) -> Res<()> {
    if Path::new(dir).is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(dir).map_err(|e| js::fs_error_message(&e, "mkdir", dir))
}

/// `fs.rmSync(p, { force: true })`: a missing file is fine, a folder is an error.
fn rm_force(p: &str) -> Res<()> {
    match std::fs::symlink_metadata(p) {
        Err(_) => Ok(()),
        Ok(m) if m.is_dir() => Err(format!("Path is a directory: rm returned EISDIR (is a directory) {p}")),
        Ok(_) => std::fs::remove_file(p).map_err(|e| js::fs_error_message(&e, "rm", p)),
    }
}

fn install_jar(mods_dir: &str, jar_path: &str, pattern: &Regex, exact: bool) -> Res<String> {
    mkdir_p(mods_dir)?;
    let base = js::win32_basename(jar_path).to_string();
    let matches: Vec<String> = read_dir_names(mods_dir)?.into_iter().filter(|n| pattern.is_match(n)).collect();
    let newer = if exact {
        None
    } else {
        let mut newer: Vec<&String> = matches.iter().filter(|n| version_cmp(n, &base) > 0.0).collect();
        newer.sort_by(|a, b| version_cmp(b, a).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        newer.first().map(|s| (*s).clone())
    };
    if let Some(newer) = newer {
        for name in &matches {
            if *name != newer {
                rm_force(&js::path_join(mods_dir, name))?;
            }
        }
        return Ok(js::path_join(mods_dir, &newer));
    }
    for name in &matches {
        if *name != base {
            let _ = std::fs::remove_file(js::path_join(mods_dir, name));
        }
    }
    let dest = js::path_join(mods_dir, &base);
    if !same_file(jar_path, &dest) {
        std::fs::copy(jar_path, &dest).map_err(|e| js::fs_error_message(&e, "copyfile", jar_path))?;
    }
    Ok(dest)
}

/// A file Node's `unlinkSync` can delete: libuv refuses folders with EPERM.
fn unlink(p: &str) -> std::io::Result<()> {
    if Path::new(p).is_dir() {
        return Err(std::io::Error::from_raw_os_error(5));
    }
    std::fs::remove_file(p)
}

fn remove_matching_jars(mods_dir: &str, pattern: &Regex, log: &mut dyn FnMut(String)) -> Res<Vec<String>> {
    if mods_dir.is_empty() || !Path::new(mods_dir).exists() {
        return Ok(Vec::new());
    }
    let mut removed = Vec::new();
    for name in read_dir_names(mods_dir)? {
        if !pattern.is_match(&name) {
            continue;
        }
        let full = js::path_join(mods_dir, &name);
        match unlink(&full) {
            Ok(()) => {
                log(format!("[X Client] HUD mod not used on this version · removed {name}"));
                removed.push(name);
            }
            Err(e) => log(format!("[X Client] Could not remove {name}: {}", js::fs_error_message(&e, "unlink", &full))),
        }
    }
    Ok(removed)
}

fn remove_old_view_model(mods_dir: &str, log: &mut dyn FnMut(String)) -> Res<()> {
    if mods_dir.is_empty() || !Path::new(mods_dir).exists() {
        return Ok(());
    }
    for name in read_dir_names(mods_dir)? {
        if !OLD_VIEWMODEL.is_match(&name) {
            continue;
        }
        let full = js::path_join(mods_dir, &name);
        match unlink(&full) {
            Ok(()) => log(format!("[X Client] View Model is in the Right Shift menu now · removed {name}")),
            Err(e) => log(format!("[X Client] Could not remove {name}: {}", js::fs_error_message(&e, "unlink", &full))),
        }
    }
    Ok(())
}

fn loader_is_fabric(loader: Option<&Value>) -> bool {
    let l = str_or_empty(loader).to_lowercase();
    l == "fabric" || l == "quilt"
}

pub fn fabric_hud_supported(mc_version: Option<&Value>, loader: Option<&Value>) -> bool {
    loader_is_fabric(loader) && HUD_VERSION.is_match(js::trim(&str_or_empty(mc_version)))
}

pub fn video_mod_supported(mc_version: Option<&Value>, loader: Option<&Value>) -> bool {
    loader_is_fabric(loader) && VIDEO_VERSION.is_match(js::trim(&str_or_empty(mc_version)))
}

fn x_mods(app_data: &str) -> String {
    js::path_join(app_data, r".xclient\mods")
}

fn sync_video_mod(electron_dir: &str, app_data: &str, mods_dir: &str, mc: Option<&Value>, loader: Option<&Value>, log: &mut dyn FnMut(String)) -> Res<()> {
    if !video_mod_supported(mc, loader) {
        remove_matching_jars(mods_dir, &VIDEO_MOD.pattern, log)?;
        let _ = remove_matching_jars(&x_mods(app_data), &VIDEO_MOD.pattern, &mut |_| {});
        return Ok(());
    }
    let Some(jar) = resolve_bridge_jar(electron_dir, &VIDEO_MOD, None)? else {
        log("[X Client] Video mod: no jar found (run node mods/xclient-video/build.cjs).".into());
        return Ok(());
    };
    let dest = install_jar(mods_dir, &jar.full, &VIDEO_MOD.pattern, false)?;
    log(format!("[X Client] Video mod ready · {}", js::win32_basename(&dest)));
    Ok(())
}

fn read_build_marker(mods_dir: &str) -> Option<String> {
    let text = std::fs::read(js::path_join(mods_dir, BUILD_MARKER)).ok()?;
    let t = js::trim(&String::from_utf8_lossy(&text)).to_string();
    (!t.is_empty()).then_some(t)
}

/// `ensureHudBridgeMods(app, gameDir, { mcVersion, loader, onLog })`. `Err` where Node throws.
pub fn ensure_hud_bridge_mods(
    electron_dir: &str,
    app_data: &str,
    game_dir: &str,
    mc: Option<&Value>,
    loader: Option<&Value>,
    log: &mut dyn FnMut(String),
) -> Res<Value> {
    let mods_dir = js::path_join(game_dir, "mods");
    mkdir_p(&mods_dir)?;

    if let Err(e) = sync_video_mod(electron_dir, app_data, &mods_dir, mc, loader, log) {
        log(format!("[X Client] Video mod skipped: {e}"));
    }

    let or_q = |v: Option<&Value>| if js::truthy(v) { js::to_string(v.unwrap()) } else { "?".into() };

    if !fabric_hud_supported(mc, loader) {
        let mut removed = Vec::new();
        for entry in BRIDGE_MODS.iter() {
            removed.extend(remove_matching_jars(&mods_dir, &entry.pattern, log)?);
        }
        let xm = x_mods(app_data);
        for entry in BRIDGE_MODS.iter() {
            if remove_matching_jars(&xm, &entry.pattern, &mut |_| {}).is_err() {
                break;
            }
        }
        log(format!(
            "[X Client] In-game Fabric HUD is for Minecraft 26.2 and 26.3 (Fabric/Quilt). Overlay menu on {} · {}.",
            or_q(mc),
            or_q(loader)
        ));
        return Ok(json!({ "ok": true, "installed": [], "fabricHud": false, "removed": removed }));
    }

    remove_old_view_model(&mods_dir, log)?;
    let mut installed: Vec<String> = Vec::new();
    let built_for = read_build_marker(&mods_dir).unwrap_or_else(|| "26.2".into());
    let exact = built_for != mc_minor(mc);
    for entry in BRIDGE_MODS.iter() {
        let Some(jar) = resolve_bridge_jar(electron_dir, entry, mc)? else {
            remove_matching_jars(&mods_dir, &entry.pattern, log)?;
            log(format!("[X Client] HUD mod {}: no build for Minecraft {}.", entry.id, or_q(mc)));
            continue;
        };
        let dest = install_jar(&mods_dir, &jar.full, &entry.pattern, exact)?;
        let base = js::win32_basename(&dest).to_string();
        log(format!("[X Client] HUD mod ready · {base}"));
        installed.push(base);
    }

    let _ = (|| -> Res<()> {
        let xm = x_mods(app_data);
        mkdir_p(&xm)?;
        if xm != mods_dir {
            remove_old_view_model(&xm, &mut |_| {})?;
            for entry in BRIDGE_MODS.iter() {
                match resolve_bridge_jar(electron_dir, entry, mc)? {
                    None => {
                        remove_matching_jars(&xm, &entry.pattern, &mut |_| {})?;
                    }
                    Some(jar) => {
                        install_jar(&xm, &jar.full, &entry.pattern, exact)?;
                    }
                }
            }
        }
        Ok(())
    })();

    let minor = mc_minor(mc);
    if !minor.is_empty() {
        let _ = std::fs::write(js::path_join(&mods_dir, BUILD_MARKER), minor);
    }
    let ok = !installed.is_empty();
    Ok(json!({ "ok": ok, "installed": installed, "fabricHud": ok }))
}

fn xclient_root(app_data: &str) -> String {
    js::path_join(app_data, ".xclient")
}

/// Legacy overlay locks are always cleared: the Fabric HUD owns drawing.
pub fn sync_overlay_locks(app_data: &str) {
    for name in ["hud-armor-overlay.lock", "hud-fps-overlay.lock"] {
        let file = js::path_join(&xclient_root(app_data), name);
        if Path::new(&file).exists() {
            let _ = unlink(&file);
        }
    }
}

pub fn write_session_bridge(app_data: &str, session_start: Option<&Value>) {
    let file = js::path_join(&xclient_root(app_data), "hud-session.json");
    let n = js::to_number(session_start);
    let start = if n == 0.0 || n.is_nan() { clock::now_ms() } else { n };
    let num = |x: f64| serde_json::Number::from_f64(x).map_or(Value::Null, Value::Number);
    let _ = std::fs::create_dir_all(js::dirname(&file));
    let _ = std::fs::write(&file, js::stringify(&json!({ "sessionStart": num(start), "updatedAt": num(clock::now_ms()) }), 0));
}

fn read_json_file(file: &str, max_age_ms: f64) -> Value {
    if !Path::new(file).exists() {
        return Value::Null;
    }
    let Ok(meta) = std::fs::metadata(file) else { return Value::Null };
    let age = clock::now_ms() - js::mtime_ms(&meta);
    let num = |x: f64| serde_json::Number::from_f64(x).map_or(Value::Null, Value::Number);
    if max_age_ms > 0.0 && age > max_age_ms {
        return json!({ "stale": true, "age": num(age), "data": null });
    }
    match std::fs::read(file).ok().and_then(|b| parse_utf8_json(&b)) {
        Some(data) => json!({ "stale": false, "age": num(age), "data": data }),
        None => Value::Null,
    }
}

pub fn read_armor_bridge(app_data: &str) -> Value {
    read_json_file(&js::path_join(&xclient_root(app_data), "hud-armor.json"), 4000.0)
}

pub fn read_fps_bridge(app_data: &str) -> Value {
    read_json_file(&js::path_join(&xclient_root(app_data), "hud-fps.json"), 2500.0)
}

static HUD_BRIDGE_NAMES: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    ["xclient-hud", "xclient-title", "xclient-viewmodel", "xclient-video", "armor-hud", "fps-hud", "crosshair-hud", "keystrokes-hud"]
        .iter()
        .map(|p| re(&format!(r"^{p}-.*\.jar$")))
        .collect()
});

pub fn is_hud_bridge_mod(file_name: Option<&Value>) -> bool {
    let n = str_or_empty(file_name);
    HUD_BRIDGE_NAMES.iter().any(|r| r.is_match(&n))
}
