//! Port of electron/modDownload.cjs: download Modrinth mods (with their required dependencies)
//! into library-files, place them in a mods folder, and look up missing mods by Fabric mod id.
//!
//! Results are the same JSON objects the Electron renderer gets. Resolved versions and project
//! titles are cached for the life of the process, like the Node module's Maps.

use crate::http::{self, NetError};
use crate::{js, mod_ops, mod_sanitize, modrinth_jar};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

const UA: &str = "X-Client/1.0 (mod downloader)";

fn api() -> String {
    format!("{}/v2", std::env::var("XCLIENT_MODRINTH_API").unwrap_or_else(|_| "https://api.modrinth.com".into()))
}

static VERSION_CACHE: LazyLock<Mutex<HashMap<String, Value>>> = LazyLock::new(Default::default);
static TITLE_CACHE: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);

/// Errors that end a call early, as the Node code throws them.
#[derive(Debug, Clone)]
pub enum DlError {
    Cancelled,
    Offline,
    /// Anything else thrown (a failed download, a file that can't be written), with its message.
    Other(String),
}

impl DlError {
    pub fn message(&self) -> String {
        match self {
            DlError::Cancelled => "Launch cancelled".into(),
            DlError::Offline => "Modrinth is not responding".into(),
            DlError::Other(m) => m.clone(),
        }
    }
}

impl From<NetError> for DlError {
    fn from(e: NetError) -> Self {
        match e {
            NetError::Cancelled => DlError::Cancelled,
            NetError::Offline => DlError::Offline,
            other => DlError::Other(other.to_string()),
        }
    }
}

fn ua() -> Vec<(String, String)> {
    vec![("User-Agent".into(), UA.into())]
}

async fn get(url: &str) -> Result<Value, DlError> {
    Ok(http::request_json(url, &ua(), http::JSON_TIMEOUT).await?)
}

pub fn library_files_dir(app_data: &str) -> Result<String, DlError> {
    let dir = js::path_join(app_data, r".xclient\library-files");
    std::fs::create_dir_all(&dir).map_err(|e| DlError::Other(js::fs_error_message(&e, "mkdir", &dir)))?;
    Ok(dir)
}

pub fn project_id_from_library_id(id: &str) -> String {
    if let Some(rest) = id.strip_prefix("mrrp-") {
        return rest.into();
    }
    id.strip_prefix("mr-").unwrap_or("").into()
}

/// `{ mcVersion, loader = 'fabric', kind = 'mod' }` as passed around the Node code.
#[derive(Clone, Default)]
pub struct Target {
    pub mc_version: Option<Value>,
    pub loader: Option<Value>,
    pub kind: Option<Value>,
}

impl Target {
    pub fn from_opts(o: &Value) -> Self {
        Target { mc_version: o.get("mcVersion").cloned(), loader: o.get("loader").cloned(), kind: o.get("kind").cloned() }
    }
    /// The destructuring default: only a missing loader becomes "fabric".
    fn loader(&self) -> Value {
        self.loader.clone().unwrap_or_else(|| json!("fabric"))
    }
    fn is_pack(&self) -> bool {
        self.kind.as_ref().unwrap_or(&json!("mod")) == "resourcepack"
    }
    fn mc(&self) -> String {
        js::or_empty(self.mc_version.as_ref())
    }
    fn cache_key(&self, id: &str) -> String {
        let or = |v: &Option<Value>, d: &str| if js::truthy(v.as_ref()) { js::to_string(v.as_ref().unwrap()) } else { d.into() };
        format!("{id}|{}|{}|{}", or(&self.mc_version, ""), or(&self.loader, "fabric"), or(&self.kind, "mod"))
    }
}

