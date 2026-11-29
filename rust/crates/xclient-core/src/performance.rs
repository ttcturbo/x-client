//! Port of electron/performance.cjs (the file and argument side): FPS Boost settings in
//! `.xclient\performance.json`, client JVM flags, heap sizing, video options in options.txt and
//! Sodium's stutter settings.
//!
//! Process priority, launcher CPU pinning and window minimizing are live Windows calls; they
//! belong with the Windows helpers (checked on the machine, not by fixtures).

use crate::{clock, js, perf_mods, privacy, resource_packs};
use serde_json::{Map, Value, json};
use std::path::Path;
use std::sync::LazyLock;

const VIDEO_OPTIONS: [(&str, &str); 9] = [
    ("enableVsync", "false"),
    ("entityShadows", "false"),
    ("particles", "0"),
    ("ao", "false"),
    ("improvedTransparency", "false"),
    ("prioritizeChunkUpdates", "0"),
    ("useNativeTransport", "true"),
    ("biomeBlendRadius", "0"),
    ("mipmapLevels", "2"),
];

const DEFAULT_KEYS: [&str; 6] = ["enabled", "installPerfMods", "applyVideoSettings", "highPriority", "minimizeLauncher", "pinLauncher"];

static PERF_MOD_PATTERNS: LazyLock<Vec<regex::Regex>> = LazyLock::new(|| {
    [
        r"^(sodium|embeddium)[-_].*\.jar$",
        r"^lithium[-_].*\.jar$",
        r"^ferritecore[-_].*\.jar$",
        r"^entityculling[-_].*\.jar$",
        r"^immediatelyfast[-_].*\.jar$",
        r"^dynamic-fps[-_].*\.jar$",
        r"^sodium-extra[-_].*\.jar$",
        r"^krypton[-_].*\.jar$",
        r"^badoptimizations[-_].*\.jar$",
        r"^modernfix[-_].*\.jar$",
    ]
    .iter()
    .map(|p| js::regex(p, true))
    .collect()
});

/// Logical CPUs (`os.cpus().length`).
pub fn cpu_count() -> usize {
    std::thread::available_parallelism().map_or(0, |n| n.get())
}

/// Chunk builder / GC threads: half the logical CPUs, 4 to 8.
pub fn cpu_chunk_threads() -> i64 {
    let n = match cpu_count() {
        0 => 8,
        n => n,
    } as i64;
    (n / 2).clamp(4, 8)
}

/// G1 tuned for a game client (short pauses), not a server.
pub fn client_jvm_args() -> Vec<String> {
    let gc = cpu_chunk_threads();
    [
        "-XX:+IgnoreUnrecognizedVMOptions",
        "-XX:+UnlockExperimentalVMOptions",
        "-XX:+DisableExplicitGC",
        "-XX:+UseG1GC",
        "-XX:+ParallelRefProcEnabled",
        "-XX:MaxGCPauseMillis=30",
        "PARALLEL",
        "-XX:ConcGCThreads=2",
        "-XX:+PerfDisableSharedMem",
        "-XX:G1NewSizePercent=23",
        "-XX:G1MaxNewSizePercent=40",
        "-XX:G1HeapRegionSize=16M",
        "-XX:G1ReservePercent=20",
        "-XX:G1HeapWastePercent=5",
        "-XX:G1MixedGCCountTarget=4",
        "-XX:InitiatingHeapOccupancyPercent=20",
        "-XX:G1MixedGCLiveThresholdPercent=90",
        "-XX:G1RSetUpdatingPauseTimePercent=5",
        "-XX:G1SATBBufferEnqueueingThresholdPercent=30",
        "-XX:G1ConcMarkStepDurationMillis=5.0",
        "-XX:SurvivorRatio=32",
        "-XX:MaxTenuringThreshold=1",
        "-XX:ReservedCodeCacheSize=400M",
        "-XX:MetaspaceSize=512M",
    ]
    .iter()
    .map(|f| if *f == "PARALLEL" { format!("-XX:ParallelGCThreads={gc}") } else { f.to_string() })
    .collect()
}

