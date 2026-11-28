//! Port of electron/modrinthJar.cjs: get a mod jar from Modrinth for a Minecraft version, kept
//! in a per-project cache (`<cache>/<slug>/`) so it still works offline.

use crate::http::{self, NetError};
use crate::js;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

const UA: &str = "X-Client/1.0 (mod injector)";

fn api_base() -> String {
    std::env::var("XCLIENT_MODRINTH_API").unwrap_or_else(|_| "https://api.modrinth.com".into())
}

#[derive(Debug, Clone, PartialEq)]
pub struct JarResult {
    pub ok: bool,
    pub project_slug: String,
    pub jar_path: Option<PathBuf>,
    pub version: Option<String>,
    pub game_version: Option<String>,
    pub from_cache: bool,
    pub message: Option<String>,
}

fn project_cache_dir(cache_dir: &Path, slug: &str) -> PathBuf {
    // path.join spells every separator the platform way; match it so paths compare equal.
    cache_dir.join(slug.to_lowercase().replace('/', std::path::MAIN_SEPARATOR_STR))
}

/// Newest jar (>= 1000 bytes) previously downloaded for this project.
pub fn find_cached_jar(cache_dir: &Path, slug: &str) -> Option<PathBuf> {
    let dir = project_cache_dir(cache_dir, slug);
    let mut jars: Vec<(PathBuf, std::time::SystemTime)> = fs::read_dir(&dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().to_lowercase().ends_with(".jar"))
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            let modified = meta.modified().ok()?;
            (meta.len() >= 1000).then(|| (e.path(), modified))
        })
        .collect();
    // Stable sort: equal times keep directory order, like Array.prototype.sort.
    jars.sort_by(|a, b| b.1.cmp(&a.1));
    jars.into_iter().next().map(|(p, _)| p)
}

fn cached_result(jar: PathBuf, slug: &str, game: Option<&str>) -> JarResult {
    JarResult {
        ok: true,
        project_slug: slug.to_string(),
        version: jar.file_name().map(|n| n.to_string_lossy().into_owned()),
        jar_path: Some(jar),
        game_version: game.map(str::to_string),
        from_cache: true,
        message: None,
    }
}

/// `encodeURIComponent`
pub fn encode_uri_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `URLSearchParams.toString()` for one value.
fn form_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"*-._".contains(&b) {
            out.push(b as char);
        } else if b == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// Returns `Err` only for Cancel; every other failure is an `ok: false` result.
pub async fn resolve_modrinth_jar(slug: &str, game_versions: &[String], loaders: &[String], cache_dir: &Path) -> Result<JarResult, NetError> {
    let dir = project_cache_dir(cache_dir, slug);
    let _ = fs::create_dir_all(&dir);
    let ua = vec![("User-Agent".to_string(), UA.to_string())];
    let loaders_json = js::stringify_strings(loaders);

    for game in game_versions {
        let url = format!(
            "{}/v2/project/{}/version?loaders={}&game_versions={}&limit=20",
            api_base(),
            encode_uri_component(slug),
            form_encode(&loaders_json),
            form_encode(&js::stringify_strings(std::slice::from_ref(game))),
        );
        let versions = match http::request_json(&url, &ua, http::JSON_TIMEOUT).await {
            Ok(v) => v,
            Err(NetError::Cancelled) => return Err(NetError::Cancelled),
            Err(_) => continue,
        };
        let Some(versions) = versions.as_array().filter(|v| !v.is_empty()) else { continue };
        // Newest stable release first; a beta only when there is no release for this version.
        let ver = versions
            .iter()
            .find(|v| v.get("version_type").and_then(Value::as_str) == Some("release"))
            .unwrap_or(&versions[0]);
        let files = ver.get("files").and_then(Value::as_array).cloned().unwrap_or_default();
        let Some(file) = files.iter().find(|f| truthy(f.get("primary"))).or(files.first()) else { continue };
        if !truthy(file.get("url")) {
            continue;
        }
        let file_url = js::to_string(&file["url"]);
        let version_number = ver.get("version_number").filter(|v| truthy(Some(v))).map(js::to_string);
        let file_name = match file.get("filename").filter(|v| truthy(Some(v))) {
            Some(name) => js::to_string(name),
            // Template-string formatting: a missing field prints "undefined", null prints "null".
            None => format!("{slug}-{}.jar", ver.get("version_number").map_or("undefined".into(), js::to_string)),
        };
        let dest = dir.join(js::win32_basename(&file_name));
        let usable = fs::metadata(&dest).is_ok_and(|m| m.len() >= 1000);
        if !usable {
            match http::download_file(&file_url, &dest, &ua, http::DOWNLOAD_IDLE).await {
                Ok(_) => {}
                Err(NetError::Cancelled) => return Err(NetError::Cancelled),
                Err(_) => {
                    if let Some(cached) = find_cached_jar(cache_dir, slug) {
                        return Ok(cached_result(cached, slug, Some(game)));
                    }
                    continue;
                }
            }
        }
        return Ok(JarResult {
            ok: true,
            project_slug: slug.to_string(),
            version: Some(version_number.unwrap_or_else(|| dest.file_name().unwrap().to_string_lossy().into_owned())),
            jar_path: Some(dest),
            game_version: Some(game.clone()),
            from_cache: false,
            message: None,
        });
    }

    // Modrinth unreachable or no build listed: use the last jar we downloaded, if any.
    if let Some(cached) = find_cached_jar(cache_dir, slug) {
        return Ok(cached_result(cached, slug, game_versions.first().map(String::as_str)));
    }
    Ok(JarResult {
        ok: false,
        project_slug: slug.to_string(),
        jar_path: None,
        version: None,
        game_version: None,
        from_cache: false,
        message: Some(format!(
            "No {slug} build found for Minecraft {}.",
            game_versions.first().filter(|g| !g.is_empty()).map_or("?", String::as_str)
        )),
    })
}
