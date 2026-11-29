//! Port of electron/modMigrate.cjs: moving a profile's mods to another Minecraft version.
//!
//! `check_mods_for_version` asks Modrinth, by each jar's SHA-1 (so hand-added jars count too),
//! whether a build exists for the target version. `migrate_mods_to_version` downloads those
//! builds into library-files and deletes the outdated jars.

use crate::{http, js, modrinth_jar};
use serde_json::{Map, Value, json};
use sha1::{Digest, Sha1};
use std::io::Read;
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

const UA: &str = "X-Client/1.0 (version switch)";
const FETCH_TIMEOUT: Duration = Duration::from_millis(20_000);

fn api() -> String {
    format!("{}/v2", std::env::var("XCLIENT_MODRINTH_API").unwrap_or_else(|_| "https://api.modrinth.com".into()))
}

fn xclient_dir(app_data: &str) -> String {
    js::path_join(app_data, ".xclient")
}

pub fn library_files_dir(app_data: &str) -> String {
    js::path_join(&xclient_dir(app_data), "library-files")
}

static BUNDLED: LazyLock<regex::Regex> =
    LazyLock::new(|| js::regex(r"^(xclient-(hud|title|viewmodel|video)|armor-hud|fps-hud)-.*\.jar$", true));

/// X Client's own jars are swapped per version by the launcher; never touched here.
pub fn is_bundled_xclient_mod(name: &str) -> bool {
    BUNDLED.is_match(name)
}

pub fn sha1_file(file: &str) -> std::io::Result<String> {
    let mut f = std::fs::File::open(file)?;
    let mut hash = Sha1::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

fn headers(post: bool) -> Vec<(String, String)> {
    let mut h = Vec::new();
    if post {
        h.push(("Content-Type".into(), "application/json".into()));
    }
    h.push(("Accept".into(), "application/json".into()));
    h.push(("User-Agent".into(), UA.into()));
    h
}

async fn post_json(url: &str, body: &Value) -> Result<Value, String> {
    http::fetch_json(url, Some(js::stringify(body, 0)), &headers(true), FETCH_TIMEOUT, |s| format!("Modrinth HTTP {s}")).await
}

async fn get_json(url: &str) -> Result<Value, String> {
    http::fetch_json(url, None, &headers(false), FETCH_TIMEOUT, |s| format!("Modrinth HTTP {s}")).await
}

static ITEM_ID: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^mr(?:rp)?-(.+)$", false));

fn project_id_from_item_id(id: Option<&Value>) -> String {
    let s = js::or_empty(id);
    ITEM_ID.captures(&s).map(|c| c[1].to_string()).unwrap_or_default()
}

fn primary_file(version: &Value) -> Option<&Value> {
    let files = version.get("files").and_then(Value::as_array)?;
    files.iter().find(|f| js::truthy(f.get("primary"))).or(files.first())
}

/// `a || b || c`: the first truthy value, else the last one.
fn or_chain<'a>(values: &[Option<&'a Value>]) -> Option<&'a Value> {
    for v in values {
        if js::truthy(*v) {
            return *v;
        }
    }
    *values.last().unwrap()
}

/// `obj[key]` on a parsed JSON answer (non-objects have no own keys worth reading).
fn lookup<'a>(obj: &'a Value, key: &str) -> Option<&'a Value> {
    obj.as_object().and_then(|m| m.get(key)).filter(|v| !v.is_null())
}

fn set(m: &mut Map<String, Value>, k: &str, v: Option<Value>) {
    // JSON.stringify drops undefined; null stays.
    if let Some(v) = v {
        m.insert(k.into(), v);
    }
}

