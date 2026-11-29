//! Port of electron/totem.cjs: the custom totem (texture from a PNG, a skin, a resource pack or
//! the generated X Client totem) and pop sound, built into the `X-Client-Totem` resource pack.
//!
//! Sounds are converted with ffmpeg, found the way the Node code finds it, with the bundled
//! copy first. Exporting through a save dialog is an app (GPUI) concern and isn't here.

use crate::{appearance, clock, js, png, privacy, resource_packs, totem_texture, x_totem};
use serde_json::{Map, Value, json};
use std::path::Path;
use std::sync::LazyLock;

const PACK_FOLDER: &str = "X-Client-Totem";
const ACTIVE_SOUND: &str = "totem_pop.ogg";
const CUSTOM_SOUND: &str = "custom_pop.ogg";
const CLIP_SEC: f64 = 3.42;
const X_TOTEM_NAME: &str = "X Client totem";

type Res<T> = Result<T, String>;

/// Where things live: app data, the folder holding `assets\` (totem-item.png, totem-sounds),
/// and the bundled ffmpeg (tried first, as `ffmpeg-static` is in the Node app).
pub struct Paths {
    pub app_data: String,
    pub electron_dir: String,
    pub bundled_ffmpeg: Option<String>,
}

impl Paths {
    fn xclient(&self) -> String {
        js::path_join(&self.app_data, ".xclient")
    }
    fn root(&self) -> String {
        js::path_join(&self.xclient(), "totem")
    }
    fn pack_dir(&self) -> String {
        js::path_join(&self.xclient(), &format!(r"resourcepacks\{PACK_FOLDER}"))
    }
    fn state_path(&self) -> String {
        js::path_join(&self.root(), "totem.json")
    }
    fn template(&self) -> String {
        js::path_join(&self.electron_dir, r"assets\totem-item.png")
    }
    fn stored(&self, name: &Value) -> String {
        js::path_join(&self.root(), &js::to_string(name))
    }
}

fn exists(p: &str) -> bool {
    Path::new(p).exists()
}

fn mkdir_p(dir: &str) -> Res<()> {
    std::fs::create_dir_all(dir).map_err(|e| js::fs_error_message(&e, "mkdir", dir))
}

fn write(file: &str, data: impl AsRef<[u8]>) -> Res<()> {
    std::fs::write(file, data).map_err(|e| js::fs_error_message(&e, "open", file))
}

fn copy(from: &str, to: &str) -> Res<()> {
    std::fs::copy(from, to).map(|_| ()).map_err(|e| js::fs_error_message(&e, "copyfile", from))
}

fn rm_quiet(file: &str) {
    if exists(file) && !Path::new(file).is_dir() {
        let _ = std::fs::remove_file(file);
    }
}

fn data_url(file: &str, mime: &str) -> Value {
    if file.is_empty() || !exists(file) {
        return Value::Null;
    }
    match std::fs::read(file) {
        Ok(buf) => json!(format!("data:{mime};base64,{}", crate::cape_gallery::base64(&buf))),
        Err(_) => Value::Null,
    }
}

// ---------------------------------------------------------------------------------------
// State

fn default_state() -> Map<String, Value> {
    let v = json!({
        "enabled": false, "textureName": null, "soundName": null, "soundId": null, "textureStored": null,
        "soundStored": null, "customStored": null, "customName": null, "customSounds": [], "xTotem": false,
        "xTotemAccent": null, "xTotemVersion": null, "textureMeta": null, "textureFrames": 1,
    });
    v.as_object().unwrap().clone()
}

fn save_state(p: &Paths, state: &Map<String, Value>) -> Res<()> {
    mkdir_p(&p.root())?;
    write(&p.state_path(), js::stringify(&Value::Object(state.clone()), 2))
}

fn load_state(p: &Paths) -> Map<String, Value> {
    let file = p.state_path();
    if !exists(&file) {
        return default_state();
    }
    let Some(parsed) = std::fs::read(&file).ok().and_then(|b| privacy::parse_utf8_json(&b)) else { return default_state() };
    let mut state = default_state();
    match parsed {
        Value::Object(m) => {
            for (k, v) in m {
                state.insert(k, v);
            }
        }
        Value::Array(a) => {
            for (i, v) in a.into_iter().enumerate() {
                state.insert(i.to_string(), v);
            }
        }
        _ => {}
    }
    if !state.get("customSounds").is_some_and(Value::is_array) {
        state.insert("customSounds".into(), json!([]));
    }
    // An older build kept one custom sound in custom_pop.ogg: list it.
    if exists(&js::path_join(&p.root(), CUSTOM_SOUND)) {
        let listed = state["customSounds"].as_array().unwrap().iter().any(|s| js::truthy(Some(s)) && s.get("stored").and_then(Value::as_str) == Some(CUSTOM_SOUND));
        if !listed {
            let name = state.get("customName").filter(|v| js::truthy(Some(v))).cloned().unwrap_or(json!("Custom"));
            state["customSounds"].as_array_mut().unwrap().push(json!({ "id": "c_legacy", "name": name, "stored": CUSTOM_SOUND }));
            if !js::truthy(state.get("customStored")) {
                state.insert("customStored".into(), json!(CUSTOM_SOUND));
            }
            let _ = save_state(p, &state);
        }
    }
    state
}

fn truthy(state: &Map<String, Value>, k: &str) -> bool {
    js::truthy(state.get(k))
}

