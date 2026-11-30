//! Port of launchGame.cjs, part 1: the game log (what the Logs page shows and "Copy logs"
//! copies), log-line levels and kill lines, hiding session tokens, crash reports and the
//! latest.log tail, and the "extra arguments" / "environment" settings parsers.
//!
//! The app's windows get each entry through `set_broadcast`; the clipboard is the app's (copy
//! returns the text).

use crate::{clock, js};
use serde_json::{Value, json};
use std::io::Write;
use std::sync::{Arc, LazyLock, Mutex};

const MAX_LOG_LINES: usize = 8000;

pub type Broadcast = Arc<dyn Fn(&str, Value) + Send + Sync>;

static LOG: Mutex<Vec<Value>> = Mutex::new(Vec::new());
static LOG_FILE: Mutex<Option<std::fs::File>> = Mutex::new(None);
static BROADCAST: Mutex<Option<Broadcast>> = Mutex::new(None);
/// Called when the game prints that it has finished loading (FPS Boost raises its priority).
static ON_LOADED: Mutex<Option<Arc<dyn Fn() + Send + Sync>>> = Mutex::new(None);

pub fn set_broadcast(b: Option<Broadcast>) {
    *BROADCAST.lock().unwrap() = b;
}

pub fn set_on_game_loaded(f: Option<Arc<dyn Fn() + Send + Sync>>) {
    *ON_LOADED.lock().unwrap() = f;
}

fn send(channel: &str, payload: Value) {
    let b = BROADCAST.lock().unwrap().clone();
    if let Some(b) = b {
        b(channel, payload);
    }
}

/// `'error' | 'warn' | 'debug' | 'info'` from the words in a line.
pub fn classify_log_line(text: &str) -> &'static str {
    static ERR: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\b(error|exception|fatal|severe)\b", false));
    static WARN: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\b(warn|warning)\b", false));
    static DEBUG: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\b(debug)\b", false));
    let t = text.to_lowercase();
    if ERR.is_match(&t) {
        "error"
    } else if WARN.is_match(&t) {
        "warn"
    } else if DEBUG.is_match(&t) {
        "debug"
    } else {
        "info"
    }
}

/// Session tokens in the launch line would let anyone with a shared log sign in as the player.
pub fn redact_secrets(text: &str) -> String {
    static RE: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"(--(?:accessToken|xuid|clientId)\s+)\S+", false));
    RE.replace_all(text, "${1}[hidden]").into_owned()
}

/// Test hook: the 5 characters `Math.random().toString(36).slice(2, 7)` gives each entry's id.
static TEST_ID: Mutex<Option<String>> = Mutex::new(None);

pub fn set_test_id_suffix(s: Option<String>) {
    *TEST_ID.lock().unwrap() = s;
}

fn random_suffix() -> String {
    if let Some(s) = TEST_ID.lock().unwrap().clone() {
        return s;
    }
    let mut b = [0u8; 4];
    getrandom::fill(&mut b).expect("random bytes");
    let mut n = u32::from_le_bytes(b) % 60_466_176; // 36^5
    let digits = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    for _ in 0..5 {
        out.push(digits[(n % 36) as usize]);
        n /= 36;
    }
    String::from_utf8(out).unwrap()
}

