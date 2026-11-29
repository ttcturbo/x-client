//! Port of electron/skindex.cjs: browsing minecraftskins.com (top skins, search, "cape"
//! searches) by reading its HTML.
//!
//! The page fetch is separate (`fetch_text`): reqwest first, then curl.exe like the Electron
//! app falls back to when Cloudflare refuses a plain TLS client. Parsing is what the parity
//! harness checks, with the same regex semantics as the JS (UTF-16 counted gaps, ASCII-only
//! case folding).

use crate::js;
use serde_json::{Value, json};

pub const ORIGIN: &str = "https://www.minecraftskins.com";
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";

/// `text.indexOf(needle, from)` with the `i` flag's ASCII-only case folding.
fn find_ci(text: &str, needle: &str, from: usize) -> Option<usize> {
    let (t, n) = (text.as_bytes(), needle.as_bytes());
    if n.is_empty() || from > t.len() || t.len() < n.len() {
        return None;
    }
    (from..=t.len() - n.len()).find(|&i| text.is_char_boundary(i) && t[i..i + n.len()].eq_ignore_ascii_case(n))
}

fn starts_ci(text: &str, at: usize, needle: &str) -> bool {
    text.as_bytes().get(at..at + needle.len()).is_some_and(|s| s.eq_ignore_ascii_case(needle.as_bytes()))
}

fn decode_entities(text: &str) -> String {
    static APOS_DEC: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| js::regex("&#0*39;", false));
    static APOS_HEX: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| js::regex("&#x0*27;", true));
    let s = text.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"");
    let s = APOS_DEC.replace_all(&s, "'");
    let s = APOS_HEX.replace_all(&s, "'");
    let s = s.replace("&apos;", "'").replace("&nbsp;", " ");
    js::trim(&s).to_string()
}

/// `new URL(path, ORIGIN).toString()` (WHATWG URL: dot segments, percent-encoding), or the
/// URL itself when it already has a scheme.
fn abs_url(path_or_url: &str) -> String {
    static SCHEME: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| js::regex(r"^https?://", true));
    if path_or_url.is_empty() {
        return String::new();
    }
    if SCHEME.is_match(path_or_url) {
        return path_or_url.to_string();
    }
    reqwest::Url::parse(ORIGIN).and_then(|base| base.join(path_or_url)).map_or_else(|_| path_or_url.to_string(), |u| u.to_string())
}

/// The list page for a query: top skins (`/`, `/N/`) or a search (`/search/skin/q/N/`).
pub fn list_url(query: Option<&Value>, page: Option<&Value>, kind: &str) -> String {
    let p = page_number(page);
    let mut q = js::collapse_ws(js::trim(&js::or_empty(query)), " ");
    if kind == "cape" && q.is_empty() {
        q = "cape".into();
    }
    if !q.is_empty() || kind == "cape" {
        let slug = crate::modrinth_jar::encode_uri_component(&q).replace("%20", "+");
        return format!("{ORIGIN}/search/skin/{slug}/{}/", js::number_to_string(p));
    }
    if p <= 1.0 { format!("{ORIGIN}/") } else { format!("{ORIGIN}/{}/", js::number_to_string(p)) }
}

/// `Math.max(1, page || 1)`.
fn page_number(page: Option<&Value>) -> f64 {
    let raw = if js::truthy(page) { js::to_number(page) } else { 1.0 };
    js::max(1.0, raw)
}

