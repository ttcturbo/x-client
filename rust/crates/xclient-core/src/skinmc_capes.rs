//! Port of electron/skinmcCapes.cjs: browsing custom capes on skinmc.net by reading its HTML.
//!
//! The Electron app clears Cloudflare in a hidden Chromium window; that has no Rust twin, so
//! the page fetch here is the curl.exe fallback the app also uses. Parsing is what the parity
//! harness checks.

use crate::js;
use serde_json::{Value, json};
use std::sync::LazyLock;

pub const ORIGIN: &str = "https://skinmc.net";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/122.0.0.0 Safari/537.36";

pub fn is_challenge_html(html: &str) -> bool {
    static RE: LazyLock<regex::Regex> = LazyLock::new(|| {
        js::regex("Just a moment|cf-mitigated|challenge-platform|Performing security verification|Enable JavaScript and cookies to continue", true)
    });
    RE.is_match(html)
}

fn decode_entities(text: &str) -> String {
    static APOS_DEC: LazyLock<regex::Regex> = LazyLock::new(|| js::regex("&#0*39;", false));
    static APOS_HEX: LazyLock<regex::Regex> = LazyLock::new(|| js::regex("&#x0*27;", true));
    let s = text.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"");
    let s = APOS_DEC.replace_all(&s, "'");
    let s = APOS_HEX.replace_all(&s, "'");
    let s = s.replace("&apos;", "'").replace("&nbsp;", " ");
    js::trim(&s).to_string()
}

fn page_number(page: Option<&Value>) -> f64 {
    let raw = if js::truthy(page) { js::to_number(page) } else { 1.0 };
    js::max(1.0, raw)
}

/// `/capes/custom` with `page` and `q` query parameters (URLSearchParams order).
pub fn list_url(query: Option<&Value>, page: Option<&Value>) -> String {
    let p = page_number(page);
    let q = js::trim(&js::or_empty(query)).to_string();
    let mut params = Vec::new();
    if p > 1.0 {
        params.push(format!("page={}", crate::modrinth_jar::form_encode(&js::number_to_string(p))));
    }
    if !q.is_empty() {
        params.push(format!("q={}", crate::modrinth_jar::form_encode(&q)));
    }
    if params.is_empty() { format!("{ORIGIN}/capes/custom") } else { format!("{ORIGIN}/capes/custom?{}", params.join("&")) }
}

fn starts_ci(text: &str, at: usize, needle: &str) -> bool {
    text.as_bytes().get(at..at + needle.len()).is_some_and(|s| s.eq_ignore_ascii_case(needle.as_bytes()))
}

fn cape(id: &str, title: String, icon: String) -> Value {
    json!({
        "id": format!("skinmc-cape-{id}"),
        "skinId": id,
        "title": title,
        "description": "skinmc.net",
        "textureUrl": format!("{ORIGIN}/capes/{id}/download"),
        "iconUrl": icon,
        "kind": "cape",
        "source": "skinmc",
        "pageUrl": format!("{ORIGIN}/cape/{id}"),
    })
}

/// The card regex, by hand (it needs a back-reference and a gap counted in UTF-16 units):
/// `href="https?://skinmc\.net/cape/(\d+)"[^>]*>[\s\S]{0,1200}?src="(https://skinmc\.net/api/v1/renders/capes/\1/[^"]+)"`
fn cards(html: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut from = 0;
    while from <= html.len() {
        let Some(at) = (from..html.len()).find(|&i| html.is_char_boundary(i) && starts_ci(html, i, "href=\"http")) else { break };
        let attempt = || -> Option<(String, String, usize)> {
            let mut p = at + "href=\"http".len();
            if starts_ci(html, p, "s") {
                p += 1;
            }
            if !starts_ci(html, p, "://skinmc.net/cape/") {
                return None;
            }
            p += "://skinmc.net/cape/".len();
            let digits = html[p..].find(|c: char| !c.is_ascii_digit()).unwrap_or(html.len() - p);
            if digits == 0 || !html[p + digits..].starts_with('"') {
                return None;
            }
            let id = html[p..p + digits].to_string();
            let tag = p + digits + 1;
            let gt = tag + html[tag..].find('>')?;
            let src = format!("src=\"https://skinmc.net/api/v1/renders/capes/{id}/");
            let mut pos = gt + 1;
            let mut used = 0;
            loop {
                if starts_ci(html, pos, &src) {
                    let tail = pos + src.len();
                    if let Some(q) = html[tail..].find('"').filter(|q| *q > 0) {
                        let url_start = pos + 5;
                        return Some((id, html[url_start..tail + q].to_string(), tail + q + 1));
                    }
                }
                let c = html[pos..].chars().next()?;
                used += c.len_utf16();
                if used > 1200 {
                    return None;
                }
                pos += c.len_utf8();
            }
        };
        match attempt() {
            Some((id, url, end)) => {
                out.push((id, url));
                from = end;
            }
            None => from = at + 1,
        }
    }
    out
}

