//! Port of electron/perfMods.cjs: the FPS Boost performance pack (Sodium, Lithium, …) from
//! Modrinth, and parking it (`.disabled` + blocklisted) when FPS Boost is off.
//!
//! Only jars X Client installed itself (listed in perf-mods-managed.json) are ever parked, so a
//! modpack's own Sodium is never touched. Fabric API is kept on the profile's Minecraft version
//! even with FPS Boost off, since a wrong build crashes before the world loads.

use crate::http::NetError;
use crate::{clock, js, mod_ops, mod_sanitize, modrinth_jar, privacy};
use regex::Regex;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::LazyLock;

const CACHE_DIR_NAME: &str = "perf-mods-cache";
const MANAGED_FILE: &str = "perf-mods-managed.json";

pub struct Entry {
    pub slug: &'static str,
    family: Regex,
    skip_if_present: bool,
    keep_always: bool,
    core: bool,
}

fn entry(slug: &'static str, family: &str, flags: &str) -> Entry {
    Entry {
        slug,
        family: js::regex(family, true),
        skip_if_present: flags.contains('s'),
        keep_always: flags.contains('k'),
        core: flags.contains('c'),
    }
}

static FABRIC_PACK: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    vec![
        entry("fabric-api", r"^fabric-api[-_].*\.jar$", "sk"),
        entry("sodium", r"^(sodium|embeddium)[-_].*\.jar$", "c"),
        entry("lithium", r"^lithium[-_].*\.jar$", ""),
        entry("ferrite-core", r"^ferritecore[-_].*\.jar$", ""),
        entry("entityculling", r"^entityculling[-_].*\.jar$", ""),
        entry("immediatelyfast", r"^immediatelyfast[-_].*\.jar$", ""),
        entry("badoptimizations", r"^badoptimizations[-_].*\.jar$", ""),
        entry("dynamic-fps", r"^dynamic-fps[-_].*\.jar$", ""),
    ]
});

static FORGE_PACK: LazyLock<Vec<Entry>> = LazyLock::new(|| {
    vec![
        entry("embeddium", r"^(embeddium|sodium)[-_].*\.jar$", "c"),
        entry("ferrite-core", r"^ferritecore[-_].*\.jar$", ""),
        entry("entityculling", r"^entityculling[-_].*\.jar$", ""),
        entry("immediatelyfast", r"^immediatelyfast[-_].*\.jar$", ""),
        entry("dynamic-fps", r"^dynamic-fps[-_].*\.jar$", ""),
    ]
});

/// Both packs minus Fabric API, duplicates kept (the Node list has them too).
fn all_parkable() -> impl Iterator<Item = &'static Entry> {
    FABRIC_PACK.iter().chain(FORGE_PACK.iter()).filter(|e| !e.keep_always)
}

static DISABLED: LazyLock<Regex> = LazyLock::new(|| js::regex(r"\.disabled$", true));
static JAR_OR_DISABLED: LazyLock<Regex> = LazyLock::new(|| js::regex(r"\.jar(?:\.disabled)?$", true));
static RANGE: LazyLock<Regex> = LazyLock::new(|| js::regex(r"26\.\d+(?:\.\d+)?-(?:mc)?26\.\d+", false));
static MINOR: LazyLock<Regex> = LazyLock::new(|| js::regex(r"(?:^|[^\d.])26\.(\d+)", false));
static TARGET: LazyLock<Regex> = LazyLock::new(|| js::regex(r"^26\.(\d+)", false));
static SLUG_TAIL: LazyLock<Regex> = LazyLock::new(|| js::regex(r"[-_].*$", false));

fn strip_disabled(name: &str) -> String {
    DISABLED.replace(name, "").into_owned()
}

type Res<T> = Result<T, String>;

fn mkdir_p(dir: &str) -> Res<()> {
    std::fs::create_dir_all(dir).map_err(|e| js::fs_error_message(&e, "mkdir", dir))
}

fn exists(p: &str) -> bool {
    Path::new(p).exists()
}

fn read_dir_names(dir: &str) -> Res<Vec<String>> {
    let rd = std::fs::read_dir(dir).map_err(|e| js::fs_error_message(&e, "scandir", dir))?;
    Ok(rd.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect())
}

/// `fs.unlinkSync`: folders fail (EPERM on Windows).
fn unlink(p: &str) -> std::io::Result<()> {
    if Path::new(p).is_dir() {
        return Err(std::io::Error::from_raw_os_error(5));
    }
    std::fs::remove_file(p)
}