fn has_texture(p: &Paths, s: &Map<String, Value>) -> bool {
    truthy(s, "textureStored") && exists(&p.stored(&s["textureStored"]))
}

fn has_sound(p: &Paths, s: &Map<String, Value>) -> bool {
    truthy(s, "soundStored") && exists(&p.stored(&s["soundStored"]))
}

fn pack_active(p: &Paths, s: &Map<String, Value>) -> bool {
    has_texture(p, s) || has_sound(p, s)
}

// ---------------------------------------------------------------------------------------
// The resource pack

fn write_pack_mcmeta(dir: &str) -> Res<()> {
    let meta = json!({ "pack": {
        "pack_format": 64, "min_format": 15, "max_format": 99,
        "supported_formats": { "min_inclusive": 15, "max_inclusive": 99 },
        "description": "X Client custom totem",
    }});
    write(&js::path_join(dir, "pack.mcmeta"), js::stringify(&meta, 2))
}

fn write_sounds_json(assets: &str, custom: bool) -> Res<()> {
    let dir = js::path_join(assets, "minecraft");
    mkdir_p(&dir)?;
    let file = js::path_join(&dir, "sounds.json");
    if !custom {
        rm_quiet(&file);
        return Ok(());
    }
    let v = json!({ "item.totem.use": {
        "subtitle": "subtitles.item.totem.use",
        "replace": true,
        "sounds": [{ "name": "item/totem/use_totem", "volume": 1, "pitch": 1, "stream": false, "preload": true }],
    }});
    write(&file, js::stringify(&v, 2))
}

fn touch_reload_flag(p: &Paths) {
    let body = js::stringify(&json!({ "updatedAt": clock::now_ms(), "reason": "totem" }), 0);
    let _ = std::fs::write(js::path_join(&p.xclient(), "totem-reload.json"), body);
}

fn strip_incompatible(text: &str) -> String {
    let Some((start, end, raw)) = resource_packs::find_line(text, "incompatibleResourcePacks") else { return text.to_string() };
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(raw) else { return text.to_string() };
    let entry = format!("file/{PACK_FOLDER}");
    let next: Vec<Value> = items.into_iter().filter(|x| js::to_string(x) != entry).collect();
    format!("{}incompatibleResourcePacks:{}{}", &text[..start], js::stringify(&Value::Array(next), 0), &text[end..])
}