/// Capes on a list page: cards with render images, named from their title links; else render
/// URLs; else relative title links.
pub fn parse_skinmc_capes(html: &str) -> Vec<Value> {
    static TITLE: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r#"href="https?://skinmc\.net/cape/(\d+)"[^>]*title="([^"]+)""#, true));
    static RENDER: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"https://skinmc\.net/api/v1/renders/capes/(\d+)/face/\d+", true));
    static REL: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r#"href="/cape/(\d+)"[^>]*title="([^"]+)""#, true));
    let mut items: Vec<Value> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for (id, url) in cards(html) {
        if seen.contains(&id) {
            continue;
        }
        seen.push(id.clone());
        let icon = format!("{}?v=1", url.split('?').next().unwrap_or(""));
        items.push(cape(&id, format!("Cape {id}"), icon));
    }
    let mut titles: Vec<(String, String)> = Vec::new();
    for c in TITLE.captures_iter(html) {
        let (id, t) = (c[1].to_string(), decode_entities(&c[2]));
        match titles.iter_mut().find(|(k, _)| *k == id) {
            Some(slot) => slot.1 = t,
            None => titles.push((id, t)),
        }
    }
    let title_of = |id: &str| titles.iter().find(|(k, _)| k == id).map(|(_, t)| t.clone()).filter(|t| !t.is_empty());
    for item in &mut items {
        if let Some(t) = title_of(item["skinId"].as_str().unwrap()) {
            item["title"] = json!(t);
        }
    }
    if items.is_empty() {
        for c in RENDER.captures_iter(html) {
            let id = c[1].to_string();
            if seen.contains(&id) {
                continue;
            }
            seen.push(id.clone());
            let title = title_of(&id).unwrap_or_else(|| format!("Cape {id}"));
            items.push(cape(&id, title, format!("https://skinmc.net/api/v1/renders/capes/{id}/face/320")));
        }
    }
    if items.is_empty() {
        for c in REL.captures_iter(html) {
            let id = c[1].to_string();
            if seen.contains(&id) {
                continue;
            }
            seen.push(id.clone());
            let t = decode_entities(&c[2]);
            let title = if t.is_empty() { format!("Cape {id}") } else { t };
            items.push(cape(&id, title, format!("https://skinmc.net/api/v1/renders/capes/{id}/face/320")));
        }
    }
    items
}

pub fn detect_has_more(html: &str, page: Option<&Value>) -> bool {
    static PAGES: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r#"capes/custom\?[^"']*page=(\d+)"#, true));
    let p = page_number(page);
    let next = js::number_to_string(p + 1.0);
    // Built like the JS (the number goes into the pattern unescaped, so "2.5" has a wildcard dot).
    if js::regex(&format!(r#"href="[^"]*capes/custom\?[^"]*page={next}""#), true).is_match(html) {
        return true;
    }
    if js::regex(&format!(r#"href="https://skinmc\.net/capes/custom\?page={next}""#), true).is_match(html) {
        return true;
    }
    let mut max = p;
    for c in PAGES.captures_iter(html) {
        let n = js::string_to_number(&c[1]);
        max = js::max(max, if n.is_nan() { 0.0 } else { n });
    }
    max > p
}

/// One page of custom capes. `fetch` returns the page HTML for a URL.
pub fn search_skinmc_capes(opts: &Value, fetch: &dyn Fn(&str) -> Result<String, String>) -> Result<Value, String> {
    let query = opts.get("query").cloned().unwrap_or(json!(""));
    let page = opts.get("page").cloned().unwrap_or(json!(1));
    let limit = opts.get("limit").cloned().unwrap_or(json!(54));
    let url = list_url(Some(&query), Some(&page));
    let html = fetch(&url)?;
    let mut items = parse_skinmc_capes(&html);
    let has_more = detect_has_more(&html, Some(&page)) || items.len() >= 40;
    let lim = js::to_number(Some(&limit));
    if lim > 0.0 {
        items.truncate(lim.trunc().min(items.len() as f64) as usize);
    }
    let p = page_number(Some(&page));
    if items.is_empty() {
        return Ok(json!({
            "ok": false, "items": [], "total": 0, "page": p, "hasMore": false, "source": "skinmc", "url": url,
            "message": "No capes found. SkinMC may still be verifying, so try Search again in a moment.",
        }));
    }
    Ok(json!({ "ok": true, "total": items.len(), "items": items, "page": p, "hasMore": has_more, "source": "skinmc", "url": url }))
}

/// curl.exe with browser headers (the Electron app's last fallback).
pub fn fetch_text(url: &str) -> Result<String, String> {
    let out = std::process::Command::new("curl.exe")
        .args(["-sL", "-A", UA, "-H", "Accept: text/html,application/xhtml+xml;q=0.9,*/*;q=0.8"])
        .args(["-H", &format!("Referer: {ORIGIN}/capes/custom"), "-w", "\n%{http_code}", url])
        .output()
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", text.as_str()));
    if code.trim() != "200" {
        return Err(format!("SkinMC request failed ({})", code.trim()));
    }
    if is_challenge_html(body) {
        return Err("SkinMC request failed (403)".into());
    }
    Ok(body.to_string())
}