/// `[v]`, plus `26.3` for `26.3.1`.
pub fn version_candidates(mc: &str) -> Vec<String> {
    let v = js::trim(mc).to_string();
    let mut out = vec![v.clone()];
    let parts: Vec<&str> = v.split('.').collect();
    if parts.len() >= 3 {
        out.push(parts[..2].join("."));
    }
    let mut uniq: Vec<String> = Vec::new();
    for s in out {
        if !s.is_empty() && !uniq.contains(&s) {
            uniq.push(s);
        }
    }
    uniq
}

pub fn xclient_root(app_data: &str) -> String {
    js::path_join(app_data, ".xclient")
}

fn managed_path(root: &str) -> String {
    js::path_join(root, MANAGED_FILE)
}

/// File names in perf-mods-managed.json (any broken file reads as empty).
pub fn load_managed(root: &str) -> Vec<String> {
    let file = managed_path(root);
    if !exists(&file) {
        return Vec::new();
    }
    let Ok(bytes) = std::fs::read(&file) else { return Vec::new() };
    match privacy::parse_utf8_json(&bytes).as_ref().and_then(|v| v.get("files")).and_then(Value::as_array) {
        Some(files) => files.iter().map(js::to_string).collect(),
        None => Vec::new(),
    }
}

fn save_managed(root: &str, files: &[String]) -> Res<()> {
    mkdir_p(root)?;
    let mut list: Vec<String> = Vec::new();
    for f in files {
        let base = js::win32_basename(f).to_string();
        if !base.is_empty() && !list.contains(&base) {
            list.push(base);
        }
    }
    let dest = managed_path(root);
    if list.is_empty() {
        if exists(&dest) {
            let _ = unlink(&dest);
        }
        return Ok(());
    }
    let body = js::stringify(&json!({ "files": list, "updatedAt": clock::now_ms() }), 2);
    std::fs::write(&dest, body).map_err(|e| js::fs_error_message(&e, "open", &dest))
}

fn list_mod_jars(mods_dir: &str) -> Res<Vec<String>> {
    if mods_dir.is_empty() || !exists(mods_dir) {
        return Ok(Vec::new());
    }
    Ok(read_dir_names(mods_dir)?.into_iter().filter(|n| JAR_OR_DISABLED.is_match(n)).collect())
}

fn enable_jar(mods_dir: &str, name: &str) -> String {
    if !name.to_lowercase().ends_with(".disabled") {
        return js::path_join(mods_dir, name);
    }
    let src = js::path_join(mods_dir, name);
    let dest = js::path_join(mods_dir, &strip_disabled(name));
    if exists(&dest) {
        let _ = unlink(&src);
    } else {
        let _ = std::fs::rename(&src, &dest);
    }
    dest
}

fn disable_jar(mods_dir: &str, name: &str) -> bool {
    if name.to_lowercase().ends_with(".disabled") {
        return false;
    }
    let src = js::path_join(mods_dir, name);
    if !exists(&src) {
        return false;
    }
    let dest = format!("{src}.disabled");
    if exists(&dest) { unlink(&src).is_ok() } else { std::fs::rename(&src, &dest).is_ok() }
}

pub fn is_perf_family_jar(file_name: &str) -> bool {
    let n = strip_disabled(file_name);
    all_parkable().any(|e| e.family.is_match(&n))
}

fn pack_for_loader(loader: Option<&Value>) -> (&'static [Entry], Vec<String>) {
    let l = if js::truthy(loader) { js::to_string(loader.unwrap()) } else { "fabric".into() }.to_lowercase();
    if l == "forge" || l == "neoforge" {
        (&FORGE_PACK, vec!["forge".into(), "neoforge".into()])
    } else {
        (&FABRIC_PACK, vec!["fabric".into()])
    }
}

