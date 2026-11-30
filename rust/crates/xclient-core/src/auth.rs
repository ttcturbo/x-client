//! Port of electron/auth.cjs and the parts of `msmc` it uses: Microsoft → Xbox Live → XSTS →
//! Minecraft sign-in, refreshing a saved account, and the saved accounts file
//! (`.xclient/ms-account.json`, with a `.bak` copy).
//!
//! The interactive Microsoft window stays with the app: `login_with_microsoft` takes
//! `get_code`, which shows the sign-in page and answers the `code` from the redirect, or the
//! error code msmc's window would throw (`error.gui.closed` when the player closes it).
//!
//! msmc reads server answers with plain property access, so a missing or odd field throws
//! JavaScript's TypeError and that text reaches the player ("Cannot read properties of
//! undefined (reading 'xui')"). The port reproduces those reads (`prop`), msmc's `node-fetch`
//! requests and errors, and its error codes. A JSON syntax error is worded "<invalid JSON>" (V8
//! words each one differently; the parity harness rewords Node's the same way).

use crate::cape_sync::{exists, mkdir_p, read_text, via, write_file};
use crate::{clock, js};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

const CLIENT_ID: &str = "00000000402b5328";
const REDIRECT: &str = "https://login.live.com/oauth20_desktop.srf";
const MC_TOKEN_LIFETIME: f64 = 23.0 * 60.0 * 60.0 * 1000.0;
const REFRESH_MARGIN: f64 = 30.0 * 60.0 * 1000.0;
pub const INVALID_JSON: &str = "<invalid JSON>";

/// What msmc and auth.cjs throw: an `Error` (its message), a bare lexicon code, or
/// `{ response, ts }` for a failed HTTP answer.
#[derive(Debug, Clone)]
pub enum AuthError {
    Error(String),
    Code(String),
    Response { ts: &'static str, status: u16 },
}

type R<T> = Result<T, AuthError>;

fn err(msg: impl Into<String>) -> AuthError {
    AuthError::Error(msg.into())
}

// ---- JavaScript property reads -------------------------------------------------------------

/// A JS value: `None` is `undefined`.
type Js = Option<Value>;

/// `v[key]`, throwing TypeError on `undefined` / `null` like V8.
fn prop(v: &Js, key: &str) -> R<Js> {
    match v {
        None => Err(err(format!("Cannot read properties of undefined (reading '{key}')"))),
        Some(Value::Null) => Err(err(format!("Cannot read properties of null (reading '{key}')"))),
        Some(other) => Ok(get(other, key)),
    }
}

/// `v?.[key]`
fn opt(v: &Js, key: &str) -> Js {
    match v {
        None | Some(Value::Null) => None,
        Some(other) => get(other, key),
    }
}

fn get(v: &Value, key: &str) -> Js {
    match v {
        Value::Object(m) => m.get(key).cloned(),
        Value::Array(a) => match key {
            "length" => Some(json!(a.len())),
            _ => index(key).and_then(|i| a.get(i).cloned()),
        },
        Value::String(s) => {
            let units: Vec<u16> = s.encode_utf16().collect();
            match key {
                "length" => Some(json!(units.len())),
                _ => index(key).and_then(|i| units.get(i).map(|u| json!(String::from_utf16_lossy(&[*u])))),
            }
        }
        _ => None,
    }
}

fn index(key: &str) -> Option<usize> {
    if key == "0" || (!key.starts_with('0') && key.bytes().all(|b| b.is_ascii_digit())) { key.parse().ok() } else { None }
}

fn truthy(v: &Js) -> bool {
    js::truthy(v.as_ref())
}

/// `` `${v}` ``
fn tpl(v: &Js) -> String {
    js::template(v.as_ref())
}

/// `a || b`
fn or(a: Js, b: Js) -> Js {
    if truthy(&a) { a } else { b }
}

fn or_null(v: Js) -> Value {
    or(v, Some(Value::Null)).unwrap_or(Value::Null)
}

/// `a === b` for JSON values (objects and arrays are never the same object).
fn strict_eq(a: &Js, b: &Js) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(Value::Null), Some(Value::Null)) => true,
        (Some(Value::Bool(x)), Some(Value::Bool(y))) => x == y,
        (Some(Value::Number(x)), Some(Value::Number(y))) => x.as_f64() == y.as_f64(),
        (Some(Value::String(x)), Some(Value::String(y))) => x == y,
        _ => false,
    }
}

/// `v == s` for a string `s` that isn't numeric.
fn loose_eq_str(v: &Js, s: &str) -> bool {
    match v {
        Some(Value::String(x)) => x == s,
        Some(Value::Array(_)) => tpl(v) == s,
        _ => false,
    }
}

/// An object built from `(key, value)` pairs, leaving out `undefined` ones (as JSON does).
fn obj(pairs: Vec<(&str, Js)>) -> Value {
    let mut m = Map::new();
    for (k, v) in pairs {
        if let Some(v) = v {
            m.insert(k.to_string(), v);
        }
    }
    Value::Object(m)
}

// ---- msmc's node-fetch ----------------------------------------------------------------------

static NODE_FETCH: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .no_proxy()
        .user_agent("node-fetch/1.0 (+https://github.com/bitinn/node-fetch)")
        // node-fetch has no keep-alive agent: a fresh connection per request. Reusing an idle
        // one can hit a server that is just closing it, a failure node-fetch never sees.
        .pool_max_idle_per_host(0)
        .redirect(reqwest::redirect::Policy::limited(20))
        .build()
        .expect("http client")
});

static UNDICI: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder().no_proxy().redirect(reqwest::redirect::Policy::limited(20)).build().expect("http client")
});

struct Res {
    status: u16,
    url: String,
    body: Vec<u8>,
}

impl Res {
    fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// node-fetch's `res.json()`: the body as UTF-8 (a BOM stays and fails), any JSON value.
    fn json(&self) -> R<Js> {
        let text = String::from_utf8_lossy(&self.body);
        serde_json::from_str::<Value>(&text)
            .map(Some)
            .map_err(|_| err(format!("invalid json response body at {} reason: {INVALID_JSON}", self.url)))
    }
}

