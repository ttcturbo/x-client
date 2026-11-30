//! Port of electron/cosmetics.cjs: the saved skins and capes library
//! (`.xclient\cosmetics\library.json` + the PNGs), importing from files, URLs and Modrinth,
//! favorites/renames, and the built-in X Client cape.
//!
//! The Electron app fetches skinmc.net textures through its Cloudflare-cleared browser session
//! first; the Rust side always uses the plain HTTP path that follows it.

use crate::{clock, js, privacy};
use serde_json::{Map, Value, json};
use sha1::{Digest, Sha1};
use std::path::Path;
use std::sync::LazyLock;

const LIBRARY_LIMIT: usize = 120;
const BUILTIN_CAPE_ID: &str = "builtin-xclient-cape";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/122.0.0.0 Safari/537.36";

type Res<T> = Result<T, String>;

/// Where things live: app data, and the folder holding `assets\x-client-cape.png`.
pub struct Paths {
    pub app_data: String,
    pub electron_dir: String,
}

impl Paths {
    pub fn root(&self) -> String {
        js::path_join(&self.app_data, r".xclient\cosmetics")
    }
    fn index_path(&self) -> String {
        js::path_join(&self.root(), "library.json")
    }
    fn sub(&self, kind: &str) -> String {
        js::path_join(&self.root(), if kind == "cape" { "capes" } else { "skins" })
    }
}

fn exists(p: &str) -> bool {
    Path::new(p).exists()
}

fn ensure_dirs(p: &Paths) -> Res<()> {
    for sub in ["skins", "capes", "cache"] {
        let d = js::path_join(&p.root(), sub);
        // Node's recursive mkdir: EEXIST when the folder itself is a file, ENOTDIR when a
        // parent is (create_dir_all reports both as "already exists").
        crate::cape_review::mkdir_p(Path::new(&d))?;
    }
    Ok(())
}

struct Index {
    skins: Vec<Value>,
    capes: Vec<Value>,
}

impl Index {
    fn list(&mut self, kind: &str) -> &mut Vec<Value> {
        if kind == "cape" { &mut self.capes } else { &mut self.skins }
    }
}

fn load_index(p: &Paths) -> Res<Index> {
    ensure_dirs(p)?;
    let file = p.index_path();
    if !exists(&file) {
        return Ok(Index { skins: vec![], capes: vec![] });
    }
    let raw = std::fs::read(&file).ok().and_then(|b| privacy::parse_utf8_json(&b));
    let arr = |k: &str| raw.as_ref().and_then(|r| r.get(k)).and_then(Value::as_array).cloned().unwrap_or_default();
    Ok(Index { skins: arr("skins"), capes: arr("capes") })
}

fn save_index(p: &Paths, index: &Index) -> Res<()> {
    ensure_dirs(p)?;
    let file = p.index_path();
    let body = js::stringify(&json!({ "skins": index.skins, "capes": index.capes }), 2);
    std::fs::write(&file, body).map_err(|e| js::fs_error_message(&e, "open", &file))
}

/// `item.id` / `item.favorite` on a null entry throws in Node; the same calls fail here.
fn no_nulls(list: &[Value]) -> Res<()> {
    if list.iter().any(Value::is_null) { Err("TypeError: Cannot read properties of null".into()) } else { Ok(()) }
}

fn to_data_url(file: &str) -> Res<String> {
    let buf = std::fs::read(file).map_err(|e| js::fs_error_message(&e, "open", file))?;
    Ok(format!("data:image/png;base64,{}", crate::cape_gallery::base64(&buf)))
}

fn sha1_hex(data: &[u8]) -> String {
    Sha1::digest(data).iter().map(|b| format!("{b:02x}")).collect()
}

/// `path.extname(p)` (win32).
fn extname(p: &str) -> &str {
    let base = js::win32_basename(p);
    match base.rfind('.') {
        Some(i) if i > 0 => &base[i..],
        _ => "",
    }
}

/// `path.basename(p, ext)`.
fn basename_without(p: &str, ext: &str) -> String {
    let base = js::win32_basename(p);
    match base.strip_suffix(ext) {
        Some(stem) if !ext.is_empty() && !stem.is_empty() => stem.to_string(),
        _ => base.to_string(),
    }
}