/// Turn the pack on/off in options.txt (write failures are ignored, as in Node).
fn enable_pack_in_options(game_dir: &str, enable: bool) {
    if game_dir.is_empty() {
        return;
    }
    let file = js::path_join(game_dir, "options.txt");
    let text = if exists(&file) { std::fs::read(&file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default() } else { String::new() };
    let text = resource_packs::set_pack_selected(&text, &format!("file/{PACK_FOLDER}"), enable);
    let mut text = strip_incompatible(&text);
    if !text.ends_with('\n') {
        text.push('\n');
    }
    if std::fs::create_dir_all(game_dir).is_ok() {
        let _ = std::fs::write(&file, text);
    }
}

fn rebuild_pack(p: &Paths) -> Res<Map<String, Value>> {
    let state = load_state(p);
    let dir = p.pack_dir();
    let assets = js::path_join(&dir, "assets");
    let tex_dir = js::path_join(&assets, r"minecraft\textures\item");
    let snd_dir = js::path_join(&assets, r"minecraft\sounds\item\totem");
    mkdir_p(&tex_dir)?;
    mkdir_p(&snd_dir)?;
    write_pack_mcmeta(&dir)?;
    let dest_tex = js::path_join(&tex_dir, "totem_of_undying.png");
    let dest_meta = format!("{dest_tex}.mcmeta");
    let tex = has_texture(p, &state);
    if tex && truthy(&state, "xTotem") {
        copy(&p.stored(&state["textureStored"]), &dest_tex)?;
        write(&dest_meta, x_totem::generate_x_totem(&js::or_empty(state.get("xTotemAccent"))).mcmeta)?;
    } else if tex {
        copy(&p.stored(&state["textureStored"]), &dest_tex)?;
        if truthy(&state, "textureMeta") {
            write(&dest_meta, js::to_string(&state["textureMeta"]))?;
        }
    } else if has_sound(p, &state) && exists(&p.template()) {
        copy(&p.template(), &dest_tex)?;
    } else {
        rm_quiet(&dest_tex);
    }
    if !(tex && (truthy(&state, "xTotem") || truthy(&state, "textureMeta"))) {
        rm_quiet(&dest_meta);
    }
    let dest_snd = js::path_join(&snd_dir, "use_totem.ogg");
    let custom = has_sound(p, &state);
    if custom {
        copy(&p.stored(&state["soundStored"]), &dest_snd)?;
    } else {
        rm_quiet(&dest_snd);
    }
    rm_quiet(&js::path_join(&assets, r"minecraft\sounds\xclient\totem_pop.ogg"));
    write_sounds_json(&assets, custom)?;
    touch_reload_flag(p);
    Ok(state)
}

/// A stored texture saved before the totem fix: re-bake it once.
fn repair_stored_texture(p: &Paths) -> bool {
    let state = load_state(p);
    if !has_texture(p, &state) || truthy(&state, "xTotem") || truthy(&state, "textureMeta") {
        return false;
    }
    let file = p.stored(&state["textureStored"]);
    let Ok(buf) = std::fs::read(&file) else { return false };
    if !totem_texture::needs_totem_fix(&buf) {
        return false;
    }
    match totem_texture::to_totem_item_png(&buf, Path::new(&p.template())) {
        Ok(png) => std::fs::write(&file, png).is_ok(),
        Err(_) => false,
    }
}

/// Re-bake the X totem when the accent or its artwork version changed.
pub fn refresh_x_totem(p: &Paths) -> Res<bool> {
    let mut state = load_state(p);
    if !truthy(&state, "xTotem") || !has_texture(p, &state) {
        return Ok(false);
    }
    let accent = appearance::load_appearance(Path::new(&p.app_data)).get("accentColor").cloned().unwrap_or(Value::Null);
    if accent == state["xTotemAccent"] && state.get("xTotemVersion") == Some(&json!(x_totem::X_TOTEM_VERSION)) {
        return Ok(false);
    }
    write(&p.stored(&state["textureStored"]), x_totem::generate_x_totem(&js::or_empty(Some(&accent))).png)?;
    state.insert("xTotemAccent".into(), accent);
    state.insert("xTotemVersion".into(), json!(x_totem::X_TOTEM_VERSION));
    save_state(p, &state)?;
    rebuild_pack(p)?;
    Ok(true)
}

fn builtin_file(p: &Paths, id: &str) -> Option<(String, String, String)> {
    if id != "oof" {
        return None;
    }
    let file = js::path_join(&p.electron_dir, r"assets\totem-sounds\oof.ogg");
    exists(&file).then(|| ("oof".to_string(), "Oof".to_string(), file))
}

pub fn list_builtin_sounds(p: &Paths) -> Vec<Value> {
    builtin_file(p, "oof")
        .map(|(id, name, file)| json!({ "id": id, "name": name, "custom": false, "preview": data_url(&file, "audio/ogg") }))
        .into_iter()
        .collect()
}

fn list_custom_sounds(p: &Paths, state: &Map<String, Value>) -> Vec<Value> {
    let empty = Vec::new();
    state.get("customSounds").and_then(Value::as_array).unwrap_or(&empty)
        .iter()
        .filter_map(|e| {
            if !js::truthy(e.get("id")) || !js::truthy(e.get("stored")) {
                return None;
            }
            let file = p.stored(&e["stored"]);
            if !exists(&file) {
                return None;
            }
            Some(json!({ "id": e["id"], "name": e.get("name").filter(|v| js::truthy(Some(v))).cloned().unwrap_or(json!("Custom")), "custom": true, "preview": data_url(&file, "audio/ogg") }))
        })
        .collect()
}

/// What the Totems page shows.
pub fn public_state(p: &Paths) -> Res<Value> {
    if repair_stored_texture(p) {
        rebuild_pack(p)?;
    }
    refresh_x_totem(p)?;
    let state = load_state(p);
    let tex_abs = if truthy(&state, "textureStored") { p.stored(&state["textureStored"]) } else { String::new() };
    let snd_abs = if truthy(&state, "soundStored") { p.stored(&state["soundStored"]) } else { String::new() };
    let customs = list_custom_sounds(p, &state);
    let or_null = |k: &str| state.get(k).filter(|v| js::truthy(Some(v))).cloned().unwrap_or(Value::Null);
    let sound_id = match or_null("soundId") {
        Value::Null if !snd_abs.is_empty() && exists(&snd_abs) => json!("custom"),
        v => v,
    };
    let frames = if truthy(&state, "xTotem") {
        json!(x_totem::X_TOTEM_FRAMES)
    } else if truthy(&state, "textureMeta") {
        state.get("textureFrames").filter(|v| js::truthy(Some(v))).cloned().unwrap_or(json!(1))
    } else {
        json!(1)
    };
    let custom_name = customs.first().and_then(|c| c.get("name")).filter(|v| js::truthy(Some(v))).cloned().unwrap_or_else(|| or_null("customName"));
    let mut sounds = list_builtin_sounds(p);
    sounds.extend(customs.iter().cloned());
    Ok(json!({
        "ok": true,
        "enabled": pack_active(p, &state),
        "textureName": or_null("textureName"),
        "soundName": or_null("soundName"),
        "soundId": sound_id,
        "texturePreview": data_url(&tex_abs, "image/png"),
        "textureFrames": frames,
        "xTotem": truthy(&state, "xTotem") && has_texture(p, &state),
        "soundPreview": data_url(&snd_abs, "audio/ogg"),
        "customSaved": !customs.is_empty(),
        "customName": custom_name,
        "sounds": sounds,
        "packFolder": PACK_FOLDER,
        "message": "Custom totem",
    }))
}

fn with_message(p: &Paths, message: String) -> Res<Value> {
    let mut v = public_state(p)?;
    v["message"] = json!(message);
    Ok(v)
}

// ---------------------------------------------------------------------------------------
// Textures

static PACK_TOTEM_PATHS: LazyLock<[regex::Regex; 3]> = LazyLock::new(|| {
    [
        js::regex(r"^(?:.*/)?assets/minecraft/textures/item/totem_of_undying\.png$", true),
        js::regex(r"^(?:.*/)?assets/minecraft/textures/items/totem\.png$", true),
        js::regex(r"^(?:.*/)?assets/minecraft/textures/items?/totem[^/]*\.png$", true),
    ]
});

/// The totem texture (and its .mcmeta) in a resource pack zip or folder.
fn read_pack_totem(path: &str) -> Res<Option<(Vec<u8>, Option<String>)>> {
    let meta = std::fs::metadata(path).map_err(|e| js::fs_error_message(&e, "stat", path))?;
    if meta.is_dir() {
        for rel in [r"assets\minecraft\textures\item\totem_of_undying.png", r"assets\minecraft\textures\items\totem.png"] {
            let file = js::path_join(path, rel);
            if !exists(&file) {
                continue;
            }
            let png = std::fs::read(&file).map_err(|e| js::fs_error_message(&e, "open", &file))?;
            let mcmeta = format!("{file}.mcmeta");
            let m = if exists(&mcmeta) { Some(String::from_utf8_lossy(&std::fs::read(&mcmeta).map_err(|e| e.to_string())?).into_owned()) } else { None };
            return Ok(Some((png, m)));
        }
        return Ok(None);
    }
    let zip = crate::modpacks::Archive::open(path)?;
    let entries = zip.entries_with_data();
    for re in PACK_TOTEM_PATHS.iter() {
        let Some((name, data)) = entries.iter().find(|(n, _)| re.is_match(&n.replace('\\', "/"))) else { continue };
        let meta_name = format!("{name}.mcmeta");
        let m = entries.iter().find(|(n, _)| *n == meta_name).map(|(_, d)| String::from_utf8_lossy(d).into_owned());
        return Ok(Some((data.clone(), m)));
    }
    Ok(None)
}

/// Resource packs (game folder + launcher library) that carry a totem texture.
pub fn list_pack_totems(p: &Paths) -> Value {
    static ZIP: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.zip(\.disabled)?$", true));
    static DISABLED: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.disabled$", true));
    let mut seen: Vec<String> = Vec::new();
    let mut out: Vec<(String, Value)> = Vec::new();
    for dir in [js::path_join(&p.xclient(), "resourcepacks"), js::path_join(&p.xclient(), "library-files")] {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for ent in rd.filter_map(Result::ok) {
            let name = ent.file_name().to_string_lossy().into_owned();
            if name == PACK_FOLDER {
                continue;
            }
            let full = js::path_join(&dir, &name);
            let Ok(meta) = std::fs::metadata(&full) else { continue };
            if !meta.is_dir() && !ZIP.is_match(&name) {
                continue;
            }
            let key = DISABLED.replace(&name, "").to_lowercase();
            if seen.contains(&key) {
                continue;
            }
            let Ok(Some((png_bytes, mcmeta))) = read_pack_totem(&full) else { continue };
            seen.push(key);
            let Ok(img) = png::read_png_rgba(&png_bytes) else { continue };
            let frames = if mcmeta.is_some() && img.height > img.width && img.height % img.width == 0 { img.height / img.width } else { 1 };
            let title = ZIP.replace(&name, "").into_owned();
            out.push((
                title.clone(),
                json!({
                    "filePath": full, "fileName": name, "title": title,
                    "preview": format!("data:image/png;base64,{}", crate::cape_gallery::base64(&png_bytes)),
                    "frames": frames,
                }),
            ));
        }
    }
    out.sort_by(|a, b| js::locale_compare(&a.0, &b.0));
    json!({ "ok": true, "packs": out.into_iter().map(|(_, v)| v).collect::<Vec<_>>() })
}

fn png_err(e: png::PngError) -> String {
    e.to_string()
}

fn set_texture(p: &Paths, png: &[u8], name: Value, meta: Option<String>, frames: u32) -> Res<()> {
    mkdir_p(&p.root())?;
    write(&js::path_join(&p.root(), "totem.png"), png)?;
    let mut state = load_state(p);
    state.insert("enabled".into(), json!(true));
    state.insert("textureStored".into(), json!("totem.png"));
    state.insert("textureName".into(), name);
    state.insert("xTotem".into(), json!(false));
    state.insert("textureMeta".into(), meta.map_or(Value::Null, Value::String));
    state.insert("textureFrames".into(), json!(frames));
    save_state(p, &state)?;
    rebuild_pack(p)?;
    enable_pack_in_options(&p.xclient(), true);
    Ok(())
}

fn apply_pack_texture(p: &Paths, file: &str, title: Option<&Value>) -> Res<Value> {
    let found = match read_pack_totem(file) {
        Ok(f) => f,
        Err(_) => return Ok(json!({ "ok": false, "message": "Could not open that resource pack." })),
    };
    let Some((png_bytes, mcmeta)) = found else {
        return Ok(json!({ "ok": false, "message": "That resource pack has no totem texture in it." }));
    };
    static EXT: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r".(zip|jar)$", true));
    let name = match title.filter(|t| js::truthy(Some(t))) {
        Some(t) => EXT.replace(&js::to_string(t), "").into_owned(),
        None => {
            let base = js::win32_basename(file);
            let ext = match base.rfind('.') {
                Some(i) if i > 0 => &base[i..],
                _ => "",
            };
            base.strip_suffix(ext).filter(|s| !s.is_empty() && !ext.is_empty()).unwrap_or(base).to_string()
        }
    };
    let img = png::read_png_rgba(&png_bytes).map_err(png_err)?;
    let (png_out, meta, frames) = if mcmeta.is_some() && img.height > img.width && img.height % img.width == 0 {
        (png_bytes, mcmeta, img.height / img.width)
    } else {
        (totem_texture::to_totem_item_png(&png_bytes, Path::new(&p.template())).map_err(png_err)?, None, 1)
    };
    set_texture(p, &png_out, json!(name), meta, frames)?;
    with_message(p, format!("Totem from pack · {name}. Press F3+T in-game if Minecraft is already open."))
}

