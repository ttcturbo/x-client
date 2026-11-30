//! Port of electron/capeReview.cjs: moderated custom capes. A cape goes to exorcism.site for
//! review and other X Client players see it only once a moderator approves it.
//!
//! Ownership is proven with the account's Mojang player certificate: the launcher signs a
//! one-time serverId from the site plus the PNG hash, and the site checks Mojang's signature on
//! the certificate. The token only ever goes to Mojang.
//!
//! Sign-in isn't ported yet (auth.cjs), so the app hands in `get_launch_auth`: an async call that
//! answers like `getLaunchAuth(app)` (a JSON value; `Err` is a thrown error's message).
//!
//! JS semantics kept on purpose: the state file and server answers are any JSON values (a
//! status can be an object, a token an array), `||` truthiness, strict `===`, the spread of a
//! non-object state, `String()` of odd values, and Node's errors for a bad key.

use crate::{clock, js};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

const DEFAULT_API: &str = "https://exorcism.site/xclient";
const MOJANG_CERTS: &str = "https://api.minecraftservices.com/player/certificates";
const UA: &str = "X-Client launcher";
const OSSL_UNSUPPORTED: &str = "error:1E08010C:DECODER routines::unsupported";

/// `process.env.XCLIENT_CAPE_API || 'https://exorcism.site/xclient'`.
pub fn api_base() -> String {
    std::env::var("XCLIENT_CAPE_API").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| DEFAULT_API.into())
}

/// Cape Provider template: approved capes only.
pub fn cape_provider_uri_template() -> String {
    format!("{}/capes/$id.png", api_base())
}

static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .no_proxy()
        .user_agent("node")
        .redirect(reqwest::redirect::Policy::limited(20))
        .build()
        .expect("http client")
});

/// Fixed hosts go to the parity harness's fake server when it sets XCLIENT_HOST_PROXY.
fn via(url: &str) -> String {
    match std::env::var("XCLIENT_HOST_PROXY") {
        Ok(proxy) if !proxy.is_empty() => match url.strip_prefix("https://") {
            Some(rest) => format!("{proxy}/{rest}"),
            None => url.to_string(),
        },
        _ => url.to_string(),
    }
}

/// `data?.key`: a field of an object answer; nothing for any other value.
fn field<'a>(v: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    match v {
        Some(Value::Object(m)) => m.get(key),
        _ => None,
    }
}

/// `a || b`
fn or(v: Option<&Value>, fallback: Value) -> Value {
    if js::truthy(v) { v.unwrap().clone() } else { fallback }
}

/// `a.message || a.error || fallback` (the value itself, not its text).
fn server_message(data: Option<&Value>, fallback: String) -> Value {
    let msg = field(data, "message");
    if js::truthy(msg) {
        return msg.unwrap().clone();
    }
    or(field(data, "error"), Value::String(fallback))
}

/// `a === b` for values that came out of JSON: objects are never the same object twice.
fn strict_eq(a: Option<&Value>, b: Option<&Value>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(Value::Null), Some(Value::Null)) => true,
        (Some(Value::Bool(x)), Some(Value::Bool(y))) => x == y,
        (Some(Value::Number(x)), Some(Value::Number(y))) => x.as_f64() == y.as_f64(),
        (Some(Value::String(x)), Some(Value::String(y))) => x == y,
        _ => false,
    }
}

struct Reply {
    status: u16,
    data: Option<Value>,
}