fn or_value(v: Option<&Value>, fallback: Value) -> Value {
    v.filter(|x| js::truthy(Some(x))).cloned().unwrap_or(fallback)
}

fn variant_of(v: Option<&Value>) -> Option<Value> {
    v.filter(|x| js::truthy(Some(x))).map(|x| json!(if x.as_str() == Some("slim") { "slim" } else { "classic" }))
}

fn entry_from_file(kind: &str, file: &str, meta: &Map<String, Value>) -> Res<Map<String, Value>> {
    let now = clock::now_ms();
    let id = match meta.get("id").filter(|v| js::truthy(Some(v))) {
        Some(v) => v.clone(),
        None => json!(format!("{kind}-{}", &sha1_hex(format!("{file}{}", js::number_to_string(now)).as_bytes())[..10])),
    };
    let mut e = Map::new();
    e.insert("id".into(), id);
    e.insert("kind".into(), json!(kind));
    e.insert("title".into(), or_value(meta.get("title"), json!(basename_without(file, extname(file)))));
    e.insert("filePath".into(), json!(file));
    e.insert("source".into(), or_value(meta.get("source"), json!("local")));
    e.insert("projectId".into(), or_value(meta.get("projectId"), Value::Null));
    e.insert("addedAt".into(), json!(now));
    if let Some(v) = variant_of(meta.get("variant")) {
        e.insert("variant".into(), v);
    }
    if let Some(h) = meta.get("hash").filter(|v| js::truthy(Some(v))) {
        e.insert("hash".into(), h.clone());
    }
    e.insert("dataUrl".into(), json!(to_data_url(file)?));
    Ok(e)
}

/// `item.hash`, computed (and kept on the item) when missing.
fn entry_hash(item: &mut Value) -> String {
    if let Some(h) = item.get("hash").filter(|v| js::truthy(Some(v))) {
        return js::to_string(h);
    }
    let path = js::or_empty(item.get("filePath"));
    let h = std::fs::read(&path).map(|b| sha1_hex(&b)).unwrap_or_default();
    if let Some(m) = item.as_object_mut() {
        m.insert("hash".into(), json!(h));
    }
    h
}

/// Favorites and the built-in cape always stay; everything else keeps the newest 120.
fn trim_list(list: Vec<Value>) -> Res<Vec<Value>> {
    no_nulls(&list)?;
    let mut kept = 0;
    Ok(list
        .into_iter()
        .filter(|item| {
            if js::truthy(item.get("favorite")) || item.get("source").and_then(Value::as_str) == Some("builtin") {
                return true;
            }
            kept += 1;
            kept <= LIBRARY_LIMIT
        })
        .collect())
}

/// Add a freshly written texture; the same picture saved again reuses its entry.
fn add_to_library(p: &Paths, kind: &str, dest: &str, meta: &Map<String, Value>) -> Res<Value> {
    let buf = std::fs::read(dest).map_err(|e| js::fs_error_message(&e, "open", dest))?;
    let hash = sha1_hex(&buf);
    let mut index = load_index(p)?;
    let list = index.list(kind);
    let mut existing = None;
    for (i, item) in list.iter_mut().enumerate() {
        let fp = js::or_empty(item.get("filePath"));
        if !fp.is_empty() && fp != dest && exists(&fp) && entry_hash(item) == hash {
            existing = Some(i);
            break;
        }
    }
    let entry: Value = match existing {
        Some(i) => {
            if !Path::new(dest).is_dir() {
                let _ = std::fs::remove_file(dest);
            }
            let mut e = list.remove(i);
            if let Some(v) = variant_of(meta.get("variant")) {
                if !js::truthy(e.get("variant")) {
                    e["variant"] = v;
                }
            }
            e["usedAt"] = json!(clock::now_ms());
            list.insert(0, e.clone());
            e
        }
        None => {
            let mut m = meta.clone();
            m.insert("hash".into(), json!(hash));
            let mut e = entry_from_file(kind, dest, &m)?;
            e.remove("dataUrl");
            let e = Value::Object(e);
            list.insert(0, e.clone());
            e
        }
    };
    index.skins = trim_list(std::mem::take(&mut index.skins))?;
    index.capes = trim_list(std::mem::take(&mut index.capes))?;
    save_index(p, &index)?;
    let mut out = entry;
    out["kind"] = json!(kind);
    out["dataUrl"] = json!(to_data_url(&js::or_empty(out.get("filePath")))?);
    out["reused"] = json!(existing.is_some());
    Ok(out)
}

