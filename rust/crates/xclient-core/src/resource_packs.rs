//! Port of electron/resourcePacks.cjs.
//!
//! Keeps resource packs loadable on modern Minecraft (26.x+): patches pack.mcmeta when
//! min_format/max_format are missing, and edits the options.txt `resourcePacks` line without
//! reordering the player's packs (last entry = top of the Selected list = wins).

use crate::js;
use serde_json::{Map, Value};
use std::fs;
use std::io::{Read, Write};
use std::path::Path;

/// `file/<basename>`, the form options.txt uses for packs in resourcepacks/.
pub fn pack_entry_name(file_name: &str) -> String {
    let base = js::win32_basename(file_name);
    if base.is_empty() {
        String::new()
    } else if base.starts_with("file/") {
        base.to_string()
    } else {
        format!("file/{base}")
    }
}

/// First `key:...` line: byte range of the whole line (without its terminator) and the value.
/// Same as the JS regex `^key:(.*)$` with the `m` flag.
pub(crate) fn find_line<'a>(text: &'a str, key: &str) -> Option<(usize, usize, &'a str)> {
    let prefix = format!("{key}:");
    let mut line_start = 0;
    loop {
        if text[line_start..].starts_with(&prefix) {
            let value_start = line_start + prefix.len();
            let end = text[value_start..]
                .find(js::is_line_terminator)
                .map_or(text.len(), |i| value_start + i);
            return Some((line_start, end, &text[value_start..end]));
        }
        let next = text[line_start..].find(js::is_line_terminator)?;
        let term = text[line_start + next..].chars().next().unwrap();
        line_start += next + term.len_utf8();
    }
}

/// The JSON array on a `key:[...]` line, as strings (`String(x)` per item); empty when missing
/// or unparsable. The bool says whether the line exists.
pub fn parse_json_line(text: &str, key: &str) -> (bool, Vec<String>) {
    let Some((_, _, raw)) = find_line(text, key) else {
        return (false, Vec::new());
    };
    let arr = match serde_json::from_str::<Value>(raw) {
        Ok(Value::Array(items)) => items.iter().map(js::to_string).collect(),
        _ => Vec::new(),
    };
    (true, arr)
}

/// Replace the `key:` line, or append one.
pub fn upsert_json_line(text: &str, key: &str, arr: &[String]) -> String {
    let line = format!("{key}:{}", js::stringify_strings(arr));
    match find_line(text, key) {
        Some((start, end, _)) => format!("{}{line}{}", &text[..start], &text[end..]),
        None => format!("{}\n{line}\n", js::trim_end(text)),
    }
}

/// Turn one pack on or off without reordering anything else. A pack already selected keeps
/// its place; a new one goes on top. `vanilla` is added underneath only if it's missing.
pub fn set_pack_in_list(arr: &[String], entry: &str, enable: bool) -> Vec<String> {
    let has = arr.iter().any(|x| x == entry);
    let mut next: Vec<String> = arr.to_vec();
    if enable && !has {
        next.push(entry.to_string());
    }
    if !enable && has {
        next.retain(|x| x != entry);
    }
    if !next.iter().any(|x| x == "vanilla") {
        next.insert(0, "vanilla".to_string());
    }
    next
}

/// options.txt text in, text out: `set_pack_in_list` on the resourcePacks line.
pub fn set_pack_selected(text: &str, entry: &str, enable: bool) -> String {
    let (exists, arr) = parse_json_line(text, "resourcePacks");
    let next = set_pack_in_list(&arr, entry, enable);
    if exists && next == arr {
        return text.to_string();
    }
    upsert_json_line(text, "resourcePacks", &next)
}

/// Drop `entry` from the `incompatibleResourcePacks` line (left alone when it isn't a JSON array).
fn strip_incompatible(text: &str, entry: &str) -> String {
    let Some((start, end, raw)) = find_line(text, "incompatibleResourcePacks") else { return text.to_string() };
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(raw) else { return text.to_string() };
    let next: Vec<Value> = items.into_iter().filter(|x| js::to_string(x) != entry).collect();
    format!("{}incompatibleResourcePacks:{}{}", &text[..start], js::stringify(&Value::Array(next), 0), &text[end..])
}

