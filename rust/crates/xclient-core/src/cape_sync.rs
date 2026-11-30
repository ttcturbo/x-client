//! Port of electron/capeSync.cjs: wearing a custom cape (Cape Provider's local files, Essential's
//! cosmetics switch, the saved active cape) and sending it for review (cape_review), plus the
//! "on X Client" presence heartbeat on exorcism.site and the legacy Supabase presence file.
//!
//! Sign-in isn't ported yet (auth.cjs), so the app hands in `get_launch_auth` (for the review)
//! and `get_account_info` (the player name when none is given): each answers like the Node call,
//! `Err` being a thrown error's message.
//!
//! Node's `process.resourcesPath` and `__dirname` (where a packaged build may ship
//! `cape-upload.key`) are `resource_dirs`.
//!
//! JS semantics kept on purpose: `||` truthiness, `String()` of odd values, the state file
//! replaced (not merged) on every save, and Node's error texts where Node throws.

use crate::{cape_review, clock, js};
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU16, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

pub const SUPABASE_URL: &str = "https://mtljucgqbhnptxncxapl.supabase.co";
pub const BUCKET: &str = "xclient-capes";
const DEFAULT_PRESENCE_API: &str = "https://exorcism.site/xclient/presence";

/// 1×1 PNG: the cape bucket rejects JSON, so presence is an image object.
const PRESENCE_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00,
    0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1f, 0x15, 0xc4, 0x89, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x44, 0x41, 0x54, 0x78, 0xda, 0x63,
    0xfc, 0xcf, 0xc0, 0xf0, 0x1f, 0x00, 0x05, 0x05, 0x02, 0x00, 0x5f, 0xc8, 0xf1, 0xd2, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44,
    0xae, 0x42, 0x60, 0x82,
];

/// `String(uuid || '').replace(/-/g, '').toLowerCase().trim()`.
pub fn normalize_uuid(uuid: Option<&Value>) -> String {
    let s = js::or_empty(uuid).replace('-', "").to_lowercase();
    js::trim(&s).to_string()
}

/// UUID with hyphens (Cape Provider `$id`), or `''` when it isn't 32 hex digits.
pub fn format_uuid(uuid: Option<&Value>) -> String {
    let id = normalize_uuid(uuid);
    if id.len() != 32 || !id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return String::new();
    }
    format!("{}-{}-{}-{}-{}", &id[..8], &id[8..12], &id[12..16], &id[16..20], &id[20..])
}

/// The moderated public cape URL (approved capes only).
pub fn public_cape_url(uuid: Option<&Value>) -> String {
    let dashed = format_uuid(uuid);
    if dashed.is_empty() { dashed } else { format!("{}/capes/{dashed}.png", cape_review::api_base()) }
}

pub fn cape_provider_uri_template() -> String {
    cape_review::cape_provider_uri_template()
}

fn presence_object_key(uuid: Option<&Value>) -> String {
    let dashed = format_uuid(uuid);
    if dashed.is_empty() { dashed } else { format!("presence/{dashed}.png") }
}

pub fn public_presence_url(uuid: Option<&Value>) -> String {
    let key = presence_object_key(uuid);
    if key.is_empty() { key } else { format!("{SUPABASE_URL}/storage/v1/object/public/{BUCKET}/{key}") }
}

fn xclient_dir(app_data: &str) -> String {
    js::path_join(app_data, ".xclient")
}

fn state_path(app_data: &str) -> String {
    js::path_join(&xclient_dir(app_data), "cape-sync.json")
}

fn upload_key_path(app_data: &str) -> String {
    js::path_join(&xclient_dir(app_data), "cape-upload.key")
}

pub fn active_cape_path(app_data: &str) -> String {
    js::path_join(&js::path_join(&xclient_dir(app_data), "cosmetics"), "active-cape.png")
}

/// `fs.readFileSync(p, 'utf8')`: a folder is EISDIR (Node names no path for a read).
pub(crate) fn read_text(p: &str) -> Result<String, String> {
    read_bytes(p).map(|b| String::from_utf8_lossy(&b).into_owned())
}

pub(crate) fn read_bytes(p: &str) -> Result<Vec<u8>, String> {
    if Path::new(p).is_dir() {
        return Err("EISDIR: illegal operation on a directory, read".into());
    }
    std::fs::read(p).map_err(|e| js::fs_error_message(&e, "open", p))
}