impl Reply {
    fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// `fetch` then `res.json()` with failures as `null`: "fetch failed" when no answer came.
async fn fetch_json(req: reqwest::RequestBuilder) -> Result<Reply, String> {
    let res = req.send().await.map_err(|_| "fetch failed".to_string())?;
    let status = res.status().as_u16();
    let data = match res.bytes().await {
        Ok(bytes) => {
            // undici drops a UTF-8 BOM, then its TextDecoder drops another.
            let text = String::from_utf8_lossy(&bytes);
            let once = text.strip_prefix('\u{feff}').unwrap_or(&text);
            serde_json::from_str::<Value>(once.strip_prefix('\u{feff}').unwrap_or(once)).ok()
        }
        Err(_) => None,
    };
    Ok(Reply { status, data })
}

async fn post_json(url: &str, body: &Value) -> Result<Reply, String> {
    let req = CLIENT
        .post(url)
        .header("Content-Type", "application/json")
        .header("User-Agent", UA)
        .body(js::stringify(body, 0));
    fetch_json(req).await
}

fn state_path(app_data: &str) -> PathBuf {
    Path::new(app_data).join(".xclient").join("cape-review.json")
}

/// The saved review state: whatever JSON the file holds, `{}` when it's unreadable or falsy.
fn load_state(app_data: &str) -> Value {
    let Ok(bytes) = std::fs::read(state_path(app_data)) else {
        return json!({});
    };
    match serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes)) {
        Ok(v) if js::truthy(Some(&v)) => v,
        _ => json!({}),
    }
}

/// `{ ...loadState(app), ...patch }` written back with two-space indents.
fn save_state(app_data: &str, patch: Vec<(&str, Value)>) -> Result<Map<String, Value>, String> {
    let mut next = js::spread(Some(&load_state(app_data)));
    for (k, v) in patch {
        next.insert(k.to_string(), v);
    }
    let p = state_path(app_data);
    let dir = p.parent().unwrap();
    mkdir_p(dir)?;
    let text = js::stringify(&Value::Object(next.clone()), 2);
    let shown = p.to_string_lossy().into_owned();
    if p.is_dir() {
        return Err(format!("EISDIR: illegal operation on a directory, open '{shown}'"));
    }
    std::fs::write(&p, text).map_err(|e| js::fs_error_message(&e, "open", &shown))?;
    Ok(next)
}

/// `fs.mkdirSync(dir, { recursive: true })`.
pub(crate) fn mkdir_p(dir: &Path) -> Result<(), String> {
    if dir.is_dir() {
        return Ok(());
    }
    // A file in the way, named as the folder asked for: EEXIST when it is that folder, ENOTDIR
    // when it is one further up.
    let shown = dir.to_string_lossy();
    if dir.exists() {
        return Err(format!("EEXIST: file already exists, mkdir '{shown}'"));
    }
    let mut cur = PathBuf::new();
    for part in dir.components() {
        cur.push(part);
        if cur.exists() && !cur.is_dir() {
            return Err(format!("ENOTDIR: not a directory, mkdir '{shown}'"));
        }
    }
    std::fs::create_dir_all(dir).map_err(|e| js::fs_error_message(&e, "mkdir", &dir.to_string_lossy()))
}

fn state_field<'a>(state: &'a Value, key: &str) -> Option<&'a Value> {
    field(Some(state), key)
}

/// Mojang player certificate, cached (per uuid) until 10 minutes before it expires.
static CERT_CACHE: Mutex<Option<(Value, Value)>> = Mutex::new(None);

/// Forget the cached certificate (a fresh `require` of the Node module).
pub fn reset_cert_cache() {
    *CERT_CACHE.lock().unwrap() = None;
}

async fn player_certificate(auth: &Value) -> Result<Value, String> {
    let uuid = field(Some(auth), "uuid");
    if let Some((cached_uuid, cert)) = CERT_CACHE.lock().unwrap().as_ref() {
        let expires = js::date_parse(&js::template(field(Some(cert), "expiresAt")));
        if strict_eq(Some(cached_uuid), uuid) && expires - clock::now_ms() > 10.0 * 60.0 * 1000.0 {
            return Ok(cert.clone());
        }
    }
    let token = js::template(field(Some(auth), "access_token"));
    let req = CLIENT.post(via(MOJANG_CERTS)).header("Authorization", format!("Bearer {token}")).body(Vec::new());
    let res = fetch_json(req).await?;
    let pair = field(res.data.as_ref(), "keyPair");
    if !res.ok()
        || !js::truthy(field(pair, "privateKey"))
        || !js::truthy(field(pair, "publicKey"))
        || !js::truthy(field(res.data.as_ref(), "publicKeySignatureV2"))
    {
        return Err(format!("Minecraft could not confirm your account ({}). Sign in again and retry.", res.status));
    }
    let cert = res.data.unwrap();
    *CERT_CACHE.lock().unwrap() = Some((uuid.cloned().unwrap_or(Value::Null), cert.clone()));
    Ok(cert)
}

