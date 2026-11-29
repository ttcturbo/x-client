//! Port of electron/modpacks.cjs: install a modpack archive into the X Client game folder.
//!
//! Formats: Modrinth `.mrpack` (modrinth.index.json), CurseForge zips (manifest.json),
//! Prism/MultiMC exports (minecraft/ or .minecraft/ inside), and plain zips that already hold
//! mods/, resourcepacks/, config/, overrides/. Downloads run six at a time, like the Node pool.

use crate::{http, js, resource_packs};
use serde_json::{Map, Value, json};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

const DOWNLOAD_IDLE: Duration = Duration::from_millis(120_000);
const DL_UA: &str = "X-Client/1.0 (modpack installer)";

type Log<'a> = &'a (dyn Fn(String) + Sync);

/// The parity harness sends fixed public hosts to a local fake server.
fn via(url: &str) -> String {
    match std::env::var("XCLIENT_HOST_PROXY") {
        Ok(proxy) if !proxy.is_empty() => match url.strip_prefix("https://") {
            Some(rest) => format!("{proxy}/{rest}"),
            None => url.to_string(),
        },
        _ => url.to_string(),
    }
}

/// `root` joined with a pack-relative path, or None when it would leave `root`.
pub fn safe_join(root: &str, relative: &str) -> Option<String> {
    let normalized = relative.replace('\\', "/");
    let normalized = normalized.trim_start_matches('/');
    if normalized.is_empty() || normalized.contains("..") {
        return None;
    }
    let full = js::path_join(root, &normalized.replace('/', "\\"));
    let root_resolved = js::resolve(root);
    if !full.starts_with(&format!("{root_resolved}\\")) && full != root_resolved {
        return None;
    }
    Some(full)
}

fn ensure_parent(file: &str) -> Result<(), String> {
    let dir = js::dirname(file);
    std::fs::create_dir_all(&dir).map_err(|e| js::fs_error_message(&e, "mkdir", &dir))
}

fn write_file(dest: &str, data: &[u8]) -> Result<(), String> {
    std::fs::write(dest, data).map_err(|e| js::fs_error_message(&e, "open", dest))
}

fn size_of(p: &str) -> Option<u64> {
    std::fs::metadata(p).ok().map(|m| m.len())
}

fn has_content(p: &str) -> bool {
    size_of(p).is_some_and(|s| s > 0)
}

// ---------------------------------------------------------------------------------------
// The archive, read the way adm-zip reads it

pub struct Archive {
    entries: Vec<(String, Vec<u8>)>,
}

impl Archive {
    /// Every entry: its name as stored (UTF-8) and its data. Fails like `new AdmZip(path)` on
    /// a file that isn't a zip.
    pub fn open(path: &str) -> Result<Archive, String> {
        let file = std::fs::File::open(path).map_err(|e| js::fs_error_message(&e, "open", path))?;
        let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("Invalid or unsupported zip format: {e}"))?;
        let mut entries = Vec::new();
        for i in 0..zip.len() {
            let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
            let name = String::from_utf8_lossy(f.name_raw()).into_owned();
            let mut data = Vec::new();
            if !is_dir_name(&name) {
                f.read_to_end(&mut data).map_err(|e| e.to_string())?;
            }
            entries.push((name, data));
        }
        Ok(Archive { entries })
    }

    /// Files (not folders) as stored: name and data, in archive order.
    pub fn entries_with_data(&self) -> Vec<(String, Vec<u8>)> {
        self.entries.iter().filter(|(n, _)| !is_dir_name(n)).cloned().collect()
    }

    /// Entry names with `\` turned into `/`.
    pub fn names(&self) -> Vec<String> {
        self.entries.iter().map(|(n, _)| n.replace('\\', "/")).collect()
    }

    /// `zip.getEntry(name)`: an exact stored name (the last one, if repeated).
    fn get(&self, name: &str) -> Option<&[u8]> {
        self.entries.iter().rev().find(|(n, _)| n == name).map(|(_, d)| d.as_slice())
    }

    fn text(&self, name: &str) -> Option<String> {
        self.get(name).map(|d| String::from_utf8_lossy(d).into_owned())
    }
}

fn is_dir_name(name: &str) -> bool {
    name.ends_with('/') || name.ends_with('\\')
}