/// Set the totem texture from a PNG (a skin is turned into a totem) or a resource pack.
pub fn apply_texture(p: &Paths, opts: &Value) -> Res<Value> {
    static DISABLED_ZIP: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"\.zip\.disabled$", true));
    let file = js::or_empty(opts.get("filePath"));
    if file.is_empty() || !exists(&file) {
        return Ok(json!({ "ok": false, "message": "Pick a PNG or resource pack for the totem." }));
    }
    let base = js::win32_basename(&file);
    let ext = match base.rfind('.') {
        Some(i) if i > 0 => base[i..].to_lowercase(),
        _ => String::new(),
    };
    if ext == ".zip" || ext == ".jar" || DISABLED_ZIP.is_match(&file) || Path::new(&file).is_dir() {
        return apply_pack_texture(p, &file, opts.get("title"));
    }
    if ext != ".png" {
        return Ok(json!({ "ok": false, "message": "Totem texture must be a PNG or a resource pack .zip." }));
    }
    mkdir_p(&p.root())?;
    let src = std::fs::read(&file).map_err(|e| js::fs_error_message(&e, "open", &file))?;
    let png_out = match totem_texture::to_totem_item_png(&src, Path::new(&p.template())) {
        Ok(b) => b,
        Err(e) => return Ok(json!({ "ok": false, "message": png_err(e) })),
    };
    let name = opts.get("title").filter(|v| js::truthy(Some(v))).cloned().unwrap_or(json!(base));
    let shown = js::to_string(&name);
    set_texture(p, &png_out, name, None, 1)?;
    with_message(p, format!("Totem texture set · {shown}. Press F3+T in-game if Minecraft is already open."))
}