/// Turn a generated pack (`file/X-Client-Totem`, `file/X-Client-Discs`) on or off in
/// `<game_dir>\options.txt`, and take it off the incompatible list. Write failures are
/// ignored, as in Node.
pub fn enable_pack_in_options(game_dir: &str, entry: &str, enable: bool) {
    if game_dir.is_empty() {
        return;
    }
    let file = js::path_join(game_dir, "options.txt");
    let text = if Path::new(&file).exists() { fs::read(&file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default() } else { String::new() };
    let text = set_pack_selected(&text, entry, enable);
    let mut text = strip_incompatible(&text, entry);
    if !text.ends_with('\n') {
        text.push('\n');
    }
    if fs::create_dir_all(game_dir).is_ok() {
        let _ = fs::write(&file, text);
    }
}

fn num(x: f64) -> Value {
    serde_json::Number::from_f64(x).map_or(Value::Null, Value::Number)
}

/// `Number(x) || fallback`
fn or_number(v: Option<&Value>, fallback: f64) -> f64 {
    let x = js::to_number(v);
    if x.is_nan() || x == 0.0 { fallback } else { x }
}

/// The pack.mcmeta rewrite on its own: `Some(new text)` when it needs changing.
pub fn patch_pack_meta(raw: &str) -> Option<String> {
    let raw = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut json: Value = serde_json::from_str(raw).ok()?;
    let pack = json.as_object_mut()?.get_mut("pack")?;
    match pack {
        Value::Object(map) => {
            if !patch_pack_object(map) {
                return None;
            }
        }
        // In JS an array is an object too: every field reads as undefined, defaults get
        // assigned as array properties (which JSON.stringify drops), and the file is rewritten.
        Value::Array(_) => {}
        _ => return None,
    }
    Some(format!("{}\n", js::stringify(&json, 2)))
}

fn patch_pack_object(pack: &mut Map<String, Value>) -> bool {
    let supported = pack.get("supported_formats").cloned();
    let mut min = js::to_number(pack.get("min_format"));
    let mut max = js::to_number(pack.get("max_format"));
    let mut pack_format = js::to_number(pack.get("pack_format"));
    let mut changed = false;

    if let Some(Value::Object(range)) = &supported {
        if !min.is_finite() {
            min = js::to_number(range.get("min_inclusive"));
            if min.is_finite() {
                pack.insert("min_format".into(), num(min));
                changed = true;
            }
        }
        if !max.is_finite() {
            max = js::to_number(range.get("max_inclusive"));
            if max.is_finite() {
                pack.insert("max_format".into(), num(max));
                changed = true;
            }
        }
    }

    if !pack_format.is_finite() || pack_format < 1.0 {
        pack.insert("pack_format".into(), num(34.0));
        pack_format = 34.0;
        changed = true;
    }

    // Modern clients require min/max whenever the pack claims formats above 64.
    let claims_high = (max.is_finite() && max > 64.0)
        || (pack_format.is_finite() && pack_format > 64.0)
        || matches!(&supported, Some(Value::Array(items)) if items.iter().any(|n| js::to_number(Some(n)) > 64.0));

    let min_missing = !js::to_number(pack.get("min_format")).is_finite();
    let max_missing = !js::to_number(pack.get("max_format")).is_finite();
    if claims_high || min_missing || max_missing {
        if min_missing {
            pack.insert("min_format".into(), num(if min.is_finite() { min } else { 15.0 }));
            changed = true;
        }
        if max_missing {
            pack.insert("max_format".into(), num(if max.is_finite() { max } else { 99.0 }));
            changed = true;
        }
    }

    if !matches!(pack.get("supported_formats"), Some(Value::Object(_) | Value::Array(_))) {
        let mut range = Map::new();
        range.insert("min_inclusive".into(), num(or_number(pack.get("min_format"), 15.0)));
        range.insert("max_inclusive".into(), num(or_number(pack.get("max_format"), 99.0)));
        pack.insert("supported_formats".into(), Value::Object(range));
        changed = true;
    }

    changed
}

/// Fix pack.mcmeta inside a pack zip. Returns true when the zip was rewritten.
pub fn ensure_pack_meta_compatible(zip_path: &Path) -> bool {
    let is_zip = zip_path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    if !is_zip || !zip_path.is_file() {
        return false;
    }
    rewrite_pack_meta(zip_path).unwrap_or(false)
}

fn rewrite_pack_meta(zip_path: &Path) -> Result<bool, Box<dyn std::error::Error>> {
    let mut archive = zip::ZipArchive::new(fs::File::open(zip_path)?)?;
    let index = match archive.index_for_name("pack.mcmeta") {
        Some(i) => i,
        None => match (0..archive.len()).find(|&i| {
            archive
                .name_for_index(i)
                .is_some_and(|n| n.is_ok_and(|n| n.replace('\\', "/") == "pack.mcmeta"))
        }) {
            Some(i) => i,
            None => return Ok(false),
        },
    };

    let mut raw = Vec::new();
    archive.by_index(index)?.read_to_end(&mut raw)?;
    let Some(next) = patch_pack_meta(&String::from_utf8_lossy(&raw)) else {
        return Ok(false);
    };

    // Write the new zip next to the old one, then swap it in, so a failure never leaves a
    // half-written pack behind.
    let tmp = zip_path.with_extension("zip.xclient-tmp");
    let result = (|| -> Result<(), Box<dyn std::error::Error>> {
        let mut writer = zip::ZipWriter::new(fs::File::create(&tmp)?);
        for i in 0..archive.len() {
            if i == index {
                let name = archive.by_index_raw(i)?.name()?.into_owned();
                let options = zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated);
                writer.start_file(name, options)?;
                writer.write_all(next.as_bytes())?;
            } else {
                writer.raw_copy_file(archive.by_index_raw(i)?)?;
            }
        }
        writer.finish()?;
        Ok(())
    })();
    drop(archive);
    if let Err(err) = result {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    js::node_rename(&tmp, on_disk_name(zip_path))?;
    Ok(true)
}

/// The path with the file name spelled the way it is on disk. Windows names are
/// case-insensitive, and renaming over `P.ZIP` when the file is `p.zip` would change its name.
fn on_disk_name(path: &Path) -> std::path::PathBuf {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return path.to_path_buf();
    };
    let wanted = name.to_string_lossy().to_lowercase();
    fs::read_dir(dir)
        .ok()
        .and_then(|entries| {
            entries
                .flatten()
                .find(|e| e.file_name().to_string_lossy().to_lowercase() == wanted)
                .map(|e| e.path())
        })
        .unwrap_or_else(|| path.to_path_buf())
}

