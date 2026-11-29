//! Port of electron/profileShareHost.cjs: publish a shared profile to a paste service and fetch
//! one back by its short code. paste.rs first, pastes.dev as the fallback.
//!
//! Requests look like Node's global `fetch`: `User-Agent: node` unless one is set, redirects
//! followed (at most 20, POST turning into GET on 301/302/303), no timeout, UTF-8 text with
//! up to two leading BOMs dropped. Every failure to connect is "fetch failed", like undici.

use crate::{js, js_json};
use serde_json::{Value, json};
use std::sync::LazyLock;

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

/// A share code from a code or a link: the last path segment, without .txt/.json/.md.
/// `raw` is any JS value (`None` = undefined); "" when it isn't a valid code.
pub fn clean_paste_id(raw: Option<&Value>) -> String {
    clean_id_text(&js::or_empty(raw))
}

fn clean_id_text(raw: &str) -> String {
    let Some(last) = js::trim(raw).split(['/', '?', '#']).filter(|s| !s.is_empty()).last() else {
        return String::new();
    };
    let lower = last.to_ascii_lowercase();
    let id = [".txt", ".json", ".md"]
        .iter()
        .find(|ext| lower.ends_with(*ext))
        .map_or(last, |ext| &last[..last.len() - ext.len()]);
    let valid = (3..=16).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    if valid { id.to_string() } else { String::new() }
}

struct Reply {
    status: u16,
    location: Option<String>,
    text: String,
}

impl Reply {
    fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

async fn send(req: reqwest::RequestBuilder) -> Result<Reply, String> {
    let res = req.send().await.map_err(|_| "fetch failed".to_string())?;
    let status = res.status().as_u16();
    let location = res.headers().get("location").map(|v| String::from_utf8_lossy(v.as_bytes()).into_owned());
    let bytes = res.bytes().await.map_err(|_| "terminated".to_string())?;
    // undici drops a UTF-8 BOM, then its TextDecoder drops another: up to two go.
    let text = String::from_utf8_lossy(&bytes);
    let once = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let text = once.strip_prefix('\u{feff}').unwrap_or(once).to_string();
    Ok(Reply { status, location, text })
}

fn headers(req: reqwest::RequestBuilder, list: &[(&str, &str)]) -> reqwest::RequestBuilder {
    list.iter().fold(req, |r, (k, v)| r.header(*k, *v))
}

async fn publish_paste_rs(body: &str) -> Result<(&'static str, String), String> {
    let req = CLIENT.post(via("https://paste.rs")).body(body.to_string());
    let r = send(headers(req, &[("Content-Type", "application/json"), ("Accept", "text/plain")])).await?;
    if !r.ok() {
        return Err(format!("paste.rs {}", r.status));
    }
    let id = clean_id_text(&r.text);
    if id.is_empty() {
        return Err("paste.rs returned no id".into());
    }
    Ok(("paste.rs", id))
}

async fn publish_pastes_dev(body: &str) -> Result<(&'static str, String), String> {
    let req = CLIENT.post(via("https://api.pastes.dev/post")).body(body.to_string());
    let list = [("Content-Type", "application/json"), ("Accept", "application/json"), ("User-Agent", "X-Client")];
    let r = send(headers(req, &list)).await?;
    if !r.ok() {
        return Err(format!("pastes.dev {}", r.status));
    }
    let mut id = clean_id_text(r.location.as_deref().unwrap_or(""));
    if id.is_empty() {
        id = match js_json::parse_top(&r.text) {
            // `json.key` on null throws inside the try, so the text itself is used.
            None | Some(js_json::Top::Null) => clean_id_text(&r.text),
            Some(top) => {
                let pick = [top.get("key"), top.get("id")].into_iter().flatten().find(|v| js_json::truthy(v));
                match pick.map(js_json::to_js_string) {
                    Some(Some(s)) => clean_id_text(&s),
                    // String() of a too-deep array is a RangeError, caught the same way.
                    Some(None) => clean_id_text(&r.text),
                    None => String::new(),
                }
            }
        };
    }
    if id.is_empty() {
        return Err("pastes.dev returned no id".into());
    }
    Ok(("pastes.dev", id))
}

async fn fetch_paste_rs(id: &str) -> Result<String, String> {
    let req = CLIENT.get(via(&format!("https://paste.rs/{id}")));
    let r = send(headers(req, &[("Accept", "text/plain, application/json")])).await?;
    if !r.ok() {
        return Err(format!("paste.rs {}", r.status));
    }
    Ok(r.text)
}

async fn fetch_pastes_dev(id: &str) -> Result<String, String> {
    let req = CLIENT.get(via(&format!("https://api.pastes.dev/{id}")));
    let r = send(headers(req, &[("Accept", "text/plain, application/json"), ("User-Agent", "X-Client")])).await?;
    if !r.ok() {
        return Err(format!("pastes.dev {}", r.status));
    }
    Ok(r.text)
}

/// `{ app: 'x-client', v: 1, profile: <truthy>, items: [...] }`.
pub fn looks_like_share_pack(text: &str) -> bool {
    let Some(top) = js_json::parse_top(text) else { return false };
    top.get("app").and_then(js_json::string).as_deref() == Some("x-client")
        && top.get("v").and_then(js_json::number) == Some(1.0)
        && top.get("profile").is_some_and(js_json::truthy)
        && top.get("items").is_some_and(|v| v.starts_with('['))
}

/// `payload.<key>` with `payload = {}` as the default: Err is the TypeError for null.
fn member<'a>(payload: Option<&'a Value>, key: &str) -> Result<Option<&'a Value>, String> {
    match payload {
        Some(Value::Null) => Err(format!("Cannot read properties of null (reading '{key}')")),
        Some(Value::Object(m)) => Ok(m.get(key)),
        _ => Ok(None),
    }
}