/// Required dependency project ids, resolving rows that only name a version.
async fn required_dep_project_ids(version: &Value) -> Result<Vec<String>, DlError> {
    let mut out: Vec<String> = Vec::new();
    for d in version.get("dependencies").and_then(Value::as_array).cloned().unwrap_or_default() {
        if !js::truthy(Some(&d)) || d.get("dependency_type").and_then(Value::as_str) != Some("required") {
            continue;
        }
        let mut project_id = js::or_empty(d.get("project_id"));
        if project_id.is_empty() && js::truthy(d.get("version_id")) {
            let url = format!("{}/version/{}", api(), modrinth_jar::encode_uri_component(&js::to_string(&d["version_id"])));
            project_id = match get(&url).await {
                Ok(ver) => js::or_empty(ver.get("project_id")),
                Err(e @ (DlError::Cancelled | DlError::Offline)) => return Err(e),
                Err(_) => String::new(),
            };
        }
        if project_id.is_empty() || out.contains(&project_id) {
            continue;
        }
        out.push(project_id);
    }
    Ok(out)
}

pub async fn get_project_title(project_id: &str) -> Result<String, DlError> {
    if let Some(t) = TITLE_CACHE.lock().unwrap().get(project_id) {
        return Ok(t.clone());
    }
    let url = format!("{}/project/{}", api(), modrinth_jar::encode_uri_component(project_id));
    let title = match get(&url).await {
        Ok(meta) => {
            let t = js::or_empty(meta.get("title"));
            if t.is_empty() { project_id.to_string() } else { t }
        }
        Err(e @ (DlError::Cancelled | DlError::Offline)) => return Err(e),
        Err(_) => project_id.to_string(),
    };
    TITLE_CACHE.lock().unwrap().insert(project_id.into(), title.clone());
    Ok(title)
}

/// The best matching Modrinth version for the exact Minecraft version (no download).
pub async fn resolve_modrinth_version(project_id: &str, t: &Target) -> Result<Value, DlError> {
    let id = js::trim(project_id).to_string();
    if id.is_empty() {
        return Ok(json!({ "ok": false, "message": "Missing Modrinth project id" }));
    }
    if http::is_modrinth_offline() {
        return Ok(json!({ "ok": false, "offline": true, "message": "Modrinth is not responding", "projectId": id }));
    }
    let key = t.cache_key(&id);
    if let Some(hit) = VERSION_CACHE.lock().unwrap().get(&key) {
        return Ok(hit.clone());
    }
    let loader = t.loader();
    let loaders: Vec<Value> = if t.is_pack() {
        vec![json!("minecraft")]
    } else {
        let mut l: Vec<Value> = Vec::new();
        for v in [loader.clone(), json!("fabric"), json!("quilt")] {
            if js::truthy(Some(&v)) && !l.contains(&v) {
                l.push(v);
            }
        }
        l
    };

    let mut last_error = "No matching version found".to_string();
    let mc = js::trim(&t.mc()).to_string();
    // Exact version only: a 1.21 build is not a 1.21.4 build.
    let games: Vec<String> = if mc.is_empty() { Vec::new() } else { vec![mc] };
    for game in games {
        let url = format!(
            "{}/project/{}/version?loaders={}&game_versions={}&limit=10",
            api(),
            modrinth_jar::encode_uri_component(&id),
            modrinth_jar::form_encode(&js::stringify(&Value::Array(loaders.clone()), 0)),
            modrinth_jar::form_encode(&js::stringify_strings(std::slice::from_ref(&game))),
        );
        let versions = match get(&url).await {
            Ok(v) => v,
            Err(DlError::Cancelled) => return Err(DlError::Cancelled),
            Err(DlError::Offline) => {
                return Ok(json!({ "ok": false, "offline": true, "message": "Modrinth is not responding", "projectId": id }));
            }
            Err(DlError::Other(m)) => {
                last_error = m;
                continue;
            }
        };
        let Some(versions) = versions.as_array().filter(|v| !v.is_empty()) else { continue };
        let preferred = versions
            .iter()
            .find(|v| v.get("loaders").and_then(Value::as_array).is_some_and(|l| l.contains(&loader)))
            .unwrap_or(&versions[0]);
        let files = preferred.get("files").and_then(Value::as_array).cloned().unwrap_or_default();
        let Some(file) = files.iter().find(|f| js::truthy(f.get("primary"))).or(files.first()).cloned() else { continue };
        if !js::truthy(file.get("url")) {
            continue;
        }
        let required = match required_dep_project_ids(preferred).await {
            Ok(r) => r,
            Err(DlError::Offline) => {
                return Ok(json!({ "ok": false, "offline": true, "message": "Modrinth is not responding", "projectId": id }));
            }
            Err(e) => return Err(e),
        };
        let file_name = if js::truthy(file.get("filename")) {
            js::to_string(&file["filename"])
        } else {
            format!("{id}-{}.jar", js::template(preferred.get("version_number")))
        };
        let mut r = Map::new();
        r.insert("ok".into(), json!(true));
        r.insert("projectId".into(), json!(id));
        r.insert("version".into(), preferred.clone());
        r.insert("file".into(), file);
        r.insert("fileName".into(), json!(file_name));
        if let Some(v) = preferred.get("version_number") {
            r.insert("versionNumber".into(), v.clone());
        }
        r.insert("gameVersion".into(), json!(game));
        r.insert("requiredDeps".into(), json!(required));
        let result = Value::Object(r);
        VERSION_CACHE.lock().unwrap().insert(key, result.clone());
        return Ok(result);
    }
    Ok(json!({ "ok": false, "message": last_error, "projectId": id }))
}

