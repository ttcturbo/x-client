//! Parity calls for privacy, appearance, capeGallery, elytraBake, xTotem, totemTexture,
//! hudBridgeInject and modSanitize. PNGs travel as base64; the harness decodes both sides'
//! PNGs with the original reader, so different (valid) compression still compares equal.

use serde_json::{Value, json};
use std::path::Path;
use xclient_core::png::PngError;
use xclient_core::{appearance, cape_gallery, clock, elytra_bake, hud_bridge, js, mod_sanitize, privacy, totem_texture, x_totem};

fn s(args: &[Value], i: usize) -> String {
    js::or_empty(args.get(i))
}

fn b64(v: &[u8]) -> Value {
    json!(cape_gallery::base64(v))
}

fn unb64(text: &str) -> Vec<u8> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let digits: Vec<u32> = text.bytes().filter_map(val).collect();
    let mut out = Vec::new();
    for chunk in digits.chunks(4) {
        let mut n = 0u32;
        for (i, d) in chunk.iter().enumerate() {
            n |= d << (18 - 6 * i);
        }
        let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        out.extend_from_slice(&bytes[..chunk.len().saturating_sub(1)]);
    }
    out
}

fn png_err(e: PngError) -> String {
    match e {
        PngError::NotPng | PngError::Unsupported => e.to_string(),
        PngError::Corrupt(_) => "corrupt".into(),
    }
}

fn opt_dir(args: &[Value], i: usize) -> Option<String> {
    args.get(i).and_then(Value::as_str).map(str::to_string)
}

pub fn call(name: &str, args: &[Value]) -> Result<Value, String> {
    let arg = |i: usize| args.get(i);
    Ok(match name {
        "privacy.loadPrivacy" => privacy::load_privacy(opt_dir(args, 0).as_deref().map(Path::new)),
        "privacy.isLocalOnly" => json!(privacy::is_local_only(opt_dir(args, 0).as_deref().map(Path::new))),
        "privacy.savePrivacy" => privacy::save_privacy(opt_dir(args, 0).as_deref().map(Path::new), arg(1))?,

        "appearance.loadAppearance" => appearance::load_appearance(Path::new(&s(args, 0))),
        "appearance.saveAppearance" => appearance::save_appearance(Path::new(&s(args, 0)), arg(1)),
        "appearance.palette" => appearance::accent_palette(arg(0)),

        "capeGallery.searchCapeGallery" => {
            let gallery = js::path_join(&s(args, 0), r"electron\assets\capes");
            cape_gallery::search_cape_gallery(Path::new(&gallery), arg(1).unwrap_or(&json!({})))?
        }

        "elytraBake.readPngRgba" => {
            let img = xclient_core::png::read_png_rgba(&unb64(&s(args, 0))).map_err(png_err)?;
            json!({ "width": img.width, "height": img.height, "rgba": b64(&img.rgba) })
        }
        "elytraBake.bakeElytraPng" => b64(&elytra_bake::bake_elytra_png(&unb64(&s(args, 0))).map_err(png_err)?),
        "elytraBake.bakeElytraFile" => {
            let dest = opt_dir(args, 1);
            elytra_bake::bake_elytra_file(Path::new(&s(args, 0)), dest.as_deref().map(Path::new)).map_err(|e| {
                if e.starts_with("Not a PNG") || e.starts_with("Unsupported") { e } else { "corrupt".into() }
            })?;
            json!(dest.unwrap_or_else(|| s(args, 0)))
        }

        "xTotem.generateXTotem" => {
            let t = x_totem::generate_x_totem(&js::or_empty(arg(0)));
            json!({ "png": b64(&t.png), "mcmeta": t.mcmeta, "frames": t.frames })
        }

        "totemTexture.toTotemItemPng" | "totemTexture.needsTotemFix" | "totemTexture.punchTransparentPng" => {
            let template = js::path_join(&s(args, 0), r"assets\totem-item.png");
            let png = unb64(&s(args, 1));
            match name {
                "totemTexture.needsTotemFix" => json!(totem_texture::needs_totem_fix(&png)),
                "totemTexture.punchTransparentPng" => b64(&totem_texture::punch_transparent_png(&png).map_err(png_err)?),
                _ => b64(&totem_texture::to_totem_item_png(&png, Path::new(&template)).map_err(png_err)?),
            }
        }

        "hudBridgeInject.script" => hud_script(args),

        "modSanitize.versionScore" => num(mod_sanitize::version_score(&s(args, 0))),
        "modSanitize.isProtectedJar" => json!(mod_sanitize::is_protected_jar(&s(args, 0))),
        "modSanitize.rangeWrongFor" => json!(mod_sanitize::range_wrong_for(&s(args, 0), &s(args, 1))),
        "modSanitize.filenameWrongFor" => json!(mod_sanitize::filename_wrong_for(&s(args, 0), &s(args, 1))),
        "modSanitize.minecraftDepWrongFor" => json!(mod_sanitize::minecraft_dep_wrong_for(&s(args, 0), &s(args, 1))),
        "modSanitize.readFabricMod" => mod_sanitize::read_fabric_mod(&s(args, 0)),
        // Not a Node call: writes the jar cache now, for the cross-read check in cache-check.cjs.
        "modSanitize.flushMetaCache" => {
            mod_sanitize::flush_meta_cache();
            Value::Null
        }
        "modSanitize.jarWrongForMcVersion" => json!(mod_sanitize::jar_wrong_for_mc_version(&s(args, 0), &s(args, 1), &s(args, 2))),
        "modSanitize.sanitizeModsForVersion" => {
            let mut logs = Vec::new();
            let (disabled, enabled) =
                mod_sanitize::sanitize_mods_for_version(&s(args, 0), &s(args, 1), &js::template(arg(1)), &mut |m| logs.push(m));
            json!({ "result": { "disabled": disabled, "enabled": enabled }, "logs": logs })
        }
        other => return Err(format!("unknown fn {other}")),
    })
}

