//! Port of electron/libraryExport.cjs: zip the player's mods or resource packs for export or
//! sharing. The save dialog, the clipboard and "show in folder" belong to the app: they come in
//! as callbacks.
//!
//! The zip is written the way adm-zip 0.6 writes it, header for header (only the deflate bytes
//! differ; both inflate to the same data):
//! - entries sorted by `name.toLowerCase().localeCompare(...)`, stable;
//! - every name flagged UTF-8; files deflated even when that makes them bigger, empty files and
//!   folders stored; a folder entry for every subfolder (not for the top folder itself);
//! - DOS times in local time (0 before 1980), external attributes from Node's `stat().mode`
//!   (0o666, or 0o444 for read-only files) plus the DOS folder bit.
//!
//! adm-zip's own oddities kept: a destination that is a folder is skipped without an error (the
//! export still reports success), and its "file in the way" error keeps the first path it was
//! ever given for the rest of the process.

use crate::{clock, js};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::sync::OnceLock;

pub struct Paths {
    /// `app.getPath('appData')`: the library is in `<appData>\.xclient\{mods|resourcepacks}`.
    pub app_data: String,
    /// `app.getPath('documents')`, where the save dialog starts.
    pub documents: String,
    /// `os.tmpdir()`, where shared zips go.
    pub temp_dir: String,
}

/// What the app does after a zip is written.
pub enum Effect<'a> {
    CopyPath(&'a str),
    ShowInFolder(&'a str),
}

static BRIDGE_JARS: OnceLock<Vec<regex::Regex>> = OnceLock::new();

/// X Client's own bridge / injected jars (also when `.disabled`): only user content is exported.
pub fn is_bridge_or_injected_jar(file_name: &str) -> bool {
    let n = strip_suffix_ci(file_name, ".disabled");
    let res = BRIDGE_JARS.get_or_init(|| {
        ["cape-provider", "xclient-hud-", "xclient-title-", "xclient-viewmodel-", "armor-hud-", "fps-hud-", "crosshair-hud-", "keystrokes-hud-"]
            .iter()
            .map(|p| js::regex(&format!(r"^{}.*\.jar$", regex::escape(p)), true))
            .collect()
    });
    res.iter().any(|re| re.is_match(n))
}

/// `s.replace(/<suffix>$/i, '')` for an ASCII suffix.
fn strip_suffix_ci<'a>(s: &'a str, suffix: &str) -> &'a str {
    let cut = s.len().checked_sub(suffix.len()).filter(|&at| s.is_char_boundary(at));
    match cut {
        Some(at) if s[at..].eq_ignore_ascii_case(suffix) => &s[..at],
        _ => s,
    }
}

fn ends_with_ci(s: &str, suffix: &str) -> bool {
    strip_suffix_ci(s, suffix).len() != s.len()
}

/// Top-level names left out: dot files, temp/tmp/cache, *.tmp / *.temp, X Client's jars.
pub fn should_skip_export_entry(name: &str) -> bool {
    if name.is_empty() || name == "." || name == ".." || name.starts_with('.') {
        return true;
    }
    if ["temp", "tmp", "cache"].iter().any(|w| name.eq_ignore_ascii_case(w)) {
        return true;
    }
    ends_with_ci(name, ".tmp") || ends_with_ci(name, ".temp") || is_bridge_or_injected_jar(name)
}

fn local_fields(ms: f64) -> Option<chrono::NaiveDateTime> {
    use chrono::TimeZone;
    let ms = ms.trunc();
    if !ms.is_finite() || ms.abs() > 8.64e15 {
        return None;
    }
    chrono::Local.timestamp_millis_opt(ms as i64).single().map(|t| t.naive_local())
}

/// `YYYYMMDD` of today in local time.
fn date_stamp() -> String {
    local_fields(clock::now_ms()).map(|t| t.format("%Y%m%d").to_string()).unwrap_or_default()
}

struct Meta {
    folder: &'static str,
    label: &'static str,
    title: &'static str,
    default_name: String,
}

fn kind_meta(resource_packs: bool) -> Meta {
    if resource_packs {
        Meta { folder: "resourcepacks", label: "resource packs", title: "Export resource packs", default_name: format!("xclient-resourcepacks-{}.zip", date_stamp()) }
    } else {
        Meta { folder: "mods", label: "mods", title: "Export mods", default_name: format!("xclient-mods-{}.zip", date_stamp()) }
    }
}

