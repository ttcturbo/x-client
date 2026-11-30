//! Port of electron/skins.cjs: the signed-in account's skins and capes on Mojang's profile API
//! (load, upload, set from a link, reset, equip / hide a cape), the public session server as a
//! fallback when that API can't be reached, capes remembered per account, and copying another
//! player's skin by username (through the cosmetics library).
//!
//! JS semantics kept on purpose: answers are any JSON values, read with `||` truthiness and
//! `String()`; a field read on `null` throws V8's TypeError text, which reaches the player.

use crate::auth;
use crate::cape_sync::{mkdir_p, read_text, via, write_file};
use crate::{clock, cosmetics, js};
use indexmap::IndexMap;
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::Duration;

const PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";
const SKINS_URL: &str = "https://api.minecraftservices.com/minecraft/profile/skins";
const SKIN_ACTIVE_URL: &str = "https://api.minecraftservices.com/minecraft/profile/skins/active";
const CAPE_ACTIVE_URL: &str = "https://api.minecraftservices.com/minecraft/profile/capes/active";

type Js = Option<Value>;

/// Like undici's `fetch`: redirects followed (20), user agent "node".
static FETCH: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder().no_proxy().user_agent("node").redirect(reqwest::redirect::Policy::limited(20)).build().expect("http client")
});

/// A thrown error: its message and, for a failed API answer, the HTTP status.
#[derive(Debug, Clone)]
struct Fail {
    message: String,
    status: Option<u16>,
}

fn fail(message: impl Into<String>) -> Fail {
    Fail { message: message.into(), status: None }
}

fn get(v: &Value, key: &str) -> Js {
    match v {
        Value::Object(m) => m.get(key).cloned(),
        Value::Array(a) => match key {
            "length" => Some(json!(a.len())),
            _ => key.parse::<usize>().ok().filter(|_| key == "0" || !key.starts_with('0')).and_then(|i| a.get(i).cloned()),
        },
        Value::String(s) => match key {
            "length" => Some(json!(js::utf16_len(s))),
            _ => None,
        },
        _ => None,
    }
}

/// `v[key]`, throwing V8's TypeError on `null` / `undefined`.
fn prop(v: &Js, key: &str) -> Result<Js, Fail> {
    match v {
        None => Err(fail(format!("Cannot read properties of undefined (reading '{key}')"))),
        Some(Value::Null) => Err(fail(format!("Cannot read properties of null (reading '{key}')"))),
        Some(x) => Ok(get(x, key)),
    }
}

/// `v?.[key]`
fn opt(v: &Js, key: &str) -> Js {
    match v {
        None | Some(Value::Null) => None,
        Some(x) => get(x, key),
    }
}

fn truthy(v: &Js) -> bool {
    js::truthy(v.as_ref())
}

fn or(a: Js, b: Js) -> Js {
    if truthy(&a) { a } else { b }
}

/// `String(a || fallback)`
fn str_or(a: Js, fallback: &str) -> String {
    if truthy(&a) { js::to_string(a.as_ref().unwrap()) } else { fallback.to_string() }
}

/// `String(v || '').replace(/-/g, '')`
fn no_dashes(v: &Js) -> String {
    str_or(v.clone(), "").replace('-', "")
}

/// undici's `res.text()`: up to two leading BOMs dropped.
fn undici_text(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let once = text.strip_prefix('\u{feff}').unwrap_or(&text);
    once.strip_prefix('\u{feff}').unwrap_or(once).to_string()
}

fn bearer(token: &Js) -> String {
    format!("Bearer {}", js::template(token.as_ref()))
}

/// `apiJson`: an authorized call; a failed answer throws its message with the status.
async fn api_json(token: &Js, url: &str, method: &str, json_body: Option<Value>) -> Result<Js, Fail> {
    let mut req = FETCH
        .request(reqwest::Method::from_bytes(method.as_bytes()).unwrap(), via(url))
        .header("Accept", "application/json")
        .header("Authorization", bearer(token))
        .header("Cache-Control", "no-cache")
        .header("Pragma", "no-cache");
    if let Some(b) = json_body {
        req = req.header("Content-Type", "application/json").body(js::stringify(&b, 0));
    }
    let res = req.send().await.map_err(|_| fail("fetch failed"))?;
    let status = res.status().as_u16();
    let text = undici_text(&res.bytes().await.map_err(|_| fail("fetch failed"))?);
    let data = if text.is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&text).unwrap_or_else(|_| json!({ "raw": text }))
    };
    if !(200..300).contains(&status) {
        let d = Some(data);
        let msg = or(or(or(opt(&d, "errorMessage"), opt(&d, "error")), opt(&d, "message")), Some(json!(format!("Request failed ({status})"))));
        return Err(Fail { message: js::to_string(msg.as_ref().unwrap()), status: Some(status) });
    }
    Ok(Some(data))
}