/// msmc's `errorResponse`: `{ response, ts }` unless the answer is 2xx.
fn check(res: &Res, ts: &'static str) -> R<()> {
    if res.ok() { Ok(()) } else { Err(AuthError::Response { ts, status: res.status }) }
}

async fn node_fetch(method: &str, url: &str, headers: &[(&str, String)], body: Option<String>) -> R<Res> {
    let url = via(url);
    let mut req = NODE_FETCH.request(reqwest::Method::from_bytes(method.as_bytes()).unwrap(), &url);
    for (k, v) in headers {
        req = req.header(*k, v);
    }
    if let Some(b) = body {
        req = req.body(b);
    }
    let res = req.send().await.map_err(|e| {
        if e.is_redirect() {
            // node-fetch names the request whose answer was one redirect too many.
            err(format!("maximum redirect reached at: {}", e.url().map_or(url.clone(), |u| u.to_string())))
        } else {
            err(format!("request to {url} failed, reason: socket hang up"))
        }
    })?;
    let status = res.status().as_u16();
    let final_url = res.url().to_string();
    let body = res.bytes().await.map_err(|_| err(format!("request to {url} failed, reason: socket hang up")))?.to_vec();
    Ok(Res { status, url: final_url, body })
}

const JSON_HEADERS: [(&str, &str); 2] = [("Content-Type", "application/json"), ("Accept", "application/json")];