pub fn is_performance_mod_jar(file_name: &str) -> bool {
    static DISABLED: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.disabled$", true));
    let n = DISABLED.replace(file_name, "");
    PERF_MOD_PATTERNS.iter().any(|re| re.is_match(&n))
}

// ---------------------------------------------------------------------------------------
// Settings

fn xclient(app_data: &str) -> String {
    js::path_join(app_data, ".xclient")
}

fn settings_file(app_data: &str) -> String {
    let root = xclient(app_data);
    let _ = std::fs::create_dir_all(&root);
    js::path_join(&root, "performance.json")
}

/// The settings object, in the Node key order. `pinLauncher` is never read back from the file
/// (Node's loadSettings rebuilds the object without it), only kept when a save sets it.
pub fn load_settings(app_data: &str) -> Map<String, Value> {
    let file = settings_file(app_data);
    let from = if Path::new(&file).exists() {
        std::fs::read(&file).ok().and_then(|b| privacy::parse_utf8_json(&b)).filter(|v| js::truthy(Some(v))).unwrap_or(json!({}))
    } else {
        json!({})
    };
    let not_false = |k: &str| from.get(k) != Some(&Value::Bool(false));
    let is_true = |k: &str| from.get(k) == Some(&Value::Bool(true));
    let mut m = Map::new();
    m.insert("enabled".into(), json!(not_false("enabled")));
    m.insert("installPerfMods".into(), json!(not_false("installPerfMods")));
    m.insert("applyVideoSettings".into(), json!(is_true("videoChoice") && is_true("applyVideoSettings")));
    m.insert("highPriority".into(), json!(from.get("highPriority").and_then(Value::as_bool).unwrap_or(false)));
    m.insert("minimizeLauncher".into(), json!(not_false("minimizeLauncher")));
    m
}

pub fn status(settings: &Map<String, Value>) -> Value {
    let mut m = Map::new();
    m.insert("ok".into(), json!(true));
    for (k, v) in settings {
        m.insert(k.clone(), v.clone());
    }
    Value::Object(m)
}

pub fn get_status(app_data: &str) -> Value {
    status(&load_settings(app_data))
}

/// Toggle settings (only boolean values in `patch` count) and apply what changes on disk now.
pub fn save_settings(app_data: &str, patch: &Value) -> Value {
    let mut settings = load_settings(app_data);
    let prev = settings.clone();
    for key in DEFAULT_KEYS {
        if let Some(Value::Bool(b)) = patch.get(key) {
            settings.insert(key.into(), json!(*b));
        }
    }
    let video_choice = patch.get("applyVideoSettings").is_some_and(Value::is_boolean) || prev.get("applyVideoSettings") == Some(&json!(true));
    let mut saved = settings.clone();
    saved.insert("videoChoice".into(), json!(video_choice));
    saved.insert("updatedAt".into(), json!(clock::now_ms()));
    let _ = std::fs::write(settings_file(app_data), js::stringify(&Value::Object(saved), 2));
    let applied = apply_settings_side_effects(app_data, &prev, &settings);
    let mut out = status(&settings);
    out["applied"] = applied;
    out
}

/// Park X Client's performance mods when they're turned off, and apply the video options the
/// moment they're turned on.
pub fn apply_settings_side_effects(app_data: &str, prev: &Map<String, Value>, next: &Map<String, Value>) -> Value {
    let root = xclient(app_data);
    let not_false = |m: &Map<String, Value>, k: &str| m.get(k) != Some(&Value::Bool(false));
    let mods_wanted = not_false(next, "enabled") && not_false(next, "installPerfMods");
    let mods_were_wanted = not_false(prev, "enabled") && not_false(prev, "installPerfMods");
    let mut parked = json!([]);
    if !mods_wanted {
        if let Ok(r) = perf_mods::park_performance_mods(&root, &mut |_| {}) {
            parked = r.get("parked").cloned().filter(|p| js::truthy(Some(p))).unwrap_or(json!([]));
        }
    }
    let mut camera = Value::Null;
    if not_false(next, "enabled") && next.get("applyVideoSettings") == Some(&json!(true)) && prev.get("applyVideoSettings") != Some(&json!(true)) {
        if let Ok(v) = apply_video_options(&root, true, true) {
            camera = v;
        }
    }
    json!({ "parkedMods": parked, "camera": camera, "modsToggledOff": mods_were_wanted && !mods_wanted })
}