struct Gate {
    ok: bool,
    needs_login: bool,
    message: Js,
    token: Js,
    profile: Js,
}

/// A usable Minecraft token: the saved one when `allow_cached` (falling back to a refresh), else
/// a fresh one from auth.
async fn ensure_token(app_data: &str, allow_cached: bool) -> Gate {
    let a = if allow_cached { auth::get_cached_auth(app_data) } else { auth::get_launch_auth(app_data, None).await };
    let a = Some(a);
    let token = opt(&opt(&a, "auth"), "access_token");
    if !truthy(&opt(&a, "ok")) || !truthy(&token) {
        if allow_cached {
            return Box::pin(ensure_token(app_data, false)).await;
        }
        return Gate {
            ok: false,
            needs_login: !truthy(&opt(&a, "transient")),
            message: or(opt(&a, "message"), Some(json!("Sign in with Microsoft to manage skins."))),
            token: None,
            profile: or(opt(&a, "profile"), Some(Value::Null)),
        };
    }
    Gate { ok: true, needs_login: false, message: opt(&a, "message"), token, profile: opt(&a, "profile") }
}

fn needs_login(gate: &Gate) -> Value {
    json!({ "ok": false, "needsLogin": true, "message": gate.message })
}

fn xclient(app_data: &str) -> String {
    js::path_join(app_data, ".xclient")
}

fn account_file(app_data: &str, kind: &str, uuid: &Js) -> String {
    let id = no_dashes(uuid).to_lowercase();
    let id = if id.is_empty() { "unknown".to_string() } else { id };
    js::path_join(&xclient(app_data), &format!("mojang-{kind}-{id}.json"))
}

fn load_remembered_capes(app_data: &str, uuid: &Js) -> Value {
    let Ok(text) = read_text(&account_file(app_data, "capes", uuid)) else { return json!([]) };
    match serde_json::from_str::<Value>(&text) {
        Ok(v) if !v.is_null() => match get(&v, "capes") {
            Some(a @ Value::Array(_)) => a,
            _ => json!([]),
        },
        _ => json!([]),
    }
}

fn save_remembered_capes(app_data: &str, uuid: &Js, capes: &Value) {
    let file = account_file(app_data, "capes", uuid);
    if mkdir_p(&js::dirname(&file)).is_ok() {
        let text = js::stringify(&json!({ "capes": capes, "updatedAt": clock::now_ms() }), 2);
        let _ = write_file(&file, text.as_bytes());
    }
}

/// `{ ...v }` with more fields set after it.
fn spread_with(v: &Value, set: &[(&str, Value)]) -> Value {
    let mut m = js::spread(Some(v));
    for (k, x) in set {
        m.insert(k.to_string(), x.clone());
    }
    Value::Object(m)
}

/// Every cape from every list once, by id and by URL; a real id replaces a `session-` one.
fn union_capes(lists: &[&Value]) -> Vec<Value> {
    let mut by_id: IndexMap<String, Value> = IndexMap::new();
    let mut by_url: HashMap<String, Value> = HashMap::new();
    for list in lists {
        let Value::Array(items) = list else { continue };
        for cape in items {
            if !js::truthy(Some(cape)) {
                continue;
            }
            let id = str_or(get(cape, "id"), "");
            let url = str_or(get(cape, "url"), "");
            if !url.is_empty()
                && let Some(prev) = by_url.get(&url).cloned()
            {
                let prev_id = js::template(prev.get("id"));
                if prev_id.starts_with("session-") && !id.is_empty() && !id.starts_with("session-") {
                    by_id.shift_remove(&prev_id);
                    let state = str_or(or(get(cape, "state"), get(&prev, "state")), "INACTIVE").to_uppercase();
                    let entry = spread_with(cape, &[("id", json!(id)), ("url", json!(url)), ("state", json!(state))]);
                    by_id.insert(id.clone(), entry.clone());
                    by_url.insert(url, entry);
                }
                continue;
            }
            if id.is_empty() && url.is_empty() {
                continue;
            }
            let tail = {
                let units: Vec<u16> = url.encode_utf16().collect();
                String::from_utf16_lossy(&units[units.len().saturating_sub(16)..])
            };
            let entry = json!({
                "id": if id.is_empty() { format!("session-{tail}") } else { id.clone() },
                "state": str_or(get(cape, "state"), "INACTIVE").to_uppercase(),
                "url": url,
                "alias": str_or(or(get(cape, "alias"), get(cape, "id")), "Cape"),
            });
            let key = entry["id"].as_str().unwrap().to_string();
            by_id.insert(key, entry.clone());
            if !url.is_empty() {
                by_url.insert(url, entry);
            }
        }
    }
    by_id.into_values().collect()
}