/// Copy a skin (by URL) onto the totem.
pub async fn apply_texture_from_url(p: &Paths, opts: &Value) -> Res<Value> {
    let src = js::trim(&js::or_empty(opts.get("url"))).to_string();
    if src.is_empty() {
        return Ok(json!({ "ok": false, "message": "No skin URL to copy." }));
    }
    // Node's global fetch, which identifies itself as "node".
    static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| reqwest::Client::builder().no_proxy().user_agent("node").build().expect("client"));
    let res = match CLIENT.get(&src).send().await {
        Ok(r) => r,
        Err(_) => return Ok(json!({ "ok": false, "message": "fetch failed" })),
    };
    let status = res.status();
    if !status.is_success() {
        return Ok(json!({ "ok": false, "message": format!("Could not download texture ({}).", status.as_u16()) }));
    }
    let Ok(buf) = res.bytes().await else { return Ok(json!({ "ok": false, "message": "fetch failed" })) };
    if buf.len() < 64 || buf[0] != 0x89 || buf[1] != 0x50 {
        return Ok(json!({ "ok": false, "message": "That file is not a PNG." }));
    }
    mkdir_p(&p.root())?;
    let png_out = match totem_texture::to_totem_item_png(&buf, Path::new(&p.template())) {
        Ok(b) => b,
        Err(e) => return Ok(json!({ "ok": false, "message": png_err(e) })),
    };
    let name = opts.get("title").filter(|v| js::truthy(Some(v))).cloned().unwrap_or(json!("My skin"));
    let shown = js::to_string(&name);
    if let Err(e) = set_texture(p, &png_out, name, None, 1) {
        return Ok(json!({ "ok": false, "message": e }));
    }
    match with_message(p, format!("Totem uses {shown}. Press F3+T in-game if Minecraft is already open.")) {
        Ok(v) => Ok(v),
        Err(e) => Ok(json!({ "ok": false, "message": e })),
    }
}

/// The generated X Client totem in the launcher's accent colour.
pub fn apply_x_totem(p: &Paths) -> Res<Value> {
    let accent = appearance::load_appearance(Path::new(&p.app_data)).get("accentColor").cloned().unwrap_or(Value::Null);
    let t = x_totem::generate_x_totem(&js::or_empty(Some(&accent)));
    mkdir_p(&p.root())?;
    write(&js::path_join(&p.root(), "totem.png"), &t.png)?;
    let mut state = load_state(p);
    for (k, v) in [
        ("enabled", json!(true)),
        ("textureStored", json!("totem.png")),
        ("textureName", json!(X_TOTEM_NAME)),
        ("xTotem", json!(true)),
        ("textureMeta", Value::Null),
        ("textureFrames", json!(1)),
        ("xTotemAccent", accent),
        ("xTotemVersion", json!(x_totem::X_TOTEM_VERSION)),
    ] {
        state.insert(k.into(), v);
    }
    save_state(p, &state)?;
    rebuild_pack(p)?;
    enable_pack_in_options(&p.xclient(), true);
    with_message(p, "X Client totem on. Press F3+T in-game if Minecraft is already open.".into())
}

/// Back to the vanilla totem skin; the pop sound stays.
pub fn clear_totem(p: &Paths) -> Res<Value> {
    let mut state = load_state(p);
    if truthy(&state, "textureStored") {
        rm_quiet(&p.stored(&state["textureStored"]));
    }
    for (k, v) in [
        ("textureStored", Value::Null),
        ("textureName", Value::Null),
        ("xTotem", json!(false)),
        ("textureMeta", Value::Null),
        ("textureFrames", json!(1)),
        ("xTotemAccent", Value::Null),
        ("xTotemVersion", Value::Null),
    ] {
        state.insert(k.into(), v);
    }
    let active = pack_active(p, &state);
    state.insert("enabled".into(), json!(active));
    save_state(p, &state)?;
    rebuild_pack(p)?;
    if !active {
        enable_pack_in_options(&p.xclient(), false);
    }
    let message = if has_sound(p, &state) { "Totem skin reset to vanilla. Your pop sound is still on." } else { "Totem skin reset to vanilla." };
    with_message(p, message.into())
}