/// Park only the jars X Client installed for FPS Boost, and blocklist them so library sync
/// doesn't turn them back on.
pub fn park_performance_mods(root: &str, log: &mut dyn FnMut(String)) -> Res<Value> {
    let mods_dir = js::path_join(root, "mods");
    mkdir_p(&mods_dir)?;
    let mut parked: Vec<String> = Vec::new();
    for prev in load_managed(root) {
        let base = strip_disabled(js::win32_basename(&prev));
        if base.is_empty() || !is_perf_family_jar(&base) {
            continue;
        }
        let live = js::path_join(&mods_dir, &base);
        let disabled = js::path_join(&mods_dir, &format!("{base}.disabled"));
        if exists(&live) {
            if disable_jar(&mods_dir, &base) && !parked.contains(&base) {
                parked.push(base.clone());
            }
        } else if exists(&disabled) && !parked.contains(&base) {
            parked.push(base.clone());
        }
        let slug = all_parkable()
            .find(|e| e.family.is_match(&base))
            .map_or_else(|| SLUG_TAIL.replace(&base, "").into_owned(), |e| e.slug.to_string());
        mod_ops::remember_removed(Path::new(root), &json!({ "fileName": base, "title": slug, "id": format!("fpsboost-{slug}") }))
            .map_err(|e| e.to_string())?;
    }
    save_managed(root, &[])?;
    if !parked.is_empty() {
        log(format!("[X Client] FPS Boost · removed {} performance mod(s) from load", parked.len()));
    }
    Ok(json!({ "ok": true, "parked": parked }))
}

/// Stops at the first write that fails, like the Node loop inside one `try`.
pub fn clear_perf_mod_blocklist(root: &str, files: &[String]) {
    let game = Path::new(root);
    let _ = (|| -> std::io::Result<()> {
        for name in files {
            mod_ops::forget_removed(game, &json!({ "fileName": name }))?;
        }
        for e in all_parkable() {
            mod_ops::forget_removed(game, &json!({ "id": format!("fpsboost-{}", e.slug), "title": e.slug }))?;
        }
        Ok(())
    })();
}

/// A managed jar whose name names only another 26.x version is the wrong build, even when its
/// metadata claims "26.2 or newer".
pub fn named_for_other_version(file_name: &str, mc: &str) -> bool {
    let Some(target) = TARGET.captures(mc) else { return false };
    let target: f64 = js::string_to_number(&target[1]);
    let n = file_name.to_lowercase();
    if RANGE.is_match(&n) {
        return false;
    }
    let minors: Vec<f64> = MINOR.captures_iter(&n).map(|c| js::string_to_number(&c[1])).collect();
    !minors.is_empty() && !minors.contains(&target)
}

fn install_jar_to_mods(mods_dir: &str, jar_path: &str, family: &Regex) -> Res<String> {
    mkdir_p(mods_dir)?;
    for name in read_dir_names(mods_dir)? {
        if family.is_match(&strip_disabled(&name)) {
            let _ = unlink(&js::path_join(mods_dir, &name));
        }
    }
    let dest = js::path_join(mods_dir, js::win32_basename(jar_path));
    std::fs::copy(jar_path, &dest).map_err(|e| js::fs_error_message(&e, "copyfile", jar_path))?;
    Ok(dest)
}

pub enum PerfError {
    Cancelled,
    Fs(String),
}

impl From<String> for PerfError {
    fn from(e: String) -> Self {
        PerfError::Fs(e)
    }
}

pub struct SyncOpts<'a> {
    pub mc_version: Option<&'a Value>,
    pub loader: Option<&'a Value>,
    pub enabled: bool,
}

fn mc_str(v: Option<&Value>) -> String {
    js::or_empty(v)
}

