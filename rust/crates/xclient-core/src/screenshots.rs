//! Port of electron/screenshots.cjs (the file side): the screenshots gallery lists
//! `.xclient\screenshots` newest first, dating Minecraft-named shots by their name.
//!
//! Serving images (Electron's xcshot:// scheme), opening/revealing files and watching the
//! folder are app (GPUI) work.

use crate::js;
use chrono::{Local, NaiveDate, NaiveDateTime, TimeZone};
use serde_json::{Value, json};
use std::path::Path;
use std::sync::LazyLock;

static IMAGE: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.(png|jpe?g|webp)$", true));
static MC_NAME: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^(\d{4})-(\d{2})-(\d{2})_(\d{2})\.(\d{2})\.(\d{2})", false));

type Res<T> = Result<T, String>;

/// `new Date(y, mo - 1, d, h, mi, s).getTime()`: out-of-range fields roll over, the time is
/// local, a time inside a DST gap moves forward and an ambiguous one takes the first.
pub fn local_time_ms(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64) -> Option<f64> {
    let months = y * 12 + (mo - 1);
    let (year, month) = (months.div_euclid(12), months.rem_euclid(12) + 1);
    let first = NaiveDate::from_ymd_opt(i32::try_from(year).ok()?, month as u32, 1)?;
    let base = first.and_hms_opt(0, 0, 0)?;
    let secs = (d - 1) * 86_400 + h * 3600 + mi * 60 + s;
    let naive: NaiveDateTime = base.checked_add_signed(chrono::Duration::seconds(secs))?;
    let local = Local.from_local_datetime(&naive);
    let dt = match local.earliest() {
        Some(dt) => dt,
        // Spring-forward gap: the wall clock skips an hour, so the time lands an hour later.
        None => Local.from_local_datetime(&(naive + chrono::Duration::hours(1))).earliest()?,
    };
    Some(dt.timestamp_millis() as f64)
}

fn taken_at_from_name(name: &str, fallback: f64) -> f64 {
    let Some(m) = MC_NAME.captures(name) else { return fallback };
    let n = |i: usize| m[i].parse::<i64>().unwrap_or(0);
    local_time_ms(n(1), n(2), n(3), n(4), n(5), n(6)).unwrap_or(fallback)
}

/// launchGame's `ensureGameDirs(xClientDir(app))`, then `screenshots`.
pub fn screenshots_dir(app_data: &str) -> Res<String> {
    let root = js::path_join(app_data, ".xclient");
    for sub in ["mods", "resourcepacks", "shaderpacks", "saves", "config", "versions", "libraries", "assets", "screenshots"] {
        let d = js::path_join(&root, sub);
        std::fs::create_dir_all(&d).map_err(|e| js::fs_error_message(&e, "mkdir", &d))?;
    }
    Ok(js::path_join(&root, "screenshots"))
}

/// A bare image name inside the screenshots folder, or None.
pub fn resolve_shot(app_data: &str, name: &str) -> Res<Option<String>> {
    let base = js::win32_basename(name);
    if base.is_empty() || base != name || !IMAGE.is_match(base) {
        return Ok(None);
    }
    let full = js::path_join(&screenshots_dir(app_data)?, base);
    Ok(Path::new(&full).exists().then_some(full))
}

pub fn list_screenshots(app_data: &str) -> Res<Value> {
    let dir = screenshots_dir(app_data)?;
    let rd = std::fs::read_dir(&dir).map_err(|e| js::fs_error_message(&e, "scandir", &dir))?;
    let mut shots: Vec<(f64, Value)> = Vec::new();
    for ent in rd.filter_map(Result::ok) {
        let name = ent.file_name().to_string_lossy().into_owned();
        if !IMAGE.is_match(&name) {
            continue;
        }
        let Ok(st) = std::fs::metadata(js::path_join(&dir, &name)) else { continue };
        if !st.is_file() {
            continue;
        }
        let mtime = js::mtime_ms(&st);
        let taken = taken_at_from_name(&name, mtime);
        let url = format!("xcshot://shot/{}?v={}", crate::modrinth_jar::encode_uri_component(&name), js::number_to_string(js::round(mtime)));
        shots.push((taken, json!({ "name": name, "size": st.len(), "takenAt": taken, "url": url })));
    }
    // Newest first (a stable sort, like Array.prototype.sort).
    shots.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    Ok(json!({ "dir": dir, "shots": shots.into_iter().map(|(_, v)| v).collect::<Vec<_>>() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rolls_over_like_js() {
        // Same wall-clock fields as their normalized form, whatever the time zone.
        assert_eq!(local_time_ms(2026, 13, 40, 25, 61, 61), local_time_ms(2027, 2, 10, 2, 2, 1));
        assert_eq!(local_time_ms(2026, 0, 0, 0, 0, 0), local_time_ms(2025, 11, 30, 0, 0, 0));
    }
}