// ---------------------------------------------------------------------------------------
// Sounds (ffmpeg)

/// ffmpeg: the bundled one, then the usual install places, then PATH. Each must run `-version`.
pub fn find_ffmpeg(p: &Paths) -> Option<String> {
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let mut candidates: Vec<String> = p.bundled_ffmpeg.iter().cloned().collect();
    candidates.extend([
        r"C:\ffmpeg\bin\ffmpeg.exe".to_string(),
        js::path_join(&local, r"Microsoft\WinGet\Links\ffmpeg.exe"),
        r"C:\ProgramData\chocolatey\bin\ffmpeg.exe".to_string(),
        "ffmpeg".to_string(),
        "ffmpeg.exe".to_string(),
    ]);
    candidates.into_iter().find(|cmd| {
        if (cmd.contains('\\') || cmd.contains('/')) && !exists(cmd) {
            return false;
        }
        let mut c = std::process::Command::new(cmd);
        c.arg("-version").stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        hide_window(&mut c);
        c.status().is_ok_and(|s| s.success())
    })
}

fn hide_window(c: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let _ = c;
}

fn probe_duration(p: &Paths, src: &str) -> Option<f64> {
    static DUR: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"Duration:\s*(\d+):(\d+):(\d+(?:\.\d+)?)", false));
    let ffmpeg = find_ffmpeg(p)?;
    let mut c = std::process::Command::new(ffmpeg);
    c.args(["-i", src]);
    hide_window(&mut c);
    let out = c.output().ok()?;
    let text = format!("{}\n{}", String::from_utf8_lossy(&out.stderr), String::from_utf8_lossy(&out.stdout));
    let m = DUR.captures(&text)?;
    Some(js::string_to_number(&m[1]) * 3600.0 + js::string_to_number(&m[2]) * 60.0 + js::string_to_number(&m[3]))
}

/// A mono 48 kHz OGG clip (`start`, `duration` seconds), leading silence trimmed.
fn convert_to_ogg(p: &Paths, src: &str, dest: &str, start: f64, duration: f64) -> Value {
    let Some(ffmpeg) = find_ffmpeg(p) else { return json!({ "ok": false, "message": "Could not convert that sound." }) };
    if let Err(e) = mkdir_p(&js::dirname(dest)) {
        return json!({ "ok": false, "message": e });
    }
    let mut c = std::process::Command::new(ffmpeg);
    c.args(["-y", "-i", src, "-ss", &js::number_to_string(js::max(0.0, start)), "-t", &js::number_to_string(duration)]);
    c.args(["-vn", "-ac", "1", "-ar", "48000", "-c:a", "libvorbis", "-q:a", "5"]);
    c.args(["-af", "silenceremove=start_periods=1:start_duration=0.01:start_threshold=-35dB", dest]);
    c.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    hide_window(&mut c);
    let ok = c.status().is_ok_and(|s| s.success());
    if !ok || std::fs::metadata(dest).map_or(true, |m| m.len() < 64) {
        return json!({ "ok": false, "message": "Could not convert that sound to OGG." });
    }
    json!({ "ok": true })
}

fn atomic_copy(src: &str, dest: &str) -> Res<()> {
    mkdir_p(&js::dirname(dest))?;
    let tmp = format!("{dest}.tmp");
    copy(src, &tmp)?;
    std::fs::rename(&tmp, dest).map_err(|e| js::fs_error_message(&e, "rename", &tmp))
}

fn encode_active_sound(p: &Paths, src: &str, dest: &str) -> Value {
    let converted = convert_to_ogg(p, src, dest, 0.0, CLIP_SEC);
    if js::truthy(converted.get("ok")) {
        return converted;
    }
    if atomic_copy(src, dest).is_ok() && std::fs::metadata(dest).is_ok_and(|m| m.len() >= 64) {
        return json!({ "ok": true });
    }
    converted
}

fn commit_active_sound(p: &Paths, sound_id: Value, sound_name: Value) -> Res<Value> {
    let mut state = load_state(p);
    state.insert("soundStored".into(), json!(ACTIVE_SOUND));
    state.insert("soundName".into(), sound_name.clone());
    state.insert("soundId".into(), sound_id);
    let active = pack_active(p, &state);
    state.insert("enabled".into(), json!(active));
    save_state(p, &state)?;
    rebuild_pack(p)?;
    enable_pack_in_options(&p.xclient(), true);
    with_message(p, format!("Totem pop sound set · {}. Press F3+T in-game if Minecraft is already open.", js::template(Some(&sound_name))))
}

