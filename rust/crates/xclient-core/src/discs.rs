//! Port of electron/discs.cjs: custom music discs. A song (a file, or YouTube audio fetched
//! with yt-dlp) replaces a vanilla disc through the `X-Client-Discs` resource pack, and a
//! datapack copied into every world gives the disc its new name and length.
//!
//! Songs are converted with ffmpeg (the bundled copy first). A disc plays from the jukebox
//! (mono, so Minecraft places it in the world) or "in your ears" (stereo, not positional).
//!
//! discs.json is read the way JS reads it: a hand-edited file where `replacements` is an array
//! still works like an object whose keys are indexes (`Bag`).

use crate::{clock, http, js, proc, resource_packs};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{LazyLock, OnceLock};
use std::time::Duration;

pub const PACK_FOLDER: &str = "X-Client-Discs";
const PACK_ENTRY: &str = "file/X-Client-Discs";

pub struct Disc {
    pub id: &'static str,
    pub name: &'static str,
    pub artist: &'static str,
    pub color: &'static str,
}

const fn disc(id: &'static str, name: &'static str, artist: &'static str, color: &'static str) -> Disc {
    Disc { id, name, artist, color }
}

pub const DISCS: [Disc; 22] = [
    disc("13", "13", "C418", "#c9b037"),
    disc("cat", "Cat", "C418", "#3d9a4a"),
    disc("blocks", "Blocks", "C418", "#d97706"),
    disc("chirp", "Chirp", "C418", "#c0392b"),
    disc("far", "Far", "C418", "#7cb342"),
    disc("mall", "Mall", "C418", "#8e44ad"),
    disc("mellohi", "Mellohi", "C418", "#d48bb8"),
    disc("stal", "Stal", "C418", "#3a3a3a"),
    disc("strad", "Strad", "C418", "#ece6d8"),
    disc("ward", "Ward", "C418", "#2e7d32"),
    disc("11", "11", "C418", "#1a1a1a"),
    disc("wait", "Wait", "C418", "#3d6bb3"),
    disc("otherside", "Otherside", "Lena Raine", "#1abc9c"),
    disc("5", "5", "Samuel Åberg", "#c8c0b0"),
    disc("pigstep", "Pigstep", "Lena Raine", "#d4a017"),
    disc("relic", "Relic", "Aaron Cherof", "#b87333"),
    disc("creator", "Creator", "Lena Raine", "#e8d5a3"),
    disc("creator_music_box", "Creator (Music Box)", "Lena Raine", "#f0e6c8"),
    disc("precipice", "Precipice", "Aaron Cherof", "#c45c26"),
    disc("tears", "Tears", "Aaron Cherof", "#5dade2"),
    disc("lava_chicken", "Lava Chicken", "Hyper Potions", "#e74c3c"),
    disc("bounce", "Bounce", "Amos Roddy", "#e91e8c"),
];

const AUDIO_EXTS: [&str; 8] = [".mp3", ".ogg", ".wav", ".m4a", ".flac", ".aac", ".opus", ".webm"];
const ENCODE_REV: f64 = 2.0;
const DEFAULT_VOLUME: f64 = 100.0;
const MAX_VOLUME: f64 = 200.0;
const PACK_MAX_FORMAT: u32 = 200;
const FALLBACK_SONG_SECONDS: f64 = 3600.0;

const LANG_CODES: [&str; 27] = [
    "en_us", "en_gb", "en_ca", "en_au", "de_de", "es_es", "es_mx", "fr_fr", "fr_ca", "it_it", "ja_jp", "ko_kr", "pt_br", "pt_pt",
    "ru_ru", "zh_cn", "zh_tw", "nl_nl", "pl_pl", "sv_se", "tr_tr", "uk_ua", "cs_cz", "hu_hu", "fi_fi", "da_dk", "nb_no",
];

type Res<T> = Result<T, String>;

/// Where things live and which helper programs to try.
pub struct Paths {
    pub app_data: String,
    /// `os.homedir()`: a Fabric dev setup keeps a client jar under `.gradle`.
    pub home: String,
    /// The bundled ffmpeg (ffmpeg-static), tried first.
    pub bundled_ffmpeg: Option<String>,
    /// `process.resourcesPath` of the packaged app; empty outside it.
    pub resources_dir: String,
    /// `os.tmpdir()`, where yt-dlp downloads go before conversion.
    pub temp_dir: String,
}

impl Paths {
    fn xclient(&self) -> String {
        js::path_join(&self.app_data, ".xclient")
    }
    fn discs_root(&self) -> String {
        js::path_join(&self.xclient(), "discs")
    }
    fn tracks_dir(&self) -> String {
        js::path_join(&self.discs_root(), "tracks")
    }
    fn pack_dir(&self) -> String {
        js::path_join(&self.xclient(), &format!(r"resourcepacks\{PACK_FOLDER}"))
    }
    fn state_path(&self) -> String {
        js::path_join(&self.discs_root(), "discs.json")
    }
    fn tools_dir(&self) -> String {
        js::path_join(&self.xclient(), "tools")
    }
    fn track_file(&self, id: &str) -> String {
        js::path_join(&self.tracks_dir(), &format!("{id}.ogg"))
    }
    fn source_dir(&self) -> String {
        js::path_join(&self.discs_root(), "sources")
    }
    fn ears_file(&self, id: &str) -> String {
        js::path_join(&self.tracks_dir(), &format!("{id}.ears.ogg"))
    }
    fn datapack_dir(&self) -> String {
        js::path_join(&self.discs_root(), "datapack")
    }
}

/// One call's view: the paths and ffmpeg, looked up once (the Node code looks it up every
/// time, with the same answer).
struct Ctx<'a> {
    p: &'a Paths,
    ffmpeg: OnceLock<Option<String>>,
}

impl<'a> Ctx<'a> {
    fn new(p: &'a Paths) -> Self {
        Ctx { p, ffmpeg: OnceLock::new() }
    }
    fn ffmpeg(&self) -> Option<&str> {
        self.ffmpeg.get_or_init(|| find_ffmpeg(self.p)).as_deref()
    }
}

// ---------------------------------------------------------------------------------------
// Files

fn exists(p: &str) -> bool {
    !p.is_empty() && Path::new(p).exists()
}

/// `fs.statSync(p).size` (0 for a folder), `None` when missing.
fn size(p: &str) -> Option<u64> {
    std::fs::metadata(p).ok().map(|m| if m.is_dir() { 0 } else { m.len() })
}

fn mkdir_p(dir: &str) -> Res<()> {
    std::fs::create_dir_all(dir).map_err(|e| js::fs_error_message(&e, "mkdir", dir))
}

fn write(file: &str, data: impl AsRef<[u8]>) -> Res<()> {
    std::fs::write(file, data).map_err(|e| js::fs_error_message(&e, "open", file))
}

fn copy(from: &str, to: &str) -> Res<()> {
    std::fs::copy(from, to).map(|_| ()).map_err(|e| format!("{} -> '{to}'", js::fs_error_message(&e, "copyfile", from)))
}

/// Delete a file if it exists; errors (a folder in the way) are ignored.
fn rm_quiet(file: &str) {
    if exists(file) {
        let _ = std::fs::remove_file(file);
    }
}

/// `fs.rmSync(p, { recursive: true, force: true })` with errors ignored.
fn rm_rf(p: &str) {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => {
            let _ = std::fs::remove_dir_all(p);
        }
        Ok(_) => {
            let _ = std::fs::remove_file(p);
        }
        Err(_) => {}
    }
}

