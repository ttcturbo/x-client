//! Port of launchGame.cjs, part 3: finding a Java install for the game (Mojang and X Client
//! runtimes, vendor folders, JAVA_HOME, PATH), guessing its version, the Fabric loader profile
//! for a Minecraft version (meta.fabricmc.net, falling back to a local one), and the official
//! Minecraft Launcher.
//!
//! Like Node, folders come from the environment (APPDATA, LOCALAPPDATA, PROGRAMFILES, …) at the
//! time of the call.

use crate::cape_sync::{exists, mkdir_p, via, write_file};
use crate::js;
use indexmap::IndexSet;
use serde_json::{Value, json};
use std::sync::LazyLock;
use std::time::Duration;

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

/// Node's `path.join(...)`: empty parts are skipped (so a missing APPDATA gives a relative path).
fn join_all(parts: &[&str]) -> String {
    let parts: Vec<&str> = parts.iter().copied().filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return ".".into();
    }
    js::normalize_path(&parts.join("\\"))
}

fn re(p: &str) -> regex::Regex {
    js::regex(p, true)
}

/// The Java major version a path suggests (Mojang runtime names, vendor folders), else 0.
pub fn guess_java_major_from_path(java_exe: &str) -> u32 {
    static RULES: LazyLock<Vec<(regex::Regex, u32)>> = LazyLock::new(|| {
        [("java-runtime-epsilon", 25), ("java-runtime-delta", 21), ("java-runtime-gamma", 17), ("java-runtime-beta", 17), ("java-runtime-alpha", 16), ("jre-legacy", 8)]
            .iter()
            .map(|(p, v)| (re(p), *v))
            .collect()
    });
    static NAMED: LazyLock<regex::Regex> = LazyLock::new(|| re(r"(?:jdk|jre|temurin|zulu|corretto|semeru|microsoft|openjdk)[-_ ]?(\d{1,2})(?:\D|$)"));
    static FOLDER: LazyLock<regex::Regex> = LazyLock::new(|| re(r"/(?:jdk-|jre-|java-)(\d{1,2})(?:\D|$)"));
    let s = java_exe.replace('\\', "/");
    if let Some((_, v)) = RULES.iter().find(|(r, _)| r.is_match(&s)) {
        return *v;
    }
    for r in [&*NAMED, &*FOLDER] {
        if let Some(c) = r.captures(&s) {
            return c[1].parse().unwrap_or(0);
        }
    }
    0
}

