//! Port of electron/javaRuntime.cjs: which Java a Minecraft version needs, finding one
//! (X Client's own runtimes, Program Files JDKs, Eclipse Temurin 25), and installing Mojang's
//! runtimes or Temurin into `%APPDATA%\.xclient\runtime\<platform>\`.
//!
//! Progress goes to a callback with the same payloads the Electron app broadcasts on
//! `java-install-progress`.

use crate::{clock, http, js, modpacks, privacy};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const RUNTIME_ALL_URL: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
const TEMURIN_DIR: &str = "temurin-25";
const TEMURIN_API: &str = "https://api.adoptium.net/v3/assets/latest/25/hotspot?os=windows&architecture=x64&image_type=jre&vendor=eclipse";
const TEMURIN_RECHECK_MS: f64 = 7.0 * 24.0 * 60.0 * 60.0 * 1000.0;
/// Node's download has no idle limit; this one only guards against a server that stalls forever.
const DOWNLOAD_IDLE: Duration = Duration::from_secs(300);

pub struct Component {
    pub min: i64,
    pub component: &'static str,
    pub label: &'static str,
}

const COMPONENTS: [Component; 5] = [
    Component { min: 25, component: "java-runtime-epsilon", label: "Java 25" },
    Component { min: 21, component: "java-runtime-delta", label: "Java 21" },
    Component { min: 17, component: "java-runtime-gamma", label: "Java 17" },
    Component { min: 16, component: "java-runtime-alpha", label: "Java 16" },
    Component { min: 8, component: "jre-legacy", label: "Java 8" },
];

pub type Log<'a> = &'a (dyn Fn(String) + Sync);
pub type Progress<'a> = &'a (dyn Fn(Value) + Sync);

pub fn platform_key() -> &'static str {
    if cfg!(windows) {
        if cfg!(target_arch = "x86") { "windows-x86" } else { "windows-x64" }
    } else if cfg!(target_os = "macos") {
        if cfg!(target_arch = "aarch64") { "mac-os-arm64" } else { "mac-os" }
    } else if cfg!(target_arch = "aarch64") {
        "linux-arm64"
    } else {
        "linux"
    }
}

/// Year versions (26.1+) need Java 25; 1.21+ needs 21, 1.17+ 17, older 8.
pub fn required_java_major(mc_version: &str) -> i64 {
    static YEAR: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| js::regex(r"^(\d{2})\.(\d+)", false));
    static CLASSIC: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| js::regex(r"^(\d+)\.(\d+)", false));
    if let Some(c) = YEAR.captures(mc_version) {
        let (year, drop) = (js::string_to_number(&c[1]), js::string_to_number(&c[2]));
        return if year > 26.0 || (year == 26.0 && drop >= 1.0) { 25 } else { 21 };
    }
    let Some(c) = CLASSIC.captures(mc_version) else { return 21 };
    let (major, minor) = (js::string_to_number(&c[1]), js::string_to_number(&c[2]));
    if major > 1.0 || (major == 1.0 && minor >= 21.0) {
        21
    } else if major == 1.0 && minor >= 17.0 {
        17
    } else {
        8
    }
}

pub fn component_for_major(major: f64) -> &'static Component {
    COMPONENTS.iter().find(|c| major >= c.min as f64).unwrap_or(&COMPONENTS[4])
}

pub fn runtime_root(app_data: &str) -> String {
    js::path_join(app_data, r".xclient\runtime")
}

fn component_install_dir(app_data: &str, component: &str) -> String {
    js::path_join(&js::path_join(&runtime_root(app_data), platform_key()), component)
}

fn exists(p: &str) -> bool {
    Path::new(p).exists()
}