fn apply_library_sound(p: &Paths, id: &Value) -> Res<Value> {
    let state = load_state(p);
    let entry = state["customSounds"].as_array().unwrap().iter().find(|s| js::truthy(Some(s)) && s.get("id") == Some(id)).cloned();
    let Some(entry) = entry else { return Ok(json!({ "ok": false, "needsPick": true, "message": "Pick a custom sound to save." })) };
    let src = p.stored(entry.get("stored").unwrap_or(&Value::Null));
    if !exists(&src) {
        return Ok(json!({ "ok": false, "needsPick": true, "message": "That saved sound is missing. Add it again." }));
    }
    let encoded = encode_active_sound(p, &src, &js::path_join(&p.root(), ACTIVE_SOUND));
    if !js::truthy(encoded.get("ok")) {
        return Ok(encoded);
    }
    let name = entry.get("name").filter(|v| js::truthy(Some(v))).cloned().unwrap_or(json!("Custom"));
    commit_active_sound(p, entry["id"].clone(), name)
}

/// `x.toFixed(1)` (ties round up, unlike Rust's formatting).
fn to_fixed1(x: f64) -> String {
    let scaled = x * 10.0;
    if scaled - scaled.floor() == 0.5 {
        return format!("{:.1}", (scaled.floor() + 1.0) / 10.0);
    }
    format!("{x:.1}")
}

/// How long a picked sound is, and whether it needs a clip picked.
pub fn probe_sound(p: &Paths, opts: &Value) -> Value {
    let file = js::or_empty(opts.get("filePath"));
    if file.is_empty() || !exists(&file) {
        return json!({ "ok": false, "message": "Pick an MP3, WAV, or OGG." });
    }
    if find_ffmpeg(p).is_none() {
        let base = js::win32_basename(&file);
        let ogg = base.rfind('.').filter(|i| *i > 0).is_some_and(|i| base[i..].eq_ignore_ascii_case(".ogg"));
        if !ogg {
            return json!({ "ok": false, "message": "Could not convert that sound." });
        }
    }
    let duration = probe_duration(p, &file);
    let needs_clip = duration.is_some_and(|d| d > CLIP_SEC);
    let message = if needs_clip { format!("This file is {}s. Pick a {}s clip.", to_fixed1(duration.unwrap()), js::number_to_string(CLIP_SEC)) } else { "Ready".into() };
    json!({ "ok": true, "duration": duration, "needsClip": needs_clip, "clipSeconds": CLIP_SEC, "message": message })
}

pub fn preview_clip(p: &Paths, opts: &Value) -> Res<Value> {
    let file = js::or_empty(opts.get("filePath"));
    if file.is_empty() || !exists(&file) {
        return Ok(json!({ "ok": false, "message": "Pick a sound first." }));
    }
    mkdir_p(&p.root())?;
    let tmp = js::path_join(&p.root(), "preview-clip.ogg");
    let start = js::to_number(opts.get("clipStart"));
    let converted = convert_to_ogg(p, &file, &tmp, if start.is_nan() { 0.0 } else { start }, CLIP_SEC);
    if !js::truthy(converted.get("ok")) {
        return Ok(converted);
    }
    Ok(json!({ "ok": true, "preview": data_url(&tmp, "audio/ogg"), "message": "Clip preview" }))
}

pub fn load_audio_file(opts: &Value) -> Value {
    let file = js::or_empty(opts.get("filePath"));
    if file.is_empty() || !exists(&file) {
        return json!({ "ok": false, "message": "Pick a sound first." });
    }
    let base = js::win32_basename(&file);
    let ext = match base.rfind('.') {
        Some(i) if i > 0 => base[i..].to_lowercase(),
        _ => String::new(),
    };
    let mime = match ext.as_str() {
        ".wav" => "audio/wav",
        ".ogg" => "audio/ogg",
        ".m4a" => "audio/mp4",
        _ => "audio/mpeg",
    };
    match std::fs::read(&file) {
        Ok(buf) if buf.len() > 48 * 1024 * 1024 => json!({ "ok": false, "message": "That file is too large to preview. Try a shorter MP3." }),
        Ok(buf) => json!({ "ok": true, "mime": mime, "data": crate::cape_gallery::base64(&buf) }),
        Err(e) => json!({ "ok": false, "message": js::fs_error_message(&e, "read", &file) }),
    }
}

/// `n.toString(36)` for a non-negative integer.
fn base36(mut n: u64) -> String {
    if n == 0 {
        return "0".into();
    }
    let mut out = Vec::new();
    while n > 0 {
        out.push(std::char::from_digit((n % 36) as u32, 36).unwrap());
        n /= 36;
    }
    out.iter().rev().collect()
}