fn options_path(game_dir: &Path) -> std::path::PathBuf {
    game_dir.join("options.txt")
}

fn read_options(game_dir: &Path) -> String {
    fs::read(options_path(game_dir))
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
}

fn write_options(game_dir: &Path, text: &str) -> std::io::Result<()> {
    fs::create_dir_all(game_dir)?;
    let body = if text.ends_with('\n') { text.to_string() } else { format!("{text}\n") };
    fs::write(options_path(game_dir), body)
}

/// Select these pack zips in options.txt and drop them from incompatibleResourcePacks.
/// Returns how many distinct packs were enabled.
pub fn enable_resource_packs_in_options(game_dir: &Path, file_names: &[String]) -> std::io::Result<usize> {
    if game_dir.as_os_str().is_empty() {
        return Ok(0);
    }
    let mut wanted: Vec<String> = Vec::new();
    for name in file_names {
        let entry = pack_entry_name(name);
        if !entry.is_empty() && !wanted.contains(&entry) {
            wanted.push(entry);
        }
    }
    if wanted.is_empty() {
        return Ok(0);
    }

    let mut text = read_options(game_dir);
    for entry in &wanted {
        text = set_pack_selected(&text, entry, true);
    }
    let (_, incompat) = parse_json_line(&text, "incompatibleResourcePacks");
    let next: Vec<String> = incompat.into_iter().filter(|x| !wanted.contains(x)).collect();
    text = upsert_json_line(&text, "incompatibleResourcePacks", &next);

    write_options(game_dir, &text)?;
    Ok(wanted.len())
}

/// Patch every pack zip under resourcepacks/ so Minecraft can load it. Never touches
/// options.txt. `wanted` limits it to those basenames; empty means every zip.
/// Returns (fixed count, log lines).
pub fn ensure_resource_packs_ready(game_dir: &Path, wanted: &[String]) -> (usize, Vec<String>) {
    let packs_dir = game_dir.join("resourcepacks");
    let mut logs = Vec::new();
    if game_dir.as_os_str().is_empty() || !packs_dir.exists() {
        return (0, logs);
    }
    let wanted: Vec<&str> = wanted
        .iter()
        .map(|n| js::win32_basename(n))
        .filter(|n| !n.is_empty())
        .collect();
    let Ok(entries) = fs::read_dir(&packs_dir) else {
        return (0, logs);
    };
    let mut fixed = 0;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.to_ascii_lowercase().ends_with(".zip") {
            continue;
        }
        if !wanted.is_empty() && !wanted.contains(&name.as_str()) {
            continue;
        }
        if ensure_pack_meta_compatible(&packs_dir.join(&name)) {
            fixed += 1;
            logs.push(format!("[X Client] Resource pack metadata fixed · {name}"));
        }
    }
    (fixed, logs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn keeps_existing_order() {
        let arr = v(&["vanilla", "file/b.zip", "file/a.zip"]);
        assert_eq!(set_pack_in_list(&arr, "file/b.zip", true), arr);
        assert_eq!(
            set_pack_in_list(&arr, "file/c.zip", true),
            v(&["vanilla", "file/b.zip", "file/a.zip", "file/c.zip"])
        );
        assert_eq!(set_pack_in_list(&[], "file/x.zip", false), v(&["vanilla"]));
    }

    #[test]
    fn edits_crlf_line_in_place() {
        let text = "a:1\r\nresourcePacks:[\"vanilla\"]\r\nb:2\r\n";
        assert_eq!(
            set_pack_selected(text, "file/x.zip", true),
            "a:1\r\nresourcePacks:[\"vanilla\",\"file/x.zip\"]\r\nb:2\r\n"
        );
    }

    #[test]
    fn patches_high_format_pack() {
        let out = patch_pack_meta(r#"{"pack":{"pack_format":70,"description":"x"}}"#).unwrap();
        assert!(out.contains("\"min_format\": 70") || out.contains("\"min_format\": 15"));
        assert!(patch_pack_meta(r#"{"pack":{"pack_format":34,"min_format":15,"max_format":99,"supported_formats":[15,99]}}"#).is_none());
    }
}