/// Whether a later page exists: a link to the next page, or any higher one.
pub fn detect_has_more(html: &str, page: Option<&Value>, kind: &str, query: Option<&Value>) -> bool {
    let p = page_number(page);
    let next = js::number_to_string(p + 1.0);
    let q = js::collapse_ws(js::trim(&js::or_empty(query)), " ");
    let effective = if kind == "cape" && q.is_empty() { "cape".to_string() } else { q };
    let number = |d: &str| {
        let n = js::string_to_number(d);
        if n.is_nan() { 0.0 } else { n }
    };
    let mut max = p;
    if !effective.is_empty() {
        let slug = crate::modrinth_jar::encode_uri_component(&effective).replace("%20", "+");
        if find_ci(html, &format!("href=\"/search/skin/{slug}/{next}/\""), 0).is_some() {
            return true;
        }
        // /href="\/search\/skin\/[^"]+\/(\d+)\/"/gi: the page number is the last /N/ before the quote.
        let prefix = "href=\"/search/skin/";
        let mut from = 0;
        while let Some(at) = find_ci(html, prefix, from) {
            let seg_start = at + prefix.len();
            let quote = html[seg_start..].find('"').map(|q| seg_start + q);
            let parsed = quote.and_then(|q| {
                let seg = html[seg_start..q].strip_suffix('/')?;
                let slash = seg.rfind('/')?;
                let digits = &seg[slash + 1..];
                (slash > 0 && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())).then_some((digits, q + 1))
            });
            match parsed {
                Some((digits, end)) => {
                    max = js::max(max, number(digits));
                    from = end;
                }
                None => from = at + 1,
            }
        }
        return max > p;
    }
    if html.contains(&format!("href=\"/{next}/\"")) {
        return true;
    }
    let mut from = 0;
    while let Some(at) = html[from..].find("href=\"/").map(|i| from + i) {
        let rest = &html[at + 7..];
        let digits_end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        if digits_end > 0 && rest[digits_end..].starts_with("/\"") {
            max = js::max(max, number(&rest[..digits_end]));
            from = at + 7 + digits_end + 2;
        } else {
            from = at + 1;
        }
    }
    max > p
}

/// UTF-16 length of a char.
fn units(c: char) -> usize {
    c.len_utf16()
}

/// Skins on a list page, in page order, each skin once.
pub fn parse_skindex_html(html: &str, kind: &str) -> Vec<Value> {
    let is_cape = kind == "cape";
    let mut items = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut from = 0;
    let head = "href=\"/skin/";
    let src = "src=\"/uploads/preview-skins/";
    while let Some(at) = find_ci(html, head, from) {
        // (\d+)\/([^/"#]+)\/"
        let p = at + head.len();
        let rest = &html[p..];
        let id_len = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        let slug_ok = id_len > 0 && rest[id_len..].starts_with('/');
        let slug_start = p + id_len + 1;
        let slug_len = if slug_ok { html[slug_start..].find(['/', '"', '#']).unwrap_or(html.len() - slug_start) } else { 0 };
        if !slug_ok || slug_len == 0 || !html[slug_start + slug_len..].starts_with("/\"") {
            from = at + 1;
            continue;
        }
        let after_href = slug_start + slug_len + 2;
        // [\s\S]{0,400}? then src="(/uploads/preview-skins/[^"]+)": the nearest src within 400
        // UTF-16 units whose path is non-empty and closed by a quote.
        let mut gap_end = None;
        let mut used = 0;
        let mut pos = after_href;
        loop {
            if starts_ci(html, pos, src) {
                let path_start = pos + 5;
                let tail_start = path_start + "/uploads/preview-skins/".len();
                if let Some(q) = html[tail_start..].find('"') {
                    if q > 0 {
                        gap_end = Some((path_start, tail_start + q));
                        break;
                    }
                }
            }
            let Some(c) = html[pos..].chars().next() else { break };
            used += units(c);
            if used > 400 {
                break;
            }
            pos += c.len_utf8();
        }
        let Some((path_start, path_end)) = gap_end else {
            from = at + 1;
            continue;
        };
        let mut end = path_end + 1;
        // (?:[^>]*alt="([^"]*)")? greedy: the last alt="…" before the next '>'.
        let tag_end = html[end..].find('>').map_or(html.len(), |i| end + i);
        let mut alt = String::new();
        let candidates = (end..tag_end).rev().filter(|&i| html.is_char_boundary(i) && starts_ci(html, i, "alt=\""));
        for a in candidates {
            if let Some(q) = html[a + 5..].find('"') {
                alt = html[a + 5..a + 5 + q].to_string();
                end = a + 5 + q + 1;
                break;
            }
        }
        let id = html[p..p + id_len].to_string();
        let slug = html[slug_start..slug_start + slug_len].to_string();
        from = end;
        if seen.contains(&id) {
            continue;
        }
        seen.push(id.clone());
        let preview_path = html[path_start..path_end].split('?').next().unwrap_or("").to_string();
        let alt = decode_entities(&alt);
        static DASHES: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| js::regex("-+", false));
        let from_slug = decode_entities(&DASHES.replace_all(&slug, " "));
        let title = if !alt.is_empty() {
            alt
        } else if !from_slug.is_empty() {
            from_slug
        } else {
            format!("Skin {id}")
        };
        let preview_url = abs_url(&preview_path);
        let texture_url = abs_url(&preview_path).replacen("/uploads/preview-skins/", "/uploads/skins/", 1);
        items.push(json!({
            "id": format!("skindex-{}{id}", if is_cape { "cape-" } else { "" }),
            "skinId": id,
            "title": title,
            "description": "minecraftskins.com",
            "textureUrl": texture_url,
            "iconUrl": preview_url,
            "kind": if is_cape { "cape" } else { "skin" },
            "source": "skindex",
            "pageUrl": format!("{ORIGIN}/skin/{id}/{slug}/"),
        }));
    }
    items
}

