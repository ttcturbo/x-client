//! Port of electron/appearance.cjs: UI scale, accent colour and clock preferences
//! (`.xclient/appearance.json`), plus the accent palette derived from the colour.
//!
//! The Electron app turns the palette into a JS snippet for the renderer; the GPUI app uses
//! the values directly, so this returns them (`accent_palette`).

use crate::js;
use crate::privacy::parse_utf8_json;
use serde_json::{Map, Value, json};
use std::path::{Path, PathBuf};

pub const DEFAULT_ACCENT: &str = "#a855f7";

pub fn appearance_path(app_data: &Path) -> PathBuf {
    app_data.join(".xclient").join("appearance.json")
}

fn defaults() -> Value {
    json!({ "uiScale": 100, "accentColor": DEFAULT_ACCENT, "accentMode": "solid", "militaryTime": false })
}

fn is_hex(s: &str, n: usize) -> bool {
    s.len() == n + 1 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// `normalizeHex(input)`: `#rrggbb` or `#rgb` (lower-cased), anything else the default.
pub fn normalize_hex(input: Option<&Value>) -> String {
    let raw = js::or_empty(input);
    let raw = js::trim(&raw);
    if is_hex(raw, 6) {
        return raw.to_ascii_lowercase();
    }
    if is_hex(raw, 3) {
        let b = raw.as_bytes();
        let (r, g, bl) = (b[1] as char, b[2] as char, b[3] as char);
        return format!("#{r}{r}{g}{g}{bl}{bl}").to_ascii_lowercase();
    }
    DEFAULT_ACCENT.into()
}

/// `typeof v === 'number' && Number.isFinite(v) ? clamp(round(v), 75, 125) : 100`
fn ui_scale(v: Option<&Value>) -> Value {
    match v.and_then(Value::as_f64) {
        Some(x) if x.is_finite() => num(js::min(125.0, js::max(75.0, js::round(x)))),
        _ => json!(100),
    }
}

fn num(x: f64) -> Value {
    serde_json::Number::from_f64(x).map_or(Value::Null, Value::Number)
}

pub fn load_appearance(app_data: &Path) -> Value {
    let file = appearance_path(app_data);
    if !file.exists() {
        return defaults();
    }
    let Some(raw) = std::fs::read(&file).ok().and_then(|b| parse_utf8_json(&b)) else { return defaults() };
    if raw.is_null() {
        return defaults();
    }
    let accent = if js::truthy(raw.get("accentColor")) { raw.get("accentColor").cloned() } else { Some(json!(DEFAULT_ACCENT)) };
    json!({
        "uiScale": ui_scale(raw.get("uiScale")),
        "accentColor": normalize_hex(accent.as_ref()),
        "accentMode": if raw.get("accentMode") == Some(&json!("rainbow")) { "rainbow" } else { "solid" },
        "militaryTime": js::truthy(raw.get("militaryTime")),
    })
}

/// `{ ...value }` own enumerable properties, for the values a JSON patch can be.
fn spread(into: &mut Map<String, Value>, v: Option<&Value>) {
    match v {
        Some(Value::Object(m)) => {
            for (k, val) in m {
                into.insert(k.clone(), val.clone());
            }
        }
        Some(Value::Array(items)) => {
            for (i, val) in items.iter().enumerate() {
                into.insert(i.to_string(), val.clone());
            }
        }
        // One property per UTF-16 unit; only whole characters are representable here.
        Some(Value::String(s)) => {
            for (i, c) in s.chars().enumerate() {
                into.insert(i.to_string(), json!(c.to_string()));
            }
        }
        _ => {}
    }
}

/// `saveAppearance(app, patch)`: unknown keys in the patch are kept and saved, like the
/// object spread in the original.
pub fn save_appearance(app_data: &Path, patch: Option<&Value>) -> Value {
    let Value::Object(mut next) = load_appearance(app_data) else { unreachable!() };
    spread(&mut next, patch);
    let ui = ui_scale(next.get("uiScale"));
    next.insert("uiScale".into(), ui);
    let accent = normalize_hex(next.get("accentColor"));
    next.insert("accentColor".into(), json!(accent));
    let mode = if next.get("accentMode") == Some(&json!("rainbow")) { "rainbow" } else { "solid" };
    next.insert("accentMode".into(), json!(mode));
    let military = js::truthy(next.get("militaryTime"));
    next.insert("militaryTime".into(), json!(military));
    let next = Value::Object(next);
    let file = appearance_path(app_data);
    if let Some(parent) = file.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&file, js::stringify(&next, 2));
    next
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgb {
    pub r: f64,
    pub g: f64,
    pub b: f64,
}

fn hex_to_rgb(hex: &str) -> Rgb {
    let h = &normalize_hex(Some(&json!(hex)))[1..];
    let p = |i: usize| f64::from(u8::from_str_radix(&h[i..i + 2], 16).unwrap());
    Rgb { r: p(0), g: p(2), b: p(4) }
}

fn mix_rgb(a: Rgb, b: Rgb, t: f64) -> Rgb {
    Rgb {
        r: js::round(a.r + (b.r - a.r) * t),
        g: js::round(a.g + (b.g - a.g) * t),
        b: js::round(a.b + (b.b - a.b) * t),
    }
}

fn rgb_to_hex(c: Rgb) -> String {
    let h = |n: f64| format!("{:02x}", n.clamp(0.0, 255.0) as u8);
    format!("#{}{}{}", h(c.r), h(c.g), h(c.b))
}

fn relative_luminance(c: Rgb) -> f64 {
    let lin = |v: f64| {
        let s = v / 255.0;
        if s <= 0.04045 { s / 12.92 } else { libm::pow((s + 0.055) / 1.055, 2.4) }
    };
    0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
}

fn on_accent_ink(c: Rgb) -> &'static str {
    if relative_luminance(c) > 0.38 { "#111113" } else { "#ffffff" }
}

/// The CSS variables `accentCssSnippet(prefs)` sets: `{ mode: "rainbow" }`, or the solid
/// palette (`--accent`, `--accent-bright`, ... as `accent`, `bright`, ...).
pub fn accent_palette(prefs: Option<&Value>) -> Value {
    let accent_raw = prefs.and_then(|p| p.get("accentColor"));
    let accent = normalize_hex(Some(&if js::truthy(accent_raw) { accent_raw.cloned().unwrap() } else { json!(DEFAULT_ACCENT) }));
    let rainbow = prefs.and_then(|p| p.get("accentMode")) == Some(&json!("rainbow"));
    if rainbow {
        return json!({ "mode": "rainbow" });
    }
    let rgb = hex_to_rgb(&accent);
    let white = Rgb { r: 255.0, g: 255.0, b: 255.0 };
    let black = Rgb { r: 0.0, g: 0.0, b: 0.0 };
    let bright = rgb_to_hex(mix_rgb(rgb, white, 0.28));
    let deep_rgb = mix_rgb(rgb, black, 0.28);
    let (r, g, b) = (rgb.r as u8, rgb.g as u8, rgb.b as u8);
    json!({
        "mode": "solid",
        "accent": accent,
        "bright": bright,
        "deep": rgb_to_hex(deep_rgb),
        "soft": format!("rgba({r}, {g}, {b}, 0.14)"),
        "rgb": format!("{r}, {g}, {b}"),
        "lineAccent": format!("rgba({r}, {g}, {b}, 0.45)"),
        "onAccent": on_accent_ink(rgb),
        "onAccentDeep": on_accent_ink(deep_rgb),
    })
}