/// payload: `{ items, mcVersion, loader }` as the renderer sends it.
pub async fn check_mods_for_version(payload: &Value) -> Value {
    let target = js::trim(&js::or_empty(payload.get("mcVersion"))).to_string();
    if target.is_empty() {
        return json!({ "ok": false, "message": "No Minecraft version given", "mods": [] });
    }
    let quilt = payload.get("loader").and_then(Value::as_str) == Some("quilt");
    let loaders: Vec<String> = if quilt { vec!["quilt".into(), "fabric".into()] } else { vec!["fabric".into()] };
    let is_pack = |item: &Value| item.get("kind").and_then(Value::as_str) == Some("resourcepack");

    struct Row<'a> {
        item: &'a Value,
        file_name: String,
        sha1: String,
    }
    let empty = Vec::new();
    let items = payload.get("items").and_then(Value::as_array).unwrap_or(&empty);
    let mut rows: Vec<Row> = Vec::new();
    for item in items {
        if !js::truthy(Some(item)) || item.get("kind").and_then(Value::as_str) == Some("modpack") {
            continue;
        }
        let file_name = if js::truthy(item.get("fileName")) {
            js::to_string(&item["fileName"])
        } else if js::truthy(item.get("filePath")) {
            js::win32_basename(&js::to_string(&item["filePath"])).to_string()
        } else {
            String::new()
        };
        if is_bundled_xclient_mod(&file_name) {
            continue;
        }
        let mut sha1 = String::new();
        if let Some(fp) = item.get("filePath").filter(|v| js::truthy(Some(v))) {
            let fp = js::to_string(fp);
            if Path::new(&fp).exists() {
                sha1 = sha1_file(&fp).unwrap_or_default();
            }
        }
        rows.push(Row { item, file_name, sha1 });
    }

    let mut current = json!({});
    let mut latest = Map::new();
    let lookups = async {
        let all: Vec<&str> = rows.iter().map(|r| r.sha1.as_str()).filter(|s| !s.is_empty()).collect();
        if !all.is_empty() {
            current = post_json(&format!("{}/version_files", api()), &json!({ "hashes": all, "algorithm": "sha1" })).await?;
        }
        for pack in [false, true] {
            let hashes: Vec<&str> = rows.iter().filter(|r| !r.sha1.is_empty() && is_pack(r.item) == pack).map(|r| r.sha1.as_str()).collect();
            if hashes.is_empty() {
                continue;
            }
            let ls: Vec<String> = if pack { vec!["minecraft".into()] } else { loaders.clone() };
            let found = post_json(
                &format!("{}/version_files/update", api()),
                &json!({ "hashes": hashes, "algorithm": "sha1", "loaders": ls, "game_versions": [target] }),
            )
            .await?;
            if let Some(m) = found.as_object() {
                for (k, v) in m {
                    latest.insert(k.clone(), v.clone());
                }
            }
        }
        Ok::<_, String>(())
    };
    if let Err(message) = lookups.await {
        return json!({ "ok": false, "offline": true, "message": message, "mods": [] });
    }
    let latest = Value::Object(latest);

    let mut need_titles: Vec<String> = Vec::new();
    let mut mods: Vec<Map<String, Value>> = Vec::new();
    for Row { item, file_name, sha1 } in &rows {
        let cur = if sha1.is_empty() { None } else { lookup(&current, sha1).cloned() };
        let mut next = if sha1.is_empty() { None } else { lookup(&latest, sha1).cloned() };
        let truthy_cur = cur.as_ref().is_some_and(|v| js::truthy(Some(v)));
        let truthy_next = next.as_ref().is_some_and(|v| js::truthy(Some(v)));
        let pid_of = |v: &Option<Value>| v.as_ref().and_then(|x| x.get("project_id")).filter(|x| js::truthy(Some(x))).map(js::to_string);
        let project_id = pid_of(&cur).or_else(|| pid_of(&next)).unwrap_or_else(|| project_id_from_item_id(item.get("id")));

        // A library item whose jar isn't on disk: look the project up by id instead of by hash.
        if !truthy_next && !truthy_cur && !project_id.is_empty() {
            let ls: Vec<String> = if is_pack(item) { vec!["minecraft".into()] } else { loaders.clone() };
            let url = format!(
                "{}/project/{}/version?loaders={}&game_versions={}",
                api(),
                modrinth_jar::encode_uri_component(&project_id),
                modrinth_jar::form_encode(&js::stringify_strings(&ls)),
                modrinth_jar::form_encode(&js::stringify_strings(std::slice::from_ref(&target))),
            );
            next = match get_json(&url).await {
                Ok(Value::Array(list)) if !list.is_empty() => Some(list[0].clone()),
                _ => None,
            };
        }

        let next_ok = next.as_ref().is_some_and(|n| {
            js::truthy(Some(n)) && n.get("game_versions").and_then(Value::as_array).is_some_and(|g| g.iter().any(|v| v.as_str() == Some(&target)))
        });
        let file = if next_ok { next.as_ref().and_then(primary_file).cloned() } else { None };
        let file_sha1 = file.as_ref().and_then(|f| f.get("hashes")).and_then(|h| h.get("sha1"));
        let status = if project_id.is_empty() {
            "unknown"
        } else if !next_ok || file.is_none() {
            "missing"
        } else if !sha1.is_empty() && file_sha1.and_then(Value::as_str) == Some(sha1.as_str()) {
            "current"
        } else {
            "update"
        };

        if !project_id.is_empty() && !need_titles.contains(&project_id) {
            need_titles.push(project_id.clone());
        }
        let fname = if file_name.is_empty() { None } else { Some(json!(file_name)) };
        let fname_ref = fname.as_ref();
        let mut m = Map::new();
        set(&mut m, "id", item.get("id").cloned());
        m.insert("kind".into(), json!(if is_pack(item) { "resourcepack" } else { "mod" }));
        set(&mut m, "title", or_chain(&[item.get("title"), fname_ref, item.get("id")]).cloned());
        m.insert("projectId".into(), if project_id.is_empty() { Value::Null } else { json!(project_id) });
        m.insert("status".into(), json!(status));
        m.insert("fromFile".into(), fname.clone().unwrap_or(Value::Null));
        let or_null = |v: Option<&Value>| v.filter(|x| js::truthy(Some(x))).cloned().unwrap_or(Value::Null);
        m.insert("fromVersion".into(), or_null(cur.as_ref().and_then(|c| c.get("version_number"))));
        m.insert("toFile".into(), or_null(file.as_ref().and_then(|f| f.get("filename"))));
        if next_ok {
            set(&mut m, "toVersion", next.as_ref().and_then(|n| n.get("version_number")).cloned());
        } else {
            m.insert("toVersion".into(), Value::Null);
        }
        m.insert("url".into(), or_null(file.as_ref().and_then(|f| f.get("url"))));
        m.insert("sha1".into(), or_null(file_sha1));
        mods.push(m);
    }

    // Nicer names for hand-added jars that turned out to be Modrinth projects.
    let mut titles: Map<String, Value> = Map::new();
    for chunk in need_titles.chunks(80) {
        let url = format!("{}/projects?ids={}", api(), modrinth_jar::encode_uri_component(&js::stringify_strings(chunk)));
        if let Ok(Value::Array(projects)) = get_json(&url).await {
            for p in projects {
                let id = p.get("id").map(js::to_string).unwrap_or_else(|| "undefined".into());
                titles.insert(id, p.get("title").cloned().unwrap_or(Value::Null));
            }
        }
    }
    static JAR: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.jar$", true));
    for m in &mut mods {
        let Some(pid) = m.get("projectId").and_then(Value::as_str) else { continue };
        let Some(t) = titles.get(pid).filter(|t| js::truthy(Some(t))).cloned() else { continue };
        let title = m.get("title");
        let title_text = title.map_or_else(|| "undefined".into(), js::to_string);
        if JAR.is_match(&title_text) || title == m.get("id") {
            m.insert("title".into(), t);
        }
    }

    let count = |s: &str| mods.iter().filter(|m| m["status"] == s).count();
    let summary = json!({ "update": count("update"), "current": count("current"), "missing": count("missing"), "unknown": count("unknown") });
    json!({ "ok": true, "mcVersion": target, "mods": mods, "summary": summary })
}