/// Install/enable the pack when FPS Boost is on; park X Client's own copies when it is off.
pub async fn sync_performance_mods(app_data: &str, game_dir: &str, opts: SyncOpts<'_>, log: &mut dyn FnMut(String)) -> Result<Value, PerfError> {
    let mods_dir = js::path_join(game_dir, "mods");
    mkdir_p(&mods_dir)?;
    let (pack, loaders) = pack_for_loader(opts.loader);

    if !opts.enabled {
        let root = if game_dir.is_empty() { xclient_root(app_data) } else { game_dir.to_string() };
        let parked = park_performance_mods(&root, log)?;
        let list = parked["parked"].clone();
        let n = list.as_array().map_or(0, Vec::len);
        return Ok(json!({ "ok": true, "installed": [], "disabled": n, "parked": list, "managed": [] }));
    }

    let mc = mc_str(opts.mc_version);
    let mc_shown = js::template(opts.mc_version);
    let has_mc = js::truthy(opts.mc_version);
    let cache_dir = js::path_join(&xclient_root(app_data), CACHE_DIR_NAME);
    let mut installed: Vec<String> = Vec::new();
    let mut sodium_ok = false;
    let mut previous: Vec<String> = Vec::new();
    for n in load_managed(game_dir) {
        let b = strip_disabled(js::win32_basename(&n));
        if !previous.contains(&b) {
            previous.push(b);
        }
    }
    let mut managed: Vec<String> = Vec::new();
    let blocklist_root = if game_dir.is_empty() { xclient_root(app_data) } else { game_dir.to_string() };
    clear_perf_mod_blocklist(&blocklist_root, &previous);

    for entry in pack {
        let mut needs_replace = false;
        let mut existing = list_mod_jars(&mods_dir)?.into_iter().find(|n| entry.family.is_match(&strip_disabled(n)));
        if let Some(name) = existing.clone() {
            let live_name = strip_disabled(&name);
            let live_path = js::path_join(&mods_dir, &name);
            if has_mc
                && exists(&live_path)
                && (mod_sanitize::jar_wrong_for_mc_version(&live_path, &mc, &live_name) || named_for_other_version(&live_name, &mc))
            {
                log(format!(
                    "[X Client] FPS Boost · {live_name} is for the wrong MC version, updating {} for {mc_shown}",
                    entry.slug
                ));
                for n in list_mod_jars(&mods_dir)? {
                    if entry.family.is_match(&strip_disabled(&n)) {
                        let _ = unlink(&js::path_join(&mods_dir, &n));
                    }
                }
                needs_replace = true;
                existing = None;
            }
        }
        if let Some(name) = existing {
            let live_name = strip_disabled(&name);
            let was_disabled = DISABLED.is_match(&name);
            if was_disabled && !previous.contains(&live_name) && !entry.keep_always {
                log(format!("[X Client] FPS Boost · leaving disabled {live_name}"));
                continue;
            }
            if mod_ops::is_blocked(Path::new(game_dir), &json!({ "fileName": live_name })) && !previous.contains(&live_name) {
                log(format!("[X Client] FPS Boost · skipped blocked {live_name}"));
                continue;
            }
            let dest = enable_jar(&mods_dir, &name);
            let live = js::win32_basename(&dest).to_string();
            installed.push(live.clone());
            if !entry.keep_always && previous.contains(&live) {
                managed.push(live.clone());
            }
            if entry.core {
                sodium_ok = true;
            }
            clear_perf_mod_blocklist(&blocklist_root, std::slice::from_ref(&live));
            log(if entry.skip_if_present {
                format!("[X Client] FPS Boost · {live} already present")
            } else {
                format!("[X Client] FPS Boost · using existing {live}")
            });
            continue;
        }
        if entry.keep_always && !needs_replace {
            continue;
        }

        let resolved = match modrinth_jar::resolve_modrinth_jar(entry.slug, &version_candidates(&mc), &loaders, Path::new(&cache_dir)).await {
            Ok(r) => r,
            Err(NetError::Cancelled) => return Err(PerfError::Cancelled),
            Err(e) => {
                log(format!("[X Client] FPS Boost · {} lookup failed ({e})", entry.slug));
                log(format!("[X Client] FPS Boost · No {} for {mc_shown}", entry.slug));
                continue;
            }
        };
        if resolved.ok {
            let jar = resolved.jar_path.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
            match install_jar_to_mods(&mods_dir, &jar, &entry.family) {
                Ok(dest) => {
                    let live = js::win32_basename(&dest).to_string();
                    installed.push(live.clone());
                    managed.push(live.clone());
                    if entry.core {
                        sodium_ok = true;
                    }
                    clear_perf_mod_blocklist(&blocklist_root, std::slice::from_ref(&live));
                    log(format!(
                        "[X Client] FPS Boost · installed {} {}",
                        entry.slug,
                        resolved.version.as_deref().unwrap_or("undefined")
                    ));
                }
                Err(e) => log(format!("[X Client] FPS Boost · could not copy {}: {e}", entry.slug)),
            }
            continue;
        }
        let msg = resolved.message.clone().filter(|m| !m.is_empty()).unwrap_or_else(|| format!("No {} for {mc_shown}", entry.slug));
        log(format!("[X Client] FPS Boost · {msg}"));
    }

    save_managed(game_dir, &managed)?;
    Ok(json!({ "ok": true, "installed": installed, "sodiumOk": sodium_ok, "managed": managed }))
}