fn headers(extra: &[(&'static str, String)]) -> Vec<(&'static str, String)> {
    let mut h: Vec<(&str, String)> = JSON_HEADERS.iter().map(|(k, v)| (*k, v.to_string())).collect();
    h.extend(extra.iter().cloned());
    h
}

// ---- msmc's flow ----------------------------------------------------------------------------

/// What `Auth._get` returns (msmc's `Xbox`): the Microsoft token answer and the Xbox Live one.
struct Xbox {
    ms: Js,
    xbl: Js,
}

impl Xbox {
    fn save(&self) -> R<Js> {
        prop(&self.ms, "refresh_token")
    }
}

/// msmc's `Minecraft`.
struct Minecraft {
    token: Js,
    profile: Js,
    xuid: Js,
    exp: f64,
}

/// Test hook: the value `Math.random()` answers (msmc makes a client token from it).
static TEST_RANDOM: AtomicU64 = AtomicU64::new(0);

pub fn set_test_random(r: Option<f64>) {
    TEST_RANDOM.store(r.map_or(0, |r| r.to_bits() | 1 << 63), Ordering::SeqCst);
}

fn random() -> f64 {
    match TEST_RANDOM.load(Ordering::SeqCst) {
        0 => {
            let mut b = [0u8; 8];
            getrandom::fill(&mut b).expect("random bytes");
            (u64::from_le_bytes(b) >> 11) as f64 / (1u64 << 53) as f64
        }
        bits => f64::from_bits(bits & !(1 << 63)),
    }
}

/// msmc's `getUUID`: five random hex groups (not a real UUID).
fn client_token() -> String {
    (0..5).map(|_| format!("{:x}", (random() * 16_777_216.0).floor() as u64 + 1_048_576)).collect::<Vec<_>>().join("-")
}

impl Minecraft {
    fn new(token: Js, profile: Js) -> R<Self> {
        let xuid = parse_login_token(&token)?;
        Ok(Minecraft { token, profile, xuid, exp: clock::now_ms() + MC_TOKEN_LIFETIME })
    }

    fn is_demo(&self) -> R<Js> {
        prop(&self.profile, "demo")
    }

    /// `mc.mclc()`
    fn mclc(&self) -> R<Value> {
        // `demo: undefined` still holds its place in the object: normalizeMclc sets it later
        // and it stays before `exp`. A null stands in (both are falsy and it's always replaced).
        let demo = self.is_demo()?.or(Some(Value::Null));
        let meta = obj(vec![("xuid", self.xuid.clone()), ("type", Some(json!("msa"))), ("demo", demo), ("exp", Some(json!(self.exp)))]);
        Ok(obj(vec![
            ("access_token", self.token.clone()),
            ("client_token", Some(json!(client_token()))),
            ("uuid", prop(&self.profile, "id")?),
            ("name", prop(&self.profile, "name")?),
            ("meta", Some(meta)),
            ("user_properties", Some(json!({}))),
        ]))
    }
}

/// Node's `Buffer.from(s, 'base64')`: other characters are skipped, `=` ends it, `-` / `_` are
/// the URL-safe digits, and a last partial byte is kept.
fn node_base64(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.chars() {
        let v = match c {
            'A'..='Z' => c as u32 - 'A' as u32,
            'a'..='z' => c as u32 - 'a' as u32 + 26,
            '0'..='9' => c as u32 - '0' as u32 + 52,
            '+' | '-' => 62,
            '/' | '_' => 63,
            '=' => break,
            _ => continue,
        };
        acc = acc << 6 | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    out
}

/// JS `decodeURIComponent` over text made only of `%XX` escapes.
fn decode_uri_component(s: &str) -> R<String> {
    let bytes: Vec<u8> = s.split('%').skip(1).map(|h| u8::from_str_radix(h, 16).unwrap_or(0)).collect();
    String::from_utf8(bytes).map_err(|_| err("URI malformed"))
}

/// msmc's `_parseLoginToken(...).xuid`.
fn parse_login_token(token: &Js) -> R<Js> {
    let s = match token {
        Some(Value::String(s)) => s,
        None | Some(Value::Null) => return Err(prop(token, "split").unwrap_err()),
        Some(_) => return Err(err("this.mcToken.split is not a function")),
    };
    let Some(part) = s.split('.').nth(1) else {
        return Err(err("Cannot read properties of undefined (reading 'replace')"));
    };
    let text = String::from_utf8_lossy(&node_base64(&part.replace('-', "+").replace('_', "/"))).into_owned();
    // Each UTF-16 unit becomes `%` and the last two hex digits of its code.
    let escaped: String = text.encode_utf16().map(|u| format!("%{:02x}", u & 0xff)).collect();
    let decoded = decode_uri_component(&escaped)?;
    let payload: Value = serde_json::from_str(&decoded).map_err(|_| err(INVALID_JSON))?;
    prop(&Some(payload), "xuid")
}

/// `Auth._get(body)`: the Microsoft token, then Xbox Live user authentication.
async fn ms_get(body: String) -> R<Xbox> {
    let res = node_fetch("POST", "https://login.live.com/oauth20_token.srf", &[("Content-Type", "application/x-www-form-urlencoded".into())], Some(body)).await?;
    check(&res, "error.auth.microsoft")?;
    let ms = res.json()?;
    let ticket = format!("d={}", tpl(&prop(&ms, "access_token")?));
    let body = js::stringify(
        &json!({
            "Properties": { "AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": ticket },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT",
        }),
        0,
    );
    let res = node_fetch("POST", "https://user.auth.xboxlive.com/user/authenticate", &headers(&[]), Some(body)).await?;
    check(&res, "error.auth.xboxLive")?;
    Ok(Xbox { ms, xbl: res.json()? })
}

/// `auth.login(code)`
async fn ms_login(code: &str) -> R<Xbox> {
    ms_get(format!("client_id={CLIENT_ID}&code={code}&grant_type=authorization_code&redirect_uri={REDIRECT}")).await
}

/// `auth.refresh(MS)`: a string is the refresh token; anything else gives its `refresh_token`.
async fn ms_refresh(saved: &Js) -> R<Xbox> {
    let token = match saved {
        Some(Value::String(_)) => saved.clone(),
        _ => prop(saved, "refresh_token")?,
    };
    ms_get(format!("client_id={CLIENT_ID}&refresh_token={}&grant_type=refresh_token", tpl(&token))).await
}

/// `xbox.xAuth(relyingParty)`: the XSTS token as an `XBL3.0` header.
async fn x_auth(xbox: &Xbox, relying_party: &str) -> R<String> {
    let user_token = prop(&xbox.xbl, "Token")?.unwrap_or(Value::Null);
    let body = js::stringify(
        &json!({ "Properties": { "SandboxId": "RETAIL", "UserTokens": [user_token] }, "RelyingParty": relying_party, "TokenType": "JWT" }),
        0,
    );
    let res = node_fetch("POST", "https://xsts.auth.xboxlive.com/xsts/authorize", &headers(&[]), Some(body)).await?;
    let xsts = res.json()?;
    let xerr = prop(&xsts, "XErr")?;
    if truthy(&xerr) {
        let code = match xerr.as_ref().and_then(Value::as_f64) {
            Some(2148916233.0) => "error.auth.xsts.userNotFound",
            Some(2148916235.0) => "error.auth.xsts.bannedCountry",
            Some(2148916236.0 | 2148916237.0) => "error.auth.xsts.child.SK",
            Some(2148916238.0) => "error.auth.xsts.child",
            _ => "error.auth.xsts",
        };
        return Err(AuthError::Code(code.into()));
    }
    let claims = prop(&xsts, "DisplayClaims")?;
    let xui = prop(&claims, "xui")?;
    let first = prop(&xui, "0")?;
    let uhs = prop(&first, "uhs")?;
    Ok(format!("XBL3.0 x={};{}", tpl(&uhs), tpl(&prop(&xsts, "Token")?)))
}

/// `xbox.getMinecraft()`
async fn get_minecraft(xbox: &Xbox) -> R<Minecraft> {
    let identity = x_auth(xbox, "rp://api.minecraftservices.com/").await?;
    let body = js::stringify(&json!({ "identityToken": identity }), 0);
    let res = node_fetch("POST", "https://api.minecraftservices.com/authentication/login_with_xbox", &headers(&[]), Some(body)).await?;
    check(&res, "error.auth.minecraft.login")?;
    let mc_auth = res.json()?;
    let access = prop(&mc_auth, "access_token")?;
    let bearer = format!("Bearer {}", tpl(&access));
    let profile_res = node_fetch("GET", "https://api.minecraftservices.com/minecraft/profile", &headers(&[("Authorization", bearer.clone())]), None).await?;
    let mc_profile = profile_res.json()?;
    let username = || prop(&mc_auth, "username");
    let profile = if truthy(&prop(&mc_profile, "error")?) {
        Some(obj(vec![("id", username()?), ("capes", Some(json!([]))), ("skins", Some(json!([]))), ("name", Some(json!("player"))), ("demo", Some(json!(true)))]))
    } else {
        mc_profile
    };
    let mut mc = Minecraft::new(access.clone(), profile)?;
    if truthy(&mc.is_demo()?) {
        let res = node_fetch("GET", "https://api.minecraftservices.com/entitlements/mcstore", &headers(&[("Authorization", bearer)]), None).await?;
        check(&res, "error.auth.minecraft.entitlements")?;
        let body = res.json()?;
        let items = prop(&body, "items")?;
        let names: Vec<Js> = match &items {
            Some(Value::Array(list)) => list.iter().map(|e| prop(&Some(e.clone()), "name")).collect::<R<_>>()?,
            None | Some(Value::Null) => return Err(prop(&items, "forEach").unwrap_err()),
            Some(_) => return Err(err("json.items.forEach is not a function")),
        };
        let owns = names.iter().any(|n| strict_eq(n, &Some(json!("game_minecraft"))) || strict_eq(n, &Some(json!("product_minecraft"))));
        if owns {
            let gamer_tag = social_gamer_tag(xbox).await?;
            let profile = obj(vec![("id", username()?), ("capes", Some(json!([]))), ("skins", Some(json!([]))), ("name", gamer_tag)]);
            mc = Minecraft::new(access, Some(profile))?;
        } else {
            check(&profile_res, "error.auth.minecraft.profile")?;
        }
    }
    Ok(mc)
}

/// `(await xbox.getSocial()).getProfile().gamerTag`, with msmc's `XPlayer` reads.
async fn social_gamer_tag(xbox: &Xbox) -> R<Js> {
    let header = x_auth(xbox, "http://xboxlive.com").await?;
    let url = "https://profile.xboxlive.com/users/me//profile/settings?settings=GameDisplayName,GameDisplayPicRaw,Gamerscore,Gamertag";
    let hs = [("Content-Type", "application/json".to_string()), ("x-xbl-contract-version", "2".into()), ("Authorization", header)];
    let profile = node_fetch("GET", url, &hs, None).await?.json()?;
    let user = prop(&prop(&profile, "profileUsers")?, "0")?;
    prop(&user, "id")?;
    let settings = prop(&user, "settings")?;
    let list = match &settings {
        Some(Value::Array(list)) => list.clone(),
        None | Some(Value::Null) => return Err(prop(&settings, "find").unwrap_err()),
        Some(_) => return Err(err("user.settings.find is not a function")),
    };
    let find = |id: &str| -> R<Js> {
        for s in &list {
            if loose_eq_str(&prop(&Some(s.clone()), "id")?, id) {
                return Ok(Some(s.clone()));
            }
        }
        Ok(None)
    };
    let gamer_tag = opt(&find("Gamertag")?, "value");
    opt(&find("GameDisplayName")?, "value");
    prop(&find("GameDisplayPicRaw")?, "value")?;
    prop(&find("Gamerscore")?, "value")?;
    Ok(gamer_tag)
}

// ---- errors ---------------------------------------------------------------------------------

/// msmc's lexicon (English).
fn lexicon(code: &str) -> Option<&'static str> {
    Some(match code {
        "error" => "An unknown error has occurred",
        "error.auth" => "An unknown authentication error has occurred",
        "error.auth.microsoft" => "Failed to login to Microsoft account",
        "error.auth.xboxLive" => "Failed to login to Xbox Live",
        "error.auth.xsts" => "Unknown error occurred when attempting to optain an Xbox Live Security Token",
        "error.auth.xsts.userNotFound" => "The given Microsoft account doesn't have an Xbox account",
        "error.auth.xsts.bannedCountry" => "The given Microsoft account is from a country where Xbox live is not available",
        "error.auth.xsts.child" => "The account is a child (under 18) and cannot proceed unless the account is added to a Family account by an adult",
        "error.auth.xsts.child.SK" => "South Korean law: Go to the Xbox page and grant parental rights to continue logging in.",
        "error.auth.minecraft" => "Unknown error occurred when attempting to login to Minecraft",
        "error.auth.minecraft.login" => "Failed to authenticate with Mojang with given Xbox account",
        "error.auth.minecraft.profile" => "Failed to fetch Minecraft profile",
        "error.auth.minecraft.entitlements" => "Failed to fetch player entitlements",
        "error.gui" => "An unknown gui framework error has occurred",
        "error.gui.closed" => "Gui closed by user",
        "error.gui.raw.noBrowser" => "no chromium browser was set, cannot continue!",
        "error.state.invalid" => "[Internal]: Method not implemented.",
        "error.state.invalid.http" => "[Internal]: Http server support not present in current environment.",
        "error.state.invalid.gui" => "[Internal]: Invalid gui framework.",
        "error.state.invalid.redirect" => "[Internal]: The token must have a redirect starting with 'http://localhost/' for this function to work!",
        "error.state.invalid.electron" => "[Internal]: It seems you're attempting to load electron on the frontend. A critical function is missing!",
        "load" => "Generic load event",
        "gui" => "Gui component",
        _ => return None,
    })
}

/// msmc's `getCode`: the code's text, shortening it a part at a time until one is known.
fn get_code(code: &str) -> String {
    let mut parts: Vec<&str> = code.split('.').collect();
    while !parts.is_empty() {
        if let Some(t) = lexicon(&parts.join(".")) {
            return t.to_string();
        }
        parts.pop();
    }
    code.to_string()
}

/// auth.cjs `describeAuthError`: a sentence the player can act on.
pub fn describe_auth_error(e: &AuthError) -> String {
    let (code, status) = match e {
        AuthError::Error(m) => return m.clone(),
        AuthError::Code(c) => (c.clone(), None),
        AuthError::Response { ts, status } => (ts.to_string(), Some(*status)),
    };
    if code == "error.gui.closed" {
        return "Sign-in cancelled".into();
    }
    if code.starts_with("error.auth.xsts.userNotFound") || code == "error.auth.xsts.user" {
        return "This Microsoft account has no Xbox profile yet. Sign in once at xbox.com, then try again.".into();
    }
    if code.starts_with("error.auth.xsts.child") {
        return "This account is under 18 and needs to be added to a Microsoft Family group by an adult.".into();
    }
    if code.starts_with("error.auth.xsts.banned") {
        return "Xbox Live isn't available in this account's country.".into();
    }
    if code == "error.auth.minecraft.profile" {
        return "This account has no Minecraft: Java Edition profile. Buy Java Edition or pick another account.".into();
    }
    let message = get_code(if code.is_empty() { "error" } else { &code });
    match status {
        Some(s) if s != 0 => format!("{message} (HTTP {s})"),
        _ if message.is_empty() => "Microsoft sign-in failed".into(),
        _ => message,
    }
}

/// Rate limits, timeouts and outages are temporary: they must never read as "signed out".
fn is_transient(e: &AuthError, msg: &str) -> bool {
    if let AuthError::Response { status, .. } = e
        && (*status == 429 || *status >= 500)
    {
        return true;
    }
    static RE: LazyLock<regex::Regex> =
        LazyLock::new(|| js::regex(r"\b(429|5\d\d)\b|rate|too many|timeout|timed out|network|fetch failed|ENOTFOUND|ECONNRESET|ETIMEDOUT|EAI_AGAIN", true));
    RE.is_match(msg)
}

// ---- the accounts file ----------------------------------------------------------------------

fn xclient(app_data: &str) -> String {
    js::path_join(app_data, ".xclient")
}

pub fn account_path(app_data: &str) -> String {
    js::path_join(&xclient(app_data), "ms-account.json")
}

/// One line per sign-in result (never tokens) in `.xclient/logs/auth.log`.
fn auth_log(app_data: &str, line: &str) {
    let file = js::path_join(&js::path_join(&xclient(app_data), "logs"), "auth.log");
    if mkdir_p(&js::dirname(&file)).is_err() || std::path::Path::new(&file).is_dir() {
        return;
    }
    let stamp = chrono::DateTime::from_timestamp_millis(clock::now_ms() as i64).unwrap_or_default().format("%Y-%m-%dT%H:%M:%S%.3fZ");
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&file) {
        let _ = f.write_all(format!("[{stamp}] {line}\n").as_bytes());
    }
}

/// auth.cjs `normalizeUuid`: `''` when falsy, else `String(uuid)` without dashes, lowercased.
fn normalize_uuid(uuid: &Js) -> String {
    if !truthy(uuid) { String::new() } else { tpl(uuid).replace('-', "").to_lowercase() }
}

fn avatar_url(uuid: &Js) -> Js {
    let id = normalize_uuid(uuid);
    if id.is_empty() { Some(Value::Null) } else { Some(json!(format!("https://mc-heads.net/avatar/{id}/64"))) }
}

/// The accounts file in memory. `accounts` keeps JS key order through `js::object_keys`.
#[derive(Clone)]
struct Store {
    active_id: Option<String>,
    accounts: Map<String, Value>,
}

impl Store {
    fn empty() -> Self {
        Store { active_id: None, accounts: Map::new() }
    }

    fn to_value(&self) -> Value {
        json!({ "version": 2, "activeId": self.active_id, "accounts": self.accounts })
    }

    /// `store.accounts[id]` is truthy: an own account, or `constructor` from Object.prototype.
    fn has(&self, id: &str) -> bool {
        id == "constructor" || js::truthy(self.accounts.get(id))
    }

    /// `store.accounts[id]` as a value (the prototype's function reads as an empty object).
    fn entry(&self, id: &str) -> Js {
        match self.accounts.get(id) {
            Some(v) => Some(v.clone()),
            None if id == "constructor" => Some(json!({})),
            None => None,
        }
    }

    fn first_key(&self) -> Option<String> {
        js::object_keys(&self.accounts).into_iter().next()
    }

    fn active_entry(&self) -> Js {
        let id = self.active_id.as_deref().filter(|s| !s.is_empty())?;
        or(self.entry(id), None)
    }
}

fn with_profile(value: &Value, id: &str, legacy: bool) -> Value {
    let profile = get(value, "profile");
    let mut p = js::spread(profile.as_ref());
    p.insert("uuid".into(), json!(id));
    p.insert("skinUrl".into(), avatar_url(&Some(json!(id))).unwrap());
    if legacy {
        return Value::Object(p);
    }
    let mut out = js::spread(Some(value));
    out.insert("profile".into(), Value::Object(p));
    Value::Object(out)
}

fn migrate_store(raw: &Value) -> Store {
    if !matches!(raw, Value::Object(_) | Value::Array(_)) {
        return Store::empty();
    }
    let accounts_raw = get(raw, "accounts");
    if js::to_number(get(raw, "version").as_ref()) >= 2.0 && truthy(&accounts_raw) && matches!(accounts_raw, Some(Value::Object(_) | Value::Array(_))) {
        let mut accounts = Map::new();
        let entries: Vec<(String, Value)> = match accounts_raw.unwrap() {
            Value::Object(m) => js::object_keys(&m).into_iter().map(|k| (k.clone(), m[&k].clone())).collect(),
            Value::Array(a) => a.into_iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
            _ => unreachable!(),
        };
        for (key, value) in entries {
            if !matches!(value, Value::Object(_) | Value::Array(_)) {
                continue;
            }
            let id = normalize_uuid(&or(opt(&get(&value, "profile"), "uuid"), Some(json!(key))));
            if id.is_empty() {
                continue;
            }
            accounts.insert(id.clone(), with_profile(&value, &id, false));
        }
        let mut store = Store { active_id: None, accounts };
        let active = normalize_uuid(&get(raw, "activeId"));
        store.active_id = if active.is_empty() || !store.has(&active) { store.first_key() } else { Some(active) };
        return store;
    }
    let refresh = get(raw, "refresh");
    let profile = get(raw, "profile");
    if truthy(&refresh) && truthy(&profile) {
        let id = normalize_uuid(&get(profile.as_ref().unwrap(), "uuid"));
        if id.is_empty() {
            return Store::empty();
        }
        let entry = obj(vec![
            ("refresh", refresh),
            ("profile", Some(with_profile(raw, &id, true))),
            ("mclc", get(raw, "mclc")),
            ("savedAt", or(get(raw, "savedAt"), Some(json!(clock::now_ms())))),
        ]);
        let mut accounts = Map::new();
        accounts.insert(id.clone(), entry);
        return Store { active_id: Some(id), accounts };
    }
    Store::empty()
}

/// The parsed file, or `None` when it's missing, blank, unreadable or broken.
fn read_store_file(file: &str) -> Option<Value> {
    if !exists(file) {
        return None;
    }
    let text = read_text(file).ok()?;
    if js::trim(&text).is_empty() {
        return None;
    }
    serde_json::from_str(&text).ok()
}

/// A corrupt or half-written file falls back to the last good copy (`.bak`).
fn load_store(app_data: &str) -> Store {
    let file = account_path(app_data);
    if let Some(raw) = read_store_file(&file).filter(|v| js::truthy(Some(v))) {
        return migrate_store(&raw);
    }
    if let Some(backup) = read_store_file(&format!("{file}.bak")).filter(|v| js::truthy(Some(v))) {
        if exists(&file) {
            auth_log(app_data, "account file unreadable · restored from backup");
        }
        return migrate_store(&backup);
    }
    Store::empty()
}

/// Written to a temp file and renamed over the original; the old file is kept as `.bak`.
fn save_store(app_data: &str, store: &Store) -> R<()> {
    let file = account_path(app_data);
    mkdir_p(&js::dirname(&file)).map_err(err)?;
    let tmp = format!("{file}.tmp");
    let text = js::stringify(&store.to_value(), 2);
    write_file(&tmp, text.as_bytes()).map_err(err)?;
    if read_store_file(&file).is_some_and(|v| js::truthy(Some(&v))) {
        let _ = std::fs::copy(&file, format!("{file}.bak"));
    }
    if js::node_rename(&tmp, &file).is_err() {
        write_file(&file, text.as_bytes()).map_err(err)?;
        let _ = std::fs::remove_file(&tmp);
    }
    Ok(())
}

fn update_store(app_data: &str, mutate: impl FnOnce(&mut Store)) -> R<Store> {
    let mut store = load_store(app_data);
    mutate(&mut store);
    save_store(app_data, &store)?;
    Ok(store)
}

/// auth.cjs `profileFromMinecraft`.
fn profile_from_minecraft(mc: &Minecraft) -> R<Value> {
    let auth = Some(mc.mclc()?);
    let uuid = normalize_uuid(&or(or(opt(&auth, "uuid"), opt(&mc.profile, "id")), Some(json!(""))));
    let demo = truthy(&mc.is_demo()?) || truthy(&opt(&mc.profile, "demo"));
    Ok(json!({
        "name": or(or(opt(&auth, "name"), opt(&mc.profile, "name")), Some(json!("Player"))),
        "uuid": uuid,
        "skinUrl": avatar_url(&Some(json!(uuid))),
        "demo": demo,
        "xuid": or(mc.xuid.clone(), Some(json!(""))),
    }))
}

/// Shape tokens the way the launcher expects (`normalizeMclc`): `None` without a token, UUID
/// or name.
fn normalize_mclc(mclc: &Js, profile: &Js) -> Option<Value> {
    let token = opt(mclc, "access_token");
    if !truthy(&token) {
        return None;
    }
    let uuid = normalize_uuid(&or(opt(mclc, "uuid"), opt(profile, "uuid")));
    let name = or(opt(mclc, "name"), opt(profile, "name"));
    if uuid.is_empty() || !truthy(&name) {
        return None;
    }
    let meta_raw = opt(mclc, "meta");
    let mut meta = match &meta_raw {
        Some(v @ (Value::Object(_) | Value::Array(_))) => js::spread(Some(v)),
        _ => Map::new(),
    };
    meta.insert("type".into(), json!("msa"));
    let demo = truthy(&opt(&meta_raw, "demo")) || truthy(&opt(profile, "demo"));
    meta.insert("demo".into(), json!(demo));
    Some(obj(vec![
        ("access_token", token),
        ("client_token", or(opt(mclc, "client_token"), Some(json!("x-client")))),
        ("uuid", Some(json!(uuid))),
        ("name", name),
        ("user_properties", or(opt(mclc, "user_properties"), Some(json!("{}")))),
        ("meta", Some(Value::Object(meta))),
    ]))
}

/// `'live' | 'dead'` (401/403) `| 'unknown'` (offline, rate-limited, server error).
async fn token_status(access_token: &Js) -> &'static str {
    if !truthy(access_token) {
        return "dead";
    }
    let req = UNDICI
        .get(via("https://api.minecraftservices.com/minecraft/profile"))
        .header("Authorization", format!("Bearer {}", tpl(access_token)))
        .header("User-Agent", "X-Client/1.0")
        .timeout(Duration::from_secs(8));
    match req.send().await {
        Ok(res) => {
            let status = res.status().as_u16();
            let _ = res.bytes().await;
            match status {
                200..=299 => "live",
                401 | 403 => "dead",
                _ => "unknown",
            }
        }
        Err(_) => "unknown",
    }
}