/// `fs.writeFileSync(p, data)`.
pub(crate) fn write_file(p: &str, data: &[u8]) -> Result<(), String> {
    if Path::new(p).is_dir() {
        return Err(format!("EISDIR: illegal operation on a directory, open '{p}'"));
    }
    std::fs::write(p, data).map_err(|e| js::fs_error_message(&e, "open", p))
}

pub(crate) fn mkdir_p(dir: &str) -> Result<(), String> {
    cape_review::mkdir_p(Path::new(dir))
}

/// `fs.existsSync(p)` (a folder counts).
pub(crate) fn exists(p: &str) -> bool {
    !p.is_empty() && Path::new(p).exists()
}

/// `fs.rmSync(p, { recursive: true, force: true })` with errors ignored.
fn rm_rf(p: &str) {
    let path = Path::new(p);
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => {
            let _ = std::fs::remove_dir_all(path);
        }
        Ok(_) => {
            let _ = std::fs::remove_file(path);
        }
        Err(_) => {}
    }
}

/// Write `key` (trimmed) to `.xclient/cape-upload.key` unless that path already exists.
pub fn ensure_upload_key(app_data: &str, key: &str) -> Result<(), String> {
    if key.is_empty() {
        return Ok(());
    }
    let p = upload_key_path(app_data);
    mkdir_p(&js::dirname(&p))?;
    if !exists(&p) {
        write_file(&p, js::trim(key).as_bytes())?;
    }
    Ok(())
}

/// Upload credential for the legacy presence file: XCLIENT_CAPE_UPLOAD_KEY, then
/// `.xclient/cape-upload.key`, then a key shipped beside the app (copied into `.xclient`).
pub fn upload_key(app_data: &str, resource_dirs: &[PathBuf]) -> String {
    if let Ok(k) = std::env::var("XCLIENT_CAPE_UPLOAD_KEY")
        && !k.is_empty()
    {
        return k;
    }
    let p = upload_key_path(app_data);
    if exists(&p)
        && let Ok(text) = read_text(&p)
    {
        return js::trim(&text).to_string();
    }
    for dir in resource_dirs {
        let c = js::path_join(&dir.to_string_lossy(), "cape-upload.key");
        if !exists(&c) {
            continue;
        }
        let Ok(text) = read_text(&c) else { return String::new() };
        let key = js::trim(&text).to_string();
        if !key.is_empty() {
            return match ensure_upload_key(app_data, &key) {
                Ok(()) => key,
                Err(_) => String::new(),
            };
        }
    }
    String::new()
}

fn default_state() -> Map<String, Value> {
    let mut m = Map::new();
    m.insert("activeCapeId".into(), Value::Null);
    m.insert("activeFilePath".into(), Value::Null);
    m
}

/// `{ activeCapeId: null, activeFilePath: null, ...JSON.parse(file) }`, the defaults alone when
/// the file is missing or unreadable.
fn load_state(app_data: &str) -> Map<String, Value> {
    let mut m = default_state();
    let file = state_path(app_data);
    if !exists(&file) {
        return m;
    }
    let Ok(text) = read_text(&file) else { return m };
    let Ok(v) = serde_json::from_str::<Value>(&text) else { return m };
    for (k, v) in js::spread(Some(&v)) {
        m.insert(k, v);
    }
    m
}

fn save_state(app_data: &str, state: Value) -> Result<(), String> {
    let p = state_path(app_data);
    mkdir_p(&js::dirname(&p))?;
    write_file(&p, js::stringify(&state, 2).as_bytes())
}

/// Test hook: the byte a fresh presence install key is made of (instead of random bytes).
static TEST_RANDOM: AtomicU16 = AtomicU16::new(0);

pub fn set_test_random_byte(b: Option<u8>) {
    TEST_RANDOM.store(b.map_or(0, |b| 0x100 | b as u16), Ordering::SeqCst);
}