struct Entry {
    name: String,
    full: String,
    is_dir: bool,
}

fn collect_entries(source_dir: &str) -> Result<Vec<Entry>, String> {
    if fs::metadata(source_dir).is_err() {
        return Ok(Vec::new());
    }
    let read = fs::read_dir(source_dir).map_err(|e| js::fs_error_message(&e, "scandir", source_dir))?;
    let mut out = Vec::new();
    for ent in read {
        let ent = ent.map_err(|e| js::fs_error_message(&e, "scandir", source_dir))?;
        let name = ent.file_name().to_string_lossy().into_owned();
        if should_skip_export_entry(&name) {
            continue;
        }
        // Dirent types: a link is neither a file nor a folder.
        let Ok(ft) = ent.file_type() else { continue };
        if !ft.is_file() && !ft.is_dir() {
            continue;
        }
        out.push(Entry { full: js::path_join(source_dir, &name), name, is_dir: ft.is_dir() });
    }
    Ok(out)
}

/// One zip entry, as adm-zip's `addFile` makes it from a stat.
struct ZipItem {
    name: String,
    data: Vec<u8>,
    is_dir: bool,
    dos_time: u32,
    attr: u32,
}

fn dos_time(mtime_ms: f64) -> u32 {
    use chrono::{Datelike, Timelike};
    match local_fields(mtime_ms) {
        Some(t) if t.year() > 1979 => {
            let date = ((((t.year() - 1980) & 0x7f) as u32) << 9) | (t.month() << 5) | t.day();
            let time = (t.hour() << 11) | (t.minute() << 5) | (t.second() >> 1);
            (date << 16) | time
        }
        _ => 0,
    }
}

fn item(name: String, path: &str) -> Result<ZipItem, String> {
    let meta = fs::metadata(path).map_err(|e| js::fs_error_message(&e, "stat", path))?;
    let is_dir = meta.is_dir();
    let data = if meta.is_file() { fs::read(path).map_err(|e| js::fs_error_message(&e, "open", path))? } else { Vec::new() };
    // Node's mode on Windows: 0o666, or 0o444 when read-only.
    let perm: u32 = if meta.permissions().readonly() { 0o444 } else { 0o666 };
    let unix = (if is_dir { 0x4000 } else { 0x8000 }) | perm;
    let attr = (if is_dir { 0x10 } else { 0 }) | (unix << 16);
    Ok(ZipItem { name, data, is_dir, dos_time: dos_time(js::mtime_ms(&meta)), attr })
}

/// adm-zip's `findFiles`: every file and folder below `dir`, parents first, folders followed
/// once by their real path.
fn find_files(dir: &str, rel: &str, visited: &mut Vec<std::path::PathBuf>, out: &mut Vec<(String, String, bool)>) -> Result<(), String> {
    let read = fs::read_dir(dir).map_err(|e| js::fs_error_message(&e, "scandir", dir))?;
    for ent in read {
        let ent = ent.map_err(|e| js::fs_error_message(&e, "scandir", dir))?;
        let name = ent.file_name().to_string_lossy().into_owned();
        let full = js::path_join(dir, &name);
        let meta = fs::metadata(&full).map_err(|e| js::fs_error_message(&e, "stat", &full))?;
        let child = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        out.push((child.clone(), full.clone(), meta.is_dir()));
        if meta.is_dir() {
            let real = fs::canonicalize(&full).map_err(|e| js::fs_error_message(&e, "realpath", &full))?;
            if !visited.contains(&real) {
                visited.push(real);
                find_files(&full, &child, visited, out)?;
            }
        }
    }
    Ok(())
}

