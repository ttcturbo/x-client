//! Parity calls for performance (settings, JVM args, options.txt and Sodium tweaks).

use serde_json::{Value, json};
use xclient_core::{clock, cosmetics, http, js, totem, performance as perf, shaders, skindex, skinmc_capes};

const NOW: f64 = 1_760_000_000_000.0;

pub fn handles(name: &str) -> bool {
    name.starts_with("performance.") || name.starts_with("shaders.") || name.starts_with("skindex.") || name.starts_with("skinmcCapes.") || name.starts_with("cosmetics.") || name.starts_with("totem.")
}

pub fn call(name: &str, args: &[Value]) -> Result<Value, String> {
    clock::set_test_now(Some(NOW));
    if name.starts_with("shaders.") {
        return shaders_call(name, args);
    }
    if name.starts_with("skindex.") {
        return skindex_call(name, args);
    }
    if name.starts_with("cosmetics.") {
        return cosmetics_call(name, args);
    }
    if name.starts_with("totem.") {
        return totem_call(name, args);
    }
    if name.starts_with("skinmcCapes.") {
        let s = |i: usize| js::or_empty(args.get(i));
        let o = args.first().cloned().unwrap_or(json!({}));
        return Ok(match name {
            "skinmcCapes.parse" => json!(skinmc_capes::parse_skinmc_capes(&s(0))),
            "skinmcCapes.listUrl" => json!(skinmc_capes::list_url(o.get("query"), o.get("page"))),
            "skinmcCapes.detectHasMore" => json!(skinmc_capes::detect_has_more(&s(0), args.get(1))),
            "skinmcCapes.isChallenge" => json!(skinmc_capes::is_challenge_html(&s(0))),
            "skinmcCapes.search" => {
                let html = s(1);
                skinmc_capes::search_skinmc_capes(&o, &|_| Ok(html.clone()))?
            }
            other => return Err(format!("unknown fn {other}")),
        });
    }
    let s = |i: usize| js::or_empty(args.get(i));
    let opt = |i: usize, k: &str| args.get(i).and_then(|o| o.get(k)).cloned();
    let threw = |_| "threw".to_string();
    Ok(match name {
        "performance.clientJvmArgs" => json!(perf::client_jvm_args()),
        "performance.isPerformanceModJar" => json!(perf::is_performance_mod_jar(&s(0))),
        "performance.loadSettings" => perf::get_status(&s(0)),
        "performance.saveSettings" => perf::save_settings(&s(0), args.get(1).unwrap_or(&json!({}))),
        // load, then save each patch in turn (module state carries over, as in the app)
        "performance.script" => {
            let mut out = vec![perf::get_status(&s(0))];
            for patch in args.get(1).and_then(Value::as_array).cloned().unwrap_or_default() {
                out.push(perf::save_settings(&s(0), &patch));
            }
            json!(out)
        }
        "performance.mergeJvmArgs" => json!(perf::merge_jvm_args(args.first(), js::truthy(opt(1, "enabled").as_ref()))),
        "performance.boostedMinMemory" => json!(perf::boosted_min_memory(args.first())),
        "performance.boostedMaxMemory" => json!(perf::boosted_max_memory(args.first(), js::to_number(args.get(1)))),
        "performance.boostEnv" => perf::boost_env(args.first()),
        "performance.applyVideoOptions" => {
            let enabled = js::truthy(opt(1, "enabled").as_ref());
            let apply = opt(1, "applyVideo") != Some(Value::Bool(false));
            perf::apply_video_options(&s(0), enabled, apply).map_err(threw)?
        }
        "performance.applySodiumStutterFixes" => perf::apply_sodium_stutter_fixes(&s(0)),
        "performance.applyCameraStutterFixes" => perf::apply_camera_stutter_fixes(&s(0)).map_err(threw)?,
        other => return Err(format!("unknown fn {other}")),
    })
}

fn shaders_call(name: &str, args: &[Value]) -> Result<Value, String> {
    let rt = http::runtime();
    let s = |i: usize| js::or_empty(args.get(i));
    let game = || js::path_join(&s(0), ".xclient");
    let threw = |_| "threw".to_string();
    Ok(match name {
        "shaders.reset" => {
            http::reset_net_state();
            Value::Null
        }
        "shaders.list" => shaders::list_shaders(&s(0)).map_err(threw)?,
        "shaders.menuState" => shaders::shader_menu_state(&s(0)).map_err(threw)?,
        "shaders.setActive" => {
            let n = args.get(1).filter(|v| js::truthy(Some(v))).map(js::to_string);
            shaders::set_active_shader(&s(0), n.as_deref()).map_err(threw)?
        }
        "shaders.addFiles" => json!(shaders::add_shader_files(&s(0), args.get(1).and_then(Value::as_array).map_or(&[][..], |v| v)).map_err(threw)?),
        "shaders.download" => match rt.block_on(shaders::download_shader(&s(0), &s(1))) {
            Ok(v) => v,
            Err(e) => json!({ "error": e }),
        },
        "shaders.ensure" => {
            let o = args.get(1).cloned().unwrap_or(json!({}));
            let mut logs = Vec::new();
            let r = rt.block_on(shaders::ensure_shader_loader(&game(), o.get("mcVersion"), o.get("loader"), js::truthy(o.get("force")), &mut |l| logs.push(l)));
            match r {
                Ok(v) => json!({ "result": v, "logs": logs }),
                Err(shaders::LoaderError::Cancelled) => json!({ "error": "cancelled", "logs": logs }),
                Err(shaders::LoaderError::Fs(_)) => json!({ "error": "threw", "logs": logs }),
            }
        }
        "shaders.irisKey" => shaders::iris_key(&s(0), &s(1)).map_err(threw)?,
        "shaders.keeps" => json!(shaders::keeps_shader_loader(&game(), &s(1))),
        "shaders.satisfies" => json!(shaders::satisfies(&s(0), args.get(1))),
        "shaders.compare" => json!(shaders::compare_versions(&s(0), &s(1))),
        other => return Err(format!("unknown fn {other}")),
    })
}