fn iso_now() -> String {
    chrono::DateTime::from_timestamp_millis(clock::now_ms() as i64).unwrap_or_default().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

/// Add game output (any number of lines) to the log. `level` overrides the guessed level.
pub fn append_log(text: Option<&Value>, level: Option<&str>) {
    let Some(text) = text.filter(|v| !v.is_null()) else { return };
    let raw = redact_secrets(&js::to_string(text)).replace("\r\n", "\n").replace('\r', "\n");
    // Node runs the boost with setImmediate: after these lines are logged.
    let loaded = raw.contains("Sound engine started");
    let chunks: Vec<&str> = raw.split('\n').collect();
    for (i, line) in chunks.iter().enumerate() {
        // Empty lines stay only mid-chunk (a blank line inside the output).
        if line.is_empty() && i == chunks.len() - 1 {
            continue;
        }
        let entry = {
            let mut log = LOG.lock().unwrap();
            let entry = json!({
                "id": format!("{}-{}-{}", js::number_to_string(clock::now_ms()), log.len(), random_suffix()),
                "time": iso_now(),
                "level": level.filter(|l| !l.is_empty()).unwrap_or_else(|| classify_log_line(line)),
                "text": line,
            });
            log.push(entry.clone());
            if log.len() > MAX_LOG_LINES {
                let extra = log.len() - MAX_LOG_LINES;
                log.drain(..extra);
            }
            entry
        };
        if let Some(f) = LOG_FILE.lock().unwrap().as_mut() {
            let _ = f.write_all(format!("{line}\n").as_bytes());
        }
        send("game-log", entry);
    }
    if loaded {
        let f = ON_LOADED.lock().unwrap().clone();
        if let Some(f) = f {
            f();
        }
    }
}

/// Convenience for the port's own messages.
pub fn log(text: &str, level: &str) {
    append_log(Some(&json!(text)), Some(level));
}

pub fn clear_logs() {
    LOG.lock().unwrap().clear();
    *LOG_FILE.lock().unwrap() = None;
    send("game-log-clear", Value::Null);
}

pub fn get_logs() -> Vec<Value> {
    LOG.lock().unwrap().clone()
}

/// Start writing the log to `<gameDir>\logs\xclient-<time>.log` as well.
pub fn open_log_file(game_dir: &str) {
    let logs = js::path_join(game_dir, "logs");
    let stamp = iso_now().replace([':', '.'], "-");
    let file = js::path_join(&logs, &format!("xclient-{stamp}.log"));
    let opened = crate::cape_sync::mkdir_p(&logs)
        .ok()
        .and_then(|()| std::fs::OpenOptions::new().create(true).append(true).open(&file).ok());
    let ok = opened.is_some();
    *LOG_FILE.lock().unwrap() = opened;
    if ok {
        log(&format!("[X Client] Writing log to {file}"), "info");
    }
}

/// A death / kill message (what "Copy kill lines" keeps).
pub fn is_kill_log_line(text: &str) -> bool {
    static A: LazyLock<regex::Regex> = LazyLock::new(|| {
        js::regex(
            r"\b(was slain by|was shot by|was killed by|was blown up by|was fireballed by|was pummeled by|was burnt to a crisp whilst fighting|was killed trying to hurt|hit the ground too hard|fell from a high place|fell out of the world|drowned|burned to death|blew up|was squashed|starved to death|suffocated in a wall|experienced kinetic energy|didn't want to live|was poked to death|was impaled|was stung to death|withered away|was frozen to death)\b",
            true,
        )
    });
    static B: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\b(killed|death|died|slain|eliminated)\b", true));
    static C: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\[(?:CHAT|System)\]\s*.*\b(killed|slain|died)\b", true));
    A.is_match(text) || B.is_match(text) || C.is_match(text)
}

/// The newest `.txt` / `.log` crash report (optionally only those from `since_ms` on, with 2 s of
/// slack): `{ path, mtimeMs, name, text }`.
pub fn read_newest_crash_report(game_dir: &str, since_ms: Option<f64>) -> Option<Value> {
    static EXT: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.(txt|log)$", true));
    let dir = js::path_join(game_dir, "crash-reports");
    if !std::path::Path::new(&dir).exists() {
        return None;
    }
    let mut names: Vec<String> = std::fs::read_dir(&dir).ok()?.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    // readdir order on NTFS is by name (case-insensitive); ties on mtime keep the first.
    names.sort_by_key(|n| n.to_uppercase());
    let mut newest: Option<(String, f64, String)> = None;
    for name in names {
        if !EXT.is_match(&name) {
            continue;
        }
        let full = js::path_join(&dir, &name);
        let Ok(meta) = std::fs::metadata(&full) else { continue };
        let mtime = js::mtime_ms(&meta);
        if since_ms.is_some_and(|s| s != 0.0 && !s.is_nan()) && mtime + 2000.0 < since_ms.unwrap() {
            continue;
        }
        if newest.as_ref().is_none_or(|n| mtime > n.1) {
            newest = Some((full, mtime, name));
        }
    }
    let (path, mtime, name) = newest?;
    let text = crate::cape_sync::read_text(&path).unwrap_or_default();
    Some(json!({ "path": path, "mtimeMs": mtime, "name": name, "text": text }))
}

/// The last `max_lines` lines of latest.log (or debug.log): `{ path, text }`.
pub fn read_latest_log_tail(game_dir: &str, max_lines: usize) -> Option<Value> {
    for name in ["latest.log", "debug.log"] {
        let file = js::path_join(&js::path_join(game_dir, "logs"), name);
        if !std::path::Path::new(&file).exists() {
            continue;
        }
        if let Ok(text) = crate::cape_sync::read_text(&file) {
            let lines: Vec<&str> = text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
            // `slice(-0)` is `slice(0)`: every line.
            let from = if max_lines == 0 { 0 } else { lines.len().saturating_sub(max_lines) };
            let tail = &lines[from..];
            return Some(json!({ "path": file, "text": tail.join("\n") }));
        }
    }
    None
}

/// What "Copy logs" copies: latest.log with X Client's own lines and crash lines before it, and
/// the newest crash report after; or only kill lines. `{ ok, killOnly, lines, text }`.
pub fn copy_logs(game_dir: &str, kill_only: bool) -> Value {
    let latest = crate::cape_sync::read_text(&js::path_join(&js::path_join(game_dir, "logs"), "latest.log"))
        .map(|t| t.replace("\r\n", "\n").replace('\r', "\n"))
        .unwrap_or_default();
    let memory: Vec<String> = get_logs().iter().map(|e| js::or_empty(e.get("text"))).collect();
    let mut text;
    if kill_only {
        let from_file: Vec<&str> = if latest.is_empty() { vec![] } else { latest.split('\n').filter(|l| is_kill_log_line(l)).collect() };
        let seen: std::collections::HashSet<&str> = from_file.iter().copied().collect();
        let extra: Vec<&str> = memory.iter().map(String::as_str).filter(|l| !l.is_empty() && is_kill_log_line(l) && !seen.contains(l)).collect();
        text = from_file.into_iter().chain(extra).collect::<Vec<_>>().join("\n");
    } else {
        static CRASH: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"BEGIN CRASH REPORT|Minecraft crashed", true));
        let extras: Vec<&str> = memory.iter().map(String::as_str).filter(|l| !l.is_empty() && (l.starts_with("[X Client]") || CRASH.is_match(l))).collect();
        text = if !latest.is_empty() {
            if extras.is_empty() { latest.clone() } else { format!("{}\n{latest}", extras.join("\n")) }
        } else {
            memory.join("\n")
        };
        if let Some(crash) = read_newest_crash_report(game_dir, None) {
            let body = js::or_empty(crash.get("text"));
            if !body.is_empty() && !text.contains("----- BEGIN CRASH REPORT -----") {
                text.push_str(&format!("\n----- BEGIN CRASH REPORT -----\n{body}\n----- END CRASH REPORT -----\n"));
            }
        }
    }
    let lines = if text.is_empty() { 0 } else { text.split('\n').count() };
    json!({ "ok": true, "killOnly": kill_only, "lines": lines, "text": text })
}