/// `getLaunchAuth(app)` checked: the auth object, or the error to show.
async fn account_auth(get_launch_auth: impl AsyncFnOnce() -> Result<Value, String>) -> Result<Value, String> {
    let res = get_launch_auth().await?;
    let auth = field(Some(&res), "auth");
    if !js::truthy(field(Some(&res), "ok"))
        || !js::truthy(field(auth, "access_token"))
        || !js::truthy(field(auth, "uuid"))
        || !js::truthy(field(auth, "name"))
    {
        let msg = field(Some(&res), "message");
        return Err(if js::truthy(msg) { js::to_string(msg.unwrap()) } else { "Sign in with Microsoft to share a cape.".into() });
    }
    Ok(auth.unwrap().clone())
}

/// `crypto.createSign('SHA256').update(message).sign(key).toString('base64')`, for the keys
/// Mojang hands out (RSA, PEM).
fn sign(key: &Value, message: &str) -> Result<String, String> {
    use rsa::pkcs1::DecodeRsaPrivateKey;
    use rsa::pkcs8::DecodePrivateKey;
    use rsa::signature::{SignatureEncoding, Signer};
    let pem = match key {
        Value::String(s) => s,
        Value::Number(n) => return Err(key_type_error(&format!("type number ({})", js::number_to_string(n.as_f64().unwrap_or(f64::NAN))))),
        Value::Bool(b) => return Err(key_type_error(&format!("type boolean ({b})"))),
        // Node reads an object as key options ({ key, passphrase, ... }); not ported.
        _ => return Err(key_type_error("an instance of Object")),
    };
    let (label, der) = pem_block(pem).ok_or(OSSL_UNSUPPORTED)?;
    let private = match label.as_str() {
        "PRIVATE KEY" => rsa::RsaPrivateKey::from_pkcs8_der(&der).ok(),
        // Mojang labels PKCS#8 keys "RSA PRIVATE KEY"; OpenSSL reads both there.
        "RSA PRIVATE KEY" => rsa::RsaPrivateKey::from_pkcs1_der(&der).or_else(|_| rsa::RsaPrivateKey::from_pkcs8_der(&der)).ok(),
        _ => None,
    }
    .ok_or(OSSL_UNSUPPORTED)?;
    let signer = rsa::pkcs1v15::SigningKey::<Sha256>::new(private);
    let sig = signer.try_sign(message.as_bytes()).map_err(|_| OSSL_UNSUPPORTED.to_string())?;
    Ok(crate::cape_gallery::base64(&sig.to_bytes()))
}

fn key_type_error(received: &str) -> String {
    format!(
        "The \"privateKey\" argument must be of type string or an instance of ArrayBuffer, Buffer, TypedArray, DataView, KeyObject, or CryptoKey. Received {received}"
    )
}

