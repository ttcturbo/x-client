//! Port of electron/gameFont.cjs: the in-game font, as a resource pack in
//! `%APPDATA%\.xclient\resourcepacks\X-Client-Font` plus the matching options.txt lines.
//!
//! The bundled pixel font ships as a pre-baked bitmap (assets/fonts/puffy_pixel.png). Node
//! re-bakes it with a canvas when the .ttf is newer; that is a build step, not ported: the Rust
//! side uses the shipped bitmap.

use crate::{clock, js, privacy, resource_packs};
use serde_json::{Map, Value, json};
use std::path::Path;

const PACK_FOLDER: &str = "X-Client-Font";
pub const DEFAULT_FONT_ID: &str = "minecraft";

fn pack_entry() -> String {
    format!("file/{PACK_FOLDER}")
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Vanilla,
    Unicode,
    Bundled,
    System,
}

struct Font {
    id: &'static str,
    title: &'static str,
    description: &'static str,
    file: Option<&'static str>,
    kind: Kind,
}

const fn f(id: &'static str, title: &'static str, description: &'static str, file: Option<&'static str>, kind: Kind) -> Font {
    Font { id, title, description, file, kind }
}

const CATALOG: &[Font] = &[
    f("minecraft", "Minecraft", "Vanilla default font", None, Kind::Vanilla),
    f("unicode", "Unicode", "Force Unicode font", None, Kind::Unicode),
    f("puffy", "Puffy Pixel", "Soft chunky pixel font", Some("puffy_pixel.ttf"), Kind::Bundled),
    f("segoe", "Segoe UI", "Clean Windows UI font", Some("segoeui.ttf"), Kind::System),
    f("arial", "Arial", "Classic sans-serif", Some("arial.ttf"), Kind::System),
    f("verdana", "Verdana", "Wide readable sans", Some("verdana.ttf"), Kind::System),
    f("tahoma", "Tahoma", "Compact UI sans", Some("tahoma.ttf"), Kind::System),
    f("georgia", "Georgia", "Serif, book-like", Some("georgia.ttf"), Kind::System),
    f("consolas", "Consolas", "Monospace HUD look", Some("consola.ttf"), Kind::System),
    f("comic", "Comic", "Casual rounded", Some("comic.ttf"), Kind::System),
    f("impact", "Impact", "Heavy display", Some("impact.ttf"), Kind::System),
];

/// The glyph rows of the baked bitmap, as electron/assets/fonts/bakePixelFont.cjs lists them
/// (rows 4, 7, 12 and 15 are not 16 wide there either).
const CHAR_ROWS: [&str; 16] = [
    "\u{0}\u{1}\u{2}\u{3}\u{4}\u{5}\u{6}\u{7}\u{8}\t\n\u{b}\u{c}\r\u{e}\u{f}",
    " !\"#$%&'()*+,-./",
    "0123456789:;<=>?",
    "@ABCDEFGHIJKLMNO",
    " PQRSTUVWXYZ[\\]^_",
    "`abcdefghijklmno",
    " pqrstuvwxyz{|}~",
    "¦ÇüéâäàåçêëèïîìÄÅ",
    "ÉæÆôöòûùÿÖÜø£Ø×ƒ",
    "áíóúñÑªº¿®¬½¼¡«»",
    "░▒▓│┤╡╢╖╕╣║╗╝╜╛┐",
    "└┴┬├─┼╞╟╚╔╝╣╦╩╬╠",
    "═╬╧╨╤╥╙╘╒╓╫╪┘┌",
    "█▄▌▐▀αßΓπΣσµτΦΘΩ",
    "δ∞φε∩≡±≥≤⌠⌡÷≈°∙·",
    "√ⁿ²■ ",
];

/// Where things live: the app data folder, the folder that holds `assets\fonts` (the Electron
/// app's own folder), and Windows' font folder.
pub struct FontPaths {
    pub app_data: String,
    pub electron_dir: String,
}

impl FontPaths {
    fn xclient(&self) -> String {
        js::path_join(&self.app_data, ".xclient")
    }
    fn pack_dir(&self) -> String {
        js::path_join(&self.xclient(), &format!(r"resourcepacks\{PACK_FOLDER}"))
    }
    fn bundled(&self, file: &str) -> String {
        js::path_join(&self.electron_dir, &format!(r"assets\fonts\{file}"))
    }
    fn source(&self, font: &Font) -> String {
        let file = font.file.unwrap_or("");
        if font.kind == Kind::Bundled { self.bundled(file) } else { windows_font_path(file) }
    }
}