/// The "extra JVM / game arguments" setting: split on whitespace, with '…' or "…" grouping.
pub fn parse_arg_string(raw: Option<&Value>) -> Vec<String> {
    let s = js::trim(&js::or_empty(raw)).to_string();
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for ch in s.chars() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                cur.push(ch);
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            quote = Some(ch);
            continue;
        }
        if js::is_js_whitespace(ch) || js::is_line_terminator(ch) {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            continue;
        }
        cur.push(ch);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// The "environment variables" setting: `KEY=value` per line or `;`, `#` comments.
pub fn parse_env_string(raw: Option<&Value>) -> serde_json::Map<String, Value> {
    let s = js::trim(&js::or_empty(raw)).to_string();
    let mut env = serde_json::Map::new();
    for chunk in s.split(['\r', '\n', ';']) {
        let line = js::trim(chunk);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some(eq) = line.find('=').filter(|&i| i > 0) else { continue };
        let key = js::trim(&line[..eq]);
        let value = js::trim(&line[eq + 1..]);
        if !key.is_empty() {
            env.insert(key.to_string(), json!(value));
        }
    }
    env
}

/// The progress bar payload: `{ percent: 0..100 rounded, message }`.
pub fn launch_progress(percent: Option<&Value>, message: Option<&Value>) -> Value {
    let n = js::to_number(percent);
    let p = if n.is_nan() { 0.0 } else { js::max(0.0, js::min(100.0, js::round(n))) };
    let mut m = serde_json::Map::new();
    m.insert("percent".into(), json!(p));
    if js::truthy(message) {
        m.insert("message".into(), json!(js::to_string(message.unwrap())));
    }
    Value::Object(m)
}

/// Send the progress bar to the app's windows.
pub fn broadcast_launch_progress(percent: Option<&Value>, message: Option<&Value>) {
    send("launch-progress", launch_progress(percent, message));
}