fn num(x: f64) -> Value {
    serde_json::Number::from_f64(x).map_or(Value::Null, Value::Number)
}

/// `[electronDir, appData, gameDir, ops]`, each op `[name, ...args]`.
fn hud_script(args: &[Value]) -> Value {
    let (electron, app_data, game) = (s(args, 0), s(args, 1), s(args, 2));
    let ops = args.get(3).and_then(Value::as_array).cloned().unwrap_or_default();
    let out: Vec<Value> = ops
        .iter()
        .map(|op| {
            let a = op.as_array().cloned().unwrap_or_default();
            let at = |i: usize| a.get(i);
            match a.first().and_then(Value::as_str).unwrap_or_default() {
                "setNow" => {
                    clock::set_test_now(at(1).and_then(Value::as_f64));
                    Value::Null
                }
                "ensure" => {
                    let opts = at(1).cloned().unwrap_or(json!({}));
                    let mut logs = Vec::new();
                    match hud_bridge::ensure_hud_bridge_mods(&electron, &app_data, &game, opts.get("mcVersion"), opts.get("loader"), &mut |m| logs.push(m)) {
                        Ok(result) => json!({ "result": result, "logs": logs }),
                        Err(_) => json!({ "error": "threw", "logs": logs }),
                    }
                }
                "syncOverlayLocks" => {
                    hud_bridge::sync_overlay_locks(&app_data);
                    Value::Null
                }
                "writeSessionBridge" => {
                    hud_bridge::write_session_bridge(&app_data, at(1));
                    Value::Null
                }
                "readArmorBridge" => hud_bridge::read_armor_bridge(&app_data),
                "readFpsBridge" => hud_bridge::read_fps_bridge(&app_data),
                "isHudBridgeMod" => json!(hud_bridge::is_hud_bridge_mod(at(1))),
                "fabricHudSupported" => json!(hud_bridge::fabric_hud_supported(at(1), at(2))),
                other => json!({ "error": format!("unknown op {other}") }),
            }
        })
        .collect();
    Value::Array(out)
}