struct Textures {
    name: Value,
    skin_url: Value,
    slim: bool,
    cape_url: Value,
}

/// `Buffer.from(v, 'base64')` for what a JSON value can be: a string decodes loosely, an array
/// of numbers is taken as bytes; anything else throws.
fn buffer_from(v: &Value) -> Option<Vec<u8>> {
    match v {
        Value::String(s) => {
            let mut out = Vec::new();
            let (mut acc, mut bits) = (0u32, 0);
            for c in s.chars() {
                let d = match c {
                    'A'..='Z' => c as u32 - 'A' as u32,
                    'a'..='z' => c as u32 - 'a' as u32 + 26,
                    '0'..='9' => c as u32 - '0' as u32 + 52,
                    '+' | '-' => 62,
                    '/' | '_' => 63,
                    '=' => break,
                    _ => continue,
                };
                acc = acc << 6 | d;
                bits += 6;
                if bits >= 8 {
                    bits -= 8;
                    out.push((acc >> bits) as u8);
                }
            }
            Some(out)
        }
        Value::Array(items) => Some(items.iter().map(|x| (js::to_number(Some(x)) as i64 & 0xff) as u8).collect()),
        _ => None,
    }
}

/// The account's live textures from Mojang's public session server (no sign-in needed).
async fn fetch_session_textures(uuid: &Js) -> Option<Textures> {
    let id = no_dashes(uuid);
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let url = via(&format!("https://sessionserver.mojang.com/session/minecraft/profile/{id}?unsigned=true"));
    let res = FETCH
        .get(url)
        .header("Accept", "application/json")
        .header("Cache-Control", "no-cache")
        .timeout(Duration::from_secs(8))
        .send()
        .await
        .ok()?;
    if !res.status().is_success() {
        return None;
    }
    let data: Value = serde_json::from_str(&undici_text(&res.bytes().await.ok()?)).ok()?;
    if data.is_null() {
        return None;
    }
    let props = or(get(&data, "properties"), Some(json!([])));
    let Some(Value::Array(list)) = props else { return None };
    let mut found = None;
    for p in &list {
        if p.is_null() {
            return None;
        }
        if get(p, "name") == Some(json!("textures")) {
            found = Some(p.clone());
            break;
        }
    }
    let value = opt(&found, "value");
    if !truthy(&value) {
        return None;
    }
    let bytes = buffer_from(value.as_ref().unwrap())?;
    let parsed: Value = serde_json::from_str(&String::from_utf8_lossy(&bytes)).ok()?;
    let tex = or(opt(&Some(parsed), "textures"), Some(json!({})));
    let skin = opt(&tex, "SKIN");
    let cape = opt(&tex, "CAPE");
    let s = |v: Js| if truthy(&v) { json!(js::to_string(v.as_ref().unwrap())) } else { Value::Null };
    Some(Textures {
        name: s(get(&data, "name")),
        skin_url: s(opt(&skin, "url")),
        slim: str_or(opt(&opt(&skin, "metadata"), "model"), "").to_lowercase() == "slim",
        cape_url: s(opt(&cape, "url")),
    })
}

fn session_cape_entry(url: &Value) -> Value {
    let text = js::to_string(url);
    let word: String = text.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    let tail = &word[word.len().saturating_sub(18)..];
    json!({ "id": format!("session-{tail}"), "state": "ACTIVE", "url": text, "alias": "Account cape" })
}