/// Random key for this install; the site lets only it refresh or remove this player's X.
fn presence_install_key(app_data: &str) -> String {
    let file = js::path_join(&xclient_dir(app_data), "presence-install.key");
    if let Ok(text) = read_text(&file) {
        let t = js::trim(&text);
        if js::utf16_len(t) >= 32 {
            return t.to_string();
        }
    }
    let mut bytes = [0u8; 32];
    match TEST_RANDOM.load(Ordering::SeqCst) {
        0 => getrandom::fill(&mut bytes).expect("random bytes"),
        v => bytes.fill(v as u8),
    }
    let key: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    if mkdir_p(&js::dirname(&file)).is_ok() {
        let _ = write_file(&file, key.as_bytes());
    }
    key
}

fn presence_api() -> String {
    std::env::var("XCLIENT_PRESENCE_API").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| DEFAULT_PRESENCE_API.into())
}

/// Fixed hosts go to the parity harness's fake server when it sets XCLIENT_HOST_PROXY.
pub(crate) fn via(url: &str) -> String {
    match std::env::var("XCLIENT_HOST_PROXY") {
        Ok(proxy) if !proxy.is_empty() => match url.strip_prefix("https://") {
            Some(rest) => format!("{proxy}/{rest}"),
            None => url.to_string(),
        },
        _ => url.to_string(),
    }
}

/// Like undici's `fetch`: redirects followed (20), user agent overridden per request.
static FETCH: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::limited(20))
        .build()
        .expect("http client")
});

/// Like Node's `http.request`: no redirects of its own, no user agent.
static RAW: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none()).build().expect("http client")
});

/// What `sitePresence` sends, worked out up front: Node makes the install key before its first
/// `await`, which matters for `clearPresence` (it doesn't wait for the site).
fn site_presence_request(app_data: &str, uuid: Option<&Value>, remove: bool) -> Option<String> {
    let id = format_uuid(uuid);
    if id.is_empty() {
        return None;
    }
    let key = presence_install_key(app_data);
    Some(js::stringify(&json!({ "uuid": id, "key": key, "remove": remove }), 0))
}

async fn send_site_presence(body: Option<String>) -> (bool, u16) {
    let Some(body) = body else { return (false, 0) };
    let req = FETCH
        .post(presence_api())
        .header("Content-Type", "application/json")
        .header("User-Agent", "X-Client")
        .timeout(Duration::from_secs(10))
        .body(body);
    match req.send().await {
        Ok(res) => {
            let status = res.status().as_u16();
            // undici reads the body before the timeout's signal is let go; the status is all
            // that's used.
            let _ = res.bytes().await;
            ((200..300).contains(&status), status)
        }
        Err(_) => (false, 0),
    }
}

/// `requestBuffer`: Node's http(s).request, following up to 8 redirects with the same method
/// and body. `Err` where Node rejects.
async fn request_buffer(url: &str, method: &str, headers: &[(&str, &str)], body: Option<&[u8]>) -> Result<u16, String> {
    let mut current = reqwest::Url::parse(url).map_err(|_| "Invalid URL".to_string())?;
    let method = reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| e.to_string())?;
    let mut redirects = 0;
    loop {
        if redirects > 8 {
            return Err("Too many redirects".into());
        }
        let mut req = RAW.request(method.clone(), current.clone());
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        if let Some(b) = body {
            req = req.body(b.to_vec());
        }
        let res = req.send().await.map_err(|e| e.to_string())?;
        let status = res.status().as_u16();
        let location = res.headers().get("location").map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned());
        if (300..400).contains(&status)
            && let Some(loc) = location.filter(|l| !l.is_empty())
        {
            current = current.join(&loc).map_err(|_| "Invalid URL".to_string())?;
            redirects += 1;
            continue;
        }
        res.bytes().await.map_err(|e| e.to_string())?;
        return Ok(status);
    }
}

fn presence_sharing_enabled(app_data: &str) -> bool {
    !crate::privacy::is_local_only(Some(Path::new(app_data)))
}