/// Publish a profile; `{ ok, host, pasteId }` or `{ ok: false, message }`.
/// Err only where the Node function rejects (a null payload).
pub async fn publish_share(payload: Option<&Value>) -> Result<Value, String> {
    let body = match member(payload, "body")? {
        Some(Value::String(s)) => s.clone(),
        other => {
            let v = other.filter(|v| js::truthy(Some(v))).cloned().unwrap_or(json!({}));
            js::stringify(&v, 0)
        }
    };
    if js::trim(&body).is_empty() {
        return Ok(json!({ "ok": false, "message": "Nothing to publish." }));
    }
    let mut errors = Vec::new();
    for paste_rs in [true, false] {
        let published = if paste_rs { publish_paste_rs(&body).await } else { publish_pastes_dev(&body).await };
        match published {
            Ok((host, id)) => return Ok(json!({ "ok": true, "host": host, "pasteId": id })),
            Err(e) => errors.push(e),
        }
    }
    Ok(json!({ "ok": false, "message": format!("Could not create a short share code ({}).", errors.join("; ")) }))
}

/// Fetch a shared profile by code; `{ ok, text }` or `{ ok: false, message }`.
pub async fn fetch_share(payload: Option<&Value>) -> Result<Value, String> {
    let id = clean_paste_id(member(payload, "pasteId")?);
    if id.is_empty() {
        return Ok(json!({ "ok": false, "message": "Invalid share code." }));
    }
    let mut errors = Vec::new();
    for paste_rs in [true, false] {
        let fetched = if paste_rs { fetch_paste_rs(&id).await } else { fetch_pastes_dev(&id).await };
        match fetched {
            Ok(text) => {
                if !text.is_empty() && looks_like_share_pack(&text) {
                    return Ok(json!({ "ok": true, "text": text }));
                }
                if !text.is_empty() && !js::trim(&text).is_empty() {
                    errors.push("response was not an X Client profile".to_string());
                }
            }
            Err(e) => errors.push(e),
        }
    }
    let joined = if errors.is_empty() { "offline".to_string() } else { errors.join("; ") };
    Ok(json!({ "ok": false, "message": format!("Share code not found ({joined}).") }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_ids() {
        let c = |v: Value| clean_paste_id(Some(&v));
        assert_eq!(c(json!("https://paste.rs/AbC12.JSON?x#y")), "");
        assert_eq!(c(json!("https://paste.rs/AbC12.JSON")), "AbC12");
        assert_eq!(c(json!("  abc/def.md/ ")), "def");
        assert_eq!(c(json!(["abc"])), "abc");
        assert_eq!(c(json!(12345)), "12345");
        assert_eq!(c(json!("\u{85}abc")), "");
        assert_eq!(c(json!("\u{feff}abc")), "abc");
        assert_eq!(c(json!("ab")), "");
        assert_eq!(c(json!(true)), "true");
        assert_eq!(clean_paste_id(None), "");
    }
}