async fn fetch_session_cape(uuid: &Js) -> Option<Value> {
    let tex = fetch_session_textures(uuid).await?;
    if tex.cape_url.is_null() { None } else { Some(session_cape_entry(&tex.cape_url)) }
}

/// Remember the last skin Mojang confirmed, so a failed lookup never shows a stale copy.
fn save_last_skin(app_data: &str, profile: &Value) {
    let p = Some(profile.clone());
    if !truthy(&opt(&p, "uuid")) || !truthy(&opt(&opt(&p, "activeSkin"), "url")) {
        return;
    }
    let file = account_file(app_data, "skin", &opt(&p, "uuid"));
    let text = js::stringify(&json!({ "name": opt(&p, "name"), "activeSkin": opt(&p, "activeSkin"), "updatedAt": clock::now_ms() }), 2);
    let _ = write_file(&file, text.as_bytes());
}

fn load_last_skin(app_data: &str, uuid: &Js) -> Js {
    let text = read_text(&account_file(app_data, "skin", uuid)).ok()?;
    let raw: Value = serde_json::from_str(&text).ok()?;
    let raw = Some(raw);
    if truthy(&opt(&opt(&raw, "activeSkin"), "url")) { raw } else { None }
}

/// skins.cjs `normalizeProfile`: `Err` where a `null` skin or cape throws.
fn normalize_profile(data: &Js, fallback: &Js) -> Result<Value, Fail> {
    let list = |key: &str, last: &str, last_default: &str| -> Result<Vec<Value>, Fail> {
        let Some(Value::Array(items)) = opt(data, key) else { return Ok(vec![]) };
        items
            .iter()
            .map(|x| {
                let x = Some(x.clone());
                let id = prop(&x, "id")?;
                let state = str_or(prop(&x, "state")?, "INACTIVE").to_uppercase();
                let url = str_or(prop(&x, "url")?, "");
                let mut m = Map::new();
                m.insert("id".into(), json!(str_or(id.clone(), "")));
                m.insert("state".into(), json!(state));
                m.insert("url".into(), json!(url));
                let lastv = if last == "alias" { str_or(or(prop(&x, "alias")?, id), last_default) } else { str_or(prop(&x, last)?, last_default).to_uppercase() };
                m.insert(last.into(), json!(lastv));
                Ok(Value::Object(m))
            })
            .collect()
    };
    let skins = list("skins", "variant", "CLASSIC")?;
    let capes = list("capes", "alias", "Cape")?;
    let active_skin = skins.iter().find(|s| s["state"] == "ACTIVE").or(skins.first()).cloned().unwrap_or(Value::Null);
    let active_cape = capes.iter().find(|c| c["state"] == "ACTIVE").cloned().unwrap_or(Value::Null);
    let uuid = str_or(or(opt(data, "id"), opt(fallback, "uuid")), "").replace('-', "");
    let name = str_or(or(opt(data, "name"), opt(fallback, "name")), "Player");
    let mc_heads = |what: &str, tail: String| if uuid.is_empty() { Value::Null } else { json!(format!("https://mc-heads.net/{what}/{uuid}/{tail}")) };
    let url_of = |v: &Value| or(v.get("url").cloned(), Some(Value::Null)).unwrap();
    Ok(json!({
        "ok": true,
        "name": name,
        "uuid": uuid,
        "skins": skins,
        "capes": capes,
        "activeSkin": active_skin,
        "activeCape": active_cape,
        "skinUrl": url_of(&active_skin),
        "capeUrl": url_of(&active_cape),
        "preview": {
            "avatar": mc_heads("avatar", "128".into()),
            "body": mc_heads("body", js::number_to_string(clock::now_ms() % 100000.0)),
            "bust": mc_heads("player", "160".into()),
        },
        "message": format!("Loaded skins for {name}"),
    }))
}