/// Keep Fabric API on the profile's Minecraft version (FPS Boost on or off).
pub async fn ensure_fabric_api_for_version(
    app_data: &str,
    game_dir: &str,
    mc_version: Option<&Value>,
    loader: Option<&Value>,
    log: &mut dyn FnMut(String),
) -> Result<Value, PerfError> {
    let l = if js::truthy(loader) { js::to_string(loader.unwrap()) } else { "fabric".into() }.to_lowercase();
    if l != "fabric" && l != "quilt" {
        return Ok(json!({ "ok": true, "skipped": true }));
    }
    let mc = mc_str(mc_version);
    let mc_shown = js::template(mc_version);
    let mods_dir = js::path_join(game_dir, "mods");
    mkdir_p(&mods_dir)?;
    let family = &FABRIC_PACK[0].family;
    let all: Vec<String> = list_mod_jars(&mods_dir)?.into_iter().filter(|n| family.is_match(&strip_disabled(n))).collect();
    let existing = all.iter().find(|n| !DISABLED.is_match(n)).or(all.first()).cloned();
    if let Some(existing) = existing {
        let live_name = strip_disabled(&existing);
        let live_path = js::path_join(&mods_dir, &existing);
        if DISABLED.is_match(&existing) {
            return Ok(json!({ "ok": true, "skipped": true, "disabled": true }));
        }
        let wrong = js::truthy(mc_version) && exists(&live_path) && mod_sanitize::jar_wrong_for_mc_version(&live_path, &mc, &live_name);
        if !wrong {
            for name in &all {
                if *name == existing || *name == format!("{live_name}.disabled") {
                    continue;
                }
                let p = js::path_join(&mods_dir, name);
                if mod_sanitize::jar_wrong_for_mc_version(&p, &mc, &strip_disabled(name)) {
                    let _ = unlink(&p);
                }
            }
            return Ok(json!({ "ok": true, "kept": live_name }));
        }
        log(format!("[X Client] Fabric API · {live_name} is for the wrong Minecraft version, updating for {mc_shown}"));
        for name in &all {
            let _ = unlink(&js::path_join(&mods_dir, name));
        }
    } else {
        log(format!("[X Client] Fabric API · installing for Minecraft {mc_shown}"));
    }

    let cache_dir = js::path_join(&xclient_root(app_data), CACHE_DIR_NAME);
    let loaders = vec!["fabric".to_string(), "quilt".to_string()];
    let resolved = match modrinth_jar::resolve_modrinth_jar("fabric-api", &version_candidates(&mc), &loaders, Path::new(&cache_dir)).await {
        Ok(r) => r,
        Err(NetError::Cancelled) => return Err(PerfError::Cancelled),
        Err(e) => {
            log(format!("[X Client] Fabric API · lookup failed ({e})"));
            return Ok(json!({ "ok": false, "message": e.to_string() }));
        }
    };
    if !resolved.ok {
        let msg = resolved.message.clone().filter(|m| !m.is_empty());
        log(format!("[X Client] Fabric API · {}", msg.clone().unwrap_or_else(|| format!("No build for {mc_shown}"))));
        return Ok(json!({ "ok": false, "message": msg.unwrap_or_else(|| format!("No Fabric API for {mc_shown}")) }));
    }
    let jar = resolved.jar_path.as_ref().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    match install_jar_to_mods(&mods_dir, &jar, family) {
        Ok(dest) => {
            let live = js::win32_basename(&dest).to_string();
            let _ = mod_ops::forget_removed(Path::new(game_dir), &json!({ "fileName": live, "title": "fabric-api", "id": "fpsboost-fabric-api" }));
            let version = resolved.version.clone().unwrap_or_else(|| "undefined".into());
            log(format!("[X Client] Fabric API · ready {version} for {mc_shown}"));
            Ok(json!({ "ok": true, "installed": live, "version": resolved.version }))
        }
        Err(e) => {
            log(format!("[X Client] Fabric API · could not install: {e}"));
            Ok(json!({ "ok": false, "message": e }))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_version_names() {
        assert!(named_for_other_version("badoptimizations-2.4.1-26.2.jar", "26.3"));
        assert!(!named_for_other_version("badoptimizations-2.4.1-26.3.jar", "26.3.1"));
        assert!(!named_for_other_version("x-26.1-26.3.jar", "26.3"));
        assert!(!named_for_other_version("sodium-0.6.jar", "26.3"));
        assert!(!named_for_other_version("x-26.2.jar", "1.21"));
    }

    #[test]
    fn candidates() {
        assert_eq!(version_candidates(" 26.3.1 "), vec!["26.3.1", "26.3"]);
        assert_eq!(version_candidates(""), Vec::<String>::new());
    }
}