/// `fs.cpSync(src, dest, { recursive: true })`.
fn copy_dir(src: &str, dest: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(dest)?;
    for ent in std::fs::read_dir(src)? {
        let ent = ent?;
        let name = ent.file_name().to_string_lossy().into_owned();
        let (from, to) = (js::path_join(src, &name), js::path_join(dest, &name));
        if ent.file_type()?.is_dir() {
            copy_dir(&from, &to)?;
        } else {
            std::fs::copy(&from, &to)?;
        }
    }
    Ok(())
}

/// `fs.readdirSync(dir)`, empty on error.
fn read_dir_names(dir: &str) -> Option<Vec<String>> {
    let rd = std::fs::read_dir(dir).ok()?;
    Some(rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
}

fn data_url(file: &str, mime: &str) -> Res<String> {
    let buf = std::fs::read(file).map_err(|e| js::fs_error_message(&e, "read", file))?;
    Ok(format!("data:{mime};base64,{}", crate::cape_gallery::base64(&buf)))
}

/// `path.join(base, rel)` where `base` may be empty (`process.resourcesPath` outside the app).
fn join_maybe(base: &str, rel: &str) -> String {
    if base.is_empty() { js::normalize_path(rel) } else { js::path_join(base, rel) }
}

fn num(x: f64) -> Value {
    serde_json::Number::from_f64(x).map_or(Value::Null, Value::Number)
}

/// `v.key` where only an object has fields worth reading.
fn prop<'v>(v: Option<&'v Value>, key: &str) -> Option<&'v Value> {
    v.and_then(Value::as_object).and_then(|o| o.get(key))
}

/// `os.mkdtempSync(prefix)`: six random letters/digits appended.
fn mkdtemp(prefix: &str) -> Res<String> {
    const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
    for _ in 0..100 {
        let mut bytes = [0u8; 6];
        getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
        let suffix: String = bytes.iter().map(|b| CHARS[*b as usize % CHARS.len()] as char).collect();
        let dir = format!("{prefix}{suffix}");
        match std::fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(js::fs_error_message(&e, "mkdtemp", &format!("{prefix}XXXXXX"))),
        }
    }
    Err(format!("EEXIST: file already exists, mkdtemp '{prefix}XXXXXX'"))
}

// ---------------------------------------------------------------------------------------
// State (discs.json)

/// A map from discs.json (`replacements`, `playback`, `volume`) the way JS holds it. A hand-
/// edited file can have an array there, which JS also accepts (`typeof [] === 'object'`):
/// ids like "13" then index into it, and other keys live beside it until the save drops them.
#[derive(Clone)]
enum Bag {
    Obj(Map<String, Value>),
    Arr(Vec<Option<Value>>, Map<String, Value>),
}

/// An array index key ("0", "13"; not "013"), as JS reads it.
fn array_index(key: &str) -> Option<usize> {
    let canonical = !key.is_empty() && key.bytes().all(|b| b.is_ascii_digit()) && (key == "0" || !key.starts_with('0'));
    if !canonical {
        return None;
    }
    key.parse::<u64>().ok().filter(|n| *n < u64::from(u32::MAX)).map(|n| n as usize)
}

impl Bag {
    fn read(v: Option<&Value>) -> Bag {
        match v {
            Some(Value::Object(m)) => Bag::Obj(m.clone()),
            Some(Value::Array(a)) => Bag::Arr(a.iter().cloned().map(Some).collect(), Map::new()),
            _ => Bag::Obj(Map::new()),
        }
    }
    fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Bag::Obj(m) => m.get(key),
            Bag::Arr(items, extra) => match array_index(key) {
                Some(i) => items.get(i).and_then(Option::as_ref),
                None => extra.get(key),
            },
        }
    }
    fn truthy(&self, key: &str) -> bool {
        js::truthy(self.get(key))
    }
    fn set(&mut self, key: &str, v: Value) {
        match self {
            Bag::Obj(m) => {
                m.insert(key.to_string(), v);
            }
            Bag::Arr(items, extra) => match array_index(key) {
                Some(i) => {
                    if i >= items.len() {
                        items.resize(i + 1, None);
                    }
                    items[i] = Some(v);
                }
                None => {
                    extra.insert(key.to_string(), v);
                }
            },
        }
    }
    fn delete(&mut self, key: &str) {
        match self {
            Bag::Obj(m) => {
                m.shift_remove(key);
            }
            Bag::Arr(items, extra) => match array_index(key) {
                Some(i) => {
                    if let Some(slot) = items.get_mut(i) {
                        *slot = None;
                    }
                }
                None => {
                    extra.shift_remove(key);
                }
            },
        }
    }
    /// As JSON.stringify writes it: holes become null, an array's other keys are dropped.
    fn to_value(&self) -> Value {
        match self {
            Bag::Obj(m) => Value::Object(m.clone()),
            Bag::Arr(items, _) => Value::Array(items.iter().map(|x| x.clone().unwrap_or(Value::Null)).collect()),
        }
    }
}

struct State {
    replacements: Bag,
    playback: Bag,
    volume: Bag,
    encode_rev: f64,
}

fn default_state() -> State {
    State { replacements: Bag::Obj(Map::new()), playback: Bag::Obj(Map::new()), volume: Bag::Obj(Map::new()), encode_rev: 0.0 }
}

fn load_state(p: &Paths) -> State {
    let Ok(bytes) = std::fs::read(p.state_path()) else { return default_state() };
    let Ok(raw) = serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes)) else { return default_state() };
    let field = |k: &str| raw.as_object().and_then(|o| o.get(k));
    let rev = js::to_number(field("encodeRev"));
    State {
        replacements: Bag::read(field("replacements")),
        playback: Bag::read(field("playback")),
        volume: Bag::read(field("volume")),
        encode_rev: if rev.is_nan() || rev == 0.0 { 0.0 } else { rev },
    }
}

fn save_state(p: &Paths, s: &State) -> Res<()> {
    mkdir_p(&p.discs_root())?;
    let v = json!({
        "replacements": s.replacements.to_value(),
        "playback": s.playback.to_value(),
        "volume": s.volume.to_value(),
        "encodeRev": num(s.encode_rev),
    });
    write(&p.state_path(), js::stringify(&v, 2))
}

fn playback_of(s: &State, id: &str) -> &'static str {
    if s.playback.get(id).and_then(Value::as_str) == Some("ears") { "ears" } else { "jukebox" }
}

fn volume_of(s: &State, id: &str) -> f64 {
    let n = js::to_number(s.volume.get(id));
    if !n.is_finite() {
        return DEFAULT_VOLUME;
    }
    js::min(MAX_VOLUME, js::max(0.0, js::round(n)))
}

fn disc_spec(id: Option<&Value>) -> Option<&'static Disc> {
    let id = id?.as_str()?;
    DISCS.iter().find(|d| d.id == id)
}

/// A saved source file for the disc (`<id>` or `<id>.<ext>`), kept to re-encode from.
fn find_source(p: &Paths, id: &str) -> Option<String> {
    let dir = p.source_dir();
    if !exists(&dir) {
        return None;
    }
    let names = read_dir_names(&dir)?;
    let found = names.into_iter().find(|n| n == id || n.starts_with(&format!("{id}.")))?;
    let file = js::path_join(&dir, &found);
    exists(&file).then_some(file)
}