fn build_items(entries: &[Entry]) -> Result<Vec<ZipItem>, String> {
    let mut items = Vec::new();
    for e in entries {
        if !e.is_dir {
            items.push(item(e.name.clone(), &e.full)?);
            continue;
        }
        let root = js::normalize_path(&e.full);
        if fs::metadata(&root).is_err() {
            return Err(format!("ADM-ZIP: File not found: \"{root}\""));
        }
        let mut visited = vec![fs::canonicalize(&root).map_err(|err| js::fs_error_message(&err, "realpath", &root))?];
        let mut found = Vec::new();
        find_files(&root, "", &mut visited, &mut found)?;
        for (rel, full, is_dir) in found {
            let name = format!("{}/{rel}{}", e.name, if is_dir { "/" } else { "" });
            items.push(item(name, &full)?);
        }
    }
    // compressToBuffer's sort (stable, like Array.prototype.sort).
    let mut keyed: Vec<(String, ZipItem)> = items.into_iter().map(|i| (i.name.to_lowercase(), i)).collect();
    keyed.sort_by(|a, b| js::locale_compare(&a.0, &b.0));
    Ok(keyed.into_iter().map(|(_, i)| i).collect())
}

fn zip_bytes(items: &[ZipItem]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for it in items {
        let stored = it.is_dir || it.data.is_empty();
        let body = if stored {
            Vec::new()
        } else {
            let mut enc = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
            enc.write_all(&it.data).expect("deflate to memory");
            enc.finish().expect("deflate to memory")
        };
        let mut crc = flate2::Crc::new();
        crc.update(&it.data);
        let (method, need): (u16, u16) = if stored { (0, 10) } else { (8, 20) };
        let name = it.name.as_bytes();
        let offset = out.len() as u32;
        let shared = |v: &mut Vec<u8>| {
            v.extend_from_slice(&need.to_le_bytes());
            v.extend_from_slice(&0x0800u16.to_le_bytes());
            v.extend_from_slice(&method.to_le_bytes());
            v.extend_from_slice(&it.dos_time.to_le_bytes());
            v.extend_from_slice(&crc.sum().to_le_bytes());
            v.extend_from_slice(&(body.len() as u32).to_le_bytes());
            v.extend_from_slice(&(it.data.len() as u32).to_le_bytes());
            v.extend_from_slice(&(name.len() as u16).to_le_bytes());
            v.extend_from_slice(&0u16.to_le_bytes()); // extra field length
        };
        out.extend_from_slice(&0x04034b50u32.to_le_bytes());
        shared(&mut out);
        out.extend_from_slice(name);
        out.extend_from_slice(&body);

        central.extend_from_slice(&0x02014b50u32.to_le_bytes());
        central.extend_from_slice(&0x0A14u16.to_le_bytes()); // made by
        shared(&mut central);
        central.extend_from_slice(&0u16.to_le_bytes()); // comment length
        central.extend_from_slice(&0u16.to_le_bytes()); // disk
        central.extend_from_slice(&0u16.to_le_bytes()); // internal attributes
        central.extend_from_slice(&it.attr.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name);
    }
    let cd_offset = out.len() as u32;
    let cd_len = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x06054b50u32.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&(items.len() as u16).to_le_bytes());
    out.extend_from_slice(&(items.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_len.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

/// adm-zip's error templates are filled in place, so the first path stays for the process.
fn file_in_the_way(path: &str) -> String {
    static FIRST: OnceLock<String> = OnceLock::new();
    format!("ADM-ZIP: There is a file in the way: {}", FIRST.get_or_init(|| format!("\"{path}\"")))
}

/// adm-zip's `makeDir`: each missing part of the path is created in turn.
fn make_dir(folder: &str) -> Result<(), String> {
    let parts: Vec<&str> = folder.split('\\').collect();
    let mut resolved = parts[0].to_string();
    for name in &parts {
        if name.is_empty() || name.ends_with(':') {
            continue;
        }
        resolved.push('\\');
        resolved.push_str(name);
        match fs::metadata(&resolved) {
            Ok(m) if m.is_file() => return Err(file_in_the_way(&resolved)),
            Ok(_) => {}
            Err(e) => {
                if !js::fs_error_message(&e, "stat", &resolved).starts_with("ENOENT") {
                    return Err(js::fs_error_message(&e, "stat", &resolved));
                }
                fs::create_dir(&resolved).map_err(|e| js::fs_error_message(&e, "mkdir", &resolved))?;
            }
        }
    }
    Ok(())
}

/// Node's `fs.chmodSync(path, 0o666)` on Windows: clears the read-only flag.
fn chmod_writable(path: &str) -> Result<(), String> {
    let meta = fs::metadata(path).map_err(|e| js::fs_error_message(&e, "chmod", path))?;
    let mut perm = meta.permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    fs::set_permissions(path, perm).map_err(|e| js::fs_error_message(&e, "chmod", path))
}

/// adm-zip's `writeFileTo(path, data, overwrite = true)`.
fn write_file_to(path: &str, data: &[u8]) -> Result<(), String> {
    if let Ok(m) = fs::metadata(path) {
        if m.is_dir() {
            return Ok(()); // "false", which writeZip ignores
        }
    }
    let folder = js::dirname(path);
    if fs::metadata(&folder).is_err() {
        make_dir(&folder)?;
    }
    let open = || fs::OpenOptions::new().write(true).create(true).truncate(true).open(path);
    let mut file = match open() {
        Ok(f) => f,
        Err(_) => {
            chmod_writable(path)?;
            open().map_err(|e| js::fs_error_message(&e, "open", path))?
        }
    };
    file.write_all(data).map_err(|e| js::fs_error_message(&e, "write", path))?;
    drop(file);
    chmod_writable(path)
}

/// `opts.<key>` (`opts = {}` by default).
fn opt<'a>(opts: Option<&'a Value>, key: &str) -> Option<&'a Value> {
    match opts {
        Some(Value::Object(m)) => m.get(key),
        _ => None,
    }
}