/// Minecraft tokens last 24h (msmc reports 23h); older saves only have `savedAt`.
fn token_expiry(entry: &Js) -> f64 {
    let finite = |k| match opt(entry, k) {
        Some(Value::Number(n)) => n.as_f64().filter(|x| x.is_finite()),
        _ => None,
    };
    finite("mcExp").or_else(|| finite("savedAt").map(|s| s + MC_TOKEN_LIFETIME)).unwrap_or(0.0)
}

fn list_profiles(store: &Store) -> Value {
    let list: Vec<Value> = js::object_keys(&store.accounts)
        .iter()
        .map(|k| {
            let entry = Some(store.accounts[k].clone());
            let profile = opt(&entry, "profile");
            let mut p = js::spread(profile.as_ref());
            let uuid = opt(&profile, "uuid");
            p.insert("skinUrl".into(), or_null(or(avatar_url(&uuid).filter(|v| !v.is_null()), opt(&profile, "skinUrl"))));
            let active = store.active_id.as_deref().is_some_and(|a| normalize_uuid(&uuid) == a);
            p.insert("active".into(), json!(active));
            Value::Object(p)
        })
        .collect();
    Value::Array(list)
}

fn signed_out_message() -> Value {
    json!({ "ok": false, "auth": null, "profile": null, "message": "Sign in with Microsoft to play online." })
}