fn size_of(p: &str) -> Option<u64> {
    std::fs::metadata(p).ok().map(|m| m.len())
}

fn exists(p: &str) -> bool {
    Path::new(p).exists()
}

/// Download the best matching version into library-files.
pub async fn download_modrinth_project(app_data: &str, project_id: &str, t: &Target) -> Result<Value, DlError> {
    let resolved = resolve_modrinth_version(project_id, t).await?;
    if !js::truthy(resolved.get("ok")) {
        return Ok(resolved);
    }
    let file_name = js::to_string(&resolved["fileName"]);
    let dest = js::path_join(&library_files_dir(app_data)?, &file_name);
    if size_of(&dest).is_none_or(|s| s < 64) {
        let url = js::to_string(&resolved["file"]["url"]);
        match http::download_file(&url, Path::new(&dest), &ua(), http::DOWNLOAD_IDLE).await {
            Ok(_) => {}
            Err(e @ (NetError::Cancelled | NetError::Offline)) => {
                return Ok(json!({ "ok": false, "offline": true, "message": e.to_string(), "projectId": project_id }));
            }
            Err(e) => return Err(e.into()),
        }
    }
    let pid = js::to_string(&resolved["projectId"]);
    let title = match get_project_title(&pid).await {
        Ok(t) => t,
        Err(DlError::Offline) => pid.clone(),
        Err(e) => return Err(e),
    };
    let mut r = Map::new();
    r.insert("ok".into(), json!(true));
    r.insert("filePath".into(), json!(dest));
    r.insert("fileName".into(), json!(file_name));
    if let Some(v) = resolved.get("versionNumber") {
        r.insert("versionNumber".into(), v.clone());
    }
    r.insert("gameVersion".into(), resolved["gameVersion"].clone());
    r.insert("projectId".into(), json!(pid));
    r.insert("title".into(), json!(title));
    r.insert("requiredDeps".into(), resolved["requiredDeps"].clone());
    Ok(Value::Object(r))
}

fn or_str(a: Option<&Value>, b: &str) -> String {
    if js::truthy(a) { js::to_string(a.unwrap()) } else { b.into() }
}