/// Copy the bundled X Client cape in and keep its entry first in the cape list.
pub fn ensure_builtin_capes(p: &Paths) -> Res<()> {
    let bundled = js::path_join(&p.electron_dir, r"assets\x-client-cape.png");
    if !exists(&bundled) {
        return Ok(());
    }
    ensure_dirs(p)?;
    let dest = js::path_join(&p.sub("cape"), "x-client-cape.png");
    if std::fs::copy(&bundled, &dest).is_err() {
        return Ok(());
    }
    let mut index = load_index(p)?;
    no_nulls(&index.capes)?;
    let idx = index.capes.iter().position(|c| c.get("id").and_then(Value::as_str) == Some(BUILTIN_CAPE_ID));
    let added_at = match idx {
        Some(i) => or_value(index.capes[i].get("addedAt"), json!(clock::now_ms())),
        None => json!(clock::now_ms()),
    };
    let fresh = json!({
        "id": BUILTIN_CAPE_ID, "kind": "cape", "title": "X Client", "filePath": dest,
        "source": "builtin", "projectId": null, "addedAt": added_at,
    });
    match idx {
        Some(i) => {
            let mut merged = match &index.capes[i] {
                Value::Object(m) => m.clone(),
                _ => Map::new(),
            };
            for (k, v) in fresh.as_object().unwrap() {
                merged.insert(k.clone(), v.clone());
            }
            index.capes[i] = Value::Object(merged);
            if i > 0 {
                let item = index.capes.remove(i);
                index.capes.insert(0, item);
            }
        }
        None => index.capes.insert(0, fresh),
    }
    save_index(p, &index)
}

pub fn list_cosmetics(p: &Paths) -> Res<Value> {
    ensure_builtin_capes(p)?;
    let index = load_index(p)?;
    let hydrate = |items: &[Value], kind: &str| -> Res<Vec<Value>> {
        let mut out = Vec::new();
        for item in items {
            let fp = js::or_empty(item.get("filePath"));
            if fp.is_empty() || !exists(&fp) {
                continue;
            }
            let mut m = item.as_object().cloned().unwrap_or_default();
            m.insert("kind".into(), json!(kind));
            m.insert("dataUrl".into(), json!(to_data_url(&fp)?));
            out.push(Value::Object(m));
        }
        Ok(out)
    };
    Ok(json!({ "ok": true, "skins": hydrate(&index.skins, "skin")?, "capes": hydrate(&index.capes, "cape")? }))
}

/// `{ ...result, ...listCosmetics(app) }`.
fn with_list(p: &Paths, mut result: Value) -> Res<Value> {
    let list = list_cosmetics(p)?;
    for (k, v) in list.as_object().unwrap() {
        result[k] = v.clone();
    }
    Ok(result)
}