/// Interactive Microsoft sign-in: adds or updates the account and makes it active. `get_code`
/// shows Microsoft's page and answers the redirect's `code`, or msmc's window error code.
pub async fn login_with_microsoft(app_data: &str, get_code: impl AsyncFnOnce() -> Result<String, String>) -> Result<Value, String> {
    let xbox = match async { ms_login(&get_code().await.map_err(AuthError::Code)?).await }.await {
        Ok(x) => x,
        Err(e) => {
            let msg = describe_auth_error(&e);
            auth_log(app_data, &format!("login: Microsoft step failed · {msg}"));
            if js::regex("cancel|closed|abort", true).is_match(&msg) {
                return Ok(json!({ "ok": false, "message": "Sign-in cancelled" }));
            }
            return Ok(json!({ "ok": false, "message": msg }));
        }
    };
    let mc = match get_minecraft(&xbox).await {
        Ok(mc) => mc,
        Err(e) => {
            let msg = describe_auth_error(&e);
            auth_log(app_data, &format!("login: Xbox/Minecraft step failed · {msg}"));
            return Ok(json!({ "ok": false, "message": msg }));
        }
    };
    let rest = async {
        if truthy(&mc.is_demo()?) {
            return Ok(json!({ "ok": false, "message": "This Microsoft account does not own Minecraft: Java Edition." }));
        }
        let profile = profile_from_minecraft(&mc)?;
        let mclc = normalize_mclc(&Some(mc.mclc()?), &Some(profile.clone()));
        let refresh = xbox.save()?;
        let id = normalize_uuid(&Some(profile["uuid"].clone()));
        let Some(mclc) = mclc.filter(|_| !id.is_empty()) else {
            return Ok(json!({ "ok": false, "message": "Microsoft login succeeded but no Minecraft profile UUID was returned." }));
        };
        let mut existed = false;
        let entry = obj(vec![
            ("refresh", refresh),
            ("profile", Some(profile.clone())),
            ("mclc", Some(mclc)),
            ("mcExp", Some(json!(mc.exp))),
            ("savedAt", Some(json!(clock::now_ms()))),
        ]);
        let store = update_store(app_data, |s| {
            existed = s.has(&id);
            s.accounts.insert(id.clone(), entry);
            s.active_id = Some(id.clone());
        })?;
        let name = tpl(&Some(profile["name"].clone()));
        auth_log(app_data, &format!("login: signed in as {name}"));
        let message = if existed { format!("Switched to {name}") } else { format!("Signed in as {name}") };
        Ok::<Value, AuthError>(json!({ "ok": true, "profile": profile, "accounts": list_profiles(&store), "message": message }))
    };
    rest.await.map_err(|e| describe_auth_error(&e))
}