fn windows_font_path(file: &str) -> String {
    let windir = std::env::var("WINDIR").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| r"C:\Windows".into());
    js::path_join(&windir, &format!(r"Fonts\{file}"))
}

fn exists(p: &str) -> bool {
    Path::new(p).exists()
}

fn find(id: &str) -> Option<&'static Font> {
    CATALOG.iter().find(|f| f.id == id)
}

pub fn load_font_id(p: &FontPaths) -> String {
    let file = js::path_join(&p.xclient(), "game-font.json");
    let raw = std::fs::read(&file).ok().and_then(|b| privacy::parse_utf8_json(&b));
    if let Some(raw) = raw {
        let id = raw.get("id").filter(|v| js::truthy(Some(v))).map_or_else(|| DEFAULT_FONT_ID.into(), js::to_string);
        if find(&id).is_some() {
            return id;
        }
    }
    DEFAULT_FONT_ID.into()
}

pub fn list_fonts(p: &FontPaths) -> Value {
    Value::Array(
        CATALOG
            .iter()
            .map(|f| {
                let mut m = Map::new();
                m.insert("id".into(), json!(f.id));
                m.insert("title".into(), json!(f.title));
                m.insert("description".into(), json!(f.description));
                if let Some(file) = f.file {
                    m.insert("file".into(), json!(file));
                }
                let kind = match f.kind {
                    Kind::Vanilla => Some("vanilla"),
                    Kind::Unicode => Some("unicode"),
                    Kind::Bundled => Some("bundled"),
                    Kind::System => None,
                };
                if let Some(k) = kind {
                    m.insert("kind".into(), json!(k));
                }
                let available = match f.kind {
                    Kind::Vanilla | Kind::Unicode => true,
                    _ => f.file.is_some_and(|_| exists(&p.source(f))),
                };
                m.insert("available".into(), json!(available));
                Value::Object(m)
            })
            .collect(),
    )
}

/// Drop this pack from the `incompatibleResourcePacks` line, if that line is a JSON array.
fn strip_incompatible(text: &str) -> String {
    let Some((start, end, raw)) = resource_packs::find_line(text, "incompatibleResourcePacks") else {
        return text.to_string();
    };
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(raw) else { return text.to_string() };
    let entry = pack_entry();
    let next: Vec<Value> = items.into_iter().filter(|x| js::to_string(x) != entry).collect();
    format!("{}incompatibleResourcePacks:{}{}", &text[..start], js::stringify(&Value::Array(next), 0), &text[end..])
}

fn set_force_unicode(text: &str, on: bool) -> String {
    let line = format!("forceUnicodeFont:{on}");
    match resource_packs::find_line(text, "forceUnicodeFont") {
        Some((start, end, _)) => format!("{}{line}{}", &text[..start], &text[end..]),
        None => format!("{}\n{line}\n", js::trim_end(text)),
    }
}

fn io_err(e: std::io::Error, syscall: &str, p: &str) -> String {
    js::fs_error_message(&e, syscall, p)
}

fn mkdir_p(dir: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| io_err(e, "mkdir", dir))
}

fn write(file: &str, text: &str) -> Result<(), String> {
    std::fs::write(file, text).map_err(|e| io_err(e, "open", file))
}

fn write_options(game_dir: &str, enable_pack: bool, unicode: bool) -> Result<(), String> {
    let file = js::path_join(game_dir, "options.txt");
    let text = if exists(&file) { std::fs::read(&file).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default() } else { String::new() };
    let text = resource_packs::set_pack_selected(&text, &pack_entry(), enable_pack);
    let text = strip_incompatible(&text);
    let mut text = set_force_unicode(&text, unicode);
    mkdir_p(game_dir)?;
    if !text.ends_with('\n') {
        text.push('\n');
    }
    write(&file, &text)
}

fn copy(src: &str, dest: &str) -> Result<(), String> {
    std::fs::copy(src, dest).map(|_| ()).map_err(|e| io_err(e, "copyfile", src))
}

fn pixel_font_default_json(png: &str) -> Value {
    json!({ "providers": [
        { "type": "bitmap", "file": "xclienthud:font/x_mark.png", "ascent": 8, "height": 8, "chars": ["\u{E000}"] },
        { "type": "reference", "id": "minecraft:include/space" },
        { "type": "bitmap", "file": format!("xclientfont:{png}"), "ascent": 7, "height": 8, "chars": CHAR_ROWS },
        { "type": "reference", "id": "minecraft:include/unifont" },
    ]})
}