/// The first PEM block the way OpenSSL finds it: a line that is exactly `-----BEGIN <label>-----`
/// (text before it is skipped), base64 lines (spaces allowed), and `-----END <label>-----`.
fn pem_block(text: &str) -> Option<(String, Vec<u8>)> {
    let mut lines = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l));
    let label = lines.by_ref().find_map(|l| l.strip_prefix("-----BEGIN ")?.strip_suffix("-----"))?.to_string();
    let end = format!("-----END {label}-----");
    let mut body = String::new();
    for line in lines {
        if line.starts_with("-----END ") {
            return if line == end { Some((label, base64_decode(&body)?)) } else { None };
        }
        body.push_str(line);
    }
    None
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let (mut acc, mut bits, mut pad) = (0u32, 0, 0);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => {
                pad += 1;
                continue;
            }
            b' ' | b'\t' | b'\r' | b'\n' => continue,
            _ => return None,
        };
        if pad > 0 {
            return None;
        }
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// The proof sent with a submit or withdraw: a one-time serverId signed with the account's
/// certificate key. `extra` is the last signed line (PNG hash, or "withdraw").
async fn prove_ownership(get_launch_auth: impl AsyncFnOnce() -> Result<Value, String>, extra: &str) -> Result<Value, String> {
    let auth = account_auth(get_launch_auth).await?;
    let ch = post_json(&format!("{}/api/capes/challenge", api_base()), &json!({})).await?;
    let server_id = field(ch.data.as_ref(), "serverId");
    let id_text = js::or_empty(server_id);
    let valid = id_text.len() == 40 && id_text.bytes().all(|b| b.is_ascii_hexdigit());
    if !ch.ok() || !valid {
        let msg = server_message(ch.data.as_ref(), format!("The cape server is not available ({}).", ch.status));
        return Err(js::to_string(&msg));
    }
    let server_id = server_id.unwrap().clone();
    let cert = player_certificate(&auth).await?;
    let uuid = js::template(field(Some(&auth), "uuid")).replace('-', "").to_lowercase();
    let message = format!("xclient-cape-v1\n{}\n{uuid}\n{extra}", js::to_string(&server_id));
    let pair = field(Some(&cert), "keyPair");
    let signature = sign(field(pair, "privateKey").unwrap(), &message)?;
    let mut certificate = Map::new();
    certificate.insert("publicKey".into(), field(pair, "publicKey").cloned().unwrap_or(Value::Null));
    certificate.insert("publicKeySignatureV2".into(), field(Some(&cert), "publicKeySignatureV2").cloned().unwrap_or(Value::Null));
    if let Some(exp) = field(Some(&cert), "expiresAt") {
        certificate.insert("expiresAt".into(), exp.clone());
    }
    Ok(json!({
        "username": field(Some(&auth), "name").cloned().unwrap_or(Value::Null),
        "serverId": server_id,
        "uuid": uuid,
        "signature": signature,
        "certificate": certificate,
    }))
}

/// Send a cape for review, unless this exact image was already sent and isn't denied.
/// Returns `{ ok, status, reason, skipped, message }`.
pub async fn submit_for_review(app_data: &str, png: &[u8], get_launch_auth: impl AsyncFnOnce() -> Result<Value, String>) -> Value {
    let hash = format!("{:x}", Sha256::digest(png));
    let state = load_state(app_data);
    let status = state_field(&state, "status");
    let is = |s: &str| strict_eq(status, Some(&json!(s)));
    if strict_eq(state_field(&state, "submittedHash"), Some(&json!(hash)))
        && js::truthy(state_field(&state, "statusToken"))
        && !is("denied")
        && !is("revoked")
    {
        return json!({
            "ok": true,
            "skipped": true,
            "status": or(status, json!("pending")),
            "reason": or(state_field(&state, "reason"), Value::Null),
        });
    }
    let run = async {
        let mut proof = prove_ownership(get_launch_auth, &hash).await?;
        proof.as_object_mut().unwrap().insert("png".into(), json!(crate::cape_gallery::base64(png)));
        let res = post_json(&format!("{}/api/capes/submit", api_base()), &proof).await?;
        let data = res.data.as_ref();
        if !res.ok() || !js::truthy(field(data, "statusToken")) {
            let msg = server_message(data, format!("The cape server refused the cape ({}).", res.status));
            return Ok(json!({ "ok": false, "message": msg }));
        }
        let status = or(field(data, "status"), json!("pending"));
        let now = clock::now_ms();
        save_state(
            app_data,
            vec![
                ("submittedHash", json!(hash)),
                ("statusToken", field(data, "statusToken").unwrap().clone()),
                ("submissionId", or(field(data, "submissionId"), Value::Null)),
                ("status", status.clone()),
                ("reason", Value::Null),
                ("submittedAt", json!(now)),
                ("updatedAt", json!(now)),
                ("uuid", proof["uuid"].clone()),
            ],
        )?;
        Ok::<Value, String>(json!({ "ok": true, "status": status, "reason": null }))
    };
    run.await.unwrap_or_else(|message| json!({ "ok": false, "message": message }))
}