/// A mod and all its required Modrinth dependencies (recursive). `seen` is shared across calls
/// so a tree is walked once.
pub async fn download_modrinth_with_deps(
    app_data: &str,
    project_id: &str,
    t: &Target,
    seen: &mut Vec<String>,
    depth: u32,
    log: &mut dyn FnMut(String),
) -> Result<Value, DlError> {
    let id = js::trim(project_id).to_string();
    if id.is_empty() {
        return Ok(json!({ "ok": false, "message": "Missing Modrinth project id", "files": [] }));
    }
    if http::is_modrinth_offline() {
        return Ok(json!({ "ok": false, "offline": true, "message": "Modrinth is not responding", "files": [] }));
    }
    if seen.contains(&id) {
        return Ok(json!({ "ok": true, "files": [], "skipped": true }));
    }
    if depth > 12 {
        return Ok(json!({ "ok": false, "message": format!("Dependency depth exceeded for {id}"), "files": [] }));
    }
    seen.push(id.clone());

    let root = Box::pin(download_modrinth_project(app_data, &id, t)).await?;
    if !js::truthy(root.get("ok")) {
        let offline = js::truthy(root.get("offline"));
        let message = root.get("message").cloned().unwrap_or(Value::Null);
        if !offline {
            log(format!("[X Client] Could not download {id}: {}", js::template(root.get("message"))));
        }
        let missing = if depth > 0 { json!([{ "projectId": id, "title": id, "message": message }]) } else { json!([]) };
        let mut r = json!({ "ok": false, "offline": offline, "files": [], "missingDeps": missing });
        if let Some(m) = root.get("message") {
            r["message"] = m.clone();
        }
        return Ok(r);
    }
    let root_title = or_str(root.get("title"), &id);
    let mut file = Map::new();
    file.insert("projectId".into(), root["projectId"].clone());
    file.insert("title".into(), json!(or_str(root.get("title"), &js::to_string(&root["projectId"]))));
    file.insert("filePath".into(), root["filePath"].clone());
    file.insert("fileName".into(), root["fileName"].clone());
    if let Some(v) = root.get("versionNumber") {
        file.insert("versionNumber".into(), v.clone());
    }
    file.insert("isDependency".into(), json!(depth > 0));
    let mut files = vec![Value::Object(file)];
    let mut missing: Vec<Value> = Vec::new();

    let deps: Vec<String> = root["requiredDeps"].as_array().map(|a| a.iter().map(js::to_string).collect()).unwrap_or_default();
    for dep in deps {
        if seen.contains(&dep) {
            continue;
        }
        let dep_title = match get_project_title(&dep).await {
            Ok(t) => t,
            Err(DlError::Offline) => {
                return Ok(json!({ "ok": false, "offline": true, "message": "Modrinth is not responding", "files": files, "missingDeps": missing }));
            }
            Err(e) => return Err(e),
        };
        log(format!("[X Client] Dependency · {dep_title} (required by {root_title})"));
        let sub = Target { kind: Some(json!("mod")), ..t.clone() };
        let nested = Box::pin(download_modrinth_with_deps(app_data, &dep, &sub, seen, depth + 1, log)).await?;
        let nested_ok = js::truthy(nested.get("ok"));
        if nested_ok && nested.get("files").is_some_and(Value::is_array) {
            files.extend(nested["files"].as_array().unwrap().iter().cloned());
            if let Some(m) = nested.get("missingDeps").and_then(Value::as_array) {
                missing.extend(m.iter().cloned());
            }
        } else if js::truthy(nested.get("offline")) {
            let mut r = json!({ "ok": false, "offline": true, "files": files, "missingDeps": missing });
            if let Some(m) = nested.get("message") {
                r["message"] = m.clone();
            }
            return Ok(r);
        } else if !nested_ok {
            let msg = or_str(nested.get("message"), "download failed");
            log(format!("[X Client] Missing dependency {dep_title}: {msg}"));
            missing.push(json!({ "projectId": dep, "title": dep_title, "message": msg, "requiredBy": root_title }));
        }
    }

    let mut r = Map::new();
    r.insert("ok".into(), json!(true));
    r.insert("partial".into(), json!(!missing.is_empty()));
    for k in ["filePath", "fileName", "versionNumber", "gameVersion", "projectId", "title"] {
        if let Some(v) = root.get(k) {
            r.insert(k.into(), v.clone());
        }
    }
    r.insert("files".into(), json!(files));
    r.insert("requiredDeps".into(), root["requiredDeps"].clone());
    if !missing.is_empty() {
        r.insert("message".into(), json!(format!("Downloaded {root_title}, but {} required mod(s) failed", missing.len())));
    }
    r.insert("missingDeps".into(), json!(missing));
    Ok(Value::Object(r))
}