/// One list page of skins (or capes). `fetch` returns the page HTML for a URL.
pub fn search_skindex(opts: &Value, fetch: &dyn Fn(&str) -> Result<String, String>) -> Result<Value, String> {
    static BLOCKED: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| js::regex("Just a moment|cf-browser-verification|challenge-platform", true));
    static PREVIEWS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| js::regex("preview-skins", true));
    let query = opts.get("query").cloned().unwrap_or(json!(""));
    let page = opts.get("page").cloned().unwrap_or(json!(1));
    let limit = opts.get("limit").cloned().unwrap_or(json!(48));
    let kind = if opts.get("kind").and_then(Value::as_str) == Some("cape") { "cape" } else { "skin" };
    let url = list_url(Some(&query), Some(&page), kind);
    let html = fetch(&url)?;
    if BLOCKED.is_match(&html) && !PREVIEWS.is_match(&html) {
        return Err("minecraftskins.com blocked the request (Cloudflare). Try again.".into());
    }
    let mut items = parse_skindex_html(&html, kind);
    let has_more = detect_has_more(&html, Some(&page), kind, Some(&query)) || items.len() >= 40;
    let lim = js::to_number(Some(&limit));
    if lim > 0.0 {
        // `slice(0, limit)`: a fractional limit is truncated.
        items.truncate(lim.trunc().min(items.len() as f64) as usize);
    }
    Ok(json!({
        "ok": true,
        "total": items.len(),
        "items": items,
        "page": page_number(Some(&page)),
        "hasMore": has_more,
        "source": "skindex",
        "url": url,
    }))
}

/// Fetch a page the way the Electron app does when its own network stack fails: curl.exe
/// with browser headers (Cloudflare lets that through where a plain TLS client gets 403).
pub fn fetch_text(url: &str) -> Result<String, String> {
    let out = std::process::Command::new("curl.exe")
        .args(["-sL", "-A", UA, "-H", "Accept: text/html,application/xhtml+xml;q=0.9,*/*;q=0.8", "-H", "Accept-Language: en-US,en;q=0.9"])
        .args(["-H", &format!("Referer: {ORIGIN}/"), "-w", "\n%{http_code}", url])
        .output()
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", text.as_str()));
    if code.trim() != "200" {
        return Err(format!("Skindex request failed ({})", code.trim()));
    }
    Ok(body.to_string())
}