/// Set the pop sound: a built-in, a saved custom one, vanilla, or a new file (clipped).
pub fn apply_sound(p: &Paths, opts: &Value) -> Res<Value> {
    mkdir_p(&p.root())?;
    let builtin = opts.get("builtin");
    let b = builtin.and_then(Value::as_str);
    if b == Some("vanilla") || b == Some("") {
        return clear_sound(p, false);
    }
    if js::truthy(builtin) && b != Some("custom") {
        let name = js::to_string(builtin.unwrap());
        if let Some((id, label, file)) = builtin_file(p, &name) {
            let encoded = encode_active_sound(p, &file, &js::path_join(&p.root(), ACTIVE_SOUND));
            if !js::truthy(encoded.get("ok")) {
                return Ok(encoded);
            }
            return commit_active_sound(p, json!(id), json!(label));
        }
        return apply_library_sound(p, &json!(name));
    }
    let file = js::or_empty(opts.get("filePath"));
    if b == Some("custom") && file.is_empty() {
        let state = load_state(p);
        let last = state["customSounds"].as_array().unwrap().last().cloned();
        return match last.filter(|l| js::truthy(Some(l))) {
            Some(l) => apply_library_sound(p, l.get("id").unwrap_or(&Value::Null)),
            None => Ok(json!({ "ok": false, "needsPick": true, "message": "Pick a custom sound to save." })),
        };
    }
    if file.is_empty() || !exists(&file) {
        return Ok(json!({ "ok": false, "needsPick": true, "message": "Pick an MP3, WAV, or OGG." }));
    }
    let duration = probe_duration(p, &file);
    let wants_clip = duration.is_none_or(|d| d > CLIP_SEC + 0.05);
    let clip = opts.get("clipStart");
    if wants_clip && (clip.is_none_or(Value::is_null) || clip == Some(&json!(""))) {
        let name = opts.get("title").filter(|v| js::truthy(Some(v))).cloned().unwrap_or(json!(js::win32_basename(&file)));
        return Ok(json!({
            "ok": true, "needsClip": true, "duration": duration, "clipSeconds": CLIP_SEC, "clipFile": file, "clipName": name,
            "message": format!("Pick a {}s clip, then add it.", js::number_to_string(CLIP_SEC)),
        }));
    }
    let max_start = duration.map_or(1e9, |d| js::max(0.0, d - CLIP_SEC));
    let raw = js::to_number(clip);
    let start = js::min(js::max(0.0, if raw.is_nan() { 0.0 } else { raw }), max_start);

    // storeCustomSound
    let base = js::win32_basename(&file);
    let ext = match base.rfind('.') {
        Some(i) if i > 0 => base[i..].to_lowercase(),
        _ => String::new(),
    };
    mkdir_p(&js::path_join(&p.root(), "customs"))?;
    if ![".ogg", ".wav", ".mp3", ".flac", ".m4a"].contains(&ext.as_str()) {
        return Ok(json!({ "ok": false, "message": "Use an MP3, WAV, or OGG sound." }));
    }
    let id = format!("c_{}", base36(clock::now_ms() as u64));
    let stored = format!(r"customs\{id}.ogg");
    let converted = convert_to_ogg(p, &file, &js::path_join(&p.root(), &stored), start, CLIP_SEC);
    if !js::truthy(converted.get("ok")) {
        return Ok(converted);
    }
    let mut state = load_state(p);
    let name = opts.get("title").filter(|v| js::truthy(Some(v))).cloned().unwrap_or(json!(base));
    state["customSounds"].as_array_mut().unwrap().push(json!({ "id": id, "name": name, "stored": stored }));
    state.insert("customStored".into(), json!(stored));
    state.insert("customName".into(), name.clone());
    save_state(p, &state)?;
    atomic_copy(&js::path_join(&p.root(), &stored), &js::path_join(&p.root(), ACTIVE_SOUND))?;
    commit_active_sound(p, json!(id), name)
}

/// Back to the vanilla pop sound (`forget` also deletes the saved custom sound).
pub fn clear_sound(p: &Paths, forget: bool) -> Res<Value> {
    let mut state = load_state(p);
    let active_id = state.get("soundId").cloned().unwrap_or(Value::Null);
    let mut removed: Option<Value> = None;
    if forget && js::truthy(Some(&active_id)) {
        let sounds = state["customSounds"].as_array().cloned().unwrap_or_default();
        if let Some(entry) = sounds.iter().find(|s| js::truthy(Some(s)) && s.get("id") == Some(&active_id)).cloned() {
            let kept: Vec<Value> = sounds.into_iter().filter(|s| js::truthy(Some(s)) && s.get("id") != Some(&active_id)).collect();
            state.insert("customSounds".into(), json!(kept));
            rm_quiet(&p.stored(entry.get("stored").unwrap_or(&Value::Null)));
            if state.get("customStored") == entry.get("stored") {
                state.insert("customStored".into(), Value::Null);
            }
            if state.get("customName") == entry.get("name") {
                state.insert("customName".into(), Value::Null);
            }
            removed = Some(entry);
        }
    }
    state.insert("soundStored".into(), Value::Null);
    state.insert("soundName".into(), Value::Null);
    state.insert("soundId".into(), Value::Null);
    let active = pack_active(p, &state);
    state.insert("enabled".into(), json!(active));
    save_state(p, &state)?;
    rebuild_pack(p)?;
    if !active {
        enable_pack_in_options(&p.xclient(), false);
    }
    let message = match removed {
        Some(r) => format!("Removed pop sound · {}.", r.get("name").filter(|v| js::truthy(Some(v))).map_or("Custom".into(), js::to_string)),
        None => "Totem pop sound reset to vanilla.".into(),
    };
    with_message(p, message)
}

/// Launch step: repair, refresh, and turn the pack on or off in the game's options.
pub fn ensure_totem_pack(p: &Paths, game_dir: &str) -> Res<Value> {
    repair_stored_texture(p);
    refresh_x_totem(p)?;
    let state = load_state(p);
    if state.get("soundId").and_then(Value::as_str) == Some("oof") {
        if let Some((_, _, file)) = builtin_file(p, "oof") {
            encode_active_sound(p, &file, &js::path_join(&p.root(), ACTIVE_SOUND));
        }
    }
    let dir = if game_dir.is_empty() { p.xclient() } else { game_dir.to_string() };
    if !pack_active(p, &state) {
        enable_pack_in_options(&dir, false);
        return Ok(json!({ "ok": true, "enabled": false }));
    }
    rebuild_pack(p)?;
    enable_pack_in_options(&dir, true);
    Ok(json!({ "ok": true, "enabled": true }))
}