pub fn jar_present_in_mods(mods_dir: &str, file_name: &str) -> bool {
    if mods_dir.is_empty() || file_name.is_empty() || !exists(mods_dir) {
        return false;
    }
    let dest = js::path_join(mods_dir, file_name);
    if exists(&dest) && size_of(&dest).unwrap_or(0) > 64 {
        return true;
    }
    let disabled = format!("{dest}.disabled");
    exists(&disabled) && size_of(&disabled).unwrap_or(0) > 64
}

fn same_path(a: &str, b: &str) -> bool {
    js::resolve(a).to_lowercase() == js::resolve(b).to_lowercase()
}

fn copy(src: &str, dest: &str) -> Result<(), DlError> {
    std::fs::copy(src, dest).map(|_| ()).map_err(|e| DlError::Other(js::fs_error_message(&e, "copyfile", src)))
}

/// Download and place the required dependencies of `project_ids` (root mods are synced
/// elsewhere). Never resurrects a dependency the player disabled or removed.
pub async fn ensure_required_dependencies(
    app_data: &str,
    project_ids: &[Value],
    t: &Target,
    mods_dir: &str,
    seen: &mut Vec<String>,
    skip: &dyn Fn(&Value) -> bool,
    log: &mut dyn FnMut(String),
) -> Result<Value, DlError> {
    std::fs::create_dir_all(mods_dir).map_err(|e| DlError::Other(js::fs_error_message(&e, "mkdir", mods_dir)))?;
    let mut installed: Vec<Value> = Vec::new();
    let mut downloaded = 0;
    let mc = t.mc();
    let dep_target = Target { kind: Some(json!("mod")), ..t.clone() };

    for raw in project_ids {
        let project_id = js::trim(&js::or_empty(Some(raw))).to_string();
        if project_id.is_empty() || seen.contains(&project_id) {
            continue;
        }
        if http::is_modrinth_offline() {
            break;
        }
        let tree = match download_modrinth_with_deps(app_data, &project_id, &dep_target, seen, 0, log).await {
            Ok(tree) => tree,
            Err(DlError::Cancelled) => return Err(DlError::Cancelled),
            Err(DlError::Offline) => break,
            Err(_) if http::is_modrinth_offline() => break,
            Err(DlError::Other(m)) => {
                log(format!("[X Client] Dependency check skipped for {project_id}: {m}"));
                continue;
            }
        };
        if !js::truthy(tree.get("ok")) {
            if js::truthy(tree.get("offline")) {
                break;
            }
            continue;
        }
        for file in tree["files"].as_array().cloned().unwrap_or_default() {
            if !js::truthy(file.get("isDependency")) {
                continue;
            }
            let src = js::or_empty(file.get("filePath"));
            if src.is_empty() || !exists(&src) {
                continue;
            }
            let name = js::to_string(&file["fileName"]);
            if skip(&file) {
                log(format!("[X Client] Left dependency off (you turned it off) · {name}"));
                continue;
            }
            let dest = js::path_join(mods_dir, &name);
            let disabled = format!("{dest}.disabled");
            if exists(&disabled) && !exists(&dest) {
                log(format!("[X Client] Left dependency disabled · {name}"));
                continue;
            }
            // Only the keys the file has (undefined ones vanish in Node).
            let hints: Map<String, Value> =
                ["fileName", "projectId", "title"].iter().filter_map(|k| file.get(*k).map(|v| (k.to_string(), v.clone()))).collect();
            let hints = Value::Object(hints);
            if mod_ops::is_blocked(Path::new(&js::dirname(mods_dir)), &hints) {
                log(format!("[X Client] Skipped blocked dependency · {name}"));
                continue;
            }
            let existed = exists(&dest) && size_of(&dest).unwrap_or(0) > 64;
            let dest_wrong = existed && mod_sanitize::jar_wrong_for_mc_version(&dest, &mc, &name);
            let same = same_path(&src, &dest);
            if !same && !existed {
                copy(&src, &dest)?;
            } else if !same && existed {
                if let (Some(a), Some(b)) = (size_of(&src), size_of(&dest)) {
                    if dest_wrong || a != b {
                        let _ = std::fs::copy(&src, &dest);
                    }
                }
            } else if same && dest_wrong {
                let _ = std::fs::copy(&src, &dest);
            }
            if !existed || dest_wrong {
                downloaded += 1;
                log(format!("[X Client] Installed dependency · {name}"));
            }
            installed.push(file);
        }
    }
    Ok(json!({ "ok": true, "installed": installed, "downloaded": downloaded }))
}