/// The first `bin\javaw.exe` (else `bin\java.exe`) under `root`, depth-first like the Node
/// stack walk (the last folder listed is searched first), at most 8 levels down.
pub fn find_java_in_dir(root: &str) -> Option<String> {
    if root.is_empty() || !exists(root) {
        return None;
    }
    let (javaw, java) = if cfg!(windows) { ("javaw.exe", "java.exe") } else { ("java", "java") };
    let mut stack = vec![(root.to_string(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        if depth > 8 {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for ent in rd.filter_map(Result::ok) {
            if !ent.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let name = ent.file_name().to_string_lossy().into_owned();
            let full = js::path_join(&dir, &name);
            if name == "bin" {
                for exe in [javaw, java] {
                    let p = js::path_join(&full, exe);
                    if exists(&p) {
                        return Some(p);
                    }
                }
            } else {
                stack.push((full, depth + 1));
            }
        }
    }
    None
}

fn find_jdk25_in_vendor_root(root: &str) -> Option<String> {
    static JDK25: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| js::regex("^jdk-25", true));
    if root.is_empty() || !exists(root) {
        return None;
    }
    let rd = std::fs::read_dir(root).ok()?;
    let mut names: Vec<String> = rd
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| JDK25.is_match(n))
        .collect();
    names.sort_by(|a, b| js::locale_compare_numeric_base(b, a));
    for name in names {
        let bin = js::path_join(&js::path_join(root, &name), "bin");
        for exe in ["javaw.exe", "java.exe"] {
            let p = js::path_join(&bin, exe);
            if exists(&p) {
                return Some(p);
            }
        }
    }
    None
}

/// A JDK 25 under `<program_files>\Java`, `Eclipse Adoptium` or `Microsoft`; newest name wins.
pub fn find_jdk25_under(program_files: &str) -> Option<String> {
    if !cfg!(windows) {
        return None;
    }
    ["Java", "Eclipse Adoptium", "Microsoft"].iter().find_map(|v| find_jdk25_in_vendor_root(&js::path_join(program_files, v)))
}

/// `%PROGRAMFILES%` (else `C:\Program Files`).
pub fn find_jdk25_under_program_files() -> Option<String> {
    let pf = std::env::var("PROGRAMFILES").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| r"C:\Program Files".into());
    find_jdk25_under(&pf)
}

fn json_headers() -> Vec<(String, String)> {
    vec![("User-Agent".into(), "X-Client/1.0".into()), ("Accept".into(), "application/json".into())]
}

fn dl_headers() -> Vec<(String, String)> {
    vec![("User-Agent".into(), "X-Client/1.0".into()), ("Accept".into(), "*/*".into())]
}

/// Fixed hosts go to the parity harness's fake server when it sets XCLIENT_HOST_PROXY.
fn via(url: &str) -> String {
    match std::env::var("XCLIENT_HOST_PROXY") {
        Ok(p) if !p.is_empty() => url.strip_prefix("https://").map_or_else(|| url.to_string(), |rest| format!("{p}/{rest}")),
        _ => url.to_string(),
    }
}

/// javaRuntime's `downloadToFile`: makes the destination folder first (even if the request
/// then fails), downloads to `.part`, renames when complete.
async fn download_to_file(url: &str, dest: &str) -> Result<(), String> {
    let dir = js::dirname(dest);
    std::fs::create_dir_all(&dir).map_err(|e| js::fs_error_message(&e, "mkdir", &dir))?;
    http::download_following(url, Path::new(dest), &dl_headers(), DOWNLOAD_IDLE).await
}

fn sha1_file(file: &str) -> Result<String, String> {
    let data = std::fs::read(file).map_err(|e| e.to_string())?;
    Ok(Sha1::digest(&data).iter().map(|b| format!("{b:02x}")).collect())
}

fn sha256_file(file: &str) -> Result<String, String> {
    use sha2::Sha256;
    let data = std::fs::read(file).map_err(|e| e.to_string())?;
    Ok(Sha256::digest(&data).iter().map(|b| format!("{b:02x}")).collect())
}