/// Zip the mods or resource packs (`opts.kind`), for `opts.mode` "export" (asks where to save
/// through `save_dialog(title, default_path)`, `None` = cancelled) or "share" (temp folder).
/// Err where the Node function rejects (the library path is a file, a null `opts`).
pub fn export_library_zip(
    p: &Paths,
    opts: Option<&Value>,
    save_dialog: impl FnOnce(&str, &str) -> Option<String>,
    mut effect: impl FnMut(Effect),
) -> Result<Value, String> {
    if let Some(Value::Null) = opts {
        return Err("Cannot read properties of null (reading 'kind')".into());
    }
    let resource_packs = opt(opts, "kind").and_then(Value::as_str) == Some("resourcepacks");
    let share = opt(opts, "mode").and_then(Value::as_str) == Some("share");
    let kind = if resource_packs { "resourcepacks" } else { "mods" };
    let mode = if share { "share" } else { "export" };
    let meta = kind_meta(resource_packs);
    let source_dir = js::path_join(&js::path_join(&p.app_data, ".xclient"), meta.folder);
    let entries = collect_entries(&source_dir)?;
    if entries.is_empty() {
        return Ok(json!({ "ok": false, "count": 0, "message": format!("No {} to {mode}", meta.label) }));
    }

    let dest = if share {
        js::path_join(&p.temp_dir, &meta.default_name)
    } else {
        match save_dialog(meta.title, &js::path_join(&p.documents, &meta.default_name)).filter(|s| !s.is_empty()) {
            None => return Ok(json!({ "ok": false, "cancelled": true, "message": "Export cancelled" })),
            Some(chosen) => if ends_with_ci(&chosen, ".zip") { chosen } else { format!("{chosen}.zip") },
        }
    };

    let written = build_items(&entries).and_then(|items| write_file_to(&dest, &zip_bytes(&items)));
    if let Err(message) = written {
        return Ok(json!({ "ok": false, "count": entries.len(), "message": message }));
    }
    effect(Effect::CopyPath(&dest));
    if share {
        effect(Effect::ShowInFolder(&dest));
    }
    let n = entries.len();
    let message = if share { format!("Shared {n} {} · path copied · shown in folder", meta.label) } else { format!("Exported {n} {}", meta.label) };
    Ok(json!({ "ok": true, "path": dest, "count": n, "kind": kind, "mode": mode, "message": message }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skipped_names() {
        for n in ["", ".", "..", ".git", "TEMP", "Cache", "x.TMP", "a.temp", "cape-provider-1.jar", "XClient-HUD-2.jar.DISABLED", "fps-hud-.jar"] {
            assert!(should_skip_export_entry(n), "{n}");
        }
        for n in ["temp2", "sodium.jar", "fps-hud.jar", "xclient-hud-1.jar.bak", "cape-provider.zip", "mytmp"] {
            assert!(!should_skip_export_entry(n), "{n}");
        }
    }
}