/// Exact name, or a nested path ending in `/name`.
fn find_entry_name(names: &[String], base: &str) -> Option<String> {
    let want = base.trim_start_matches('/');
    if want.is_empty() {
        return None;
    }
    if names.iter().any(|n| n == want) {
        return Some(want.to_string());
    }
    let suffix = format!("/{want}");
    let lower = suffix.to_lowercase();
    names.iter().find(|n| *n == want || n.ends_with(&suffix) || n.to_lowercase().ends_with(&lower)).cloned()
}

/// Write the files under `prefix` into `dest_root`, `strip` bytes cut off each name.
fn extract_entries(zip: &Archive, dest_root: &str, prefix: &str) -> Result<u32, String> {
    let mut count = 0;
    for (raw, data) in &zip.entries {
        if is_dir_name(raw) {
            continue;
        }
        let name = raw.replace('\\', "/");
        if !name.starts_with(prefix) || name.ends_with('/') {
            continue;
        }
        let relative = &name[prefix.len()..];
        if relative.is_empty() || relative.ends_with('/') {
            continue;
        }
        let Some(dest) = safe_join(dest_root, relative) else { continue };
        ensure_parent(&dest)?;
        write_file(&dest, data)?;
        count += 1;
    }
    Ok(count)
}

/// adm-zip's `canonical(name)`: `\` → `/`, normalized as an absolute POSIX path (so `..`
/// can't climb out), then made relative.
fn canonical(name: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let slashed = name.replace('\\', "/");
    for seg in slashed.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("\\")
}

/// `zip.extractAllTo(dir, true)`.
pub(crate) fn extract_all(zip: &Archive, dir: &str) -> Result<(), String> {
    for (name, data) in &zip.entries {
        let rel = canonical(name);
        let target = if rel.is_empty() { js::resolve(dir) } else { js::path_join(&js::resolve(dir), &rel) };
        if is_dir_name(name) {
            std::fs::create_dir_all(&target).map_err(|e| js::fs_error_message(&e, "mkdir", &target))?;
            continue;
        }
        if Path::new(&target).is_dir() {
            continue; // adm-zip won't write a file over a folder
        }
        ensure_parent(&target)?;
        write_file(&target, data)?;
    }
    Ok(())
}

fn copy_dir_contents(src_dir: &str, dest_root: &str) -> Result<u32, String> {
    fn walk(dir: &str, rel: &str, dest_root: &str, count: &mut u32) -> Result<(), String> {
        let rd = std::fs::read_dir(dir).map_err(|e| js::fs_error_message(&e, "scandir", dir))?;
        for ent in rd.filter_map(Result::ok) {
            let name = ent.file_name().to_string_lossy().into_owned();
            let from = js::path_join(dir, &name);
            let next = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if ent.file_type().is_ok_and(|t| t.is_dir()) {
                walk(&from, &next, dest_root, count)?;
                continue;
            }
            let Some(dest) = safe_join(dest_root, &next) else { continue };
            ensure_parent(&dest)?;
            std::fs::copy(&from, &dest).map_err(|e| js::fs_error_message(&e, "copyfile", &from))?;
            *count += 1;
        }
        Ok(())
    }
    if !Path::new(src_dir).exists() {
        return Ok(0);
    }
    let mut count = 0;
    walk(src_dir, "", dest_root, &mut count)?;
    Ok(count)
}

fn installed_resource_packs(game_dir: &str) -> Vec<String> {
    static ZIP: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.zip$", true));
    let dir = js::path_join(game_dir, "resourcepacks");
    let Ok(rd) = std::fs::read_dir(&dir) else { return Vec::new() };
    rd.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| ZIP.is_match(n)).collect()
}

// ---------------------------------------------------------------------------------------
// Downloads

fn dl_headers() -> Vec<(String, String)> {
    vec![("User-Agent".into(), DL_UA.into()), ("Accept".into(), "*/*".into())]
}

/// Try each URL until one leaves a non-empty file at `dest`.
async fn download_with_mirrors(urls: &[Value], dest: &str) -> Result<(), String> {
    let mut last: Option<String> = None;
    for url in urls {
        if !js::truthy(Some(url)) {
            continue;
        }
        if has_content(dest) {
            return Ok(());
        }
        match http::download_following(&js::to_string(url), Path::new(dest), &dl_headers(), DOWNLOAD_IDLE).await {
            Ok(()) if has_content(dest) => return Ok(()),
            Ok(()) => {}
            Err(e) => {
                last = Some(e);
                if Path::new(dest).exists() {
                    let _ = std::fs::remove_file(dest);
                }
            }
        }
    }
    Err(last.unwrap_or_else(|| format!("No download URL for {dest}")))
}