/// When the profile API can't be reached, still show the skin the account really has: the
/// public session server first, then the last skin seen for this account.
async fn fallback_skin_profile(app_data: &str, fallback: &Js, remembered: &Value, message: Js) -> Result<Option<Value>, Fail> {
    let uuid = no_dashes(&opt(fallback, "uuid"));
    if uuid.is_empty() {
        return Ok(None);
    }
    let uuid_v = Some(json!(uuid));
    let tex = fetch_session_textures(&uuid_v).await;
    let active_skin = match &tex {
        Some(t) if !t.skin_url.is_null() => {
            json!({ "id": "session-skin", "state": "ACTIVE", "url": t.skin_url, "variant": if t.slim { "SLIM" } else { "CLASSIC" } })
        }
        _ => or(opt(&load_last_skin(app_data, &uuid_v), "activeSkin"), Some(Value::Null)).unwrap(),
    };
    if !js::truthy(Some(&active_skin)) {
        return Ok(None);
    }
    let session_cape = tex.as_ref().filter(|t| !t.cape_url.is_null()).map(|t| session_cape_entry(&t.cape_url));
    let extra = json!(session_cape.iter().cloned().collect::<Vec<_>>());
    let capes: Vec<Value> = union_capes(&[remembered, &extra])
        .into_iter()
        .map(|c| {
            let on = session_cape.as_ref().is_some_and(|s| c["url"] == s["url"]);
            spread_with(&c, &[("state", json!(if on { "ACTIVE" } else { "INACTIVE" }))])
        })
        .collect();
    let name = or(tex.as_ref().map(|t| t.name.clone()), opt(fallback, "name"));
    let data = Some(json!({ "id": uuid, "name": name, "skins": [active_skin], "capes": capes }));
    let profile = normalize_profile(&data, fallback)?;
    let msg = or(message, Some(profile["message"].clone())).unwrap();
    Ok(Some(spread_with(&profile, &[("stale", json!(true)), ("message", msg)])))
}

fn empty_profile(needs_login: bool, message: Value, capes: Value) -> Value {
    json!({
        "ok": false, "needsLogin": needs_login, "message": message, "skins": [], "capes": capes,
        "activeSkin": null, "activeCape": null, "preview": { "avatar": null, "body": null, "bust": null },
    })
}

/// The account's skins and capes. `allow_cached` tries the saved token first.
pub async fn get_skin_profile(app_data: &str, allow_cached: bool) -> Result<Value, String> {
    let gate = ensure_token(app_data, allow_cached).await;
    if !gate.ok {
        let uuid = opt(&gate.profile, "uuid");
        if !gate.needs_login && truthy(&uuid) {
            let remembered = load_remembered_capes(app_data, &uuid);
            if let Some(p) = fallback_skin_profile(app_data, &gate.profile, &remembered, gate.message.clone()).await.map_err(|f| f.message)? {
                return Ok(p);
            }
        }
        return Ok(empty_profile(true, gate.message.unwrap_or(Value::Null), json!([])));
    }
    let uuid = or(opt(&gate.profile, "uuid"), Some(json!("")));
    let remembered = load_remembered_capes(app_data, &uuid);
    let attempt = async {
        let data = api_json(&gate.token, PROFILE_URL, "GET", None).await?;
        let mut profile = normalize_profile(&data, &gate.profile)?;
        let key = or(Some(profile["uuid"].clone()), uuid.clone());
        let session_cape = fetch_session_cape(&key).await;
        let extra = json!(session_cape.iter().cloned().collect::<Vec<_>>());
        let mut capes = union_capes(&[&remembered, &profile["capes"].clone(), &extra]);
        match (&session_cape, profile["activeCape"].is_null()) {
            (Some(sc), true) => {
                if let Some(m) = capes.iter_mut().find(|c| c["url"] == sc["url"]) {
                    m["state"] = json!("ACTIVE");
                    profile["activeCape"] = m.clone();
                    profile["capeUrl"] = m["url"].clone();
                }
            }
            (_, false) => {
                let ac = profile["activeCape"].clone();
                capes = capes
                    .into_iter()
                    .map(|c| {
                        let state = if c["id"] == ac["id"] || c["url"] == ac["url"] {
                            json!("ACTIVE")
                        } else if c["state"] == "ACTIVE" {
                            json!("INACTIVE")
                        } else {
                            c["state"].clone()
                        };
                        spread_with(&c, &[("state", state)])
                    })
                    .collect();
            }
            _ => {}
        }
        profile["capes"] = json!(capes);
        save_remembered_capes(app_data, &key, &profile["capes"]);
        save_last_skin(app_data, &profile);
        Ok::<Value, Fail>(profile)
    };
    match attempt.await {
        Ok(p) => Ok(p),
        Err(e) => {
            let auth_failed = matches!(e.status, Some(401 | 403));
            if allow_cached && auth_failed {
                return Box::pin(get_skin_profile(app_data, false)).await;
            }
            if !auth_failed
                && let Some(p) = fallback_skin_profile(app_data, &gate.profile, &remembered, Some(json!(e.message))).await.map_err(|f| f.message)?
            {
                return Ok(p);
            }
            Ok(empty_profile(auth_failed, json!(e.message), remembered))
        }
    }
}