/// Old Supabase presence file, still read by X Client 1.0.5 and earlier. Needs the upload key.
async fn heartbeat_legacy_presence(app_data: &str, uuid: Option<&Value>, resource_dirs: &[PathBuf]) -> Result<(bool, u16), String> {
    let object_key = presence_object_key(uuid);
    let key = upload_key(app_data, resource_dirs);
    if object_key.is_empty() || key.is_empty() {
        return Ok((false, 0));
    }
    let url = via(&format!("{SUPABASE_URL}/storage/v1/object/{BUCKET}/{object_key}"));
    let bearer = format!("Bearer {key}");
    let headers = [("apikey", key.as_str()), ("Authorization", bearer.as_str()), ("Content-Type", "image/png"), ("x-upsert", "true")];
    let mut status = request_buffer(&url, "POST", &headers, Some(PRESENCE_PNG)).await?;
    if !(200..300).contains(&status) {
        status = request_buffer(&url, "PUT", &headers, Some(PRESENCE_PNG)).await?;
    }
    Ok(((200..300).contains(&status), status))
}

/// Tell exorcism.site (and the legacy Supabase file) that this player is on X Client.
/// `{ ok, status }`, or `{ ok: false, skipped: true, status: 0 }` while privacy is local-only.
pub async fn heartbeat_presence(app_data: &str, uuid: Option<&Value>, resource_dirs: &[PathBuf]) -> Value {
    if !presence_sharing_enabled(app_data) {
        return json!({ "ok": false, "skipped": true, "status": 0 });
    }
    let site = send_site_presence(site_presence_request(app_data, uuid, false)).await;
    let legacy = heartbeat_legacy_presence(app_data, uuid, resource_dirs).await.unwrap_or((false, 0));
    let status = if site.0 { site.1 } else if legacy.1 != 0 { legacy.1 } else { site.1 };
    json!({ "ok": site.0 || legacy.0, "status": status })
}

/// Remove this player's presence: the site call isn't waited for (as in Node).
pub async fn clear_presence(app_data: &str, uuid: Option<&Value>, resource_dirs: &[PathBuf]) -> Value {
    let body = site_presence_request(app_data, uuid, true);
    crate::http::runtime().spawn(send_site_presence(body));
    let object_key = presence_object_key(uuid);
    let key = upload_key(app_data, resource_dirs);
    if object_key.is_empty() || key.is_empty() {
        return json!({ "ok": false });
    }
    let url = via(&format!("{SUPABASE_URL}/storage/v1/object/{BUCKET}/{object_key}"));
    let bearer = format!("Bearer {key}");
    let _ = request_buffer(&url, "DELETE", &[("apikey", key.as_str()), ("Authorization", bearer.as_str())], None).await;
    json!({ "ok": true })
}

pub type LogFn = Arc<dyn Fn(&str, &str) + Send + Sync>;

static PRESENCE_TIMER: Mutex<Option<tokio::task::JoinHandle<()>>> = Mutex::new(None);

/// Post presence now and every 4 minutes (presence lasts 10 on the site). The first result is
/// logged once through `on_log(line, level)`. Nothing runs while privacy is local-only.
pub fn start_presence_heartbeat(app_data: &str, uuid: Option<&Value>, resource_dirs: Vec<PathBuf>, on_log: Option<LogFn>) {
    stop_presence_heartbeat(None);
    if !presence_sharing_enabled(app_data) {
        return;
    }
    let id = format_uuid(uuid);
    if id.is_empty() {
        return;
    }
    let app_data = app_data.to_string();
    let task = crate::http::runtime().spawn(async move {
        let id = Value::String(id);
        let mut announced = false;
        loop {
            let r = heartbeat_presence(&app_data, Some(&id), &resource_dirs).await;
            if !announced && let Some(log) = &on_log {
                announced = true;
                if r["ok"] == Value::Bool(true) {
                    log("[X Client] X Client presence posted · others can see your tab X", "info");
                } else {
                    let status = r["status"].as_u64().filter(|s| *s != 0).map_or("no upload key".to_string(), |s| s.to_string());
                    log(&format!("[X Client] Presence heartbeat failed ({status})"), "warn");
                }
            }
            tokio::time::sleep(Duration::from_secs(4 * 60)).await;
        }
    });
    *PRESENCE_TIMER.lock().unwrap() = Some(task);
}