/// Star / unstar, remember the model, or rename a saved skin or cape.
pub fn update_cosmetic(p: &Paths, opts: &Value) -> Res<Value> {
    let kind = if opts.get("kind").and_then(Value::as_str) == Some("cape") { "cape" } else { "skin" };
    let mut index = load_index(p)?;
    let id = opts.get("id");
    let list = index.list(kind);
    no_nulls(list)?;
    let Some(item) = list.iter_mut().find(|i| i.get("id") == id || (i.get("id").is_none() && id.is_none())) else {
        return with_list(p, json!({ "ok": false, "message": "That item is no longer saved." }));
    };
    let favorite = opts.get("favorite").and_then(Value::as_bool);
    if let (Some(f), Some(m)) = (favorite, item.as_object_mut()) {
        m.insert("favorite".into(), json!(f));
    }
    if let Some(v) = opts.get("variant").and_then(Value::as_str).filter(|v| *v == "slim" || *v == "classic") {
        if let Some(m) = item.as_object_mut() {
            m.insert("variant".into(), json!(v));
        }
    }
    if let Some(t) = opts.get("title").and_then(Value::as_str).map(js::trim).filter(|t| !t.is_empty()) {
        if let Some(m) = item.as_object_mut() {
            m.insert("title".into(), json!(js::utf16_prefix(t, 48)));
        }
    }
    let title = js::template(item.get("title"));
    save_index(p, &index)?;
    let message = match favorite {
        Some(true) => format!("Added “{title}” to favorites"),
        Some(false) => format!("Removed “{title}” from favorites"),
        None => "Saved".into(),
    };
    with_list(p, json!({ "ok": true, "message": message }))
}

/// `[^\w.-]+` → `_`.
fn safe_name(s: &str) -> String {
    static RE: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"[^\w.-]+", false));
    RE.replace_all(s, "_").into_owned()
}

fn saved_message(kind: &str, title: &Value) -> String {
    let t = js::template(Some(title));
    if kind == "cape" { format!("Saved cape “{t}”") } else { format!("Saved skin “{t}”") }
}

fn imported(p: &Paths, entry: Value, message: String) -> Res<Value> {
    let fp = entry["filePath"].clone();
    with_list(p, json!({ "ok": true, "entry": entry, "filePath": fp, "message": message }))
}

/// The given keys of `opts` that are present (entryFromFile applies the `||` defaults).
fn meta_from(opts: &Value, keys: &[&str]) -> Map<String, Value> {
    keys.iter().filter_map(|k| opts.get(*k).map(|v| (k.to_string(), v.clone()))).collect()
}

/// Import a .png from disk into the library.
pub fn import_cosmetic_file(p: &Paths, opts: &Value) -> Res<Value> {
    let file = js::or_empty(opts.get("filePath"));
    if file.is_empty() || !exists(&file) {
        return Ok(json!({ "ok": false, "message": "File not found." }));
    }
    if extname(&file).to_lowercase() != ".png" {
        return Ok(json!({ "ok": false, "message": "Please choose a .png file." }));
    }
    let kind = if opts.get("kind").and_then(Value::as_str) == Some("cape") { "cape" } else { "skin" };
    ensure_dirs(p)?;
    let base = format!("{}-{}", js::number_to_string(clock::now_ms()), safe_name(js::win32_basename(&file)));
    let dest = js::path_join(&p.sub(kind), &if base.ends_with(".png") { base } else { format!("{base}.png") });
    std::fs::copy(&file, &dest).map_err(|e| js::fs_error_message(&e, "copyfile", &file))?;
    let meta = meta_from(opts, &["title", "source", "projectId", "variant"]);
    let entry = add_to_library(p, kind, &dest, &meta)?;
    let msg = saved_message(kind, &entry["title"]);
    imported(p, entry, msg)
}

pub fn remove_cosmetic(p: &Paths, opts: &Value) -> Res<Value> {
    let kind = if opts.get("kind").and_then(Value::as_str) == Some("cape") { "cape" } else { "skin" };
    let mut index = load_index(p)?;
    let id = opts.get("id");
    let list = index.list(kind);
    no_nulls(list)?;
    let same = |i: &Value| i.get("id") == id || (i.get("id").is_none() && id.is_none());
    let item = list.iter().find(|i| same(i)).cloned();
    if item.as_ref().and_then(|i| i.get("source")).and_then(Value::as_str) == Some("builtin") || id.and_then(Value::as_str) == Some(BUILTIN_CAPE_ID) {
        return with_list(p, json!({ "ok": false, "message": "The X Client cape can’t be removed." }));
    }
    list.retain(|i| !same(i));
    save_index(p, &index)?;
    let fp = js::or_empty(item.as_ref().and_then(|i| i.get("filePath")));
    if !fp.is_empty() && exists(&fp) && !Path::new(&fp).is_dir() {
        let _ = std::fs::remove_file(&fp);
    }
    with_list(p, json!({ "ok": true, "message": "Removed from library" }))
}