/// Full Microsoft → Xbox → Minecraft refresh. The rotated refresh token is saved the moment it
/// arrives, before the steps that hit rate limits.
async fn refresh_entry(app_data: &str, id: &str, entry: &Js) -> R<Value> {
    let saved = opt(entry, "refresh");
    let xbox = ms_refresh(&saved).await?;
    let rotated = xbox.save()?;
    if truthy(&rotated) && !strict_eq(&rotated, &saved) {
        update_store(app_data, |s| {
            if let Some(Value::Object(e)) = s.accounts.get_mut(id) {
                e.insert("refresh".into(), rotated.clone().unwrap());
            }
        })?;
    }
    let mc = get_minecraft(&xbox).await?;
    if truthy(&mc.is_demo()?) {
        return Err(err("This Microsoft account does not own Minecraft: Java Edition."));
    }
    let profile = profile_from_minecraft(&mc)?;
    let Some(mclc) = normalize_mclc(&Some(mc.mclc()?), &Some(profile.clone())) else {
        return Err(err("Microsoft refresh succeeded but no Minecraft session token was returned."));
    };
    Ok(obj(vec![
        ("refresh", or(rotated, saved)),
        ("profile", Some(profile)),
        ("mclc", Some(mclc)),
        ("mcExp", Some(json!(mc.exp))),
        ("savedAt", Some(json!(clock::now_ms()))),
    ]))
}