/// The guess, else what `java -version` says (8 s at most).
pub fn java_major_version(java_exe: &str) -> u32 {
    let guessed = guess_java_major_from_path(java_exe);
    if guessed > 0 {
        return guessed;
    }
    let o = crate::proc::run(java_exe, &["-version".to_string()], Duration::from_secs(8));
    let text = format!("{}{}", o.stderr, o.stdout);
    static LEGACY: LazyLock<regex::Regex> = LazyLock::new(|| re(r#"version\s+"1\.(\d+)"#));
    static MODERN: LazyLock<regex::Regex> = LazyLock::new(|| re(r#"version\s+"(\d+)"#));
    if let Some(c) = LEGACY.captures(&text) {
        return c[1].parse().unwrap_or(0);
    }
    if let Some(c) = MODERN.captures(&text) {
        return c[1].parse().unwrap_or(0);
    }
    0
}

/// Every java.exe / javaw.exe found: JAVA_HOME, then `bin` folders under the runtime and vendor
/// roots (8 levels deep), then PATH when nothing else turned up.
fn add_candidate(found: &mut Vec<String>, seen: &mut IndexSet<String>, p: &str) {
    if p.is_empty() {
        return;
    }
    let full = js::resolve(p);
    if seen.contains(&full.to_lowercase()) || !exists(&full) {
        return;
    }
    seen.insert(full.to_lowercase());
    found.push(full);
}

pub fn collect_java_candidates() -> Vec<String> {
    let mut found: Vec<String> = vec![];
    let mut seen: IndexSet<String> = IndexSet::new();
    let app_data = env("APPDATA").unwrap_or_default();
    let local = env("LOCALAPPDATA").unwrap_or_default();
    let pf = env("PROGRAMFILES").unwrap_or_else(|| r"C:\Program Files".into());
    let pf86 = env("PROGRAMFILES(X86)").unwrap_or_else(|| r"C:\Program Files (x86)".into());
    if let Some(home) = env("JAVA_HOME") {
        let bin = js::path_join(&home, "bin");
        add_candidate(&mut found, &mut seen, &js::path_join(&bin, "javaw.exe"));
        add_candidate(&mut found, &mut seen, &js::path_join(&bin, "java.exe"));
    }
    let j = |parts: &[&str]| join_all(parts);
    let roots = [
        j(&[&app_data, ".minecraft", "runtime"]),
        j(&[&app_data, ".xclient", "runtime"]),
        j(&[&local, "Packages", "Microsoft.4297127D64EC6_8wekyb3d8bbwe", "LocalCache", "Local", "runtime"]),
        j(&[&pf, "Eclipse Adoptium"]),
        j(&[&pf, "Microsoft"]),
        j(&[&pf, "Java"]),
        j(&[&pf, "Zulu"]),
        j(&[&pf, "Amazon Corretto"]),
        j(&[&pf, "BellSoft"]),
        j(&[&pf, "Semeru"]),
        j(&[&pf86, "Eclipse Adoptium"]),
        j(&[&pf86, "Java"]),
        j(&[&local, "Programs", "Eclipse Adoptium"]),
        j(&[&local, "Programs", "Microsoft"]),
    ];
    for root in roots {
        if !exists(&root) {
            continue;
        }
        let mut stack = vec![(root, 0)];
        while let Some((dir, depth)) = stack.pop() {
            if depth > 8 {
                continue;
            }
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for ent in entries.filter_map(|e| e.ok()) {
                let name = ent.file_name().to_string_lossy().into_owned();
                let full = js::path_join(&dir, &name);
                if ent.file_type().is_ok_and(|t| t.is_dir()) {
                    if name == "bin" {
                        add_candidate(&mut found, &mut seen, &js::path_join(&full, "javaw.exe"));
                        add_candidate(&mut found, &mut seen, &js::path_join(&full, "java.exe"));
                    } else {
                        stack.push((full, depth + 1));
                    }
                }
            }
        }
    }
    if found.is_empty() {
        for exe in ["javaw", "java"] {
            let o = crate::proc::run("where", &[exe.to_string()], Duration::from_secs(5));
            if o.ok {
                for line in o.stdout.split('\n') {
                    let l = js::trim(line.strip_suffix('\r').unwrap_or(line));
                    if !l.is_empty() {
                        add_candidate(&mut found, &mut seen, l);
                    }
                }
            }
        }
    }
    found
}

/// The best Java of at least `preferred_major`: javaw over java, X Client / Mojang runtimes and
/// known vendors first. `None` when nothing suitable is installed.
pub fn find_java(preferred_major: u32) -> Option<String> {
    static WRAP: LazyLock<regex::Regex> = LazyLock::new(|| re(r"javaw\.exe$"));
    static MANAGED: LazyLock<regex::Regex> = LazyLock::new(|| re(r"[\\/]\.xclient[\\/]runtime[\\/]|java-runtime-|jre-legacy"));
    static VENDOR: LazyLock<regex::Regex> = LazyLock::new(|| re(r"Eclipse Adoptium|Microsoft|jdk-2[15]|java-2[15]|temurin"));
    let mut scored: Vec<(String, f64)> = collect_java_candidates()
        .into_iter()
        .filter_map(|exe| {
            let major = java_major_version(&exe);
            let mut score = major as f64;
            if WRAP.is_match(&exe) {
                score += 0.5;
            }
            if major >= preferred_major {
                score += 100.0;
            }
            if MANAGED.is_match(&exe) {
                score += 20.0;
            }
            if VENDOR.is_match(&exe) {
                score += 5.0;
            }
            (major >= preferred_major).then_some((exe, score))
        })
        .collect();
    js::v8_sort(&mut scored, |a, b| b.1 - a.1);
    scored.into_iter().next().map(|(exe, _)| exe)
}

static FETCH: LazyLock<reqwest::Client> =
    LazyLock::new(|| reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::limited(20)).build().expect("http client"));

/// launchGame's `fetchJson`: GET with a 10 s limit; a non-2xx answer throws "Request failed".
async fn fetch_json(url: &str) -> Result<Value, String> {
    let res = FETCH
        .get(via(url))
        .header("User-Agent", "X-Client/1.0")
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|e| if e.is_timeout() { "This operation was aborted".to_string() } else { "fetch failed".to_string() })?;
    let status = res.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(format!("Request failed {status} for {url}"));
    }
    let bytes = res.bytes().await.map_err(|_| "fetch failed".to_string())?;
    let text = String::from_utf8_lossy(&bytes);
    let once = text.strip_prefix('\u{feff}').unwrap_or(&text);
    serde_json::from_str(once.strip_prefix('\u{feff}').unwrap_or(once)).map_err(|_| crate::auth::INVALID_JSON.to_string())
}

/// The newest `versions\fabric-loader-<x>-<mc>` with its json: `{ id, loaderVersion, mtime }`.
/// `Err` where Node throws (`versions` is a file).
pub fn find_local_fabric_profile(game_dir: &str, mc_version: &str) -> Result<Option<Value>, String> {
    let versions = js::path_join(game_dir, "versions");
    if !exists(&versions) {
        return Ok(None);
    }
    let prefix = "fabric-loader-";
    let suffix = format!("-{mc_version}");
    let mut list: Vec<(Value, f64)> = std::fs::read_dir(&versions)
        .map_err(|e| js::fs_error_message(&e, "scandir", &versions))?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with(prefix) && n.ends_with(&suffix))
        .filter_map(|name| {
            let json_path = js::path_join(&js::path_join(&versions, &name), &format!("{name}.json"));
            if !exists(&json_path) {
                return None;
            }
            let units: Vec<u16> = name.encode_utf16().collect();
            let (a, b) = (prefix.len(), units.len().saturating_sub(js::utf16_len(&suffix)));
            let mid = if b > a { String::from_utf16_lossy(&units[a..b]) } else { String::new() };
            let mtime = std::fs::metadata(&json_path).map(|m| js::mtime_ms(&m)).unwrap_or(0.0);
            Some((json!({ "id": name, "loaderVersion": mid, "mtime": mtime }), mtime))
        })
        .collect();
    js::v8_sort(&mut list, |a, b| b.1 - a.1);
    Ok(list.into_iter().next().map(|(v, _)| v))
}