/// Modrinth hosts many of the same files: find one by SHA-1 when the pack's own link fails.
async fn modrinth_url_for_sha1(sha1: Option<&Value>) -> Option<String> {
    let sha1 = js::or_empty(sha1);
    if sha1.len() != 40 || !sha1.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let url = via(&format!("https://api.modrinth.com/v2/version_file/{sha1}?algorithm=sha1"));
    let headers = vec![("User-Agent".to_string(), "X-Client/1.0".to_string()), ("Accept".to_string(), "application/json".to_string())];
    let v = http::get_json_following(&url, &headers).await.ok()?;
    let files = match v.get("files") {
        None | Some(Value::Null) => return None,
        Some(Value::Array(f)) => f.clone(),
        Some(_) => return None, // `.find` on a non-array throws; caught as "no mirror"
    };
    let want = sha1.to_lowercase();
    let file = files
        .iter()
        .find(|f| f.get("hashes").and_then(|h| h.get("sha1")).and_then(Value::as_str) == Some(&want))
        .or(files.first())?;
    file.get("url").filter(|u| js::truthy(Some(u))).map(js::to_string)
}

/// Run `worker(i)` for every index below `count`, six at a time (the six lanes below).
async fn run_pool<F, Fut>(count: usize, worker: F)
where
    F: Fn(usize) -> Fut + Sync,
    Fut: Future<Output = ()>,
{
    let next = AtomicUsize::new(0);
    let lane = || async {
        loop {
            let i = next.fetch_add(1, Ordering::SeqCst);
            if i >= count {
                break;
            }
            worker(i).await;
        }
    };
    tokio::join!(lane(), lane(), lane(), lane(), lane(), lane());
}

// ---------------------------------------------------------------------------------------
// Formats

fn client_wanted(env: Option<&Value>) -> bool {
    match env {
        Some(Value::Object(m)) => m.get("client").and_then(Value::as_str) != Some("unsupported"),
        _ => true,
    }
}

fn set(m: &mut Map<String, Value>, k: &str, v: Option<&Value>) {
    if let Some(v) = v {
        m.insert(k.into(), v.clone());
    }
}

fn or_value(v: Option<&Value>, fallback: &str) -> Value {
    v.filter(|x| js::truthy(Some(x))).cloned().unwrap_or_else(|| json!(fallback))
}

fn parse(raw: &str) -> Result<Value, String> {
    serde_json::from_str(raw).map_err(|e| format!("SyntaxError: {e}"))
}