fn ok_result(entry: &Js) -> R<Value> {
    let profile = opt(entry, "profile");
    let name = prop(&profile, "name")?;
    Ok(obj(vec![
        ("ok", Some(json!(true))),
        ("auth", Some(normalize_mclc(&opt(entry, "mclc"), &profile).unwrap_or(Value::Null))),
        ("profile", profile),
        ("message", Some(json!(format!("Using account {}", tpl(&name))))),
    ]))
}

async fn resolve_launch_auth(app_data: &str, id: &str) -> Value {
    let entry = load_store(app_data).entry(id);
    if !truthy(&opt(&entry, "refresh")) {
        return signed_out_message();
    }
    let profile = opt(&entry, "profile");
    // Reuse the saved Minecraft token while it's valid: refreshing on every launch is what
    // tripped Mojang's rate limit.
    let cached = normalize_mclc(&opt(&entry, "mclc"), &profile);
    let exp = token_expiry(&entry);
    if let Some(c) = &cached
        && exp - clock::now_ms() > REFRESH_MARGIN
    {
        if token_status(&get(c, "access_token")).await != "dead" {
            return ok_result(&entry).unwrap_or_else(|e| json!({ "threw": describe_auth_error(&e) }));
        }
        auth_log(app_data, "saved Minecraft token rejected · refreshing");
    }
    let refreshed = async {
        let updated = refresh_entry(app_data, id, &entry).await?;
        let new_id = Some(normalize_uuid(&opt(&opt(&Some(updated.clone()), "profile"), "uuid"))).filter(|s| !s.is_empty()).unwrap_or_else(|| id.to_string());
        update_store(app_data, |s| {
            if new_id != id {
                s.accounts.shift_remove(id);
            }
            s.accounts.insert(new_id.clone(), updated.clone());
            if s.active_id.as_deref() == Some(id) {
                s.active_id = Some(new_id.clone());
            }
        })?;
        ok_result(&Some(updated))
    };
    match refreshed.await {
        Ok(v) => v,
        Err(e) => {
            let msg = describe_auth_error(&e);
            let transient = is_transient(&e, &msg);
            auth_log(app_data, &format!("refresh failed{} · {msg}", if transient { " (temporary)" } else { "" }));
            let profile = or_null(profile);
            if transient {
                if cached.is_some() && exp > clock::now_ms() {
                    return ok_result(&entry).unwrap_or_else(|e| json!({ "threw": describe_auth_error(&e) }));
                }
                return json!({
                    "ok": false, "auth": null, "transient": true, "profile": profile,
                    "message": format!("Microsoft is busy right now. You're still signed in, so try again in a minute. ({msg})"),
                });
            }
            json!({ "ok": false, "auth": null, "profile": profile, "message": format!("Session expired. Sign in with Microsoft again. ({msg})") })
        }
    }
}

type Inflight = Arc<tokio::sync::OnceCell<Value>>;
static INFLIGHT: LazyLock<Mutex<HashMap<String, Inflight>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// A valid launch authorization, refreshing only when needed. `account_id` picks a saved account
/// other than the active one. Calls for the same account share one refresh (the refresh token
/// rotates, so two at once would race).
pub async fn get_launch_auth(app_data: &str, account_id: Option<&Value>) -> Value {
    let store = load_store(app_data);
    let wanted = normalize_uuid(&account_id.cloned());
    let id = if wanted.is_empty() { store.active_id.clone().unwrap_or_default() } else { wanted };
    if id.is_empty() || !truthy(&opt(&store.entry(&id), "refresh")) {
        return signed_out_message();
    }
    let (cell, first) = {
        let mut map = INFLIGHT.lock().unwrap();
        match map.get(&id) {
            Some(c) => (c.clone(), false),
            None => {
                let c: Inflight = Arc::new(tokio::sync::OnceCell::new());
                map.insert(id.clone(), c.clone());
                (c, true)
            }
        }
    };
    let value = cell.get_or_init(|| resolve_launch_auth(app_data, &id)).await.clone();
    if first {
        INFLIGHT.lock().unwrap().remove(&id);
    }
    value
}