fn from_cache(local: &Value) -> Value {
    json!({ "id": local["id"], "loaderVersion": local["loaderVersion"], "fromCache": true })
}

/// The Fabric loader profile for this Minecraft version (the newest stable loader), written to
/// `versions\` if missing; a local one when Fabric's site can't be reached. `{ id, loaderVersion }`.
pub async fn ensure_fabric_profile(game_dir: &str, mc_version: &str) -> Result<Value, String> {
    let local = find_local_fabric_profile(game_dir, mc_version)?;
    let enc = crate::modrinth_jar::encode_uri_component;
    let run = async {
        let loaders = fetch_json(&format!("https://meta.fabricmc.net/v2/versions/loader/{}", enc(mc_version))).await?;
        let list = match &loaders {
            Value::Array(a) if !a.is_empty() => a.clone(),
            _ => {
                if let Some(l) = &local {
                    return Ok(from_cache(l));
                }
                return Err(format!("No Fabric loader found for Minecraft {mc_version}"));
            }
        };
        let stable = list.iter().find(|l| js::truthy(l.get("loader").and_then(|x| x.get("stable")))).unwrap_or(&list[0]);
        let loader = match stable {
            Value::Null => return Err("Cannot read properties of null (reading 'loader')".into()),
            Value::Object(m) => m.get("loader").cloned(),
            _ => None,
        };
        let version = match &loader {
            None => return Err("Cannot read properties of undefined (reading 'version')".into()),
            Some(Value::Null) => return Err("Cannot read properties of null (reading 'version')".into()),
            Some(Value::Object(m)) => m.get("version").cloned(),
            Some(_) => None,
        };
        let id = format!("fabric-loader-{}-{mc_version}", js::template(version.as_ref()));
        let version_dir = js::path_join(&js::path_join(game_dir, "versions"), &id);
        let json_path = js::path_join(&version_dir, &format!("{id}.json"));
        if !exists(&json_path) {
            let lv = js::template(version.as_ref());
            let profile = fetch_json(&format!("https://meta.fabricmc.net/v2/versions/loader/{}/{}/profile/json", enc(mc_version), enc(&lv))).await?;
            mkdir_p(&version_dir)?;
            write_file(&json_path, js::stringify(&profile, 2).as_bytes())?;
        }
        let mut out = serde_json::Map::new();
        out.insert("id".into(), json!(id));
        if let Some(v) = version {
            out.insert("loaderVersion".into(), v);
        }
        Ok(Value::Object(out))
    };
    match run.await {
        Ok(v) => Ok(v),
        Err(e) => match &local {
            Some(l) => Ok(from_cache(l)),
            None => Err(e),
        },
    }
}

/// MinecraftLauncher.exe in its usual install places.
pub fn find_official_minecraft_launcher() -> Option<String> {
    let local = env("LOCALAPPDATA").unwrap_or_default();
    let pf = env("PROGRAMFILES").unwrap_or_default();
    let pf86 = env("PROGRAMFILES(X86)").unwrap_or_default();
    let j = |a: &str, rest: &[&str]| join_all(&[&[a], rest].concat());
    [
        j(&pf86, &["Minecraft Launcher", "MinecraftLauncher.exe"]),
        j(&pf, &["Minecraft Launcher", "MinecraftLauncher.exe"]),
        j(&local, &["Programs", "Minecraft Launcher", "MinecraftLauncher.exe"]),
    ]
    .into_iter()
    .find(|c| exists(c))
}