async fn install_mrpack(zip: &Archive, game_dir: &str, log: Log<'_>, index_name: &str) -> Result<Map<String, Value>, String> {
    let raw = zip.text(index_name).ok_or("Missing modrinth.index.json")?;
    let index = parse(&raw)?;
    if index.is_null() {
        return Err("TypeError: index is null".into());
    }
    let files = index.get("files").and_then(Value::as_array).cloned().unwrap_or_default();
    let downloaded = AtomicUsize::new(0);
    let skipped = AtomicUsize::new(0);
    let failed = Mutex::new(Vec::<String>::new());

    let files = &files;
    run_pool(files.len(), |i| {
        let file = &files[i];
        let (downloaded, skipped, failed) = (&downloaded, &skipped, &failed);
        async move {
            if !client_wanted(file.get("env")) {
                skipped.fetch_add(1, Ordering::SeqCst);
                return;
            }
            let shown = js::template(file.get("path"));
            let Some(dest) = safe_join(game_dir, &js::or_empty(file.get("path"))) else { return };
            if has_content(&dest) {
                skipped.fetch_add(1, Ordering::SeqCst);
                return;
            }
            let urls = file.get("downloads").and_then(Value::as_array).cloned().unwrap_or_default();
            log(format!("[X Client] Pack download · {shown}"));
            let attempt = async {
                let first = if urls.is_empty() { Err("no download URL".to_string()) } else { download_with_mirrors(&urls, &dest).await };
                if let Err(first) = first {
                    let mirror = modrinth_url_for_sha1(file.get("hashes").and_then(|h| h.get("sha1"))).await;
                    match mirror {
                        Some(m) if !urls.iter().any(|u| u.as_str() == Some(&m)) => download_with_mirrors(&[json!(m)], &dest).await?,
                        _ => return Err(first),
                    }
                }
                Ok::<_, String>(())
            };
            match attempt.await {
                Ok(()) => {
                    downloaded.fetch_add(1, Ordering::SeqCst);
                }
                Err(e) => {
                    failed.lock().unwrap().push(shown.clone());
                    log(format!("[X Client] Pack download failed · {shown}: {e}"));
                }
            }
        }
    })
    .await;

    let index_dir = match index_name.rfind('/') {
        Some(i) => &index_name[..=i],
        None => "",
    };
    let overrides = extract_entries(zip, game_dir, &format!("{index_dir}overrides/"))?
        + extract_entries(zip, game_dir, &format!("{index_dir}client-overrides/"))?;

    let empty = json!({});
    let deps = index.get("dependencies").filter(|d| js::truthy(Some(d))).unwrap_or(&empty);
    let mut r = Map::new();
    r.insert("kind".into(), json!("mrpack"));
    r.insert("name".into(), or_value(index.get("name"), "Modrinth pack"));
    r.insert("downloaded".into(), json!(downloaded.load(Ordering::SeqCst)));
    r.insert("skipped".into(), json!(skipped.load(Ordering::SeqCst)));
    r.insert("failed".into(), json!(failed.lock().unwrap().len()));
    r.insert("overrides".into(), json!(overrides));
    for (k, key) in [("minecraft", "minecraft"), ("fabric", "fabric-loader"), ("quilt", "quilt-loader"), ("forge", "forge"), ("neoforge", "neoforge")] {
        set(&mut r, k, deps.get(key));
    }
    r.insert("resourcePacks".into(), json!(installed_resource_packs(game_dir)));
    Ok(r)
}

struct CurseFile {
    file_name: String,
    urls: Vec<Value>,
    sha1: Option<Value>,
}

async fn resolve_curse_file(project: &Value, file_id: &Value) -> Result<CurseFile, String> {
    let (p, f) = (js::to_string(project), js::to_string(file_id));
    let headers = vec![("User-Agent".to_string(), "X-Client/1.0".to_string()), ("Accept".to_string(), "application/json".to_string())];
    let meta = http::get_json_following(&via(&format!("https://api.curse.tools/v1/cf/mods/{p}/files/{f}")), &headers).await?;
    let data = meta.get("data").filter(|d| js::truthy(Some(d))).cloned().unwrap_or(meta);
    let file_name = data.get("fileName").filter(|v| js::truthy(Some(v))).map_or_else(|| format!("cf-{p}-{f}.jar"), js::to_string);
    let sha1 = match data.get("hashes") {
        Some(Value::Array(h)) => h.iter().find(|x| x.get("algo").and_then(Value::as_f64) == Some(1.0)).and_then(|x| x.get("value")).filter(|v| js::truthy(Some(v))).cloned(),
        None | Some(Value::Null) => None,
        Some(_) => return Err("TypeError: hashes.find is not a function".into()),
    };
    let mut urls = Vec::new();
    if let Some(u) = data.get("downloadUrl").filter(|v| js::truthy(Some(v))) {
        urls.push(u.clone());
    }
    urls.push(json!(via(&format!("https://www.curseforge.com/api/v1/mods/{p}/files/{f}/download"))));
    let id = js::to_number(Some(file_id));
    if id.is_finite() && js::truthy(data.get("fileName")) {
        let a = js::number_to_string((id / 1000.0).floor());
        let b_num = id % 1000.0;
        let b = js::number_to_string(b_num);
        let b_pad = format!("{b:0>3}");
        let encoded = modrinth_jar_encode(&js::to_string(&data["fileName"]));
        for (host, part) in [("edge", &b), ("edge", &b_pad), ("mediafilez", &b), ("mediafilez", &b_pad), ("media", &b_pad)] {
            urls.push(json!(via(&format!("https://{host}.forgecdn.net/files/{a}/{part}/{encoded}"))));
        }
    }
    Ok(CurseFile { file_name, urls, sha1 })
}