/// Copy downloaded jars into a mods folder (skipping a copy onto itself or an identical jar).
/// `revive` re-enables a `.disabled` copy, for mods the player asked to install.
pub fn place_files_in_mods_dir(mods_dir: &str, files: &[Value], revive: bool, log: &mut dyn FnMut(String)) -> Result<u32, DlError> {
    std::fs::create_dir_all(mods_dir).map_err(|e| DlError::Other(js::fs_error_message(&e, "mkdir", mods_dir)))?;
    let mut placed = 0;
    for file in files {
        let (src, name) = (js::or_empty(file.get("filePath")), js::or_empty(file.get("fileName")));
        if src.is_empty() || name.is_empty() || !exists(&src) {
            continue;
        }
        let dest = js::path_join(mods_dir, &name);
        let disabled = format!("{dest}.disabled");
        if exists(&disabled) && !exists(&dest) {
            if !revive {
                continue;
            }
            if std::fs::rename(&disabled, &dest).is_ok() {
                placed += 1;
                log(format!("[X Client] Re-enabled · {name}"));
            }
        }
        if !same_path(&src, &dest) {
            let dest_exists = exists(&dest) && size_of(&dest).unwrap_or(0) > 64;
            let differs = || -> Option<bool> { Some(size_of(&src)? != size_of(&dest)?) };
            let need = if dest_exists { differs() } else { Some(true) };
            if need == Some(true) && std::fs::copy(&src, &dest).is_ok() {
                placed += 1;
            }
        }
    }
    Ok(placed)
}

/// After installing `file_name`, switch off older copies of the same mod id.
fn retire_older_copies(mods_dir: &str, file_name: &str, log: &mut dyn FnMut(String)) -> Result<u32, DlError> {
    let fresh = js::path_join(mods_dir, file_name);
    if !exists(&fresh) {
        return Ok(0);
    }
    let info = mod_sanitize::read_fabric_mod(&fresh);
    if !js::truthy(info.get("id")) {
        return Ok(0);
    }
    let score = mod_sanitize::version_score(&js::or_empty(info.get("version")));
    let names = std::fs::read_dir(mods_dir)
        .map_err(|e| DlError::Other(js::fs_error_message(&e, "scandir", mods_dir)))?
        .filter_map(Result::ok)
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect::<Vec<_>>();
    static JAR: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.jar$", true));
    let mut retired = 0;
    for name in names {
        if !JAR.is_match(&name) || name.to_lowercase() == file_name.to_lowercase() {
            continue;
        }
        let other = mod_sanitize::read_fabric_mod(&js::path_join(mods_dir, &name));
        if other.get("id") != info.get("id") || mod_sanitize::version_score(&js::or_empty(other.get("version"))) >= score {
            continue;
        }
        let from = js::path_join(mods_dir, &name);
        if std::fs::rename(&from, format!("{from}.disabled")).is_ok() {
            retired += 1;
            log(format!("[X Client] Mod disabled · {name} · replaced by {file_name}"));
        } else {
            log(format!("[X Client] Could not disable {name} (file in use)"));
        }
    }
    Ok(retired)
}

static MOD_PREFIX: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^mod[_-]", true));

fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect()
}