/// Stop the heartbeat; with `(app_data, uuid, resource_dirs)` also clear the presence (not waited
/// for, as in Node).
pub fn stop_presence_heartbeat(clear: Option<(&str, &Value, Vec<PathBuf>)>) {
    if let Some(task) = PRESENCE_TIMER.lock().unwrap().take() {
        task.abort();
    }
    if let Some((app_data, uuid, dirs)) = clear
        && js::truthy(Some(uuid))
    {
        let (app_data, uuid) = (app_data.to_string(), uuid.clone());
        crate::http::runtime().spawn(async move {
            clear_presence(&app_data, Some(&uuid), &dirs).await;
        });
    }
}

/// Cape Provider's local files so the worn cape shows in-game for this player. `None` when
/// there's no game folder or the UUID is invalid; `Err` where Node throws.
pub fn write_local_cape_provider_files(game_dir: &str, uuid: Option<&Value>, png: &[u8], player_name: Option<&Value>) -> Result<Option<String>, String> {
    if game_dir.is_empty() {
        return Ok(None);
    }
    let dashed = format_uuid(uuid);
    if dashed.is_empty() {
        return Ok(None);
    }
    let mut owners = vec![dashed];
    let name = js::trim(&js::or_empty(player_name)).to_string();
    let valid = (3..=16).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if valid {
        owners.push(name);
    }
    let owners_text = format!("{}\n", owners.join("\n"));
    let cfg_root = js::path_join(&js::path_join(game_dir, "config"), "cape-provider");
    mkdir_p(&cfg_root)?;
    let put = |dir: &str| -> Result<(), String> {
        write_file(&js::path_join(dir, "cape.png"), png)?;
        write_file(&js::path_join(dir, "owners.txt"), owners_text.as_bytes())?;
        write_file(&js::path_join(dir, "name.txt"), b"X Client Cape")
    };
    put(&cfg_root)?;
    let custom = js::path_join(&cfg_root, "simple-custom");
    let dir = js::path_join(&custom, "xclientworn");
    mkdir_p(&dir)?;
    put(&dir)?;
    rm_rf(&js::path_join(&custom, "xclient-worn"));
    Ok(Some(cfg_root))
}

pub fn clear_local_cape_provider_files(game_dir: &str) {
    if game_dir.is_empty() {
        return;
    }
    let cfg_root = js::path_join(&js::path_join(game_dir, "config"), "cape-provider");
    for rel in ["cape.png", "owners.txt", "name.txt", "simple-custom\\xclientworn", "simple-custom\\xclient-worn"] {
        rm_rf(&js::path_join(&cfg_root, rel));
    }
}

pub fn clear_cape_provider_texture_cache(game_dir: &str) {
    if game_dir.is_empty() {
        return;
    }
    for parent in [".mods", "config"] {
        rm_rf(&js::path_join(&js::path_join(&js::path_join(game_dir, parent), "cape-provider"), "texture-cache"));
    }
}

/// Essential's cosmetics override Cape Provider: switched off while an X Client cape is worn.
pub fn set_essential_cosmetics_disabled(game_dir: &str, disabled: bool) -> Value {
    let cfg = js::path_join(&js::path_join(game_dir, "essential"), "config.toml");
    if !exists(&cfg) {
        return json!({ "ok": false, "skipped": true });
    }
    let run = || -> Result<Option<()>, String> {
        let text = read_text(&cfg)?;
        if !js::regex(r"disable_cosmetics\s*=", false).is_match(&text) {
            return Ok(None);
        }
        let re = js::regex(r"disable_cosmetics\s*=\s*(true|false)", true);
        let with = format!("disable_cosmetics = {disabled}");
        let next = re.replacen(&text, 1, regex::NoExpand(&with));
        write_file(&cfg, next.as_bytes())?;
        Ok(Some(()))
    };
    match run() {
        Ok(None) => json!({ "ok": false, "skipped": true }),
        Ok(Some(())) => json!({ "ok": true, "disabled": disabled }),
        Err(message) => json!({ "ok": false, "message": message }),
    }
}

/// Stop other players seeing the cape: withdraws it (pending and approved) from review.
pub async fn clear_published_cape(app_data: &str, uuid: Option<&Value>, get_launch_auth: impl AsyncFnOnce() -> Result<Value, String>) -> Value {
    if format_uuid(uuid).is_empty() {
        return json!({ "ok": false, "message": "Invalid UUID" });
    }
    if !js::truthy(Some(&cape_review::review_state(app_data)["status"])) {
        return json!({ "ok": true, "skipped": true });
    }
    cape_review::withdraw(app_data, get_launch_auth).await
}