fn skindex_call(name: &str, args: &[Value]) -> Result<Value, String> {
    let s = |i: usize| js::or_empty(args.get(i));
    let kind = |i: usize| if args.get(i).and_then(Value::as_str) == Some("cape") { "cape" } else { "skin" };
    Ok(match name {
        "skindex.parse" => json!(skindex::parse_skindex_html(&s(0), kind(1))),
        "skindex.listUrl" => {
            let o = args.first().cloned().unwrap_or(json!({}));
            let k = if o.get("kind").is_none() { "skin" } else { o.get("kind").and_then(Value::as_str).unwrap_or("") };
            json!(skindex::list_url(o.get("query"), o.get("page"), k))
        }
        "skindex.detectHasMore" => json!(skindex::detect_has_more(&s(0), args.get(1), &s(2), args.get(3))),
        "skindex.search" => {
            let html = s(1);
            skindex::search_skindex(args.first().unwrap_or(&json!({})), &|_| Ok(html.clone())).map_err(|e| e)?
        }
        other => return Err(format!("unknown fn {other}")),
    })
}

/// `[dir, opts]` with `<dir>\appdata` and `<dir>\electron` (assets\x-client-cape.png).
fn cosmetics_call(name: &str, args: &[Value]) -> Result<Value, String> {
    let rt = http::runtime();
    let dir = js::or_empty(args.first());
    let p = cosmetics::Paths { app_data: js::path_join(&dir, "appdata"), electron_dir: js::path_join(&dir, "electron") };
    let empty = json!({});
    let o = args.get(1).unwrap_or(&empty);
    let threw = |_| "threw".to_string();
    Ok(match name {
        "cosmetics.list" => cosmetics::list_cosmetics(&p).map_err(threw)?,
        "cosmetics.importFile" => cosmetics::import_cosmetic_file(&p, o).map_err(threw)?,
        "cosmetics.update" => cosmetics::update_cosmetic(&p, o).map_err(threw)?,
        "cosmetics.remove" => cosmetics::remove_cosmetic(&p, o).map_err(threw)?,
        "cosmetics.importUrl" => rt.block_on(cosmetics::import_from_url(&p, o)).unwrap_or_else(|e| json!({ "threw": e })),
        "cosmetics.importModrinth" => rt.block_on(cosmetics::import_from_modrinth(&p, o)).unwrap_or_else(|e| {
            let known = ["Download failed", "TRANSPORT", "aborted", "Too many"].iter().any(|k| e.contains(k));
            json!({ "threw": if known { e } else { "threw".into() } })
        }),
        other => return Err(format!("unknown fn {other}")),
    })
}

/// `[dir, opts]`: `<dir>\appdata`, `<dir>\electron\assets`; ffmpeg where Node's ffmpeg-static says.
fn totem_call(name: &str, args: &[Value]) -> Result<Value, String> {
    let rt = http::runtime();
    let dir = js::or_empty(args.first());
    let repo = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    let p = totem::Paths {
        app_data: js::path_join(&dir, "appdata"),
        electron_dir: js::path_join(&dir, "electron"),
        bundled_ffmpeg: Some(js::path_join(&repo, r"node_modules\ffmpeg-static\ffmpeg.exe")),
    };
    let empty = json!({});
    let o = args.get(1).unwrap_or(&empty);
    let threw = |_| "threw".to_string();
    Ok(match name {
        "totem.getTotem" => totem::public_state(&p).map_err(threw)?,
        "totem.listPackTotems" => totem::list_pack_totems(&p),
        "totem.applyTexture" => totem::apply_texture(&p, o).map_err(threw)?,
        "totem.applyTextureFromUrl" => rt.block_on(totem::apply_texture_from_url(&p, o)).map_err(threw)?,
        "totem.applyXTotem" => totem::apply_x_totem(&p).map_err(threw)?,
        "totem.clearTotem" => totem::clear_totem(&p).map_err(threw)?,
        "totem.applySound" => totem::apply_sound(&p, o).map_err(threw)?,
        "totem.probeSound" => totem::probe_sound(&p, o),
        "totem.previewClip" => totem::preview_clip(&p, o).map_err(threw)?,
        "totem.loadAudioFile" => totem::load_audio_file(o),
        "totem.clearSound" => totem::clear_sound(&p, js::truthy(o.get("forget"))).map_err(threw)?,
        "totem.ensureTotemPack" => totem::ensure_totem_pack(&p, &js::or_empty(args.get(1))).map_err(threw)?,
        other => return Err(format!("unknown fn {other}")),
    })
}