// ---------------------------------------------------------------------------------------
// Downloads

/// The parity harness sends fixed hosts to a local fake server.
fn via(url: &str) -> String {
    match std::env::var("XCLIENT_HOST_PROXY") {
        Ok(p) if !p.is_empty() => url.strip_prefix("https://").map_or_else(|| url.to_string(), |rest| format!("{p}/{rest}")),
        _ => url.to_string(),
    }
}

fn modrinth_api() -> String {
    std::env::var("XCLIENT_MODRINTH_API").unwrap_or_else(|_| "https://api.modrinth.com".into())
}

/// GET following redirects; the Referer is skinmc's for skinmc hosts, else minecraftskins'.
async fn download_buffer(url: &str) -> Res<Vec<u8>> {
    static CLIENT: LazyLock<reqwest::Client> =
        LazyLock::new(|| reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).no_proxy().build().expect("client"));
    let mut current = via(url);
    for _ in 0..=8 {
        let host = reqwest::Url::parse(&current).ok().and_then(|u| u.host_str().map(str::to_string)).unwrap_or_default();
        let referer = if host.contains("skinmc.net") { "https://skinmc.net/capes/custom" } else { "https://www.minecraftskins.com/" };
        let res = CLIENT
            .get(&current)
            .header("User-Agent", UA)
            .header("Accept", "*/*")
            .header("Referer", referer)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = res.status().as_u16();
        let location = res.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()).map(str::to_string);
        if let Some(loc) = location.filter(|_| (300..400).contains(&status)) {
            current = reqwest::Url::parse(&current).and_then(|b| b.join(&loc)).map_err(|e| e.to_string())?.to_string();
            continue;
        }
        if status >= 400 {
            return Err(format!("Download failed ({status})"));
        }
        return res.bytes().await.map(|b| b.to_vec()).map_err(|_| "aborted".to_string());
    }
    Err("Too many redirects".into())
}

fn is_png(buf: &[u8]) -> bool {
    buf.first() == Some(&0x89) && buf.get(1) == Some(&0x50)
}

fn dims(buf: &[u8]) -> Option<(f64, f64)> {
    if buf.len() < 24 || !is_png(buf) {
        return None;
    }
    let w = u32::from_be_bytes(buf[16..20].try_into().unwrap()) as f64;
    let h = u32::from_be_bytes(buf[20..24].try_into().unwrap()) as f64;
    Some((w, h))
}

pub fn png_looks_like_skin(buf: &[u8]) -> bool {
    let Some((w, h)) = dims(buf) else { return false };
    if w < 64.0 || h < 32.0 {
        return false;
    }
    if w != h && w * 2.0 != h && h * 2.0 != w && w != h * 2.0 && !(w == h || w == h * 2.0 || h == w * 2.0) {
        return false;
    }
    w <= 1024.0 && h <= 1024.0
}

pub fn png_looks_like_cape(buf: &[u8]) -> bool {
    let Some((w, h)) = dims(buf) else { return false };
    if w >= 22.0 && h >= 17.0 && w <= 1024.0 && h <= 1024.0 {
        return true;
    }
    w >= 64.0 && w <= 1024.0 && h > w / 2.0 && h % (w / 2.0) == 0.0 && h / (w / 2.0) <= 128.0
}