fn opt<'a>(opts: &'a Value, key: &str) -> Option<&'a Value> {
    opts.as_object().and_then(|m| m.get(key))
}

/// `a || b`
fn or(v: Option<&Value>, fallback: Value) -> Value {
    if js::truthy(v) { v.unwrap().clone() } else { fallback }
}

/// The game folder: `gameDir || <appData>/.xclient`.
fn resolve_game_dir(app_data: &str, game_dir: Option<&Value>) -> String {
    if js::truthy(game_dir) { js::to_string(game_dir.unwrap()) } else { xclient_dir(app_data) }
}

/// Wear a cape from `filePath`: bake its elytra, save it as the active cape, write Cape
/// Provider's files, switch off Essential's cosmetics and send it for review.
/// `opts` is `{ uuid, filePath, capeId, title, gameDir, playerName }`. `Err` where Node throws.
pub async fn wear_custom_cape(
    app_data: &str,
    opts: &Value,
    get_launch_auth: impl AsyncFnOnce() -> Result<Value, String>,
    get_account_info: impl FnOnce() -> Result<Value, String>,
) -> Result<Value, String> {
    let id = normalize_uuid(opt(opts, "uuid"));
    if id.is_empty() {
        return Ok(json!({ "ok": false, "message": "Sign in before wearing a cape." }));
    }
    let file_path = match opt(opts, "filePath") {
        Some(Value::String(s)) if exists(s) => s.clone(),
        _ => return Ok(json!({ "ok": false, "message": "Cape file not found." })),
    };
    let game_dir = resolve_game_dir(app_data, opt(opts, "gameDir"));
    mkdir_p(&game_dir)?;

    let mut buf = read_bytes(&file_path)?;
    if buf.len() < 2 || buf[0] != 0x89 || buf[1] != 0x50 {
        return Ok(json!({ "ok": false, "message": "Cape file is not a PNG." }));
    }
    if let Ok(baked) = crate::elytra_bake::bake_elytra_png(&buf) {
        buf = baked;
    }

    // Canonical saved cape: this is what launch re-applies every time.
    let saved = active_cape_path(app_data);
    mkdir_p(&js::dirname(&saved))?;
    write_file(&saved, &buf)?;

    let mut player = Value::String(js::trim(&js::or_empty(opt(opts, "playerName"))).to_string());
    if player == "" {
        let info = get_account_info().unwrap_or(Value::Null);
        let name = info.get("profile").filter(|p| p.is_object()).and_then(|p| p.get("name"));
        player = or(name, json!(""));
    }

    let id_value = Value::String(id.clone());
    let equip = || -> Result<(), String> {
        write_local_cape_provider_files(&game_dir, Some(&id_value), &buf, Some(&player))?;
        clear_cape_provider_texture_cache(&game_dir);
        set_essential_cosmetics_disabled(&game_dir, true);
        Ok(())
    };
    if let Err(e) = equip() {
        return Ok(json!({ "ok": false, "message": format!("Could not equip cape in-game: {e}") }));
    }

    // Share with other X Client players once a moderator approves it. The same image isn't
    // resent (launch re-applies the worn cape every time).
    let mut published = Value::Null;
    let mut note = String::new();
    let review = cape_review::submit_for_review(app_data, &buf, get_launch_auth).await;
    if !js::truthy(Some(&review["ok"])) {
        note = format!(" Not shared yet: {}", js::template(review.get("message")));
    } else if review["status"] == "approved" {
        published = json!(public_cape_url(Some(&id_value)));
        note = " Approved: other X Client players can see it.".into();
    } else if review["status"] == "pending" {
        note = " Sent for review: other players see it once a moderator approves it. Until then only you can see it.".into();
    }

    let title = opt(opts, "title");
    save_state(
        app_data,
        json!({
            "activeCapeId": or(opt(opts, "capeId"), Value::Null),
            "activeFilePath": saved,
            "sourceFilePath": file_path,
            "title": or(title, Value::Null),
            "publishedUrl": published,
            "playerName": or(Some(&player), Value::Null),
            "updatedAt": clock::now_ms(),
            "gameDir": game_dir,
        }),
    )?;

    let shown = if js::truthy(title) { js::to_string(title.unwrap()) } else { "cape".into() };
    let mut out = Map::new();
    out.insert("ok".into(), json!(true));
    out.insert("url".into(), published);
    out.insert("gameDir".into(), json!(game_dir));
    out.insert("filePath".into(), json!(saved));
    out.insert(
        "message".into(),
        json!(format!("Equipped \u{201c}{shown}\u{201d} as your cape.{note} Restart Minecraft (Fabric) if it\u{2019}s already open.")),
    );
    out.extend(load_state(app_data));
    Ok(Value::Object(out))
}