/// Latest review result for the last submitted cape.
pub async fn refresh_status(app_data: &str) -> Value {
    let state = load_state(app_data);
    let token = state_field(&state, "statusToken");
    if !js::truthy(token) {
        return json!({ "ok": true, "status": null, "reason": null });
    }
    let old_status = or(state_field(&state, "status"), Value::Null);
    let old_reason = or(state_field(&state, "reason"), Value::Null);
    let run = async {
        let url = format!("{}/api/capes/status?token={}", api_base(), crate::modrinth_jar::encode_uri_component(&js::to_string(token.unwrap())));
        let res = fetch_json(CLIENT.get(url).header("User-Agent", UA)).await?;
        let data = res.data.as_ref();
        if !res.ok() || !js::truthy(field(data, "status")) {
            let msg = server_message(data, format!("Status check failed ({}).", res.status));
            return Ok(json!({ "ok": false, "status": old_status, "reason": old_reason, "message": msg }));
        }
        let next = save_state(
            app_data,
            vec![
                ("status", field(data, "status").unwrap().clone()),
                ("reason", or(field(data, "reason"), Value::Null)),
                ("updatedAt", or(field(data, "updatedAt"), json!(clock::now_ms()))),
            ],
        )?;
        Ok::<Value, String>(json!({ "ok": true, "status": next["status"], "reason": next["reason"] }))
    };
    run.await.unwrap_or_else(|message| json!({ "ok": false, "status": old_status, "reason": old_reason, "message": message }))
}

/// Remove your cape (pending and approved) from what other players see.
pub async fn withdraw(app_data: &str, get_launch_auth: impl AsyncFnOnce() -> Result<Value, String>) -> Value {
    let run = async {
        let proof = prove_ownership(get_launch_auth, "withdraw").await?;
        let res = post_json(&format!("{}/api/capes/withdraw", api_base()), &proof).await?;
        if !res.ok() {
            let msg = server_message(res.data.as_ref(), format!("Could not remove your shared cape ({}).", res.status));
            return Ok(json!({ "ok": false, "message": msg }));
        }
        save_state(
            app_data,
            vec![
                ("submittedHash", Value::Null),
                ("statusToken", Value::Null),
                ("submissionId", Value::Null),
                ("status", Value::Null),
                ("reason", Value::Null),
                ("updatedAt", json!(clock::now_ms())),
            ],
        )?;
        Ok::<Value, String>(json!({ "ok": true }))
    };
    run.await.unwrap_or_else(|message| json!({ "ok": false, "message": message }))
}

/// What the cape screen shows about the last submission.
pub fn review_state(app_data: &str) -> Value {
    let s = load_state(app_data);
    json!({
        "status": or(state_field(&s, "status"), Value::Null),
        "reason": or(state_field(&s, "reason"), Value::Null),
        "submittedAt": or(state_field(&s, "submittedAt"), Value::Null),
        "updatedAt": or(state_field(&s, "updatedAt"), Value::Null),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pem_rules() {
        assert!(pem_block("-----BEGIN X-----\nQUJD\n-----END X-----").is_some());
        assert!(pem_block(" -----BEGIN X-----\nQUJD\n-----END X-----").is_none());
        assert!(pem_block("-----BEGIN X-----\nQUJD\n-----END Y-----").is_none());
        assert_eq!(pem_block("junk\r\n-----BEGIN X-----\r\n  QU JD\r\n-----END X-----\r\n").unwrap().1, b"ABC");
    }

    #[test]
    fn iso_dates() {
        assert_eq!(js::date_parse("2026-11-30T05:13:08.123456Z"), 1_796_015_588_123.0);
        assert_eq!(js::date_parse("2026-11-30"), 1_795_996_800_000.0);
        assert_eq!(js::date_parse("2026-02-30T00:00:00Z"), 1_772_409_600_000.0);
        assert_eq!(js::date_parse("2026-11-30T24:00:00Z"), 1_796_083_200_000.0);
        assert_eq!(js::date_parse("2026-11-30T05:13:08+02:00"), 1_796_008_388_000.0);
        assert!(js::date_parse("2026-13-30T05:13:08Z").is_nan());
        assert!(js::date_parse("2026-11-30T05:13:08.Z").is_nan());
        assert!(js::date_parse("null").is_nan());
    }
}