/// The answer after a change: Mojang's profile in the reply, or fetched when the reply is empty.
async fn profile_after(gate: &Gate, data: Js) -> Result<Value, Fail> {
    let data = if truthy(&data) { data } else { api_json(&gate.token, PROFILE_URL, "GET", None).await? };
    normalize_profile(&data, &gate.profile)
}

/// undici's multipart body for `FormData` with `variant` and a PNG `file`.
fn multipart(boundary: &str, variant: &str, filename: &str, png: &[u8]) -> Vec<u8> {
    let escape = |s: &str| s.replace('\n', "%0A").replace('\r', "%0D").replace('"', "%22");
    let mut body = Vec::new();
    body.extend_from_slice(format!("--{boundary}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{variant}\r\n").as_bytes());
    body.extend_from_slice(
        format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{}\"\r\nContent-Type: image/png\r\n\r\n", escape(filename)).as_bytes(),
    );
    body.extend_from_slice(png);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    body
}

fn model(variant: Option<&Value>) -> &'static str {
    let v = variant.map_or("classic".to_string(), js::to_string);
    if v.to_lowercase() == "slim" { "slim" } else { "classic" }
}

/// Upload a skin PNG (`opts`: `{ filePath, variant }`). `Err` where Node throws (a folder named
/// like a PNG).
pub async fn upload_skin(app_data: &str, opts: &Value) -> Result<Value, String> {
    let gate = ensure_token(app_data, false).await;
    if !gate.ok {
        return Ok(needs_login(&gate));
    }
    let file_path = match opts.get("filePath") {
        Some(Value::String(s)) if !s.is_empty() && std::path::Path::new(s).exists() => s.clone(),
        _ => return Ok(json!({ "ok": false, "message": "Pick a valid skin PNG first." })),
    };
    if js::extname(&file_path).to_lowercase() != ".png" {
        return Ok(json!({ "ok": false, "message": "Skins must be a .png file (64\u{d7}64 or 64\u{d7}32)." }));
    }
    let model = model(opts.get("variant"));
    let buf = crate::cape_sync::read_bytes(&file_path)?;
    if buf.len() < 64 || buf.len() > 5_000_000 {
        return Ok(json!({ "ok": false, "message": "Skin file looks invalid or is too large." }));
    }
    let attempt = async {
        let name = js::win32_basename(&file_path);
        let name = if name.is_empty() { "skin.png" } else { name };
        let boundary = format!("----formdata-undici-0{:011}", test_boundary());
        let res = FETCH
            .post(via(SKINS_URL))
            .header("Authorization", bearer(&gate.token))
            .header("Accept", "application/json")
            .header("Content-Type", format!("multipart/form-data; boundary={boundary}"))
            .body(multipart(&boundary, model, name, &buf))
            .send()
            .await
            .map_err(|_| fail("fetch failed"))?;
        let status = res.status().as_u16();
        let text = undici_text(&res.bytes().await.map_err(|_| fail("fetch failed"))?);
        let data: Js = if text.is_empty() { None } else { serde_json::from_str(&text).ok() };
        if !(200..300).contains(&status) {
            let msg = or(or(opt(&data, "errorMessage"), opt(&data, "error")), Some(json!(format!("Skin upload failed ({status})"))));
            return Ok(json!({ "ok": false, "message": msg }));
        }
        let profile = profile_after(&gate, data).await?;
        save_last_skin(app_data, &profile);
        let msg = format!("Skin uploaded for {}", js::template(profile.get("name")));
        Ok::<Value, Fail>(spread_with(&profile, &[("ok", json!(true)), ("message", json!(msg))]))
    };
    Ok(attempt.await.unwrap_or_else(|e| json!({ "ok": false, "message": e.message })))
}

/// undici's multipart boundary number (random); the parity harness fixes it.
fn test_boundary() -> u64 {
    match std::env::var("XCLIENT_TEST_BOUNDARY").ok().and_then(|s| s.parse().ok()) {
        Some(n) => n,
        None => {
            let mut b = [0u8; 8];
            getrandom::fill(&mut b).expect("random bytes");
            u64::from_le_bytes(b) % 100_000_000_000
        }
    }
}