/// A Fabric/Quilt mod id or Modrinth slug → a Modrinth project.
pub async fn resolve_project_by_mod_id(mod_id: &str) -> Result<Value, DlError> {
    let raw = js::trim(mod_id).to_string();
    if raw.is_empty() {
        return Ok(json!({ "ok": false, "message": "Missing mod id" }));
    }
    if http::is_modrinth_offline() {
        return Ok(json!({ "ok": false, "offline": true, "message": "Modrinth is not responding" }));
    }
    let mut candidates: Vec<String> = Vec::new();
    for c in [raw.clone(), MOD_PREFIX.replace(&raw, "").into_owned(), raw.to_lowercase()] {
        if !c.is_empty() && !candidates.contains(&c) {
            candidates.push(c);
        }
    }
    for slug in &candidates {
        let url = format!("{}/project/{}", api(), modrinth_jar::encode_uri_component(slug));
        match get(&url).await {
            Ok(meta) if js::truthy(meta.get("id")) => {
                return Ok(json!({
                    "ok": true,
                    "projectId": meta["id"],
                    "title": if js::truthy(meta.get("title")) { meta["title"].clone() } else { json!(slug) },
                    "slug": if js::truthy(meta.get("slug")) { meta["slug"].clone() } else { json!(slug) },
                }));
            }
            Ok(_) => {}
            Err(DlError::Cancelled) => return Err(DlError::Cancelled),
            Err(DlError::Offline) => return Ok(json!({ "ok": false, "offline": true, "message": "Modrinth is not responding" })),
            Err(_) => {}
        }
    }

    let url = format!(
        "{}/search?query={}&limit=8&facets={}",
        api(),
        modrinth_jar::form_encode(&raw),
        modrinth_jar::form_encode(r#"[["project_type:mod"]]"#),
    );
    let search = match get(&url).await {
        Ok(s) => s,
        Err(DlError::Cancelled) => return Err(DlError::Cancelled),
        Err(DlError::Offline) => return Ok(json!({ "ok": false, "offline": true, "message": "Modrinth is not responding" })),
        Err(DlError::Other(m)) => return Ok(json!({ "ok": false, "message": m })),
    };
    let hits = search.get("hits").and_then(Value::as_array).cloned().unwrap_or_default();
    // Only a hit that is clearly this mod: substring matches installed the wrong project for
    // short ids like "api".
    let want = norm(&MOD_PREFIX.replace(&raw, ""));
    let slug_of = |h: &Value| js::or_empty(h.get("slug"));
    let hit = hits
        .iter()
        .find(|h| slug_of(h).to_lowercase() == raw.to_lowercase())
        .or_else(|| hits.iter().find(|h| !want.is_empty() && (norm(&slug_of(h)) == want || norm(&js::or_empty(h.get("title"))) == want)));
    if let Some(h) = hit {
        if js::truthy(h.get("project_id")) || js::truthy(h.get("slug")) {
            let pick = |keys: &[&str], last: &str| keys.iter().find_map(|k| h.get(*k).filter(|v| js::truthy(Some(v))).cloned()).unwrap_or(json!(last));
            return Ok(json!({
                "ok": true,
                "projectId": pick(&["project_id", "slug"], ""),
                "title": pick(&["title", "slug"], &raw),
                "slug": pick(&["slug"], &raw),
            }));
        }
    }
    Ok(json!({ "ok": false, "message": format!("No Modrinth project found for {raw}") }))
}

/// Look up missing mods by mod id / slug, download them with their dependencies and place
/// them in `mods_dir` (re-enabling disabled copies and disabling older ones).
pub async fn install_missing_mods_by_ids(app_data: &str, fixes: &[Value], t: &Target, mods_dir: Option<&str>, log: &mut dyn FnMut(String)) -> Result<Value, DlError> {
    let mut installed: Vec<Value> = Vec::new();
    let mut failed: Vec<Value> = Vec::new();
    let mut files: Vec<Value> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let dep_target = Target { kind: Some(json!("mod")), ..t.clone() };

    for fix in fixes {
        let mod_id = if js::truthy(fix.get("modId")) { js::to_string(&fix["modId"]) } else { js::or_empty(fix.get("slug")) };
        let mod_id = js::trim(&mod_id).to_string();
        if mod_id.is_empty() {
            continue;
        }
        log(format!("[X Client] Looking up missing mod · {mod_id}"));
        let resolved = resolve_project_by_mod_id(&mod_id).await?;
        if !js::truthy(resolved.get("ok")) {
            let msg = or_str(resolved.get("message"), "not found");
            failed.push(json!({ "modId": mod_id, "message": msg }));
            log(format!("[X Client] Could not find {mod_id}: {}", js::template(resolved.get("message"))));
            continue;
        }
        let pid = js::to_string(&resolved["projectId"]);
        let tree = download_modrinth_with_deps(app_data, &pid, &dep_target, &mut seen, 0, log).await?;
        let tree_files: Vec<Value> = tree.get("files").and_then(Value::as_array).cloned().unwrap_or_default();
        if !js::truthy(tree.get("ok")) && tree_files.is_empty() {
            let mut f = json!({ "modId": mod_id, "message": or_str(tree.get("message"), "download failed") });
            if let Some(title) = resolved.get("title") {
                f["title"] = title.clone();
            }
            failed.push(f);
            continue;
        }
        if let Some(dir) = mods_dir.filter(|d| !d.is_empty()) {
            place_files_in_mods_dir(dir, &tree_files, true, log)?;
            for f in &tree_files {
                if js::truthy(f.get("fileName")) {
                    retire_older_copies(dir, &js::to_string(&f["fileName"]), log)?;
                }
            }
        }
        if fix.get("kind").and_then(Value::as_str) == Some("update") {
            let shown = if js::truthy(tree.get("versionNumber")) { tree.get("versionNumber") } else { tree.get("fileName") };
            log(format!("[X Client] Updated · {} → {}", or_str(resolved.get("title"), &mod_id), js::template(shown)));
        }
        files.extend(tree_files.iter().cloned());
        let mut row = Map::new();
        row.insert("modId".into(), json!(mod_id));
        row.insert("projectId".into(), resolved["projectId"].clone());
        let title = if js::truthy(resolved.get("title")) { resolved.get("title") } else { tree.get("title") };
        if let Some(t) = title {
            row.insert("title".into(), t.clone());
        }
        if let Some(s) = resolved.get("slug") {
            row.insert("slug".into(), s.clone());
        }
        for k in ["fileName", "filePath"] {
            if let Some(v) = tree.get(k) {
                row.insert(k.into(), v.clone());
            }
        }
        row.insert("files".into(), json!(tree_files));
        let missing = tree.get("missingDeps").filter(|v| js::truthy(Some(v))).cloned().unwrap_or(json!([]));
        row.insert("missingDeps".into(), missing.clone());
        installed.push(Value::Object(row));
        for miss in missing.as_array().cloned().unwrap_or_default() {
            let id = if js::truthy(miss.get("projectId")) { miss.get("projectId") } else { miss.get("title") };
            let mut f = Map::new();
            if let Some(v) = id {
                f.insert("modId".into(), v.clone());
            }
            if let Some(v) = miss.get("title") {
                f.insert("title".into(), v.clone());
            }
            if let Some(v) = miss.get("message") {
                f.insert("message".into(), v.clone());
            }
            failed.push(Value::Object(f));
        }
    }

    let message = if installed.is_empty() {
        failed.first().and_then(|f| f.get("message")).filter(|m| js::truthy(Some(m))).map_or_else(|| "Could not install missing mods".into(), js::to_string)
    } else if !failed.is_empty() {
        format!("Installed {} mod(s); {} still missing", installed.len(), failed.len())
    } else if fixes.iter().any(|f| f.get("kind").and_then(Value::as_str) == Some("update")) {
        "Mods fixed. Press Play again.".into()
    } else {
        format!("Installed {} missing mod(s)", installed.len())
    };
    Ok(json!({ "ok": failed.is_empty() && !installed.is_empty(), "installed": installed, "failed": failed, "files": files, "message": message }))
}