fn modrinth_jar_encode(s: &str) -> String {
    crate::modrinth_jar::encode_uri_component(s)
}

/// CurseForge lists resource and shader packs next to mods; they don't belong in mods/.
fn curse_file_folder(file_name: &str) -> &'static str {
    static JAR: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.jar$", true));
    static SHADER: LazyLock<regex::Regex> = LazyLock::new(|| js::regex("shader", true));
    static ZIP: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.zip$", true));
    if JAR.is_match(file_name) {
        "mods"
    } else if SHADER.is_match(file_name) {
        "shaderpacks"
    } else if ZIP.is_match(file_name) {
        "resourcepacks"
    } else {
        "mods"
    }
}

/// `a ?? b`
fn nullish<'a>(a: Option<&'a Value>, b: Option<&'a Value>) -> Option<&'a Value> {
    match a {
        Some(v) if !v.is_null() => Some(v),
        _ => b,
    }
}

async fn install_curse(zip: &Archive, game_dir: &str, log: Log<'_>, manifest_name: &str) -> Result<Map<String, Value>, String> {
    let raw = zip.text(manifest_name).ok_or("Missing manifest.json")?;
    let manifest = parse(&raw)?;
    let files = manifest.get("files").and_then(Value::as_array).cloned().unwrap_or_default();
    let downloaded = AtomicUsize::new(0);
    let skipped = AtomicUsize::new(0);
    let failed = AtomicUsize::new(0);
    let mods_dir = js::path_join(game_dir, "mods");
    std::fs::create_dir_all(&mods_dir).map_err(|e| js::fs_error_message(&e, "mkdir", &mods_dir))?;

    let files = &files;
    run_pool(files.len(), |i| {
        let file = &files[i];
        let (downloaded, skipped, failed) = (&downloaded, &skipped, &failed);
        async move {
            if file.get("required") == Some(&Value::Bool(false)) {
                skipped.fetch_add(1, Ordering::SeqCst);
                return;
            }
            let project = nullish(file.get("projectID"), file.get("projectId"));
            let file_id = nullish(file.get("fileID"), file.get("fileId"));
            let (Some(project), Some(file_id)) = (project.filter(|v| js::truthy(Some(v))), file_id.filter(|v| js::truthy(Some(v)))) else {
                return;
            };
            let attempt = async {
                let cf = resolve_curse_file(project, file_id).await?;
                let dest = js::path_join(game_dir, &format!("{}\\{}", curse_file_folder(&cf.file_name), js::win32_basename(&cf.file_name)));
                if has_content(&dest) {
                    return Ok(false);
                }
                log(format!("[X Client] Pack download · {}", cf.file_name));
                if let Err(first) = download_with_mirrors(&cf.urls, &dest).await {
                    match modrinth_url_for_sha1(cf.sha1.as_ref()).await {
                        Some(m) => download_with_mirrors(&[json!(m)], &dest).await?,
                        None => return Err(first),
                    }
                }
                Ok::<_, String>(true)
            };
            match attempt.await {
                Ok(true) => {
                    downloaded.fetch_add(1, Ordering::SeqCst);
                }
                Ok(false) => {
                    skipped.fetch_add(1, Ordering::SeqCst);
                }
                Err(e) => {
                    failed.fetch_add(1, Ordering::SeqCst);
                    log(format!("[X Client] Could not download CurseForge file {}/{}: {e}", js::to_string(project), js::to_string(file_id)));
                }
            }
        }
    })
    .await;

    let tmp = js::path_join(game_dir, ".xclient-pack-tmp");
    remove_tree(&tmp);
    std::fs::create_dir_all(&tmp).map_err(|e| js::fs_error_message(&e, "mkdir", &tmp))?;
    extract_all(zip, &tmp)?;
    let manifest_dir = if manifest_name.contains('/') {
        let segs: Vec<&str> = manifest_name.split('/').collect();
        js::path_join(&tmp, &segs[..segs.len() - 1].join("\\"))
    } else {
        tmp.clone()
    };
    let mut overrides = 0;
    for src in [js::path_join(&manifest_dir, "overrides"), js::path_join(&tmp, "overrides"), js::path_join(&manifest_dir, "override")] {
        if Path::new(&src).exists() {
            overrides += copy_dir_contents(&src, game_dir)?;
        }
    }
    remove_tree(&tmp);

    let empty = json!({});
    let mc = manifest.get("minecraft").filter(|v| js::truthy(Some(v))).unwrap_or(&empty);
    let loaders = mc.get("modLoaders").and_then(Value::as_array).cloned().unwrap_or_default();
    let id_text = |l: &Value| js::or_empty(l.get("id"));
    let pick = |re: &str| -> Result<Option<Value>, String> {
        let re = js::regex(re, true);
        for l in &loaders {
            if l.is_null() {
                return Err("TypeError: Cannot read properties of null (reading 'id')".into());
            }
            if re.is_match(&id_text(l)) {
                return Ok(l.get("id").cloned());
            }
        }
        Ok(None)
    };
    let mut r = Map::new();
    r.insert("kind".into(), json!("curseforge"));
    r.insert("name".into(), or_value(manifest.get("name"), "CurseForge pack"));
    r.insert("downloaded".into(), json!(downloaded.load(Ordering::SeqCst)));
    r.insert("skipped".into(), json!(skipped.load(Ordering::SeqCst)));
    r.insert("failed".into(), json!(failed.load(Ordering::SeqCst)));
    r.insert("overrides".into(), json!(overrides));
    set(&mut r, "minecraft", mc.get("version"));
    for (k, re) in [("fabric", "fabric"), ("quilt", "quilt"), ("forge", "^forge"), ("neoforge", "neoforge")] {
        set(&mut r, k, pick(re)?.as_ref());
    }
    r.insert("resourcePacks".into(), json!(installed_resource_packs(game_dir)));
    Ok(r)
}