/// Ask Mojang to take the skin from a direct HTTPS link (`opts`: `{ url, variant }`).
pub async fn set_skin_from_url(app_data: &str, opts: &Value) -> Value {
    let gate = ensure_token(app_data, false).await;
    if !gate.ok {
        return needs_login(&gate);
    }
    let skin_url = js::trim(&js::or_empty(opts.get("url"))).to_string();
    if !js::regex(r"^https://", true).is_match(&skin_url) {
        return json!({ "ok": false, "message": "Enter a direct HTTPS link to a skin PNG." });
    }
    let model = model(opts.get("variant"));
    let attempt = async {
        let data = api_json(&gate.token, SKINS_URL, "POST", Some(json!({ "variant": model, "url": skin_url }))).await?;
        let profile = normalize_profile(&data, &gate.profile)?;
        let msg = format!("Skin applied for {}", js::template(profile.get("name")));
        Ok::<Value, Fail>(spread_with(&profile, &[("ok", json!(true)), ("message", json!(msg))]))
    };
    attempt.await.unwrap_or_else(|e| json!({ "ok": false, "message": e.message }))
}

/// A change with no body of our own (reset skin, hide cape): Mojang's answer or a fresh profile.
async fn simple_change(app_data: &str, method: &str, url: &str, body: Option<Value>, done: impl Fn(&Value) -> String) -> Value {
    let gate = ensure_token(app_data, false).await;
    if !gate.ok {
        return needs_login(&gate);
    }
    let attempt = async {
        let data = api_json(&gate.token, url, method, body).await?;
        let profile = profile_after(&gate, data).await?;
        let msg = done(&profile);
        Ok::<Value, Fail>(spread_with(&profile, &[("ok", json!(true)), ("message", json!(msg))]))
    };
    attempt.await.unwrap_or_else(|e| json!({ "ok": false, "message": e.message }))
}

pub async fn reset_skin(app_data: &str) -> Value {
    simple_change(app_data, "DELETE", SKIN_ACTIVE_URL, None, |_| "Skin reset to default".into()).await
}

pub async fn hide_cape(app_data: &str) -> Value {
    simple_change(app_data, "DELETE", CAPE_ACTIVE_URL, None, |_| "Cape hidden".into()).await
}

/// Equip one of the account's capes.
pub async fn activate_cape(app_data: &str, cape_id: Option<&Value>) -> Value {
    let gate = ensure_token(app_data, false).await;
    if !gate.ok {
        return needs_login(&gate);
    }
    let id = js::trim(&str_or(cape_id.cloned(), "")).to_string();
    if id.is_empty() {
        return json!({ "ok": false, "message": "Pick a cape first." });
    }
    let attempt = async {
        let data = api_json(&gate.token, CAPE_ACTIVE_URL, "PUT", Some(json!({ "capeId": id }))).await?;
        let profile = profile_after(&gate, data).await?;
        let alias = or(opt(&Some(profile["activeCape"].clone()), "alias"), Some(json!("Cape")));
        let msg = format!("Equipped {}", js::template(alias.as_ref()));
        Ok::<Value, Fail>(spread_with(&profile, &[("ok", json!(true)), ("message", json!(msg))]))
    };
    attempt.await.unwrap_or_else(|e| json!({ "ok": false, "message": e.message }))
}