fn save_source(p: &Paths, id: &str, src: &str) -> Res<String> {
    let dir = p.source_dir();
    mkdir_p(&dir)?;
    for name in read_dir_names(&dir).unwrap_or_default() {
        if name == id || name.starts_with(&format!("{id}.")) {
            rm_quiet(&js::path_join(&dir, &name));
        }
    }
    let ext = match js::extname(src) {
        "" => ".bin",
        e => e,
    };
    let dest = js::path_join(&dir, &format!("{id}{ext}"));
    copy(src, &dest)?;
    Ok(dest)
}

fn clear_source(p: &Paths, id: &str) {
    let dir = p.source_dir();
    if !exists(&dir) {
        return;
    }
    for name in read_dir_names(&dir).unwrap_or_default() {
        if name == id || name.starts_with(&format!("{id}.")) {
            rm_quiet(&js::path_join(&dir, &name));
        }
    }
}

// ---------------------------------------------------------------------------------------
// Names

/// A title for the game: extension and characters Windows forbids removed, spaces collapsed,
/// at most 80 characters.
pub fn clean_display_name(raw: &str) -> String {
    static EXT: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.[a-z0-9]{2,5}$", true));
    static BAD: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r#"[<>:"/\\|?*\u0000-\u001f]+"#, false));
    let s = EXT.replace(raw, "");
    let s = BAD.replace_all(&s, " ");
    let s = js::collapse_ws(&s, " ");
    let s = js::trim(&s);
    if js::utf16_len(s) > 80 {
        return format!("{}...", js::trim(js::utf16_prefix(s, 77)));
    }
    s.to_string()
}

fn file_display_name(file_path: &str) -> String {
    let name = clean_display_name(js::win32_basename(file_path));
    if name.is_empty() { "Custom".into() } else { name }
}

// ---------------------------------------------------------------------------------------
// ffmpeg

fn find_ffmpeg(p: &Paths) -> Option<String> {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let mut candidates: Vec<String> = p.bundled_ffmpeg.iter().filter(|b| exists(b)).cloned().collect();
    candidates.extend([
        join_maybe(&p.resources_dir, "ffmpeg.exe"),
        join_maybe(&p.resources_dir, "ffmpeg"),
        r"C:\ffmpeg\bin\ffmpeg.exe".to_string(),
        join_maybe(&local, r"Microsoft\WinGet\Links\ffmpeg.exe"),
        r"C:\ProgramData\chocolatey\bin\ffmpeg.exe".to_string(),
        "ffmpeg".to_string(),
        "ffmpeg.exe".to_string(),
    ]);
    candidates.into_iter().find(|cmd| {
        if (cmd.contains('\\') || cmd.contains('/')) && !exists(cmd) {
            return false;
        }
        proc::runs(cmd, "-version", Duration::from_millis(4000))
    })
}

fn clock_to_seconds(h: &str, m: &str, s: &str) -> Option<f64> {
    let sec = js::string_to_number(h) * 3600.0 + js::string_to_number(m) * 60.0 + js::string_to_number(s);
    (sec.is_finite() && sec > 0.25).then_some(sec)
}

/// The length ffmpeg reports: the `Duration:` header, else the last `time=` progress stamp.
pub fn parse_ffmpeg_duration(text: &str) -> Option<f64> {
    static HEADER: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"Duration:\s*(\d+):(\d+):(\d+(?:\.\d+)?)", false));
    static TIME: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\btime=\s*(\d+):(\d+):(\d+(?:\.\d+)?)", false));
    for c in HEADER.captures_iter(text) {
        if let Some(sec) = clock_to_seconds(&c[1], &c[2], &c[3]) {
            return Some(sec);
        }
    }
    let last = TIME.captures_iter(text).last()?;
    clock_to_seconds(&last[1], &last[2], &last[3])
}

/// A guess from the file size (~80 kbps) when ffmpeg can't tell.
fn estimate_duration(src: &str) -> Option<f64> {
    let size = size(src)?;
    if size < 64 {
        return None;
    }
    let sec = size as f64 * 8.0 / 80000.0;
    (sec.is_finite() && sec > 1.0).then_some(sec)
}

fn ffmpeg_text(o: &proc::Output) -> String {
    format!("{}\n{}", o.stderr, o.stdout)
}

fn probe_duration(ctx: &Ctx, src: Option<&str>) -> Option<f64> {
    let ffmpeg = ctx.ffmpeg();
    let src = src.filter(|s| exists(s))?;
    if let Some(f) = ffmpeg {
        let info = proc::run(f, &["-i".into(), src.into()], Duration::from_secs(20));
        if let Some(sec) = parse_ffmpeg_duration(&ffmpeg_text(&info)) {
            return Some(sec);
        }
        let args: Vec<String> = ["-i", src, "-vn", "-f", "null", "NUL"].iter().map(|s| s.to_string()).collect();
        let decoded = proc::run(f, &args, Duration::from_secs(180));
        if let Some(sec) = parse_ffmpeg_duration(&ffmpeg_text(&decoded)) {
            return Some(sec);
        }
    }
    estimate_duration(src)
}

fn song_duration_of(ctx: &Ctx, s: &State, id: &str, file: &str) -> f64 {
    let stored = js::to_number(prop(s.replacements.get(id), "duration"));
    if stored.is_finite() && stored > 1.0 {
        return stored;
    }
    probe_duration(ctx, Some(file)).or_else(|| probe_duration(ctx, find_source(ctx.p, id).as_deref())).unwrap_or(FALLBACK_SONG_SECONDS)
}

fn probe_channels(ctx: &Ctx, src: &str) -> Option<u8> {
    static MONO: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\bmono\b", true));
    static STEREO: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\bstereo\b", true));
    static TWO: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\b2\s*channels?\b", true));
    let f = ctx.ffmpeg()?;
    if !exists(src) {
        return None;
    }
    let text = ffmpeg_text(&proc::run(f, &["-i".into(), src.into()], Duration::from_secs(20)));
    if MONO.is_match(&text) {
        Some(1)
    } else if STEREO.is_match(&text) || TWO.is_match(&text) {
        Some(2)
    } else {
        None
    }
}

fn channels_for(playback: &str) -> u8 {
    if playback == "ears" { 2 } else { 1 }
}

fn audio_filter(playback: &str) -> String {
    let limit = "alimiter=limit=0.89:attack=5:release=50:level=0";
    if playback == "ears" {
        format!("aformat=sample_fmts=fltp,{limit}")
    } else {
        format!("aformat=sample_fmts=fltp:channel_layouts=stereo,pan=mono|c0=0.5*FL+0.5*FR,{limit}")
    }
}

/// Encode `src` to a 48 kHz Vorbis file at `dest` (through a temp file). `Ok(duration)`, or
/// `Err(message)` for the user.
fn convert_to_ogg(ctx: &Ctx, src: &str, dest: &str, playback: &str) -> Result<Option<f64>, String> {
    let Some(ffmpeg) = ctx.ffmpeg() else { return Err("Could not convert that sound because ffmpeg is missing.".into()) };
    mkdir_p(&js::dirname(dest))?;
    let tmp = format!("{dest}.converting.ogg");
    rm_quiet(&tmp);
    let args: Vec<String> = ["-y", "-i", src, "-vn", "-filter:a", &audio_filter(playback), "-ar", "48000", "-c:a", "libvorbis", "-q:a", "8", &tmp]
        .iter()
        .map(|s| s.to_string())
        .collect();
    let result = proc::run(ffmpeg, &args, Duration::from_secs(180));
    if !result.ok || !exists(&tmp) || size(&tmp).unwrap_or(0) < 64 {
        rm_quiet(&tmp);
        return Err("Could not convert that audio to OGG.".into());
    }
    rm_quiet(dest);
    js::node_rename(&tmp, dest).map_err(|e| format!("{} -> '{dest}'", js::fs_error_message(&e, "rename", &tmp)))?;
    Ok(parse_ffmpeg_duration(&result.stderr).or_else(|| probe_duration(ctx, Some(dest))).or_else(|| probe_duration(ctx, Some(src))))
}