fn remove_tree(p: &str) {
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

static MC_FOLDER: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"/(minecraft|\.minecraft)/", true));
static MC_PREFIX: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^(.*/)?(minecraft|\.minecraft)/", true));
static MC_ANY: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"(^|/)(minecraft|\.minecraft)/", true));

/// Counts a file written at `relative` as a mod, a resource pack or something else.
fn tally(relative: &str, counts: &mut [u32; 3]) {
    if relative.starts_with("mods/") && relative.to_lowercase().ends_with(".jar") {
        counts[0] += 1;
    } else if relative.starts_with("resourcepacks/") {
        counts[1] += 1;
    } else {
        counts[2] += 1;
    }
}

fn install_mmc(zip: &Archive, game_dir: &str, log: Log<'_>, names: &[String]) -> Result<Map<String, Value>, String> {
    let mut prefix = ["minecraft/", ".minecraft/"].into_iter().find(|r| names.iter().any(|n| n.starts_with(r))).map(str::to_string);
    if prefix.is_none() {
        if let Some(hit) = names.iter().find(|n| MC_FOLDER.is_match(n)) {
            if let Some(m) = MC_PREFIX.find(hit) {
                prefix = Some(hit[..m.end()].to_string());
            }
        }
    }
    let prefix = prefix.ok_or("MMC/Prism pack has no minecraft folder")?;
    let mut counts = [0u32; 3];
    for (raw, data) in &zip.entries {
        if is_dir_name(raw) {
            continue;
        }
        let name = raw.replace('\\', "/");
        if !name.starts_with(&prefix) || name.ends_with('/') {
            continue;
        }
        let relative = &name[prefix.len()..];
        if relative.is_empty() {
            continue;
        }
        let Some(dest) = safe_join(game_dir, relative) else { continue };
        ensure_parent(&dest)?;
        write_file(&dest, data)?;
        tally(relative, &mut counts);
    }

    let mut found: Map<String, Value> = Map::new();
    if let Some(raw) = find_entry_name(names, "mmc-pack.json").and_then(|n| zip.text(&n)) {
        if let Ok(mmc) = serde_json::from_str::<Value>(&raw) {
            let components = mmc.get("components").and_then(Value::as_array).cloned().unwrap_or_default();
            for c in components {
                if c.is_null() {
                    break; // `c.uid` throws; the catch keeps what was found so far
                }
                let uid = js::or_empty(c.get("uid"));
                let key = match uid.as_str() {
                    "net.minecraft" => "minecraft",
                    "net.fabricmc.fabric-loader" => "fabric",
                    "org.quiltmc.quilt-loader" => "quilt",
                    "net.minecraftforge" => "forge",
                    "net.neoforged" => "neoforge",
                    _ => continue,
                };
                match c.get("version") {
                    Some(v) => found.insert(key.into(), v.clone()),
                    None => found.remove(key),
                };
            }
        }
    }
    log(format!(
        "[X Client] Extracted Prism/MultiMC pack · {} mod(s), {} resource pack(s), {} other",
        counts[0], counts[1], counts[2]
    ));
    let mut r = Map::new();
    r.insert("kind".into(), json!("mmc"));
    r.insert("name".into(), json!("Prism/MultiMC pack"));
    r.insert("downloaded".into(), json!(counts[0]));
    r.insert("skipped".into(), json!(0));
    r.insert("overrides".into(), json!(counts[1] + counts[2]));
    for (k, v) in found {
        r.insert(k, v);
    }
    r.insert("resourcePacks".into(), json!(installed_resource_packs(game_dir)));
    Ok(r)
}