/// The texture in a zip that best fits `prefer` (by name, shape, then shallow paths).
fn pick_png_from_zip(buf: &[u8], prefer: &str) -> Res<Option<(String, Vec<u8>)>> {
    use std::io::Read;
    static CAPE: LazyLock<regex::Regex> = LazyLock::new(|| js::regex("cape", false));
    static SKIN: LazyLock<regex::Regex> = LazyLock::new(|| js::regex("skin|player|entity/player", false));
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(buf)).map_err(|e| format!("Invalid or unsupported zip format: {e}"))?;
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = String::from_utf8_lossy(f.name_raw()).into_owned();
        if name.ends_with('/') || name.ends_with('\\') || !name.to_lowercase().ends_with(".png") {
            continue;
        }
        let mut data = Vec::new();
        f.read_to_end(&mut data).map_err(|e| e.to_string())?;
        entries.push((name, data));
    }
    if entries.is_empty() {
        return Ok(None);
    }
    let mut scored: Vec<(usize, f64)> = entries
        .iter()
        .enumerate()
        .map(|(i, (name, data))| {
            let lower = name.to_lowercase();
            let mut score = 0.0;
            if prefer == "cape" {
                if CAPE.is_match(&lower) {
                    score += 50.0;
                }
                if png_looks_like_cape(data) {
                    score += 20.0;
                }
            } else {
                if SKIN.is_match(&lower) {
                    score += 50.0;
                }
                if png_looks_like_skin(data) {
                    score += 30.0;
                }
                if png_looks_like_cape(data) && !png_looks_like_skin(data) {
                    score -= 10.0;
                }
            }
            score -= lower.split('/').count() as f64;
            (i, score)
        })
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap());
    let (best, score) = scored[0];
    let pick = if score < 5.0 { 0 } else { best };
    Ok(Some(entries.swap_remove(pick)))
}

/// A Modrinth project's texture (PNG, or the best PNG in its zip) into the library.
pub async fn import_from_modrinth(p: &Paths, opts: &Value) -> Res<Value> {
    let project = opts.get("projectId").filter(|v| js::truthy(Some(v)));
    let Some(project) = project else { return Ok(json!({ "ok": false, "message": "Missing project id" })) };
    let project_text = js::to_string(project);
    let kind = if opts.get("kind").and_then(Value::as_str) == Some("cape") { "cape" } else { "skin" };
    ensure_dirs(p)?;
    let url = format!("{}/v2/project/{}/version", modrinth_api(), crate::modrinth_jar::encode_uri_component(&project_text));
    let body = download_buffer(&url).await?;
    let versions: Value = serde_json::from_str(&String::from_utf8_lossy(&body)).map_err(|e| format!("SyntaxError: {e}"))?;
    let Some(version) = versions.as_array().and_then(|v| v.first()).cloned() else {
        return Ok(json!({ "ok": false, "message": "No files found on Modrinth for this project." }));
    };
    if version.is_null() {
        return Err("TypeError: version is null".into());
    }
    static EXT: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.(png|zip)$", true));
    let files = version.get("files").and_then(Value::as_array).cloned().unwrap_or_default();
    let name_of = |f: &Value| if js::truthy(f.get("filename")) { js::to_string(&f["filename"]) } else { js::or_empty(f.get("url")) };
    let file = files
        .iter()
        .find(|f| js::truthy(f.get("primary")))
        .or_else(|| files.iter().find(|f| EXT.is_match(&name_of(f))))
        .or(files.first());
    let Some(file) = file.filter(|f| js::truthy(f.get("url"))) else {
        return Ok(json!({ "ok": false, "message": "Modrinth project has no downloadable file." }));
    };
    let buf = download_buffer(&js::to_string(&file["url"])).await?;
    let lower = name_of(file).to_lowercase();
    let (png, png_name) = if lower.ends_with(".png") || is_png(&buf) {
        let n = if js::truthy(file.get("filename")) { js::to_string(&file["filename"]) } else { "texture.png".into() };
        (buf, js::win32_basename(&n).to_string())
    } else if lower.ends_with(".zip") || buf.first() == Some(&0x50) {
        match pick_png_from_zip(&buf, kind)? {
            Some((name, data)) => (data, js::win32_basename(&name).to_string()),
            None => return Ok(json!({ "ok": false, "message": "No PNG textures found inside that Modrinth file." })),
        }
    } else {
        return Ok(json!({ "ok": false, "message": "Unsupported Modrinth file type (need PNG or ZIP)." }));
    };
    let dest = js::path_join(&p.sub(kind), &format!("{}-{}", js::number_to_string(clock::now_ms()), safe_name(&png_name)));
    std::fs::write(&dest, &png).map_err(|e| js::fs_error_message(&e, "open", &dest))?;
    let title = opts.get("title").filter(|v| js::truthy(Some(v))).or_else(|| version.get("name").filter(|v| js::truthy(Some(v)))).cloned().unwrap_or(project.clone());
    let mut meta = Map::new();
    meta.insert("title".into(), title);
    meta.insert("source".into(), json!("modrinth"));
    meta.insert("projectId".into(), project.clone());
    let entry = add_to_library(p, kind, &dest, &meta)?;
    let t = js::template(entry.get("title"));
    let msg = if kind == "cape" { format!("Imported cape “{t}” from Modrinth (preview in X Client)") } else { format!("Imported skin “{t}” from Modrinth") };
    imported(p, entry, msg)
}