// ---------------------------------------------------------------------------------------
// The resource pack and datapack

struct Item {
    id: &'static str,
    file: Option<String>,
    playback: &'static str,
    volume: f64,
    custom: bool,
    duration: f64,
    display_name: Option<String>,
}

fn write_pack_mcmeta(dir: &str) -> Res<()> {
    let meta = json!({ "pack": {
        "pack_format": 64, "min_format": 15, "max_format": PACK_MAX_FORMAT,
        "supported_formats": { "min_inclusive": 15, "max_inclusive": PACK_MAX_FORMAT },
        "description": "X Client custom music discs",
    }});
    write(&js::path_join(dir, "pack.mcmeta"), js::stringify(&meta, 2))
}

fn write_sounds_json(assets: &str, items: &[Item]) -> Res<()> {
    let dir = js::path_join(assets, "minecraft");
    mkdir_p(&dir)?;
    let file = js::path_join(&dir, "sounds.json");
    if items.is_empty() {
        rm_quiet(&file);
        return Ok(());
    }
    let mut out = Map::new();
    for item in items {
        let mut sound = json!({ "name": format!("records/{}", item.id), "stream": true, "volume": num(item.volume) });
        if item.playback != "ears" {
            sound["attenuation_distance"] = json!(64);
        }
        out.insert(format!("music_disc.{}", item.id), json!({ "replace": true, "sounds": [sound] }));
    }
    write(&file, js::stringify(&Value::Object(out), 2))
}

fn write_lang_files(assets: &str, items: &[Item]) -> Res<()> {
    let dir = js::path_join(assets, r"minecraft\lang");
    let named: Vec<&Item> = items.iter().filter(|i| i.display_name.is_some()).collect();
    if named.is_empty() {
        if exists(&dir) {
            rm_rf(&dir);
        }
        return Ok(());
    }
    mkdir_p(&dir)?;
    let mut out = Map::new();
    for item in named {
        let name = json!(item.display_name.as_deref().unwrap_or_default());
        out.insert(format!("item.minecraft.music_disc_{}", item.id), name.clone());
        out.insert(format!("item.minecraft.music_disc_{}.desc", item.id), name.clone());
        out.insert(format!("jukebox_song.minecraft.{}", item.id), name);
    }
    let text = js::stringify(&Value::Object(out), 2);
    for code in LANG_CODES {
        write(&js::path_join(&dir, &format!("{code}.json")), &text)?;
    }
    Ok(())
}

/// The client jar, read like adm-zip: an entry is found by its exact name (the last one when
/// repeated) and only decompressed when read, so one bad entry doesn't spoil the others.
struct Jar {
    zip: zip::ZipArchive<std::fs::File>,
    names: HashMap<String, usize>,
}

impl Jar {
    fn open(path: &str) -> Option<Jar> {
        let mut zip = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
        // Names as stored, read as UTF-8 (as modpacks::Archive and adm-zip do).
        let names = (0..zip.len()).filter_map(|i| zip.by_index_raw(i).ok().map(|f| (String::from_utf8_lossy(f.name_raw()).into_owned(), i))).collect();
        Some(Jar { zip, names })
    }
    /// `None`: no such entry. `Some(Err)`: reading it failed (adm-zip throws).
    fn read(&mut self, name: &str) -> Option<Result<Vec<u8>, ()>> {
        use std::io::Read;
        let i = *self.names.get(name)?;
        let mut data = Vec::new();
        Some(self.zip.by_index(i).map_err(|_| ()).and_then(|mut f| f.read_to_end(&mut data).map(|_| data).map_err(|_| ())))
    }
}

/// Where the vanilla game jar is: the 26.2 install, a Fabric dev jar, or any jar in versions/.
fn find_client_jar(p: &Paths) -> Option<String> {
    let preferred = [js::path_join(&p.xclient(), r"versions\26.2\26.2.jar"), js::path_join(&p.home, r".gradle\caches\fabric-loom\26.2\minecraft-client.jar")];
    if let Some(f) = preferred.into_iter().find(|f| exists(f)) {
        return Some(f);
    }
    fn walk(dir: &str, depth: i32, found: &mut Vec<String>) {
        if depth < 0 || found.len() > 40 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for ent in rd.flatten() {
            let name = ent.file_name().to_string_lossy().into_owned();
            let next = js::path_join(dir, &name);
            let Ok(ft) = ent.file_type() else { continue };
            if ft.is_dir() {
                walk(&next, depth - 1, found);
            } else if ft.is_file() && name.to_lowercase().ends_with(".jar") {
                found.push(next);
            }
        }
    }
    let mut found = Vec::new();
    walk(&js::path_join(&p.xclient(), "versions"), 3, &mut found);
    let score = |s: &String| if s.contains("26.2") { 2.0 } else if s.contains("minecraft") { 1.0 } else { 0.0 };
    js::v8_sort(&mut found, |a, b| score(b) - score(a));
    found.into_iter().next()
}

/// Each vanilla disc's `comparator_output` from the jar's jukebox_song files. A file that
/// won't parse stops the reading (the rest keep the default), as the Node loop does.
fn jukebox_comparators(p: &Paths) -> HashMap<&'static str, f64> {
    let mut out = HashMap::new();
    let Some(mut jar) = find_client_jar(p).and_then(|f| Jar::open(&f)) else { return out };
    for spec in &DISCS {
        let Some(data) = jar.read(&format!("data/minecraft/jukebox_song/{}.json", spec.id)) else { continue };
        let Ok(data) = data else { break };
        let Ok(parsed) = serde_json::from_str::<Value>(&String::from_utf8_lossy(&data)) else { break };
        if parsed.is_null() {
            break;
        }
        let c = js::to_number(prop(Some(&parsed), "comparator_output"));
        out.insert(spec.id, if c.is_nan() || c == 0.0 { 1.0 } else { c });
    }
    out
}

fn write_datapack(p: &Paths, items: &[Item]) -> Res<Option<String>> {
    let dir = p.datapack_dir();
    if exists(&dir) {
        rm_rf(&dir);
    }
    let custom: Vec<&Item> = items.iter().filter(|i| i.custom && i.file.is_some()).collect();
    if custom.is_empty() {
        return Ok(None);
    }
    let song_dir = js::path_join(&dir, r"data\minecraft\jukebox_song");
    mkdir_p(&song_dir)?;
    let meta = json!({ "pack": {
        "pack_format": 48, "min_format": 15, "max_format": PACK_MAX_FORMAT,
        "supported_formats": { "min_inclusive": 15, "max_inclusive": PACK_MAX_FORMAT },
        "description": "X Client custom disc names and lengths",
    }});
    write(&js::path_join(&dir, "pack.mcmeta"), js::stringify(&meta, 2))?;
    let comparators = jukebox_comparators(p);
    for item in custom {
        let d = if item.duration.is_nan() || item.duration == 0.0 { FALLBACK_SONG_SECONDS } else { item.duration };
        let duration = js::max(1.0, d);
        let description = match &item.display_name {
            Some(name) => json!({ "text": name }),
            None => json!({ "translate": format!("jukebox_song.minecraft.{}", item.id) }),
        };
        let song = json!({
            "comparator_output": num(comparators.get(item.id).copied().unwrap_or(1.0)),
            "description": description,
            "length_in_seconds": num(js::round((duration + 0.6) * 10.0) / 10.0),
            "sound_event": format!("minecraft:music_disc.{}", item.id),
        });
        write(&js::path_join(&song_dir, &format!("{}.json", item.id)), js::stringify(&song, 2))?;
    }
    Ok(Some(dir))
}