const TOP: [&str; 6] = ["mods", "resourcepacks", "shaderpacks", "config", "overrides", "saves"];

fn install_bundled(zip: &Archive, game_dir: &str, log: Log<'_>) -> Result<Map<String, Value>, String> {
    static SKIP: LazyLock<regex::Regex> =
        LazyLock::new(|| js::regex(r"(^|/)modrinth\.index\.json$|(^|/)manifest\.json$|(^|/)mmc-pack\.json$", true));
    let mut counts = [0u32; 3];
    for (raw, data) in &zip.entries {
        if is_dir_name(raw) {
            continue;
        }
        let name = raw.replace('\\', "/");
        if name.ends_with('/') || SKIP.is_match(&name) || name.starts_with("META-INF/") {
            continue;
        }
        let parts: Vec<&str> = name.split('/').collect();
        let mut relative = name.clone();
        if parts.len() > 1 && !TOP.contains(&parts[0]) && TOP.contains(&parts[1]) {
            relative = parts[1..].join("/");
        }
        if let Some(rest) = relative.strip_prefix("overrides/") {
            relative = rest.to_string();
        }
        let Some(dest) = safe_join(game_dir, &relative) else { continue };
        ensure_parent(&dest)?;
        write_file(&dest, data)?;
        tally(&relative, &mut counts);
    }
    log(format!("[X Client] Extracted bundled pack · {} mod(s), {} resource pack(s), {} other", counts[0], counts[1], counts[2]));
    let mut r = Map::new();
    r.insert("kind".into(), json!("bundled"));
    r.insert("name".into(), json!("Bundled pack"));
    r.insert("downloaded".into(), json!(counts[0]));
    r.insert("skipped".into(), json!(0));
    r.insert("overrides".into(), json!(counts[1] + counts[2]));
    r.insert("resourcePacks".into(), json!(installed_resource_packs(game_dir)));
    Ok(r)
}

fn is_curse_manifest(raw: Option<&str>) -> bool {
    match raw.and_then(|r| serde_json::from_str::<Value>(r).ok()) {
        Some(m) => {
            m.get("manifestType").and_then(Value::as_str) == Some("minecraftModpack")
                || (m.get("files").is_some_and(Value::is_array) && js::truthy(m.get("minecraft")))
        }
        None => false,
    }
}

/// `{ kind, entry? }` from the archive's entry names.
pub fn detect_pack_format(names: &[String], zip: Option<&Archive>) -> Value {
    if let Some(mr) = find_entry_name(names, "modrinth.index.json") {
        return json!({ "kind": "mrpack", "entry": mr });
    }
    if let Some(m) = find_entry_name(names, "manifest.json") {
        if zip.is_none_or(|z| is_curse_manifest(z.text(&m).as_deref())) {
            return json!({ "kind": "curseforge", "entry": m });
        }
    }
    if find_entry_name(names, "mmc-pack.json").is_some() || names.iter().any(|n| MC_ANY.is_match(n)) {
        return json!({ "kind": "mmc" });
    }
    json!({ "kind": "bundled" })
}