fn write_pack(p: &FontPaths, font: &Font) -> Result<(), String> {
    let dir = p.pack_dir();
    let font_dir = js::path_join(&dir, r"assets\xclientfont\font");
    let mc_font_dir = js::path_join(&dir, r"assets\minecraft\font");
    mkdir_p(&font_dir)?;
    mkdir_p(&mc_font_dir)?;
    let meta = json!({ "pack": {
        "pack_format": 64,
        "min_format": 15,
        "max_format": 99,
        "supported_formats": { "min_inclusive": 15, "max_inclusive": 99 },
        "description": format!("X Client font · {}", font.title),
    }});
    write(&js::path_join(&dir, "pack.mcmeta"), &js::stringify(&meta, 2))?;
    let providers = if font.kind == Kind::Bundled {
        let file = font.file.unwrap_or("");
        let ttf = p.bundled(file);
        if !exists(&ttf) {
            return Err(format!("Missing bundled font: {file}"));
        }
        let png_name = js::regex(r"\.ttf$", true).replace(file, ".png").into_owned();
        let png = p.bundled(&png_name);
        if !exists(&png) {
            return Err(format!("Missing baked bitmap font: {png_name}"));
        }
        copy(&png, &js::path_join(&font_dir, js::win32_basename(&png)))?;
        pixel_font_default_json(js::win32_basename(&png))
    } else {
        copy(&p.source(font), &js::path_join(&font_dir, "game.ttf"))?;
        json!({ "providers": [
            { "type": "bitmap", "file": "xclienthud:font/x_mark.png", "ascent": 8, "height": 8, "chars": ["\u{E000}"] },
            { "type": "reference", "id": "minecraft:include/space" },
            { "type": "ttf", "file": "xclientfont:game.ttf", "shift": [0, 0.5], "size": 11.0, "oversample": 4.0, "skip": "" },
            { "type": "reference", "id": "minecraft:include/unifont" },
        ]})
    };
    write(&js::path_join(&mc_font_dir, "default.json"), &js::stringify(&providers, 2))
}

fn remove_pack(p: &FontPaths) {
    let dir = p.pack_dir();
    match std::fs::symlink_metadata(&dir) {
        Ok(m) if m.is_dir() => {
            let _ = std::fs::remove_dir_all(&dir);
        }
        Ok(_) => {
            let _ = std::fs::remove_file(&dir);
        }
        Err(_) => {}
    }
}

fn request_reload(p: &FontPaths) {
    let body = js::stringify(&json!({ "updatedAt": clock::now_ms(), "reason": "font" }), 0);
    let _ = std::fs::write(js::path_join(&p.xclient(), "totem-reload.json"), body);
}

/// Switch the in-game font. `font_id` is whatever the renderer sent; unknown ids mean vanilla.
pub fn apply_font(p: &FontPaths, font_id: Option<&Value>) -> Result<Value, String> {
    let font = font_id.and_then(Value::as_str).and_then(find).unwrap_or(&CATALOG[0]);
    let game_dir = p.xclient();
    match font.kind {
        Kind::Vanilla | Kind::Unicode => {
            remove_pack(p);
            write_options(&game_dir, false, font.kind == Kind::Unicode)?;
        }
        _ => {
            let src = p.source(font);
            if font.file.is_none() || src.is_empty() || !exists(&src) {
                return Ok(json!({ "ok": false, "id": load_font_id(p), "message": format!("{} is not installed on this PC.", font.title) }));
            }
            write_pack(p, font)?;
            write_options(&game_dir, true, false)?;
        }
    }
    mkdir_p(&game_dir)?;
    write(&js::path_join(&game_dir, "game-font.json"), &js::stringify(&json!({ "id": font.id, "updatedAt": clock::now_ms() }), 2))?;
    request_reload(p);
    let message = if font.kind == Kind::Unicode {
        "Unicode font applied. Rejoin or press F3+T if it does not refresh."
    } else {
        "In-game font updated. Press F3+T if chat does not refresh."
    };
    Ok(json!({ "ok": true, "id": font.id, "fonts": list_fonts(p), "message": message }))
}

pub fn get_font_state(p: &FontPaths) -> Value {
    json!({ "id": load_font_id(p), "fonts": list_fonts(p) })
}