/// Put the datapack into every world (or take it out when `src` is `None`).
fn install_world_datapacks(p: &Paths, src: Option<&str>) {
    let saves = js::path_join(&p.xclient(), "saves");
    let worlds: Vec<String> = match std::fs::read_dir(&saves) {
        Ok(rd) => rd.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).map(|e| e.file_name().to_string_lossy().into_owned()).collect(),
        Err(_) => Vec::new(),
    };
    for world in worlds {
        let dest = js::path_join(&saves, &format!(r"{world}\datapacks\{PACK_FOLDER}"));
        if exists(&dest) {
            rm_rf(&dest);
        }
        let Some(src) = src else { continue };
        if std::fs::create_dir_all(js::dirname(&dest)).is_ok() {
            let _ = copy_dir(src, &dest);
        }
    }
}

fn touch_reload_flag(p: &Paths) {
    let body = js::stringify(&json!({ "updatedAt": clock::now_ms(), "reason": "discs" }), 0);
    let _ = std::fs::write(js::path_join(&p.xclient(), "totem-reload.json"), body);
}

fn enable_pack_in_options(game_dir: &str, enable: bool) {
    resource_packs::enable_pack_in_options(game_dir, PACK_ENTRY, enable);
}

struct Active {
    id: &'static str,
    name: Value,
    source: &'static str,
}

fn active_replacements(p: &Paths, s: &State) -> Vec<Active> {
    let mut out = Vec::new();
    for spec in &DISCS {
        let entry = s.replacements.get(spec.id);
        if !js::truthy(entry) {
            continue;
        }
        let file = p.track_file(spec.id);
        if !exists(&file) || size(&file).unwrap_or(0) < 64 {
            continue;
        }
        let name = prop(entry, "name").filter(|n| js::truthy(Some(n))).cloned().unwrap_or(json!("Custom"));
        let source = if prop(entry, "source").and_then(Value::as_str) == Some("youtube") { "youtube" } else { "file" };
        out.push(Active { id: spec.id, name, source });
    }
    out
}

fn pack_items(ctx: &Ctx, s: &State) -> Vec<Item> {
    let p = ctx.p;
    let mut items = Vec::new();
    for spec in &DISCS {
        let playback = playback_of(s, spec.id);
        let volume = volume_of(s, spec.id) / 100.0;
        let custom = p.track_file(spec.id);
        if s.replacements.truthy(spec.id) && exists(&custom) && size(&custom).unwrap_or(0) >= 64 {
            let label = clean_display_name(&js::or_empty(prop(s.replacements.get(spec.id), "name")));
            let duration = song_duration_of(ctx, s, spec.id, &custom);
            let display_name = (!label.is_empty() && label != "YouTube" && label != "Custom").then_some(label);
            items.push(Item { id: spec.id, file: Some(custom), playback, volume, custom: true, duration, display_name });
            continue;
        }
        if playback == "ears" {
            let ears = p.ears_file(spec.id);
            if exists(&ears) && size(&ears).unwrap_or(0) >= 64 {
                items.push(Item { id: spec.id, file: Some(ears), playback: "ears", volume, custom: false, duration: f64::NAN, display_name: None });
                continue;
            }
        }
        if volume_of(s, spec.id) != DEFAULT_VOLUME {
            items.push(Item { id: spec.id, file: None, playback, volume, custom: false, duration: f64::NAN, display_name: None });
        }
    }
    items
}

/// Store probed song lengths so later builds don't probe again.
fn persist_song_durations(p: &Paths, items: &[Item]) -> Res<()> {
    let mut s = load_state(p);
    let mut changed = false;
    for item in items {
        if !item.custom || !(item.duration > 1.0) {
            continue;
        }
        let Some(entry) = s.replacements.get(item.id).cloned() else { continue };
        if !js::truthy(Some(&entry)) {
            continue;
        }
        if js::to_number(prop(Some(&entry), "duration")) != item.duration {
            let mut next = js::spread(Some(&entry));
            next.insert("duration".into(), num(item.duration));
            s.replacements.set(item.id, Value::Object(next));
            changed = true;
        }
    }
    if changed {
        save_state(p, &s)?;
    }
    Ok(())
}

/// Rebuild the resource pack (and the worlds' datapacks) from the saved state.
fn rebuild_pack(ctx: &Ctx) -> Res<(bool, usize)> {
    let p = ctx.p;
    let s = load_state(p);
    let items = pack_items(ctx, &s);
    let dir = p.pack_dir();
    if items.is_empty() {
        if exists(&dir) {
            rm_rf(&dir);
        }
        write_datapack(p, &[])?;
        install_world_datapacks(p, None);
        touch_reload_flag(p);
        return Ok((false, 0));
    }
    let records = js::path_join(&dir, r"assets\minecraft\sounds\records");
    mkdir_p(&records)?;
    write_pack_mcmeta(&dir)?;
    let keep: Vec<String> = items.iter().filter(|i| i.file.is_some()).map(|i| format!("{}.ogg", i.id)).collect();
    for name in read_dir_names(&records).unwrap_or_default() {
        if !keep.contains(&name) {
            rm_quiet(&js::path_join(&records, &name));
        }
    }
    for item in &items {
        if let Some(file) = &item.file {
            copy(file, &js::path_join(&records, &format!("{}.ogg", item.id)))?;
        }
    }
    let assets = js::path_join(&dir, "assets");
    write_sounds_json(&assets, &items)?;
    write_lang_files(&assets, &items)?;
    persist_song_durations(p, &items)?;
    let datapack = write_datapack(p, &items)?;
    install_world_datapacks(p, datapack.as_deref());
    touch_reload_flag(p);
    Ok((true, items.len()))
}

// ---------------------------------------------------------------------------------------
// Vanilla files

/// The vanilla disc's .ogg in the launcher's asset store (26.2's index first).
fn find_vanilla_record(p: &Paths, id: &str) -> Option<String> {
    let assets = js::path_join(&p.xclient(), "assets");
    let indexes = js::path_join(&assets, "indexes");
    let key = format!("minecraft/sounds/records/{id}.ogg");
    if !exists(&indexes) {
        return None;
    }
    let mut names: Vec<String> = read_dir_names(&indexes)?.into_iter().filter(|n| n.to_lowercase().ends_with(".json")).collect();
    // Not a consistent ordering (two 26.2 indexes each sort first), so it is run as V8 runs it.
    js::v8_sort(&mut names, |a, b| if a.contains("26.2") { -1.0 } else if b.contains("26.2") { 1.0 } else { 0.0 });
    for name in names {
        let Ok(bytes) = std::fs::read(js::path_join(&indexes, &name)) else { continue };
        let Ok(idx) = serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes)) else { continue };
        let obj = prop(prop(Some(&idx), "objects"), &key);
        let hash = prop(obj, "hash");
        if !js::truthy(hash) {
            continue;
        }
        // path.join throws on a hash that isn't a string; the loop moves on.
        let Some(hash) = hash.and_then(Value::as_str) else { continue };
        let file = js::path_join(&assets, &format!(r"objects\{}\{hash}", js::utf16_prefix(hash, 2)));
        if exists(&file) && size(&file).unwrap_or(0) > 64 {
            return Some(file);
        }
    }
    None
}