/// The profile loader/version an install result suggests.
pub fn infer_loader_from_result(result: Option<&Value>) -> Value {
    let Some(r) = result.filter(|v| js::truthy(Some(v))) else { return json!({ "loader": null, "mcVersion": null }) };
    let mc = r.get("minecraft").filter(|v| js::truthy(Some(v))).cloned().unwrap_or(Value::Null);
    let loader = ["fabric", "quilt", "neoforge", "forge"].into_iter().find(|k| js::truthy(r.get(*k)));
    json!({ "loader": loader, "mcVersion": mc })
}

/// Install a modpack archive into `game_dir`.
pub async fn install_modpack(archive: &str, game_dir: &str, log: Log<'_>) -> Result<Value, String> {
    if archive.is_empty() || !Path::new(archive).exists() {
        return Err(format!("Mod pack not found: {}", if archive.is_empty() { "(missing path)" } else { archive }));
    }
    let zip = Archive::open(archive)?;
    let names = zip.names();
    let detected = detect_pack_format(&names, Some(&zip));
    let base = js::win32_basename(archive).to_string();
    let entry = js::or_empty(detected.get("entry"));
    let mut result = match detected["kind"].as_str().unwrap_or_default() {
        "mrpack" => {
            log(format!("[X Client] Installing Modrinth pack · {base}"));
            install_mrpack(&zip, game_dir, log, &entry).await?
        }
        "curseforge" => {
            log(format!("[X Client] Installing CurseForge pack · {base}"));
            install_curse(&zip, game_dir, log, &entry).await?
        }
        "mmc" => {
            log(format!("[X Client] Installing Prism/MultiMC pack · {base}"));
            install_mmc(&zip, game_dir, log, &names)?
        }
        _ => {
            log(format!("[X Client] Installing bundled pack · {base}"));
            install_bundled(&zip, game_dir, log)?
        }
    };

    let inferred = infer_loader_from_result(Some(&Value::Object(result.clone())));
    let loader = inferred["loader"].as_str().map(str::to_string);
    if js::truthy(inferred.get("mcVersion")) {
        let suffix = loader.as_ref().map_or(String::new(), |l| format!(" · {l}"));
        log(format!("[X Client] Pack targets Minecraft {}{suffix}", js::to_string(&inferred["mcVersion"])));
    }
    if js::truthy(result.get("failed")) {
        log(format!("[X Client] Pack finished with {} failed download(s)", js::to_string(&result["failed"])));
    }

    // Fix up / turn on the resource packs the pack dropped in.
    let packs: Vec<String> = result["resourcePacks"].as_array().map(|a| a.iter().map(js::to_string).collect()).unwrap_or_default();
    if !packs.is_empty() {
        let (_, logs) = resource_packs::ensure_resource_packs_ready(Path::new(game_dir), &packs);
        for l in logs {
            log(l);
        }
    }

    let warning = match loader.as_deref() {
        Some(l @ ("forge" | "neoforge" | "quilt")) => {
            let name = match l {
                "forge" => "Forge",
                "neoforge" => "NeoForge",
                _ => "Quilt",
            };
            let w = format!("This pack is made for {name}. Its files are installed, but X Client launches Fabric, so it may not start.");
            log(format!("[X Client] {w}"));
            Value::String(w)
        }
        _ => Value::Null,
    };
    result.insert("loader".into(), inferred["loader"].clone());
    result.insert("mcVersion".into(), inferred["mcVersion"].clone());
    result.insert("warning".into(), warning);
    Ok(Value::Object(result))
}

/// Copy a picked pack into `.xclient\library-files` so its path survives.
pub fn persist_modpack_archive(app_data: &str, file_path: &str, file_name: &str) -> Result<Value, String> {
    if file_path.is_empty() || !Path::new(file_path).exists() {
        return Ok(json!({ "ok": false, "message": "Mod pack file not found" }));
    }
    let dest_dir = js::path_join(app_data, r".xclient\library-files");
    std::fs::create_dir_all(&dest_dir).map_err(|e| js::fs_error_message(&e, "mkdir", &dest_dir))?;
    let base = if file_name.is_empty() { js::win32_basename(file_path).to_string() } else { file_name.to_string() };
    let dest = js::path_join(&dest_dir, &base);
    if js::resolve(file_path) != js::resolve(&dest) {
        std::fs::copy(file_path, &dest).map_err(|e| js::fs_error_message(&e, "copyfile", file_path))?;
    }
    Ok(json!({ "ok": true, "filePath": dest, "fileName": base }))
}