// ---------------------------------------------------------------------------------------
// JVM arguments and heap

fn jvm_flag_key(arg: &Value) -> String {
    static XMEM: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^-Xm[xs]|^-Xss", true));
    let s = js::trim(&js::to_string(arg)).to_string();
    if s.is_empty() {
        return String::new();
    }
    if XMEM.is_match(&s) {
        return js::utf16_prefix(&s, 4).to_lowercase();
    }
    if let Some(eq) = s.find('=').filter(|e| *e > 0) {
        return s[..eq].to_string();
    }
    for p in ["-XX:+", "-XX:-"] {
        if let Some(rest) = s.strip_prefix(p) {
            return format!("-XX:{rest}");
        }
    }
    s
}

fn user_has_gc_flags(args: &[Value]) -> bool {
    static GC: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^-XX:[+-]Use(G1|Z|Shenandoah|Parallel|Serial|ZGenerational)GC$", true));
    args.iter().any(|a| GC.is_match(&js::to_string(a)))
}

const DIAG_JVM_ARGS: [&str; 3] = ["-Xss4M", "-XX:ErrorFile=logs/hs_err_pid%p.log", "-Xlog:gc:file=logs/gc.log:time,uptime:filecount=2,filesize=5m"];

/// The player's JVM args with X Client's diagnostics and (unless they chose a collector) the
/// client G1 tuning added in front; a flag the player set wins.
pub fn merge_jvm_args(existing: Option<&Value>, enabled: bool) -> Vec<Value> {
    let user: Vec<Value> = match existing {
        Some(Value::Array(a)) => a.iter().filter(|v| js::truthy(Some(v))).cloned().collect(),
        _ => Vec::new(),
    };
    if !enabled {
        return user;
    }
    let mut have: Vec<String> = user.iter().map(jvm_flag_key).filter(|k| !k.is_empty()).collect();
    let mut extra: Vec<Value> = Vec::new();
    for flag in DIAG_JVM_ARGS {
        let key = if flag.starts_with("-Xlog") { "-Xlog".to_string() } else { jvm_flag_key(&json!(flag)) };
        let taken = user.iter().any(|a| if key == "-Xlog" { js::to_string(a).starts_with("-Xlog") } else { jvm_flag_key(a) == key });
        if !taken {
            extra.push(json!(flag));
        }
    }
    if !user_has_gc_flags(&user) {
        for flag in client_jvm_args() {
            let key = jvm_flag_key(&json!(flag));
            if !key.is_empty() && have.contains(&key) {
                continue;
            }
            extra.push(json!(flag));
            if !key.is_empty() {
                have.push(key);
            }
        }
    }
    extra.extend(user);
    extra
}

fn parse_mem_gb(value: Option<&Value>, fallback: f64) -> f64 {
    static MEM: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^(\d+(?:\.\d+)?)([GM])?$", false));
    let raw = js::trim(&js::or_empty(value)).to_uppercase();
    let Some(c) = MEM.captures(&raw) else { return fallback };
    let n = js::string_to_number(&c[1]);
    if !n.is_finite() {
        return fallback;
    }
    if c.get(2).map(|m| m.as_str()) == Some("M") { n / 1024.0 } else { n }
}

/// `-Xms`: the profile's value up to 8G; for bigger heaps, half of it (2G to 4G).
pub fn boosted_min_memory(max_mem: Option<&Value>) -> String {
    let max_gb = parse_mem_gb(max_mem, 4.0);
    if max_gb <= 8.0 {
        return js::template(max_mem);
    }
    let min_gb = js::max(2.0, js::min(4.0, (max_gb / 2.0).floor()));
    format!("{}G", js::number_to_string(min_gb))
}