fn disc_icons(p: &Paths) -> HashMap<&'static str, String> {
    let mut out = HashMap::new();
    let Some(mut jar) = find_client_jar(p).and_then(|f| Jar::open(&f)) else { return out };
    for spec in &DISCS {
        let Some(data) = jar.read(&format!("assets/minecraft/textures/item/music_disc_{}.png", spec.id)) else { continue };
        let Ok(buf) = data else { break };
        if buf.len() > 32 {
            out.insert(spec.id, format!("data:image/png;base64,{}", crate::cape_gallery::base64(&buf)));
        }
    }
    out
}

fn public_state(p: &Paths) -> Value {
    let s = load_state(p);
    let active = active_replacements(p, &s);
    let icons = disc_icons(p);
    let discs: Vec<Value> = DISCS
        .iter()
        .map(|spec| {
            let custom = active.iter().find(|a| a.id == spec.id);
            json!({
                "id": spec.id,
                "name": spec.name,
                "artist": spec.artist,
                "color": spec.color,
                "icon": icons.get(spec.id),
                "custom": custom.is_some(),
                "sourceName": custom.map_or(Value::Null, |c| c.name.clone()),
                "source": custom.map(|c| c.source),
                "playback": playback_of(&s, spec.id),
                "volume": num(volume_of(&s, spec.id)),
            })
        })
        .collect();
    json!({ "ok": true, "discs": discs, "customCount": active.len(), "packFolder": PACK_FOLDER })
}

fn with_message(mut v: Value, message: String) -> Value {
    v["message"] = json!(message);
    v
}

fn fail(message: impl Into<String>) -> Value {
    json!({ "ok": false, "message": message.into() })
}

// ---------------------------------------------------------------------------------------
// YouTube (yt-dlp)

pub fn is_youtube_url(raw: &str) -> bool {
    static WWW: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^www\.", true));
    let Ok(u) = reqwest::Url::parse(js::trim(raw)) else { return false };
    let host = WWW.replace(u.host_str().unwrap_or(""), "").to_lowercase();
    matches!(host.as_str(), "youtube.com" | "youtu.be" | "m.youtube.com" | "music.youtube.com" | "youtube-nocookie.com")
}

fn find_yt_dlp(p: &Paths) -> Option<String> {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let candidates = [
        js::path_join(&p.tools_dir(), "yt-dlp.exe"),
        join_maybe(&local, r"Microsoft\WinGet\Links\yt-dlp.exe"),
        r"C:\ProgramData\chocolatey\bin\yt-dlp.exe".to_string(),
        "yt-dlp.exe".to_string(),
        "yt-dlp".to_string(),
    ];
    candidates.into_iter().find(|cmd| {
        if (cmd.contains('\\') || cmd.contains('/')) && !exists(cmd) {
            return false;
        }
        proc::runs(cmd, "--version", Duration::from_millis(6000))
    })
}

/// The parity harness sends fixed hosts to a local fake server.
fn via(url: &str) -> String {
    match std::env::var("XCLIENT_HOST_PROXY") {
        Ok(p) if !p.is_empty() => url.strip_prefix("https://").map_or_else(|| url.to_string(), |rest| format!("{p}/{rest}")),
        _ => url.to_string(),
    }
}

async fn download_yt_dlp(p: &Paths) -> Res<String> {
    let dest = js::path_join(&p.tools_dir(), "yt-dlp.exe");
    let url = via("https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe");
    let (status, buf) = http::get_bytes_following(&url, &[("User-Agent".into(), "X-Client/1.0".into())]).await?;
    if !(200..300).contains(&status) {
        return Err(format!("Could not download yt-dlp ({status})."));
    }
    if buf.len() < 10000 {
        return Err("yt-dlp download was empty.".into());
    }
    mkdir_p(&js::dirname(&dest))?;
    write(&dest, buf)?;
    Ok(dest)
}

/// yt-dlp if it is installed, else downloaded into tools/ (`None` if that fails too).
async fn ensure_yt_dlp(p: &Paths) -> Option<String> {
    if let Some(found) = find_yt_dlp(p) {
        return Some(found);
    }
    let dest = download_yt_dlp(p).await.ok()?;
    Some(find_yt_dlp(p).unwrap_or(dest))
}

pub fn youtube_fail_message(stderr: &str) -> &'static str {
    static PRIVATE: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"private video|login required|sign in", true));
    static GONE: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"video unavailable|removed|not available", true));
    static AGE: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"age.?restrict", true));
    if PRIVATE.is_match(stderr) {
        "That YouTube video is private or needs a sign-in."
    } else if GONE.is_match(stderr) {
        "That YouTube video is unavailable."
    } else if AGE.is_match(stderr) {
        "That YouTube video is age-restricted."
    } else {
        "Could not download that YouTube audio. Check the link and try again."
    }
}

fn run_yt(yt: &str, args: &[String], timeout: Duration) -> proc::Output {
    let mut out = proc::run(yt, args, timeout);
    if let Some(e) = out.spawn_error.take() {
        out.stderr = e;
    } else if out.timed_out {
        out.stderr = format!("{}\nTimed out", out.stderr).trim().to_string();
    }
    out
}

struct Downloaded {
    file: String,
    tmp: String,
    title: String,
}