/// The stored session only: no Microsoft refresh, no live profile check.
pub fn get_cached_auth(app_data: &str) -> Value {
    let store = load_store(app_data);
    let entry = store.active_entry();
    let profile = opt(&entry, "profile");
    if !truthy(&profile) {
        return signed_out_message();
    }
    let auth = normalize_mclc(&opt(&entry, "mclc"), &profile);
    let token = auth.as_ref().and_then(|a| a.get("access_token")).cloned();
    if !truthy(&token) || token_expiry(&entry) <= clock::now_ms() {
        return json!({ "ok": false, "auth": null, "profile": profile, "message": "Session expired. Sign in with Microsoft again." });
    }
    json!({ "ok": true, "auth": auth, "profile": profile, "message": format!("Using account {}", tpl(&opt(&profile, "name"))) })
}

fn account_info(store: &Store) -> Value {
    let entry = store.active_entry();
    let accounts = list_profiles(store);
    let profile = opt(&entry, "profile");
    if !truthy(&profile) {
        return json!({ "signedIn": false, "profile": null, "accounts": accounts });
    }
    let mut p = js::spread(profile.as_ref());
    p.insert("skinUrl".into(), or_null(or(avatar_url(&get(profile.as_ref().unwrap(), "uuid")).filter(|v| !v.is_null()), get(profile.as_ref().unwrap(), "skinUrl"))));
    json!({ "signedIn": true, "profile": p, "accounts": accounts })
}

pub fn get_account_info(app_data: &str) -> Value {
    account_info(&load_store(app_data))
}

fn with_info(head: Value, info: Value) -> Value {
    let mut out = head.as_object().cloned().unwrap_or_default();
    out.extend(info.as_object().cloned().unwrap_or_default());
    Value::Object(out)
}

fn info_name(info: &Value) -> Js {
    opt(&info.get("profile").cloned(), "name")
}

/// `Err` where Node throws (the accounts file can't be written).
pub fn switch_account(app_data: &str, uuid: Option<&Value>) -> Result<Value, String> {
    let mut store = load_store(app_data);
    let id = normalize_uuid(&uuid.cloned());
    if id.is_empty() || !store.has(&id) {
        return Ok(with_info(json!({ "ok": false, "message": "Account not found" }), get_account_info(app_data)));
    }
    store.active_id = Some(id);
    save_store(app_data, &store).map_err(|e| describe_auth_error(&e))?;
    let info = get_account_info(app_data);
    let name = or(info_name(&info), Some(json!("account")));
    Ok(with_info(json!({ "ok": true, "message": format!("Switched to {}", tpl(&name)) }), info))
}

/// Remove one saved account; if it was active, the next one (or none) becomes active.
pub fn remove_account(app_data: &str, uuid: Option<&Value>) -> Result<Value, String> {
    let mut store = load_store(app_data);
    let id = normalize_uuid(&uuid.cloned());
    if id.is_empty() || !store.has(&id) {
        return Ok(with_info(json!({ "ok": false, "message": "Account not found" }), get_account_info(app_data)));
    }
    let name = tpl(&or(opt(&opt(&store.entry(&id), "profile"), "name"), Some(json!("account"))));
    store.accounts.shift_remove(&id);
    if store.active_id.as_deref() == Some(id.as_str()) {
        store.active_id = store.first_key();
    }
    save_store(app_data, &store).map_err(|e| describe_auth_error(&e))?;
    let info = get_account_info(app_data);
    let message = if info["signedIn"] == true { format!("Removed {name} · now using {}", tpl(&info_name(&info))) } else { format!("Removed {name}") };
    Ok(with_info(json!({ "ok": true, "message": message }), info))
}

/// Sign out of the active account only (other saved accounts stay).
pub fn logout_microsoft(app_data: &str) -> Result<Value, String> {
    let mut store = load_store(app_data);
    let active = store.active_id.clone().filter(|a| !a.is_empty() && store.has(a));
    let Some(active) = active else {
        save_store(app_data, &Store::empty()).map_err(|e| describe_auth_error(&e))?;
        return Ok(json!({ "ok": true, "message": "Signed out", "signedIn": false, "profile": null, "accounts": [] }));
    };
    let name = tpl(&or(opt(&opt(&store.entry(&active), "profile"), "name"), Some(json!("account"))));
    store.accounts.shift_remove(&active);
    store.active_id = store.first_key();
    save_store(app_data, &store).map_err(|e| describe_auth_error(&e))?;
    let info = get_account_info(app_data);
    let message = if info["signedIn"] == true { format!("Signed out of {name} · switched to {}", tpl(&info_name(&info))) } else { format!("Signed out of {name}") };
    Ok(with_info(json!({ "ok": true, "message": message }), info))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_like_node() {
        assert_eq!(node_base64("eyJ4dWlkIjoiMSJ9ab"), b"{\"xuid\":\"1\"}i");
        assert_eq!(node_base64("ey!J4 dWl=kIjoi"), b"{\"xui");
        assert_eq!(node_base64("e"), b"");
    }

    #[test]
    fn codes() {
        assert_eq!(get_code("error.auth.xsts.weird"), "Unknown error occurred when attempting to optain an Xbox Live Security Token");
        assert_eq!(describe_auth_error(&AuthError::Response { ts: "error.auth.microsoft", status: 400 }), "Failed to login to Microsoft account (HTTP 400)");
        assert_eq!(describe_auth_error(&AuthError::Code("error.gui.closed".into())), "Sign-in cancelled");
    }
}