/// `-Xmx` lowered to 40% of RAM (never below 4G) so Windows doesn't page.
pub fn boosted_max_memory(max_mem: Option<&Value>, total_bytes: f64) -> String {
    let max_gb = parse_mem_gb(max_mem, 4.0);
    let total_gb = total_bytes / 1024f64.powi(3);
    let safe_gb = js::max(4.0, (total_gb * 0.4).floor());
    if max_gb > safe_gb { format!("{}G", js::number_to_string(safe_gb)) } else { js::template(max_mem) }
}

/// The environment for the game: NVIDIA threaded optimizations always off.
pub fn boost_env(existing: Option<&Value>) -> Value {
    let mut env = Map::new();
    match existing {
        Some(Value::Object(m)) => env = m.clone(),
        Some(Value::Array(a)) => {
            for (i, v) in a.iter().enumerate() {
                env.insert(i.to_string(), v.clone());
            }
        }
        _ => {}
    }
    env.insert("__GL_THREADED_OPTIMIZATIONS".into(), json!("0"));
    Value::Object(env)
}

// ---------------------------------------------------------------------------------------
// options.txt and Sodium

pub fn upsert_option_line(text: &str, key: &str, value: &str) -> String {
    let line = format!("{key}:{value}");
    match resource_packs::find_line(text, key) {
        Some((start, end, _)) => format!("{}{line}{}", &text[..start], &text[end..]),
        None => {
            let body = js::trim_end(text);
            format!("{body}{}{line}\n", if body.is_empty() { "" } else { "\n" })
        }
    }
}

/// Line starts (after any JS line terminator) of `text`.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    let mut starts = vec![0];
    for (i, c) in text.char_indices() {
        if js::is_line_terminator(c) {
            starts.push(i + c.len_utf8());
        }
    }
    starts.into_iter().map(move |s| {
        let rest = &text[s..];
        &rest[..rest.find(js::is_line_terminator).unwrap_or(rest.len())]
    })
}

/// `/^key:(\d+)\s*$/m`: the digits of the first `key:` line holding only digits and spaces.
fn number_line<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let prefix = format!("{key}:");
    lines(text).find_map(|l| {
        let rest = l.strip_prefix(&prefix)?;
        let digits_end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        (digits_end > 0 && rest[digits_end..].chars().all(js::is_js_whitespace)).then(|| &rest[..digits_end])
    })
}

fn cap_simulation_distance(text: &str) -> String {
    match number_line(text, "simulationDistance") {
        None => upsert_option_line(text, "simulationDistance", "8"),
        Some(d) => {
            let n = js::string_to_number(d);
            if n.is_finite() && n > 12.0 { upsert_option_line(text, "simulationDistance", "12") } else { text.to_string() }
        }
    }
}

/// Fancy clouds (`renderClouds:"true"`) down to fast; "false"/"fast" are left alone.
fn fast_clouds(text: &str) -> String {
    let value = lines(text).find_map(|l| {
        let rest = l.strip_prefix("renderClouds:")?;
        let rest = rest.strip_prefix('"').unwrap_or(rest);
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len());
        if end == 0 {
            return None;
        }
        let after = &rest[end..];
        let after = after.strip_prefix('"').unwrap_or(after);
        after.chars().all(js::is_js_whitespace).then(|| &rest[..end])
    });
    if value == Some("true") { upsert_option_line(text, "renderClouds", "\"fast\"") } else { text.to_string() }
}