async fn download_youtube_audio(ctx: &Ctx<'_>, url: &str) -> Res<Result<Downloaded, &'static str>> {
    let Some(yt) = ensure_yt_dlp(ctx.p).await else {
        return Ok(Err("Need yt-dlp to pull YouTube audio. X Client could not download it automatically."));
    };
    let tmp = mkdtemp(&js::path_join(&ctx.p.temp_dir, "xclient-disc-"))?;
    let out = js::path_join(&tmp, "audio.%(ext)s");
    let title_file = js::path_join(&tmp, "title.txt");
    let mut args: Vec<String> = ["--no-playlist", "--no-warnings", "--no-progress", "--restrict-filenames", "-f", "bestaudio/best", "--print-to-file", "%(title)s", &title_file, "-o", &out, url]
        .iter()
        .map(|s| s.to_string())
        .collect();
    if let Some(f) = ctx.ffmpeg() {
        let at = args.len() - 1;
        args.splice(at..at, ["--ffmpeg-location".to_string(), f.to_string()]);
    }
    let result = run_yt(&yt, &args, Duration::from_secs(240));
    let file = read_dir_names(&tmp).and_then(|names| {
        names
            .into_iter()
            .map(|n| js::path_join(&tmp, &n))
            .find(|f| js::win32_basename(f) != "title.txt" && std::fs::metadata(f).is_ok_and(|m| m.is_file() && m.len() > 64))
    });
    let Some(file) = file.filter(|_| result.ok) else {
        rm_rf(&tmp);
        return Ok(Err(youtube_fail_message(&result.stderr)));
    };
    let title = if exists(&title_file) { std::fs::read(&title_file).map(|b| clean_display_name(&String::from_utf8_lossy(&b))).unwrap_or_default() } else { String::new() };
    Ok(Ok(Downloaded { file, tmp, title: if title.is_empty() { "YouTube".into() } else { title } }))
}

fn set_replacement(p: &Paths, id: &str, name: &str, source: &str, url: Value, duration: Option<f64>) -> Res<()> {
    let mut s = load_state(p);
    let d = duration.unwrap_or(f64::NAN);
    s.replacements.set(
        id,
        json!({
            "name": if name.is_empty() { "Custom" } else { name },
            "source": source,
            "url": if js::truthy(Some(&url)) { url } else { Value::Null },
            "encodeRev": ENCODE_REV as u32,
            "duration": if d.is_finite() && d > 1.0 { num(d) } else { Value::Null },
        }),
    );
    save_state(p, &s)
}

/// Keep a copy of the source and encode the disc's track from it.
fn encode_custom(ctx: &Ctx, id: &str, src: &str, playback: &str) -> Res<Result<Option<f64>, String>> {
    mkdir_p(&ctx.p.tracks_dir())?;
    let _ = save_source(ctx.p, id, src);
    let from = find_source(ctx.p, id).unwrap_or_else(|| src.to_string());
    Ok(convert_to_ogg(ctx, &from, &ctx.p.track_file(id), playback))
}

async fn fetch_youtube_title(ctx: &Ctx<'_>, url: &Value) -> Res<String> {
    let yt = match find_yt_dlp(ctx.p) {
        Some(y) => Some(y),
        None => ensure_yt_dlp(ctx.p).await,
    };
    let Some(yt) = yt else { return Ok(String::new()) };
    let tmp = mkdtemp(&js::path_join(&ctx.p.temp_dir, "xclient-disc-title-"))?;
    let title_file = js::path_join(&tmp, "title.txt");
    let args: Vec<String> = ["--skip-download", "--no-playlist", "--no-warnings", "--no-progress", "--print-to-file", "%(title)s", &title_file, &js::to_string(url)]
        .iter()
        .map(|s| s.to_string())
        .collect();
    run_yt(&yt, &args, Duration::from_secs(60));
    let title = if exists(&title_file) { std::fs::read(&title_file).map(|b| clean_display_name(&String::from_utf8_lossy(&b))).unwrap_or_default() } else { String::new() };
    rm_rf(&tmp);
    Ok(title)
}

/// Bring saved tracks up to date: re-encode after an encoder change or a playback switch,
/// fill in YouTube titles and missing lengths.
async fn migrate_playback_files(ctx: &Ctx<'_>) -> Res<()> {
    let p = ctx.p;
    let mut s = load_state(p);
    let stale = s.encode_rev != ENCODE_REV;
    let mut changed = stale;
    for spec in &DISCS {
        let playback = playback_of(&s, spec.id);
        let entry = s.replacements.get(spec.id).cloned();
        let custom = js::truthy(entry.as_ref()).then(|| p.track_file(spec.id));
        let name = prop(entry.as_ref(), "name");
        let named_youtube = name.and_then(Value::as_str) == Some("YouTube") || !js::truthy(name);
        if js::truthy(entry.as_ref()) && named_youtube && prop(entry.as_ref(), "source").and_then(Value::as_str) == Some("youtube") && js::truthy(prop(entry.as_ref(), "url")) {
            let title = fetch_youtube_title(ctx, prop(entry.as_ref(), "url").unwrap()).await?;
            if !title.is_empty() {
                let mut next = js::spread(entry.as_ref());
                next.insert("name".into(), json!(title));
                s.replacements.set(spec.id, Value::Object(next));
                changed = true;
            }
        }
        match custom {
            Some(custom) if exists(&custom) => {
                let want = channels_for(playback);
                let have = probe_channels(ctx, &custom);
                // `entry.encodeRev !== 2`: only the number 2 counts (not "2").
                let rev = prop(s.replacements.get(spec.id), "encodeRev").and_then(Value::as_f64);
                let needs_quality = stale || rev != Some(ENCODE_REV);
                if needs_quality || have.is_some_and(|h| h != want) {
                    let src = find_source(p, spec.id).unwrap_or_else(|| custom.clone());
                    if let Ok(duration) = convert_to_ogg(ctx, &src, &custom, playback) {
                        let current = s.replacements.get(spec.id).cloned();
                        let mut next = js::spread(current.as_ref());
                        next.insert("encodeRev".into(), json!(2));
                        let old = prop(current.as_ref(), "duration").filter(|d| js::truthy(Some(d))).cloned();
                        next.insert("duration".into(), duration.filter(|d| *d != 0.0).map(num).or(old).unwrap_or(Value::Null));
                        s.replacements.set(spec.id, Value::Object(next));
                        changed = true;
                    }
                } else {
                    let dur = js::to_number(prop(s.replacements.get(spec.id), "duration"));
                    if !(dur.is_finite() && dur > 1.0) {
                        let probed = probe_duration(ctx, Some(&custom)).or_else(|| probe_duration(ctx, find_source(p, spec.id).as_deref()));
                        if let Some(probed) = probed {
                            let mut next = js::spread(s.replacements.get(spec.id));
                            next.insert("duration".into(), num(probed));
                            s.replacements.set(spec.id, Value::Object(next));
                            changed = true;
                        }
                    }
                }
            }
            _ if stale && playback == "ears" => {
                let ears = p.ears_file(spec.id);
                if let Some(vanilla) = find_vanilla_record(p, spec.id).filter(|_| exists(&ears)) {
                    let _ = convert_to_ogg(ctx, &vanilla, &ears, "ears");
                    changed = true;
                }
            }
            _ => {}
        }
    }
    if changed {
        s.encode_rev = ENCODE_REV;
        save_state(p, &s)?;
    }
    Ok(())
}

fn pack_message(ctx: &Ctx) -> Res<bool> {
    let (enabled, _) = rebuild_pack(ctx)?;
    enable_pack_in_options(&ctx.p.xclient(), enabled);
    Ok(enabled)
}

fn plays_from(mode: &str) -> &'static str {
    if mode == "ears" { "headphones" } else { "jukebox" }
}

/// The playback the call asked for, else the disc's saved one.
fn requested_mode(opts: &Value, s: &State, id: &str) -> &'static str {
    match opts.get("playback").and_then(Value::as_str) {
        Some("ears") => "ears",
        Some("jukebox") => "jukebox",
        _ => playback_of(s, id),
    }
}

// ---------------------------------------------------------------------------------------
// The page's actions

/// Replace a disc with an audio file.
pub fn apply_file(p: &Paths, opts: &Value) -> Res<Value> {
    let ctx = Ctx::new(p);
    let Some(spec) = disc_spec(opts.get("discId")) else { return Ok(fail("Pick a music disc first.")) };
    let file_path = opts.get("filePath").and_then(Value::as_str).filter(|f| exists(f));
    let Some(file_path) = file_path else { return Ok(fail("Pick an MP3 or other audio file.")) };
    if !AUDIO_EXTS.contains(&js::extname(file_path).to_lowercase().as_str()) {
        return Ok(fail("Use an MP3, OGG, WAV, or M4A file."));
    }
    let mut s = load_state(p);
    let mode = requested_mode(opts, &s, spec.id);
    s.playback.set(spec.id, json!(mode));
    save_state(p, &s)?;
    let duration = match encode_custom(&ctx, spec.id, file_path, mode)? {
        Ok(d) => d,
        Err(message) => return Ok(fail(message)),
    };
    rm_quiet(&p.ears_file(spec.id));
    let name = file_display_name(file_path);
    set_replacement(p, spec.id, &name, "file", Value::Null, duration)?;
    let message = if pack_message(&ctx)? {
        format!(
            "Replaced {} as {name} · plays from the {}. Press F3+T (and /reload if a world is open) so the in-game name updates.",
            spec.name,
            plays_from(mode)
        )
    } else {
        format!("Saved {}, but the disc pack is empty.", spec.name)
    };
    Ok(with_message(public_state(p), message))
}