fn obj(pairs: Vec<(&str, Value)>) -> Value {
    Value::Object(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

/// Install one of Mojang's Java runtimes for `major` (default 21).
pub async fn install_java_runtime(app_data: &str, major: Option<f64>, log: Log<'_>, progress: Progress<'_>) -> Result<Value, String> {
    let need = major.filter(|m| *m != 0.0 && !m.is_nan()).unwrap_or(21.0);
    let meta = component_for_major(need);
    let component = meta.component;
    let dest_root = component_install_dir(app_data, component);
    if let Some(existing) = find_java_in_dir(&dest_root) {
        log(format!("[X Client] Java already installed: {existing}"));
        return Ok(obj(vec![
            ("ok", json!(true)),
            ("alreadyInstalled", json!(true)),
            ("component", json!(component)),
            ("label", json!(meta.label)),
            ("major", json!(need)),
            ("javaPath", json!(existing)),
            ("message", json!(format!("{} is already installed locally.", meta.label))),
        ]));
    }

    log(format!("[X Client] Downloading {} ({component})…", meta.label));
    progress(json!({ "phase": "resolve", "component": component, "label": meta.label, "percent": 0, "message": format!("Looking up {}…", meta.label) }));

    let all = http::get_json_following(&via(RUNTIME_ALL_URL), &json_headers()).await?;
    let plat = platform_key();
    let list = all.get(plat).and_then(|p| p.get(component)).and_then(Value::as_array).filter(|l| !l.is_empty());
    let Some(list) = list else {
        return Err(format!("No Mojang Java runtime “{component}” for {plat}"));
    };
    let manifest_url = list[0].get("manifest").and_then(|m| m.get("url")).ok_or("TypeError: no manifest url")?;
    let manifest = http::get_json_following(&js::to_string(manifest_url), &json_headers()).await?;
    let entries: Vec<(String, Value)> = match manifest.get("files") {
        Some(Value::Object(m)) => js::object_keys(m)
            .into_iter()
            .filter_map(|k| {
                let info = m[&k].clone();
                (info.get("type").and_then(Value::as_str) == Some("file")).then_some((k, info))
            })
            .collect(),
        _ => Vec::new(),
    };
    let total = entries.len();
    progress(json!({ "phase": "download", "component": component, "label": meta.label, "percent": 1, "done": 0, "total": total, "message": format!("Downloading {} (0 / {total})…", meta.label) }));
    std::fs::create_dir_all(&dest_root).map_err(|e| js::fs_error_message(&e, "mkdir", &dest_root))?;

    // Ten at a time. A failure doesn't stop the other lanes (as in Node, whose other workers
    // keep going after Promise.all rejects); the first failure is the answer.
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let first_error: Mutex<Option<String>> = Mutex::new(None);
    let entries = &entries;
    let worker = |i: usize| {
        let (rel, info) = &entries[i];
        let dest = js::path_join(&dest_root, &rel.replace('/', "\\"));
        async move {
            let raw = info.get("downloads").and_then(|d| d.get("raw"));
            let url = raw.and_then(|r| r.get("url")).filter(|u| js::truthy(Some(u))).map(js::to_string);
            let Some(url) = url else { return Err(format!("Missing download for {rel}")) };
            let want = raw.and_then(|r| r.get("sha1")).cloned().unwrap_or(Value::Null);
            let mut needs = true;
            if exists(&dest) {
                if let Ok(have) = sha1_file(&dest) {
                    if want.as_str() == Some(have.as_str()) {
                        needs = false;
                    }
                }
            }
            if needs {
                download_to_file(&url, &dest).await?;
                if js::truthy(Some(&want)) && sha1_file(&dest).ok().as_deref() != want.as_str() {
                    let _ = std::fs::remove_file(&dest);
                    return Err(format!("Checksum failed for {rel}"));
                }
            }
            Ok(())
        }
    };
    let lane = || async {
        loop {
            let i = next.fetch_add(1, Ordering::SeqCst);
            let Some(entry) = entries.get(i) else { break };
            match worker(i).await {
                Ok(()) => {
                    let d = done.fetch_add(1, Ordering::SeqCst) + 1;
                    if d == total || d % 8 == 0 {
                        let percent = js::max(1.0, js::min(99.0, js::round(d as f64 / total as f64 * 100.0)));
                        progress(json!({ "phase": "download", "component": component, "label": meta.label, "percent": percent, "done": d, "total": total, "file": entry.0, "message": format!("Downloading {} ({d} / {total})…", meta.label) }));
                    }
                }
                Err(e) => {
                    first_error.lock().unwrap().get_or_insert(e);
                    break; // this lane stops, like the Node worker whose await threw
                }
            }
        }
    };
    tokio::join!(lane(), lane(), lane(), lane(), lane(), lane(), lane(), lane(), lane(), lane());
    if let Some(e) = first_error.into_inner().unwrap() {
        return Err(e);
    }

    let Some(java_path) = find_java_in_dir(&dest_root) else {
        return Err(format!("Installed {} but javaw.exe was not found.", meta.label));
    };
    progress(json!({ "phase": "done", "component": component, "label": meta.label, "percent": 100, "done": total, "total": total, "javaPath": java_path, "message": format!("{} installed.", meta.label) }));
    log(format!("[X Client] Installed {} → {java_path}", meta.label));
    Ok(obj(vec![
        ("ok", json!(true)),
        ("alreadyInstalled", json!(false)),
        ("component", json!(component)),
        ("label", json!(meta.label)),
        ("major", json!(need)),
        ("javaPath", json!(java_path)),
        ("message", json!(format!("{} installed into X Client.", meta.label))),
    ]))
}

fn temurin_dir(app_data: &str) -> String {
    component_install_dir(app_data, TEMURIN_DIR)
}

pub fn find_temurin25(app_data: &str) -> Option<String> {
    if !(cfg!(windows) && cfg!(target_arch = "x86_64")) {
        return None;
    }
    find_java_in_dir(&temurin_dir(app_data))
}

fn rm_rf(p: &str) {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => {
            let _ = std::fs::remove_dir_all(p);
        }
        Ok(_) => {
            let _ = std::fs::remove_file(p);
        }
        Err(_) => {}
    }
}

/// `JSON.stringify({ release, checkedAt })`: an undefined release is left out.
fn marker_json(release: Option<&Value>) -> String {
    let mut m = serde_json::Map::new();
    if let Some(r) = release {
        m.insert("release".into(), r.clone());
    }
    m.insert("checkedAt".into(), json!(clock::now_ms()));
    js::stringify(&Value::Object(m), 0)
}

/// Install or update (at most weekly) Eclipse Temurin 25. Never fails: the result has
/// `javaPath` (or null) and a `message` when something went wrong.
pub async fn ensure_temurin25(app_data: &str, log: Log<'_>, progress: Progress<'_>) -> Value {
    if !(cfg!(windows) && cfg!(target_arch = "x86_64")) {
        return json!({ "javaPath": null });
    }
    let dir = temurin_dir(app_data);
    let marker_path = js::path_join(&dir, ".xclient-release.json");
    let installed = find_java_in_dir(&dir);
    let marker = std::fs::read(&marker_path).ok().and_then(|b| privacy::parse_utf8_json(&b));
    let marker_release = || marker.as_ref().and_then(|m| m.get("release")).cloned();
    if let (Some(path), Some(m)) = (&installed, marker.as_ref().filter(|m| js::truthy(Some(m)))) {
        let checked = js::to_number(Some(m.get("checkedAt").filter(|v| js::truthy(Some(v))).unwrap_or(&json!(0))));
        if clock::now_ms() - checked < TEMURIN_RECHECK_MS {
            return with_release(json!({ "javaPath": path }), marker_release());
        }
    }

    let asset = async {
        let list = http::get_json_following(&via(TEMURIN_API), &json_headers()).await?;
        let found = list.as_array().and_then(|l| {
            l.iter()
                .find(|a| {
                    let pkg = a.get("binary").and_then(|b| b.get("package"));
                    js::truthy(pkg.and_then(|p| p.get("link"))) && js::regex(r"\.zip$", true).is_match(&js::template(pkg.and_then(|p| p.get("name"))))
                })
                .cloned()
        });
        found.ok_or_else(|| "no Windows x64 JRE listed".to_string())
    };
    let asset = match asset.await {
        Ok(a) => a,
        Err(e) => {
            return match installed {
                Some(path) => with_release(json!({ "javaPath": path }), marker_release()),
                None => json!({ "javaPath": null, "message": format!("Temurin lookup failed: {e}") }),
            };
        }
    };

    let release = asset.get("release_name").cloned();
    if let Some(path) = &installed {
        // `marker?.release === release`: no marker and no release name match too.
        if marker_release() == release {
            let _ = std::fs::write(&marker_path, marker_json(release.as_ref()));
            return with_release(json!({ "javaPath": path }), release);
        }
    }

    let base = js::dirname(&dir);
    let zip_path = js::path_join(&base, &format!("{TEMURIN_DIR}.download.zip"));
    let stage = js::path_join(&base, &format!("{TEMURIN_DIR}.new"));
    let shown = js::template(release.as_ref());
    let pkg = asset["binary"]["package"].clone();
    let attempt = async {
        log(format!("[X Client] Downloading Java {shown} (Eclipse Temurin)…"));
        progress(json!({ "phase": "download", "label": "Java 25", "percent": 5, "message": format!("Updating Java to {shown}…") }));
        download_to_file(&js::to_string(&pkg["link"]), &zip_path).await?;
        let want = js::or_empty(pkg.get("checksum")).to_lowercase();
        let got = sha256_file(&zip_path)?;
        if want.is_empty() || got != want {
            return Err("checksum mismatch".to_string());
        }
        rm_rf(&stage);
        let zip = modpacks::Archive::open(&zip_path)?;
        modpacks::extract_all(&zip, &stage)?;
        if find_java_in_dir(&stage).is_none() {
            return Err("javaw.exe missing from the download".into());
        }
        std::fs::write(js::path_join(&stage, ".xclient-release.json"), marker_json(release.as_ref())).map_err(|e| e.to_string())?;
        rm_rf(&dir);
        std::fs::rename(&stage, &dir).map_err(|e| e.to_string())?;
        let java_path = find_java_in_dir(&dir);
        log(format!("[X Client] Installed Java {shown} → {}", js::template(java_path.as_ref().map(|p| json!(p)).as_ref())));
        progress(json!({ "phase": "done", "label": "Java 25", "percent": 100, "javaPath": java_path, "message": format!("Java {shown} installed.") }));
        Ok(java_path)
    };
    let result = match attempt.await {
        Ok(java_path) => with_release(json!({ "javaPath": java_path, "updated": true }), release),
        Err(e) => {
            rm_rf(&stage);
            let still = find_java_in_dir(&dir);
            let message = format!("Java update skipped: {e}");
            log(format!("[X Client] {message}"));
            progress(json!({ "phase": "done", "label": "Java 25", "percent": 100, "message": message }));
            json!({ "javaPath": still, "message": message })
        }
    };
    if !Path::new(&zip_path).is_dir() {
        let _ = std::fs::remove_file(&zip_path);
    }
    result
}

/// `{ ..., release }` with `release` dropped when it is undefined (as JSON does).
fn with_release(mut v: Value, release: Option<Value>) -> Value {
    if let Some(r) = release {
        v["release"] = r;
    }
    v
}

pub fn list_installed_runtimes(app_data: &str) -> Result<Vec<Value>, String> {
    let base = js::path_join(&runtime_root(app_data), platform_key());
    if !exists(&base) {
        return Ok(Vec::new());
    }
    let rd = std::fs::read_dir(&base).map_err(|e| js::fs_error_message(&e, "scandir", &base))?;
    let mut out = Vec::new();
    for ent in rd.filter_map(Result::ok) {
        let name = ent.file_name().to_string_lossy().into_owned();
        let Some(java_path) = find_java_in_dir(&js::path_join(&base, &name)) else { continue };
        let meta = COMPONENTS.iter().find(|c| c.component == name);
        out.push(json!({
            "component": name,
            "label": meta.map_or(name.as_str(), |m| m.label),
            "major": meta.map_or(0, |m| m.min),
            "javaPath": java_path,
        }));
    }
    Ok(out)
}

/// What Java `mc_version` needs and whether one is ready. `find_java` is the launcher's
/// system-wide search, used only when nothing closer is found.
pub fn get_java_requirement(
    app_data: &str,
    mc_version: Option<&Value>,
    program_files: &str,
    find_java: Option<&dyn Fn(i64) -> Value>,
) -> Result<Value, String> {
    let major = required_java_major(&js::or_empty(mc_version));
    let meta = component_for_major(major as f64);
    let local = find_java_in_dir(&component_install_dir(app_data, meta.component));
    let pf_jdk25 = if major >= 25 { find_jdk25_under(program_files) } else { None };
    let system = match (&pf_jdk25, &local, find_java) {
        (None, None, Some(f)) => Some(f(major)),
        _ => None,
    };
    let temurin = if major >= 25 { find_temurin25(app_data) } else { None };
    let java_path: Value = if let Some(t) = &temurin {
        json!(t)
    } else if let Some(p) = &pf_jdk25 {
        json!(p)
    } else if let Some(l) = &local {
        json!(l)
    } else {
        system.unwrap_or(Value::Null)
    };
    let ready = js::truthy(Some(&java_path));
    Ok(json!({
        "ready": ready,
        "needsDownload": !ready,
        "major": major,
        "component": meta.component,
        "label": meta.label,
        "javaPath": if ready { java_path } else { Value::Null },
        "localJava": local,
        "programFilesJdk25": pf_jdk25,
        "installed": list_installed_runtimes(app_data)?,
        "message": if ready {
            format!("Using {}", meta.label)
        } else {
            format!("{} is required for Minecraft {}. Download it into X Client?", meta.label, js::template(mc_version))
        },
    }))
}
