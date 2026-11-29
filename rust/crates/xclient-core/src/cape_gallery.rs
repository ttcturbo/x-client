//! Port of electron/capeGallery.cjs: search the capes shipped with X Client
//! (`assets/capes/gallery.json` + PNGs), returned as data URLs.

use crate::js;
use crate::privacy::parse_utf8_json;
use serde_json::{Value, json};
use std::path::Path;

fn load_meta(gallery_dir: &Path) -> Vec<Value> {
    let meta = gallery_dir.join("gallery.json");
    if !meta.exists() {
        return Vec::new();
    }
    match std::fs::read(&meta).ok().and_then(|b| parse_utf8_json(&b)) {
        Some(Value::Array(items)) => items,
        _ => Vec::new(),
    }
}

pub fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// `slice(start, end)` index conversion: ToIntegerOrInfinity, negatives from the end.
fn slice_index(x: f64, len: usize) -> usize {
    let x = if x.is_nan() { 0.0 } else { x.trunc() };
    let len_f = len as f64;
    if x < 0.0 { (len_f + x).max(0.0) as usize } else { x.min(len_f) as usize }
}

fn num(x: f64) -> Value {
    serde_json::Number::from_f64(x).map_or(Value::Null, Value::Number)
}

/// `searchCapeGallery({ query, page, limit })`. `Err` where Node throws (a `null` entry in
/// gallery.json).
pub fn search_cape_gallery(gallery_dir: &Path, opts: &Value) -> Result<Value, String> {
    let field = |k: &str| opts.get(k);
    let query = match field("query") {
        None => String::new(),
        v => js::or_empty(v),
    };
    let q = js::trim(&query).to_lowercase();
    let dir = gallery_dir.to_string_lossy().into_owned();

    let mut all: Vec<(Value, String, bool)> = Vec::new();
    for entry in load_meta(gallery_dir) {
        if entry.is_null() {
            return Err("TypeError".into());
        }
        let id = entry.get("id");
        let file_name = if js::truthy(entry.get("file")) {
            js::to_string(entry.get("file").unwrap())
        } else {
            format!("{}.png", js::template(id))
        };
        let file_path = js::path_join(&dir, &file_name);
        if !Path::new(&file_path).exists() {
            continue;
        }
        // Titles and ids are strings in gallery.json; anything else makes Node throw here.
        let title = if js::truthy(entry.get("title")) { entry.get("title") } else { id };
        let Some(Value::String(title)) = title else { return Err("TypeError".into()) };
        let id_str = js::template(id);
        if !q.is_empty() && !title.to_lowercase().contains(&q) && !id_str.to_lowercase().contains(&q) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&file_path) else { continue };
        let data_url = format!("data:image/png;base64,{}", base64(&bytes));
        let animated = js::truthy(entry.get("animated"));
        all.push((
            json!({
                "id": format!("gallery-{id_str}"),
                "skinId": id_str,
                "title": title,
                "description": if animated { "Animated · X Client gallery" } else { "X Client gallery" },
                "animated": animated,
                "textureUrl": data_url,
                "iconUrl": data_url,
                "filePath": file_path,
                "kind": "cape",
                "source": "gallery",
            }),
            title.clone(),
            animated,
        ));
    }

    all.sort_by(|a, b| {
        use std::cmp::Ordering;
        let (axc, bxc) = (a.0["skinId"] == "x-client", b.0["skinId"] == "x-client");
        match (axc, bxc) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            _ if a.2 != b.2 => {
                if a.2 { Ordering::Less } else { Ordering::Greater }
            }
            _ => js::locale_compare(&a.1, &b.1),
        }
    });

    let page = if js::truthy(field("page")) { js::to_number(field("page")) } else { 1.0 };
    let page = if field("page").is_none() { 1.0 } else { page };
    let p = js::max(1.0, page);
    let limit = if js::truthy(field("limit")) { js::to_number(field("limit")) } else { 48.0 };
    let limit = if field("limit").is_none() { 54.0 } else { limit };
    let size = js::min(54.0, js::max(1.0, limit));
    let start = (p - 1.0) * size;
    let total = all.len();
    let (from, to) = (slice_index(start, total), slice_index(start + size, total));
    let items: Vec<Value> = if to > from { all[from..to].iter().map(|x| x.0.clone()).collect() } else { Vec::new() };
    let has_more = start + (items.len() as f64) < total as f64;
    Ok(json!({
        "ok": true,
        "items": items,
        "total": total,
        "page": num(p),
        "hasMore": has_more,
        "source": "gallery",
    }))
}