fn remove_from_mods_dir(app_data: &str, file_name: &str, kind: Option<&Value>) {
    if file_name.is_empty() {
        return;
    }
    let sub = if kind.and_then(Value::as_str) == Some("resourcepack") { "resourcepacks" } else { "mods" };
    let mods_dir = js::path_join(&xclient_dir(app_data), sub);
    for name in [file_name.to_string(), format!("{file_name}.disabled")] {
        let p = js::path_join(&mods_dir, &name);
        if !Path::new(&p).is_dir() {
            let _ = std::fs::remove_file(&p);
        }
    }
}

/// `fs.rmSync(p, { force: true })`: missing is fine, a folder is an error.
fn rm_force(p: &str) -> Result<(), String> {
    match std::fs::symlink_metadata(p) {
        Err(_) => Ok(()),
        Ok(m) if m.is_dir() => Err(format!("Path is a directory: rm returned EISDIR (is a directory) {p}")),
        Ok(_) => std::fs::remove_file(p).map_err(|e| js::fs_error_message(&e, "rm", p)),
    }
}

fn net_message(e: &http::NetError) -> String {
    e.to_string()
}

/// payload: `{ mods, keepPaths }`; `log` gets the per-mod lines.
pub async fn migrate_mods_to_version(app_data: &str, payload: &Value, log: &mut dyn FnMut(String)) -> Result<Value, String> {
    let lib_dir = library_files_dir(app_data);
    std::fs::create_dir_all(&lib_dir).map_err(|e| js::fs_error_message(&e, "mkdir", &lib_dir))?;
    let keep: Vec<String> = payload
        .get("keepPaths")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|p| js::resolve(&js::to_string(p)).to_lowercase()).collect())
        .unwrap_or_default();
    let empty = Vec::new();
    let mods = payload.get("mods").and_then(Value::as_array).unwrap_or(&empty);
    let mut updated = Vec::new();
    let mut failed = Vec::new();
    let ua = vec![("User-Agent".to_string(), UA.to_string())];

    for m in mods {
        if !js::truthy(m.get("url")) || !js::truthy(m.get("toFile")) {
            continue;
        }
        let base = js::win32_basename(&js::to_string(&m["toFile"])).to_string();
        let dest = js::path_join(&lib_dir, &base);
        let want = m.get("sha1").filter(|v| js::truthy(Some(v))).map(js::to_string);
        let title = or_chain(&[m.get("title"), m.get("id")]).map_or_else(|| "undefined".into(), js::to_string);
        let attempt = async {
            let exists = Path::new(&dest).exists();
            let have = if exists && want.is_some() { Some(sha1_file(&dest).map_err(|e| js::fs_error_message(&e, "read", &dest))?) } else { None };
            if !exists || (want.is_some() && have != want) {
                http::download_file(&js::to_string(&m["url"]), Path::new(&dest), &ua, http::DOWNLOAD_IDLE).await.map_err(|e| net_message(&e))?;
                if let Some(w) = &want {
                    if sha1_file(&dest).ok().as_ref() != Some(w) {
                        let _ = rm_force(&dest);
                        return Err("download did not match Modrinth checksum".to_string());
                    }
                }
            }
            // Remove the outdated jar, unless it is the same file or another profile still uses it.
            if js::truthy(m.get("fromPath")) {
                let old = js::resolve(&js::to_string(&m["fromPath"]));
                if old.to_lowercase() != js::resolve(&dest).to_lowercase() {
                    let in_library = js::dirname(&old).to_lowercase() == js::resolve(&lib_dir).to_lowercase();
                    if in_library && !keep.contains(&old.to_lowercase()) {
                        rm_force(&old)?;
                    }
                }
            }
            let from = m.get("fromFile").filter(|v| js::truthy(Some(v))).map(js::to_string);
            if let Some(from) = &from {
                if *from != base {
                    remove_from_mods_dir(app_data, from, m.get("kind"));
                }
            }
            Ok(from)
        };
        match attempt.await {
            Ok(from) => {
                log(format!("[X Client] Updated {title} · {} → {base}", from.unwrap_or_else(|| "?".into())));
                let mut u = Map::new();
                set(&mut u, "id", m.get("id").cloned());
                u.insert("filePath".into(), json!(dest));
                u.insert("fileName".into(), json!(base));
                u.insert("version".into(), m.get("toVersion").filter(|v| js::truthy(Some(v))).cloned().unwrap_or(Value::Null));
                updated.push(Value::Object(u));
            }
            Err(message) => {
                log(format!("[X Client] Could not update {title}: {message}"));
                let mut f = Map::new();
                set(&mut f, "id", m.get("id").cloned());
                set(&mut f, "title", or_chain(&[m.get("title"), m.get("id")]).cloned());
                f.insert("message".into(), json!(message));
                failed.push(Value::Object(f));
            }
        }
    }

    let n = updated.len();
    let message = format!(
        "Updated {n} mod{}{}",
        if n == 1 { "" } else { "s" },
        if failed.is_empty() { String::new() } else { format!(" · {} failed", failed.len()) }
    );
    Ok(json!({ "ok": failed.is_empty(), "updated": updated, "failed": failed, "message": message }))
}

/// Disabled mods with no build for the new version: drop them from the game folder too.
pub fn remove_outdated_from_game(app_data: &str, file_names: &[String]) {
    for name in file_names {
        remove_from_mods_dir(app_data, name, None);
    }
}