/// Take the cape off: withdraw it from review, remove the saved cape and Cape Provider's files,
/// switch Essential's cosmetics back on. `opts` is `{ uuid, gameDir }`.
pub async fn clear_custom_cape(app_data: &str, opts: &Value, get_launch_auth: impl AsyncFnOnce() -> Result<Value, String>) -> Result<Value, String> {
    let id = normalize_uuid(opt(opts, "uuid"));
    let game_dir = resolve_game_dir(app_data, opt(opts, "gameDir"));
    if !id.is_empty() {
        clear_published_cape(app_data, Some(&Value::String(id)), get_launch_auth).await;
    }
    let saved = active_cape_path(app_data);
    if exists(&saved) {
        let _ = std::fs::remove_file(&saved);
    }
    clear_local_cape_provider_files(&game_dir);
    clear_cape_provider_texture_cache(&game_dir);
    set_essential_cosmetics_disabled(&game_dir, false);
    save_state(
        app_data,
        json!({
            "activeCapeId": null,
            "activeFilePath": null,
            "sourceFilePath": null,
            "publishedUrl": null,
            "title": null,
            "updatedAt": clock::now_ms(),
        }),
    )?;
    Ok(json!({ "ok": true, "message": "Cleared your X Client cape." }))
}

pub fn get_cape_sync_state(app_data: &str) -> Value {
    let mut out = Map::new();
    out.insert("ok".into(), json!(true));
    out.extend(load_state(app_data));
    out.insert("publicTemplate".into(), json!(cape_provider_uri_template()));
    out.insert("configured".into(), json!(true));
    out.insert("review".into(), cape_review::review_state(app_data));
    out.insert("activeCapePath".into(), json!(active_cape_path(app_data)));
    Value::Object(out)
}

/// Wear the saved active cape again (at launch). `{ ok: true, skipped: true }` when there is none.
pub async fn republish_active_cape(
    app_data: &str,
    uuid: Option<&Value>,
    game_dir: Option<&Value>,
    player_name: Option<&Value>,
    get_launch_auth: impl AsyncFnOnce() -> Result<Value, String>,
    get_account_info: impl FnOnce() -> Result<Value, String>,
) -> Result<Value, String> {
    let state = load_state(app_data);
    let saved = active_cape_path(app_data);
    let file_path = if exists(&saved) {
        saved
    } else {
        match state.get("activeFilePath") {
            Some(Value::String(s)) if exists(s) => s.clone(),
            _ => return Ok(json!({ "ok": true, "skipped": true })),
        }
    };
    let mut opts = Map::new();
    let mut put = |k: &str, v: Option<&Value>| {
        if let Some(v) = v {
            opts.insert(k.into(), v.clone());
        }
    };
    put("uuid", uuid);
    put("filePath", Some(&json!(file_path)));
    put("capeId", state.get("activeCapeId"));
    put("title", state.get("title"));
    put("gameDir", game_dir);
    let player = if js::truthy(player_name) { player_name } else { state.get("playerName") };
    put("playerName", player);
    wear_custom_cape(app_data, &Value::Object(opts), get_launch_auth, get_account_info).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuids() {
        let v = json!("0123ABCD-4567-89ab-CDEF-0123456789ab ");
        assert_eq!(format_uuid(Some(&v)), "0123abcd-4567-89ab-cdef-0123456789ab");
        assert_eq!(format_uuid(Some(&json!("xyz"))), "");
        assert_eq!(normalize_uuid(None), "");
    }

    #[test]
    fn presence_png_is_the_node_one() {
        assert_eq!(crate::cape_gallery::base64(PRESENCE_PNG), "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==");
    }
}