/// `Buffer.from(s, 'base64')`: stops at the first `=`, a lone trailing character is dropped.
fn base64_node(s: &str) -> Vec<u8> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32)
    };
    let digits: Vec<u32> = s.bytes().take_while(|b| *b != b'=').filter_map(val).collect();
    let mut out = Vec::new();
    for chunk in digits.chunks(4) {
        let mut n = 0u32;
        for (i, d) in chunk.iter().enumerate() {
            n |= d << (18 - 6 * i);
        }
        let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        out.extend_from_slice(&bytes[..chunk.len().saturating_sub(1)]);
    }
    out
}

/// A texture from an https URL (no local/private hosts) or a PNG data URL, into the library.
pub async fn import_from_url(p: &Paths, opts: &Value) -> Res<Value> {
    static DATA: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^data:image/png;base64,([A-Za-z0-9+/=]+)$", false));
    static MOJANG: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^http://textures\.minecraft\.net/", true));
    static WEB: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^https?://", true));
    static PRIVATE: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^(10\.|192\.168\.|172\.(1[6-9]|2\d|3[0-1])\.|169\.254\.)", false));
    let kind = if opts.get("kind").and_then(Value::as_str) == Some("cape") { "cape" } else { "skin" };
    let raw = js::trim(&js::or_empty(opts.get("url"))).to_string();
    let data = DATA.captures(&raw).map(|c| c[1].to_string());
    let url = MOJANG.replace(&raw, "https://textures.minecraft.net/").into_owned();
    if data.is_none() {
        if !WEB.is_match(&url) {
            return Ok(json!({ "ok": false, "message": "Invalid texture URL." }));
        }
        let Ok(parsed) = reqwest::Url::parse(&url) else { return Ok(json!({ "ok": false, "message": "Invalid texture URL." })) };
        if parsed.scheme() != "https" {
            return Ok(json!({ "ok": false, "message": "Texture URLs must use HTTPS." }));
        }
        let host = parsed.host_str().unwrap_or("").to_lowercase();
        if host == "localhost" || host == "127.0.0.1" || host == "::1" || host.ends_with(".local") || PRIVATE.is_match(&host) {
            return Ok(json!({ "ok": false, "message": "Texture URL host is not allowed." }));
        }
    }
    ensure_dirs(p)?;
    let buf = match &data {
        Some(b64) => base64_node(b64),
        None => download_buffer(&url).await?,
    };
    if !is_png(&buf) {
        return Ok(json!({ "ok": false, "message": "URL did not return a PNG texture." }));
    }
    let title_v = opts.get("title").filter(|v| js::truthy(Some(v)));
    let safe_title: String = {
        let s = safe_name(&title_v.map_or_else(|| kind.to_string(), js::to_string));
        js::utf16_prefix(&s, 40).to_string()
    };
    let dest = js::path_join(&p.sub(kind), &format!("{}-{safe_title}.png", js::number_to_string(clock::now_ms())));
    std::fs::write(&dest, &buf).map_err(|e| js::fs_error_message(&e, "open", &dest))?;
    let mut meta = Map::new();
    meta.insert("title".into(), title_v.cloned().unwrap_or(json!(safe_title)));
    meta.insert("source".into(), opts.get("source").cloned().unwrap_or(json!("url")));
    if let Some(v) = opts.get("variant") {
        meta.insert("variant".into(), v.clone());
    }
    let entry = add_to_library(p, kind, &dest, &meta)?;
    let msg = saved_message(kind, &entry["title"]);
    imported(p, entry, msg)
}