/// Look up a player by name and take their skin (`opts`: `{ name, variant, apply }`). With
/// `apply` (the default) it goes into the cosmetics library and onto the signed-in account.
pub async fn fetch_skin_by_username(app_data: &str, cosmetics_paths: &cosmetics::Paths, opts: &Value) -> Result<Value, String> {
    let username = js::trim(&js::or_empty(opts.get("name"))).to_string();
    let valid = (1..=16).contains(&username.len()) && username.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if !valid {
        return Ok(json!({ "ok": false, "message": "Enter a valid Minecraft username (1 to 16 letters, numbers, or _)." }));
    }
    let lookup = async {
        let url = via(&format!("https://api.mojang.com/users/profiles/minecraft/{}", crate::modrinth_jar::encode_uri_component(&username)));
        let res = FETCH.get(url).header("Accept", "application/json").send().await.map_err(|_| fail("fetch failed"))?;
        let status = res.status().as_u16();
        if status == 204 || status == 404 {
            return Ok(Err(format!("No Minecraft account named \u{201c}{username}\u{201d}")));
        }
        if !(200..300).contains(&status) {
            return Ok(Err(format!("Could not look up \u{201c}{username}\u{201d} ({status})")));
        }
        let text = undici_text(&res.bytes().await.map_err(|_| fail("fetch failed"))?);
        let data: Value = serde_json::from_str(&text).map_err(|_| fail(auth::INVALID_JSON))?;
        let d = Some(data);
        let uuid = no_dashes(&prop(&d, "id")?);
        let correct = str_or(prop(&d, "name")?, &username);
        if uuid.is_empty() {
            return Ok(Err(format!("No Minecraft account named \u{201c}{username}\u{201d}")));
        }
        Ok::<Result<(String, String), String>, Fail>(Ok((uuid, correct)))
    };
    let (uuid, correct) = match lookup.await {
        Ok(Ok(pair)) => pair,
        Ok(Err(message)) => return Ok(json!({ "ok": false, "message": message })),
        Err(e) => return Ok(json!({ "ok": false, "message": e.message })),
    };
    let skin_url = format!("https://mc-heads.net/skin/{uuid}");
    let head_url = format!("https://mc-heads.net/avatar/{uuid}/64");
    let apply = opts.get("apply").is_none_or(|a| js::truthy(Some(a)));
    if !apply {
        return Ok(json!({
            "ok": true, "message": format!("Found {correct}"), "playerName": correct, "uuid": uuid,
            "skinUrl": skin_url, "headUrl": head_url, "previewUrl": skin_url,
        }));
    }
    let variant = opts.get("variant").cloned();
    let base = |extra: Value, message: Value| -> Value {
        let mut m = extra.as_object().cloned().unwrap_or_default();
        for (k, v) in [("playerName", json!(correct)), ("uuid", json!(uuid)), ("skinUrl", json!(skin_url)), ("headUrl", json!(head_url))] {
            m.insert(k.into(), v);
        }
        m.insert("previewUrl".into(), json!(skin_url));
        m.insert("message".into(), message);
        Value::Object(m)
    };
    let import_opts = json!({ "kind": "skin", "url": skin_url, "title": format!("{correct}'s skin"), "source": "player" });
    let saved = match cosmetics::import_from_url(cosmetics_paths, &import_opts).await {
        Ok(v) => v,
        Err(message) => {
            let mut out = json!({ "ok": false });
            out = base(out, json!(message));
            return Ok(out);
        }
    };
    let saved_s = Some(saved.clone());
    let file_path = opt(&saved_s, "filePath");
    if !truthy(&opt(&saved_s, "ok")) || !truthy(&file_path) {
        let mut url_opts = json!({ "url": skin_url });
        if let Some(v) = &variant {
            url_opts["variant"] = v.clone();
        }
        let applied = set_skin_from_url(app_data, &url_opts).await;
        let message = if applied["ok"] == true {
            json!(format!("Applied {correct}'s skin"))
        } else {
            or(or(opt(&saved_s, "message"), applied.get("message").cloned()), Some(json!("Could not download that skin"))).unwrap()
        };
        return Ok(base(applied, message));
    }
    let mut up_opts = json!({ "filePath": file_path });
    if let Some(v) = &variant {
        up_opts["variant"] = v.clone();
    }
    let uploaded = match upload_skin(app_data, &up_opts).await {
        Ok(v) => v,
        Err(message) => return Ok(base(json!({ "ok": false }), json!(message))),
    };
    let message = if uploaded["ok"] == true {
        json!(format!("Applied {correct}'s skin"))
    } else {
        or(uploaded.get("message").cloned(), Some(json!("Skin downloaded but upload failed"))).unwrap()
    };
    let mut out = base(uploaded, message.clone());
    let m = out.as_object_mut().unwrap();
    let entry = opt(&saved_s, "entry");
    m.insert("previewUrl".into(), or(opt(&entry, "dataUrl"), Some(json!(skin_url))).unwrap());
    for k in ["entry", "skins", "capes"] {
        match opt(&saved_s, k) {
            Some(v) => {
                m.insert(k.into(), v);
            }
            None => {
                m.shift_remove(k);
            }
        }
    }
    m.insert("message".into(), message);
    Ok(out)
}