/// Replace a disc with a YouTube video's audio.
pub async fn apply_youtube(p: &Paths, opts: &Value) -> Res<Value> {
    static SCHEME: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^https?://", true));
    let ctx = Ctx::new(p);
    let Some(spec) = disc_spec(opts.get("discId")) else { return Ok(fail("Pick a music disc first.")) };
    let mut link = js::trim(&js::or_empty(opts.get("url"))).to_string();
    if !link.is_empty() && !SCHEME.is_match(&link) {
        link = format!("https://{link}");
    }
    if !is_youtube_url(&link) {
        return Ok(fail("Paste a YouTube URL."));
    }
    let downloaded = match download_youtube_audio(&ctx, &link).await? {
        Ok(d) => d,
        Err(message) => return Ok(fail(message)),
    };
    let result = (|| -> Res<Value> {
        let mut s = load_state(p);
        let mode = requested_mode(opts, &s, spec.id);
        s.playback.set(spec.id, json!(mode));
        save_state(p, &s)?;
        let duration = match encode_custom(&ctx, spec.id, &downloaded.file, mode)? {
            Ok(d) => d,
            Err(message) => return Ok(fail(message)),
        };
        rm_quiet(&p.ears_file(spec.id));
        set_replacement(p, spec.id, &downloaded.title, "youtube", json!(link), duration)?;
        pack_message(&ctx)?;
        let message = format!(
            "Replaced {} as {} · plays from the {}. Press F3+T (and /reload if a world is open) so the in-game name updates.",
            spec.name,
            downloaded.title,
            plays_from(mode)
        );
        Ok(with_message(public_state(p), message))
    })();
    rm_rf(&downloaded.tmp);
    result
}

/// Switch a disc between the jukebox (mono, positional) and the player's ears (stereo).
pub fn set_playback(p: &Paths, opts: &Value) -> Res<Value> {
    let ctx = Ctx::new(p);
    let Some(spec) = disc_spec(opts.get("discId")) else { return Ok(fail("Pick a music disc first.")) };
    let mode = if opts.get("playback").and_then(Value::as_str) == Some("ears") { "ears" } else { "jukebox" };
    let mut s = load_state(p);
    s.playback.set(spec.id, json!(mode));
    save_state(p, &s)?;

    let custom = s.replacements.truthy(spec.id).then(|| p.track_file(spec.id));
    match custom {
        Some(custom) if exists(&custom) => {
            let src = find_source(p, spec.id).unwrap_or_else(|| custom.clone());
            let duration = match convert_to_ogg(&ctx, &src, &custom, mode) {
                Ok(d) => d,
                Err(message) => return Ok(fail(message)),
            };
            rm_quiet(&p.ears_file(spec.id));
            if let Some(d) = duration.filter(|d| *d != 0.0) {
                let mut next = load_state(p);
                if next.replacements.truthy(spec.id) {
                    let mut entry = js::spread(next.replacements.get(spec.id));
                    entry.insert("duration".into(), num(d));
                    next.replacements.set(spec.id, Value::Object(entry));
                    save_state(p, &next)?;
                }
            }
        }
        _ if mode == "ears" => {
            let Some(vanilla) = find_vanilla_record(p, spec.id) else {
                return Ok(fail("Launch Minecraft once so X Client can copy the vanilla disc, or import a song first."));
            };
            mkdir_p(&p.tracks_dir())?;
            if let Err(message) = convert_to_ogg(&ctx, &vanilla, &p.ears_file(spec.id), "ears") {
                return Ok(fail(message));
            }
        }
        _ => rm_quiet(&p.ears_file(spec.id)),
    }

    pack_message(&ctx)?;
    let message = if mode == "ears" {
        format!("{} plays in your ears. Press F3+T in-game if Minecraft is already open.", spec.name)
    } else {
        format!("{} plays from the jukebox. Press F3+T in-game if Minecraft is already open.", spec.name)
    };
    Ok(with_message(public_state(p), message))
}

/// A disc's volume, 0–200 %.
pub fn set_volume(p: &Paths, opts: &Value) -> Res<Value> {
    let ctx = Ctx::new(p);
    let Some(spec) = disc_spec(opts.get("discId")) else { return Ok(fail("Pick a music disc first.")) };
    let n = js::round(js::to_number(opts.get("volume")));
    let next = js::min(MAX_VOLUME, js::max(0.0, if n.is_finite() { n } else { DEFAULT_VOLUME }));
    let mut s = load_state(p);
    s.volume.set(spec.id, num(next));
    save_state(p, &s)?;
    pack_message(&ctx)?;
    Ok(public_state(p))
}

/// The disc's custom (or ears) track as a data URL for the page to play.
pub fn preview_disc(p: &Paths, opts: &Value) -> Res<Value> {
    let Some(spec) = disc_spec(opts.get("discId")) else { return Ok(fail("Pick a music disc first.")) };
    let s = load_state(p);
    let (custom, ears) = (p.track_file(spec.id), p.ears_file(spec.id));
    let file = if s.replacements.truthy(spec.id) && exists(&custom) {
        custom
    } else if exists(&ears) {
        ears
    } else {
        return Ok(fail("That disc still uses the vanilla song."));
    };
    Ok(json!({ "ok": true, "preview": data_url(&file, "audio/ogg")? }))
}

pub fn clear_disc(p: &Paths, opts: &Value) -> Res<Value> {
    let ctx = Ctx::new(p);
    let Some(spec) = disc_spec(opts.get("discId")) else { return Ok(fail("Pick a music disc first.")) };
    let mut s = load_state(p);
    s.replacements.delete(spec.id);
    save_state(p, &s)?;
    rm_quiet(&p.track_file(spec.id));
    clear_source(p, spec.id);
    pack_message(&ctx)?;
    Ok(with_message(public_state(p), format!("{} is back to the vanilla song. Press F3+T in-game if Minecraft is already open.", spec.name)))
}

pub fn clear_all(p: &Paths) -> Res<Value> {
    let ctx = Ctx::new(p);
    save_state(p, &default_state())?;
    for dir in [p.tracks_dir(), p.source_dir()] {
        if exists(&dir) {
            rm_rf(&dir);
        }
    }
    pack_message(&ctx)?;
    Ok(with_message(public_state(p), "All discs restored to vanilla. Press F3+T in-game if Minecraft is already open.".into()))
}

/// The Discs page's state, after bringing tracks and the pack up to date.
pub async fn get_discs(p: &Paths) -> Res<Value> {
    let ctx = Ctx::new(p);
    migrate_playback_files(&ctx).await?;
    pack_message(&ctx)?;
    Ok(public_state(p))
}

/// Before a launch: tracks up to date, the pack rebuilt and switched on in `game_dir`.
pub async fn ensure_disc_pack(p: &Paths, game_dir: &str) -> Res<Value> {
    let ctx = Ctx::new(p);
    migrate_playback_files(&ctx).await?;
    let (enabled, count) = rebuild_pack(&ctx)?;
    let dir = if game_dir.is_empty() { p.xclient() } else { game_dir.to_string() };
    enable_pack_in_options(&dir, enabled);
    Ok(json!({ "ok": true, "enabled": enabled, "count": count }))
}