fn read_options(file: &str) -> String {
    if !Path::new(file).exists() {
        return String::new();
    }
    std::fs::read(file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}

fn write_options(game_dir: &str, file: &str, text: &str) -> Result<(), String> {
    std::fs::create_dir_all(game_dir).map_err(|e| js::fs_error_message(&e, "mkdir", game_dir))?;
    let out = if text.ends_with('\n') { text.to_string() } else { format!("{text}\n") };
    std::fs::write(file, out).map_err(|e| js::fs_error_message(&e, "open", file))
}

/// The competitive video options (when the player turned them on).
pub fn apply_video_options(game_dir: &str, enabled: bool, apply_video: bool) -> Result<Value, String> {
    if !enabled || !apply_video {
        return Ok(json!({ "ok": false, "skipped": true }));
    }
    let file = js::path_join(game_dir, "options.txt");
    let mut text = read_options(&file);
    for (k, v) in VIDEO_OPTIONS {
        text = upsert_option_line(&text, k, v);
    }
    let text = fast_clouds(&cap_simulation_distance(&text));
    write_options(game_dir, &file, &text)?;
    Ok(json!({ "ok": true }))
}

/// Sodium settings that stop hitches when turning the camera.
pub fn apply_sodium_stutter_fixes(game_dir: &str) -> Value {
    if game_dir.is_empty() {
        return json!({ "ok": false });
    }
    let file = js::path_join(game_dir, r"config\sodium-options.json");
    if !Path::new(&file).exists() {
        return json!({ "ok": false, "missing": true });
    }
    let attempt = || -> Option<Value> {
        let mut raw = privacy::parse_utf8_json(&std::fs::read(&file).ok()?)?;
        if !(raw.is_object() || raw.is_array()) {
            return Some(json!({ "ok": false }));
        }
        let mut perf: Map<String, Value> = match raw.get("performance") {
            Some(Value::Object(m)) => m.clone(),
            Some(Value::Array(a)) => a.iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect(),
            _ => Map::new(),
        };
        let mut changed = false;
        let mut set = |k: &str, v: Value| {
            let same = match (perf.get(k), &v) {
                (Some(Value::Number(a)), Value::Number(b)) => a.as_f64() == b.as_f64(),
                (Some(a), b) => a == b,
                (None, _) => false,
            };
            if !same {
                perf.insert(k.into(), v);
                changed = true;
            }
        };
        set("chunk_build_defer_mode", json!("ONE_FRAME"));
        set("chunk_builder_threads", json!(cpu_chunk_threads()));
        set("animate_only_visible_textures", json!(true));
        set("use_entity_culling", json!(true));
        set("use_fog_occlusion", json!(true));
        set("use_block_face_culling", json!(true));
        set("use_no_error_g_l_context", json!(false));
        if !changed {
            return Some(json!({ "ok": true, "changed": false }));
        }
        // An array keeps its items only: JSON.stringify drops the added property.
        if let Value::Object(m) = &mut raw {
            m.insert("performance".into(), Value::Object(perf));
        }
        std::fs::create_dir_all(js::dirname(&file)).ok()?;
        std::fs::write(&file, format!("{}\n", js::stringify(&raw, 2))).ok()?;
        Some(json!({ "ok": true, "changed": true }))
    };
    attempt().unwrap_or_else(|| json!({ "ok": false }))
}

/// Always-on smoothness fixes (even with the video options off); returns what changed.
pub fn apply_camera_stutter_fixes(game_dir: &str) -> Result<Value, String> {
    if game_dir.is_empty() {
        return Ok(json!({ "ok": false }));
    }
    let file = js::path_join(game_dir, "options.txt");
    let before = read_options(&file);
    let mut text = upsert_option_line(&before, "prioritizeChunkUpdates", "0");
    text = upsert_option_line(&text, "enableVsync", "false");
    if let Some(d) = number_line(&text, "maxFps") {
        let fps = js::string_to_number(d);
        if !fps.is_finite() || fps < 30.0 {
            text = upsert_option_line(&text, "maxFps", "260");
        }
    }
    text = upsert_option_line(&text, "entityDistanceScaling", "0.5");
    text = upsert_option_line(&text, "entityShadows", "false");
    text = upsert_option_line(&text, "particles", "0");
    text = fast_clouds(&cap_simulation_distance(&text));
    let changed = text != before;
    if changed {
        write_options(game_dir, &file, &text)?;
    }
    Ok(json!({ "ok": true, "optionsChanged": changed, "sodium": apply_sodium_stutter_fixes(game_dir) }))
}
