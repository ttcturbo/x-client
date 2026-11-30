//! Port of launchGame.cjs, part 6: pressing Play. `launch_x_client_game` runs the whole launch
//! (RAM and loader choice, the library sync, sign-in, capes, totems, discs, X Client's HUD mods,
//! mod cleanup, FPS Boost mods, shaders, Fabric API, Java, the Fabric profile, servers, extra
//! arguments, hooks, video settings) and starts the game through `mclc`, then hands it to
//! `game_session`. `launch_second_instance` starts another account's game next to it.
//!
//! The steps that are other modules go through `LaunchDeps` (the app's implementation calls the
//! ported modules), so the order, messages and early exits here can be checked on their own.

use crate::{game_log, game_session as gs, js, library_sync};
use serde_json::{Map, Value, json};
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub type BoxFuture<T> = Pin<Box<dyn Future<Output = T> + Send>>;
pub type Log = Arc<dyn Fn(String) + Send + Sync>;

/// What a launch needs from the rest of the launcher. Results are JSON as the Node modules
/// return them; `Err` is a thrown error's message.
pub trait LaunchDeps: Send + Sync {
    fn restore_options(&self, game_dir: &str) -> Vec<String>;
    /// FPS Boost: `(isEnabled, shouldInstallMods, getStatus().applyVideoSettings === true)`.
    fn perf_flags(&self) -> (bool, bool, bool);
    fn boosted_max_memory(&self, chosen: &str) -> String;
    fn boosted_min_memory(&self, max: &str, min: &str) -> String;
    fn apply_pending_mod_ops(&self, game_dir: &str) -> Vec<String>;
    fn sync_library(&self, game_dir: &str, library: &Value, mc: &str, loader: &str, log: Log) -> BoxFuture<Result<Value, library_sync::SyncError>>;
    fn get_launch_auth(&self, account_id: Option<Value>) -> BoxFuture<Value>;
    fn ensure_cape_provider(&self, game_dir: &str, mc: &str, log: Log) -> BoxFuture<Result<(), String>>;
    fn republish_active_cape(&self, uuid: &str, game_dir: &str, player: Option<Value>) -> BoxFuture<Result<Value, String>>;
    fn ensure_totem_pack(&self, game_dir: &str) -> Result<Value, String>;
    fn ensure_disc_pack(&self, game_dir: &str) -> BoxFuture<Result<Value, String>>;
    fn ensure_hud_bridge_mods(&self, game_dir: &str, mc: &str, loader: &str, log: Log) -> Result<Value, String>;
    fn set_launch_context(&self, mc: &str, loader: &str, fabric_hud: bool);
    fn sanitize_mods(&self, mods_dir: &str, mc: &str, log: Log) -> Result<(u32, u32), String>;
    fn sync_performance_mods(&self, game_dir: &str, mc: &str, loader: &str, wanted: &Value, enabled: bool, log: Log) -> BoxFuture<Result<Value, String>>;
    fn ensure_shader_loader(&self, game_dir: &str, mc: &str, loader: &str, log: Log) -> BoxFuture<Result<Value, String>>;
    fn ensure_fabric_api(&self, game_dir: &str, mc: &str, loader: &str, log: Log) -> BoxFuture<Result<Value, String>>;
    fn required_java_major(&self, mc: &str) -> i64;
    fn ensure_temurin25(&self, log: Log) -> BoxFuture<()>;
    fn java_requirement(&self, mc: &str) -> Value;
    fn find_java(&self, major: i64) -> Option<String>;
    fn java_major_version(&self, path: &str) -> u32;
    fn ensure_fabric_profile(&self, game_dir: &str, mc: &str) -> BoxFuture<Result<Value, String>>;
    fn normalize_address(&self, address: Option<&Value>) -> Option<String>;
    fn ensure_server_listed(&self, address: &str, name: &Value) -> BoxFuture<Result<(), String>>;
    fn save_last_server(&self, address: &str);
    fn set_connected_server(&self, address: Option<&str>);
    fn quick_play_for_version(&self, mc: &str, address: &str) -> Option<Value>;
    fn merge_jvm_args(&self, args: &[String], enabled: bool, java_major: u32) -> Vec<Value>;
    fn boost_env(&self, env: &Value, enabled: bool) -> Value;
    fn apply_video_options(&self, game_dir: &str) -> Result<(), String>;
    fn apply_camera_stutter_fixes(&self, game_dir: &str) -> Result<Value, String>;
    /// minecraft-launcher-core: `Some(pid)` once Java runs; `on_close(code)` when it exits, and
    /// also when the launch fails before Java (code 1).
    fn launch(&self, opts: Value, on_debug: Log, on_close: Arc<dyn Fn(Option<i64>) + Send + Sync>) -> BoxFuture<Result<Option<u32>, String>>;
    fn find_official_launcher(&self) -> Option<String>;
    /// Start the official launcher with `--workDir game_dir`, detached: its pid.
    fn spawn_official_launcher(&self, path: &str, game_dir: &str) -> Option<u32>;
    fn exists(&self, path: &str) -> bool {
        crate::cape_sync::exists(path)
    }
    fn free_memory(&self) -> f64;
    /// `process.kill(pid)`: a second game started after its launch was cancelled.
    fn kill(&self, pid: u32);
}

fn progress(percent: f64, message: &str) {
    game_log::broadcast_launch_progress(Some(&json!(percent)), Some(&json!(message)));
}

fn log(text: &str, level: &str) {
    game_log::log(text, level);
}

fn info_log() -> Log {
    Arc::new(|l: String| game_log::log(&l, "info"))
}

fn get<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    v.as_object().and_then(|m| m.get(k))
}

fn truthy(v: Option<&Value>) -> bool {
    js::truthy(v)
}

/// `{ ...a, ...b }` for two object values.
fn merge(a: Value, b: Value) -> Value {
    let mut m = a.as_object().cloned().unwrap_or_default();
    m.extend(b.as_object().cloned().unwrap_or_default());
    Value::Object(m)
}

struct Cancelled;

fn check_cancel() -> Result<(), Cancelled> {
    if gs::is_launch_cancelled() { Err(Cancelled) } else { Ok(()) }
}

/// Start the main game for `payload` (the Play button). The result as the renderer gets it.
pub async fn launch_x_client_game(app_data: &str, payload: &Value, deps: Arc<dyn LaunchDeps>) -> Result<Value, String> {
    let p = |k: &str| get(payload, k).cloned();
    // Destructuring defaults apply to undefined only.
    let profile_mc = p("mcVersion").unwrap_or(json!("1.21.1"));
    let loader = p("loader").unwrap_or(json!("fabric"));
    let library = p("library").unwrap_or(json!([]));
    let mut mc_version = if truthy(Some(&profile_mc)) { js::to_string(&profile_mc) } else { "1.21.1".into() };
    if gs::main_mods_busy() {
        return Ok(json!({ "ok": false, "running": false, "message": "Minecraft is already running." }));
    }
    gs::reset_cancel();
    game_log::clear_logs();
    gs::set_app(app_data);
    let profile_id = p("profileId").filter(|v| truthy(Some(v))).map_or("default".to_string(), |v| js::to_string(&v));
    gs::set_profile_id(&profile_id);
    gs::playtime_mut(|pt| {
        pt.set_launch_profile(std::path::Path::new(app_data), &profile_id);
        pt.ensure_store(std::path::Path::new(app_data));
    });
    let game_dir = library_sync::ensure_game_dirs(&library_sync::x_client_dir(app_data))?;
    gs::set_last_game_dir(&game_dir);
    gs::set_launch_started_at(crate::clock::now_ms());
    game_log::open_log_file(&game_dir);
    for l in deps.restore_options(&game_dir) {
        log(&l, "info");
    }
    let (fps_boost, install_perf, apply_video) = deps.perf_flags();
    let chosen_max = gs::normalize_memory(p("memoryMax").as_ref(), "4G");
    let max_mem = if fps_boost { gs::normalize_memory(Some(&json!(deps.boosted_max_memory(&chosen_max))), &chosen_max) } else { chosen_max.clone() };
    let mut min_mem = gs::normalize_memory(p("memoryMin").as_ref(), "1G");
    if fps_boost {
        min_mem = gs::normalize_memory(Some(&json!(deps.boosted_min_memory(&max_mem, &min_mem))), &min_mem);
    }
    if max_mem != chosen_max {
        log(&format!("[X Client] FPS Boost \u{b7} RAM limited to {max_mem} (profile asks for {chosen_max}) so Windows doesn't page"), "info");
    }
    let lib_items: Vec<Value> = library.as_array().cloned().unwrap_or_default();
    let mods_on_disk = library_sync::count_mods(&game_dir);
    let mut effective = library_sync::resolve_launch_loader(Some(&loader), &lib_items, mods_on_disk);
    let loader_text = js::to_string(&loader);
    if json!(effective) != loader {
        log(&format!("[X Client] Loader adjusted \u{b7} {loader_text} \u{2192} {effective} (mods require a mod loader)"), "warn");
    }
    log(
        &format!("[X Client] Preparing launch \u{b7} MC {mc_version} \u{b7} {effective} \u{b7} RAM {min_mem}-{max_mem}{}", if fps_boost { " \u{b7} FPS Boost on" } else { "" }),
        "info",
    );
    progress(4.0, "Preparing launch\u{2026}");

    let run = async {
        check_cancel()?;
        if let Some(pid) = gs::wait_for_leftover_minecraft(&game_dir).await {
            return Ok(json!({
                "ok": false, "running": false, "gameDir": game_dir,
                "message": format!("Another Minecraft (PID {pid}) is already using X Client's folder. Close it, then press Play again."),
            }));
        }
        check_cancel()?;
        for l in deps.apply_pending_mod_ops(&game_dir) {
            log(&l, "info");
        }
        progress(12.0, "Syncing mods & packs\u{2026}");
        let mut sync = match deps.sync_library(&game_dir, &library, &mc_version, &effective, info_log()).await {
            Ok(v) => v,
            Err(library_sync::SyncError::Cancelled) => return Err(Cancelled),
            Err(library_sync::SyncError::Other(m)) => return Ok(json!({ "$throw": m })),
        };
        check_cancel()?;
        progress(32.0, "Library ready");
        if truthy(sync.get("packMinecraft")) && js::to_string(&sync["packMinecraft"]) != mc_version {
            let pack_mc = js::to_string(&sync["packMinecraft"]);
            log(&format!("[X Client] Mod pack targets Minecraft {pack_mc} \u{b7} switching from {mc_version}"), "info");
            mc_version = pack_mc;
        }
        if truthy(sync.get("packLoader")) {
            let next = library_sync::resolve_launch_loader(sync.get("packLoader"), &lib_items, library_sync::count_mods(&game_dir));
            if next != effective {
                log(&format!("[X Client] Mod pack loader \u{b7} {effective} \u{2192} {next}"), "info");
                effective = next;
            }
        }
        let mc_root = js::path_join(app_data, ".minecraft");
        log(&format!("[X Client] Game directory: {game_dir}"), "info");
        let n = |k: &str| js::template(sync.get(k));
        let opt_n = |k: &str, label: &str| if truthy(sync.get(k)) { format!(" \u{b7} {label}: {}", n(k)) } else { String::new() };
        log(
            &format!(
                "[X Client] Library sync \u{b7} resource packs: {} \u{b7} mod packs: {} \u{b7} files: {}{}{}",
                n("resourcePacks"),
                n("packsInstalled"),
                n("copied"),
                opt_n("downloaded", "downloaded"),
                opt_n("depsInstalled", "deps")
            ),
            "info",
        );
        let copied = sync.get("copied").cloned().unwrap_or(Value::Null);
        progress(40.0, "Checking Microsoft account\u{2026}");
        let ms = deps.get_launch_auth(p("accountId")).await;
        check_cancel()?;
        if !truthy(ms.get("ok")) || !truthy(ms.get("auth")) {
            progress(0.0, if truthy(ms.get("transient")) { "Microsoft is busy" } else { "Sign-in required" });
            let message = if truthy(ms.get("message")) { ms["message"].clone() } else { json!("Sign in with Microsoft before playing.") };
            return Ok(json!({ "ok": false, "running": false, "gameDir": game_dir, "needsLogin": !truthy(ms.get("transient")), "message": message }));
        }
        let auth = ms["auth"].clone();
        progress(48.0, "Account ready");
        let first = |vals: &[Option<&Value>]| vals.iter().find(|v| truthy(**v)).map_or(String::new(), |v| js::to_string(v.unwrap()));
        let presence = first(&[auth.get("uuid"), auth.get("selectedProfile").and_then(|s| s.get("id")), ms.get("profile").and_then(|p| p.get("uuid"))]);
        gs::set_presence_uuid(&presence);
        let name = first(&[auth.get("name"), ms.get("profile").and_then(|p| p.get("name"))]);
        gs::set_main_account(&gs::plain_uuid(Some(&json!(presence))), &name);

        if effective == "fabric" || effective == "quilt" {
            let capes = async {
                check_cancel().map_err(Err)?;
                progress(55.0, "Setting up local capes\u{2026}");
                deps.ensure_cape_provider(&game_dir, &mc_version, info_log()).await.map_err(Ok)?;
                check_cancel().map_err(Err)?;
                let player = [auth.get("name"), auth.get("selectedProfile").and_then(|s| s.get("name")), ms.get("profile").and_then(|p| p.get("name"))]
                    .into_iter()
                    .find(|v| truthy(*v))
                    .flatten()
                    .cloned();
                if !presence.is_empty() {
                    let publ = deps.republish_active_cape(&presence, &game_dir, player).await.map_err(Ok)?;
                    if truthy(publ.get("ok")) && !truthy(publ.get("skipped")) {
                        let title = if truthy(publ.get("title")) { js::to_string(&publ["title"]) } else { "cape".into() };
                        log(&format!("[X Client] Equipped saved cape for in-game \u{b7} {title}"), "info");
                    }
                }
                Ok::<(), Result<String, Cancelled>>(())
            };
            match capes.await {
                Ok(()) => {}
                Err(Err(Cancelled)) => return Err(Cancelled),
                Err(Ok(m)) => log(&format!("[X Client] Cape setup skipped: {m}"), "warn"),
            }
            match deps.ensure_totem_pack(&game_dir) {
                Ok(t) if truthy(t.get("enabled")) => log("[X Client] Custom totem pack enabled", "info"),
                Ok(_) => {}
                Err(m) => log(&format!("[X Client] Totem pack skipped: {m}"), "warn"),
            }
            match deps.ensure_disc_pack(&game_dir).await {
                Ok(d) if truthy(d.get("enabled")) => {
                    let count = d.get("count").cloned().unwrap_or(Value::Null);
                    let shown = if truthy(Some(&count)) { js::to_string(&count) } else { "0".into() };
                    log(&format!("[X Client] Custom disc pack enabled \u{b7} {shown} track{}", if count == json!(1) { "" } else { "s" }), "info");
                }
                Ok(_) => {}
                Err(m) => log(&format!("[X Client] Disc pack skipped: {m}"), "warn"),
            }
        }

        let sync_hud = |mc: &str, loader: &str| -> Result<(), String> {
            let hud = deps.ensure_hud_bridge_mods(&game_dir, mc, loader, info_log())?;
            deps.set_launch_context(mc, loader, truthy(hud.get("fabricHud")));
            Ok(())
        };
        check_cancel()?;
        if let Err(m) = sync_hud(&mc_version, &effective) {
            log(&format!("[X Client] HUD bridge install skipped: {m}"), "warn");
        }
        match deps.sanitize_mods(&js::path_join(&game_dir, "mods"), &mc_version, info_log()) {
            Ok((disabled, enabled)) if disabled > 0 || enabled > 0 => {
                log(&format!("[X Client] Mods cleaned for {mc_version} \u{b7} disabled {disabled}, restored {enabled}"), "info");
            }
            Ok(_) => {}
            Err(m) => log(&format!("[X Client] Mod cleanup skipped: {m}"), "warn"),
        }
        check_cancel()?;
        let perf_on = fps_boost && install_perf;
        if perf_on {
            progress(60.0, "Installing FPS boost mods\u{2026}");
        }
        let wanted = sync.get("wantedMods").cloned().unwrap_or(Value::Null);
        match deps.sync_performance_mods(&game_dir, &mc_version, &effective, &wanted, perf_on, info_log()).await {
            Ok(perf) => {
                let installed = perf.get("installed").and_then(Value::as_array).map_or(0, Vec::len);
                if installed > 0 {
                    log(&format!("[X Client] FPS Boost \u{b7} {installed} performance mod(s) ready"), "info");
                }
                if let Some(Value::Array(wm)) = sync.get_mut("wantedMods") {
                    if !perf_on {
                        let parked: Vec<String> = perf.get("parked").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(js::to_string).collect();
                        wm.retain(|n| !parked.contains(&js::to_string(n)));
                    } else if let Some(Value::Array(managed)) = perf.get("managed") {
                        for n in managed {
                            if truthy(Some(n)) && !wm.contains(n) {
                                wm.push(n.clone());
                            }
                        }
                    }
                }
            }
            Err(m) => log(&format!("[X Client] FPS Boost mods skipped: {m}"), "warn"),
        }
        check_cancel()?;
        match deps.ensure_shader_loader(&game_dir, &mc_version, &effective, info_log()).await {
            Ok(sh) => {
                if truthy(sh.get("message")) {
                    log(&format!("[X Client] {}", js::to_string(&sh["message"])), "warn");
                }
                if let Some(Value::Array(wm)) = sync.get_mut("wantedMods") {
                    for n in sh.get("installed").and_then(Value::as_array).cloned().unwrap_or_default() {
                        if !wm.contains(&n) {
                            wm.push(n);
                        }
                    }
                }
            }
            Err(m) => log(&format!("[X Client] Shader loader skipped: {m}"), "warn"),
        }
        check_cancel()?;
        match deps.ensure_fabric_api(&game_dir, &mc_version, &effective, info_log()).await {
            Ok(api) => {
                if let Some(Value::Array(wm)) = sync.get_mut("wantedMods") {
                    if truthy(api.get("installed")) {
                        wm.push(api["installed"].clone());
                    } else if truthy(api.get("kept")) && !wm.contains(&api["kept"]) {
                        wm.push(api["kept"].clone());
                    }
                }
            }
            Err(m) => log(&format!("[X Client] Fabric API check skipped: {m}"), "warn"),
        }
        check_cancel()?;
        progress(62.0, "Checking Java\u{2026}");
        let mods_count = library_sync::count_mods(&game_dir);
        log(&format!("[X Client] Mods ready: {mods_count} jar(s) in mods folder"), "info");
        if effective == "vanilla" && mods_count > 0 {
            effective = "fabric".into();
            log(&format!("[X Client] Loader adjusted \u{b7} vanilla \u{2192} fabric ({mods_count} mod jar(s) on disk)"), "warn");
        }
        if let Err(m) = sync_hud(&mc_version, &effective) {
            log(&format!("[X Client] HUD bridge install skipped: {m}"), "warn");
        }
        {
            let mut wanted: Vec<Value> = sync.get("wantedMods").and_then(Value::as_array).cloned().unwrap_or_default();
            let mods_now = js::path_join(&game_dir, "mods");
            if crate::cape_sync::exists(&mods_now) {
                for f in std::fs::read_dir(&mods_now).map(|d| d.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect::<Vec<_>>()).unwrap_or_default() {
                    if (library_sync::is_protected_game_mod(&f, app_data) || crate::shaders::keeps_shader_loader(&game_dir, &f)) && f.to_lowercase().ends_with(".jar") && !wanted.contains(&json!(f)) {
                        wanted.push(json!(f));
                    }
                }
            }
            let enforced = library_sync::disable_unlisted_mod_jars(&mods_now, &wanted, Some(&game_dir), app_data, &|l| log(&l, "info"));
            let n = js::to_number(enforced.get("disabled"));
            if n > 0.0 {
                log(&format!("[X Client] {} jar(s) disabled, only enabled library mods will load", js::number_to_string(n)), "info");
            }
        }
        let prefer = deps.required_java_major(&mc_version);
        if prefer >= 25 {
            progress(66.0, "Checking Java");
            deps.ensure_temurin25(info_log()).await;
            check_cancel()?;
        }
        let java_req = deps.java_requirement(&mc_version);
        let java_path = if truthy(java_req.get("javaPath")) { Some(js::to_string(&java_req["javaPath"])) } else { deps.find_java(prefer) };
        let Some(java_path) = java_path else {
            progress(0.0, "Java required");
            let label = js::template(java_req.get("label"));
            let message = if truthy(java_req.get("message")) { java_req["message"].clone() } else { json!(format!("{label} is required. Download it into X Client, then try Play again.")) };
            return Ok(json!({
                "ok": false, "running": false, "gameDir": game_dir, "needsJavaDownload": true,
                "javaMajor": java_req.get("major"), "javaLabel": java_req.get("label"), "javaComponent": java_req.get("component"),
                "message": message,
            }));
        };
        log(&format!("[X Client] Using Java: {java_path}"), "info");
        progress(70.0, "Java ready");
        check_cancel()?;
        let version_number = mc_version.clone();
        static SNAP: std::sync::LazyLock<[regex::Regex; 2]> =
            std::sync::LazyLock::new(|| [js::regex(r"^\d{2}\.\d", false), js::regex(r"snapshot|pre|rc|w\d", true)]);
        let version_type = if SNAP.iter().any(|r| r.is_match(&mc_version)) { "snapshot" } else { "release" };
        let mut custom_version: Option<String> = None;
        if effective == "fabric" || effective == "quilt" {
            progress(78.0, "Installing Fabric\u{2026}");
            match deps.ensure_fabric_profile(&game_dir, &mc_version).await {
                Ok(f) => {
                    // `customVersion = fabric.id`: a profile without an id counts as no Fabric.
                    custom_version = f.get("id").filter(|id| truthy(Some(id))).map(js::to_string);
                    log(
                        &format!(
                            "[X Client] Fabric profile \u{b7} {} (loader {}){}",
                            js::template(f.get("id")),
                            js::template(f.get("loaderVersion")),
                            if truthy(f.get("fromCache")) { " \u{b7} local cache" } else { "" }
                        ),
                        "info",
                    );
                }
                Err(m) => {
                    if mods_count > 0 {
                        return Ok(json!({ "ok": false, "gameDir": game_dir, "message": format!("Could not install Fabric for {mc_version}: {m}. Pick a Fabric-supported version, then Play again.") }));
                    }
                }
            }
        }
        check_cancel()?;
        progress(88.0, "Starting Minecraft\u{2026}");
        if mods_count > 0 && custom_version.is_none() {
            progress(0.0, "Fabric required");
            return Ok(json!({
                "ok": false, "running": false, "gameDir": game_dir,
                "message": format!("You have {mods_count} mod(s) in the mods folder but Fabric did not install. Check your connection and try Play again."),
            }));
        }
        let join = deps.normalize_address(p("serverAddress").as_ref());
        let mut quick_play = None;
        match &join {
            Some(addr) => {
                let server_name = p("serverName").filter(|n| truthy(Some(n))).unwrap_or(json!(addr));
                if let Err(m) = deps.ensure_server_listed(addr, &server_name).await {
                    log(&format!("[X Client] Could not update servers.dat: {m}"), "warn");
                }
                deps.save_last_server(addr);
                deps.set_connected_server(Some(addr));
                quick_play = deps.quick_play_for_version(&mc_version, addr);
                log(&format!("[X Client] Auto-join server \u{b7} {addr}"), "info");
            }
            None => deps.set_connected_server(None),
        }
        let java_major = if truthy(java_req.get("javaPath")) { js::to_number(java_req.get("major")) as u32 } else { deps.java_major_version(&java_path) };
        let mut custom_args = deps.merge_jvm_args(&game_log::parse_arg_string(p("javaArgs").as_ref()), fps_boost, java_major);
        if (effective == "fabric" || effective == "quilt") && !custom_args.iter().any(|a| js::to_string(a).contains("fabric.noGui")) {
            custom_args.push(json!("-Dfabric.noGui=true"));
        }
        let custom_env = deps.boost_env(&Value::Object(game_log::parse_env_string(p("envVars").as_ref())), fps_boost);
        gs::set_post_exit_hook(&js::or_empty(p("postExitHook").as_ref()));
        if truthy(p("preLaunchHook").as_ref()) {
            gs::run_hook_command(&js::to_string(&p("preLaunchHook").unwrap()), "Pre-launch hook");
        }
        let change_video = fps_boost && apply_video;
        if change_video {
            match deps.apply_video_options(&game_dir) {
                Ok(()) => log("[X Client] FPS Boost \u{b7} competitive video settings applied (your FPS cap kept)", "info"),
                Err(m) => log(&format!("[X Client] FPS Boost video settings skipped: {m}"), "warn"),
            }
            match deps.apply_camera_stutter_fixes(&game_dir) {
                Ok(s) if truthy(s.get("optionsChanged")) || truthy(s.get("sodium").and_then(|x| x.get("changed"))) => {
                    log("[X Client] Smooth look \u{b7} NVIDIA threaded GL off \u{b7} VSync off \u{b7} Sodium culling restored", "info");
                }
                Ok(_) => {}
                Err(m) => log(&format!("[X Client] Camera stutter fixes skipped: {m}"), "warn"),
            }
        }
        if !custom_args.is_empty() {
            log(&format!("[X Client] Extra Java args \u{b7} {}", custom_args.iter().map(js::to_string).collect::<Vec<_>>().join(" ")), "info");
        }
        let env_keys = custom_env.as_object().map(|m| js::object_keys(m)).unwrap_or_default();
        if !env_keys.is_empty() {
            log(&format!("[X Client] Custom env \u{b7} {}", env_keys.join(", ")), "info");
        }
        let wrapper = js::trim(&js::or_empty(p("wrapperCommand").as_ref())).to_string();
        if truthy(p("wrapperCommand").as_ref()) {
            log(&format!("[X Client] Wrapper \u{b7} {}", js::to_string(&p("wrapperCommand").unwrap())), "info");
        }
        let mut setup = json!({
            "profileId": profile_id,
            "requestedMc": if truthy(Some(&profile_mc)) { js::to_string(&profile_mc) } else { String::new() },
            "loader": effective,
            "gameDir": game_dir,
            "mcRoot": mc_root,
            "mcVersion": mc_version,
            "versionNumber": version_number,
            "versionType": version_type,
            "customVersion": custom_version,
            "javaPath": java_path,
            "maxMem": max_mem,
            "minMem": min_mem,
            "customArgs": custom_args,
            "customEnv": custom_env,
            "wrapperCommand": wrapper,
        });
        // JS leaves an undefined customVersion out of the running-games file.
        if custom_version.is_none() {
            setup.as_object_mut().unwrap().shift_remove("customVersion");
        }
        gs::set_launch_setup(Some(setup));
        let mut version = json!({ "number": version_number, "type": version_type });
        if let Some(c) = &custom_version {
            version["custom"] = json!(c);
        }
        let mut overrides = json!({ "detached": true });
        if deps.exists(&js::path_join(&mc_root, "assets")) {
            overrides["assetRoot"] = json!(js::path_join(&mc_root, "assets"));
        }
        if deps.exists(&js::path_join(&mc_root, "libraries")) {
            overrides["libraryRoot"] = json!(js::path_join(&mc_root, "libraries"));
        }
        let mut opts = Map::new();
        opts.insert("authorization".into(), auth.clone());
        opts.insert("root".into(), json!(game_dir));
        opts.insert("version".into(), version);
        opts.insert("memory".into(), json!({ "max": max_mem, "min": min_mem }));
        opts.insert("javaPath".into(), json!(java_path));
        if let Some(q) = quick_play {
            opts.insert("quickPlay".into(), q);
        }
        if !custom_args.is_empty() {
            opts.insert("customArgs".into(), json!(custom_args));
        }
        opts.insert("customEnv".into(), custom_env);
        opts.insert("wrapperCommand".into(), json!(wrapper));
        opts.insert("overrides".into(), overrides);
        let result = start_and_watch(Value::Object(opts), &game_dir, &mc_version, &loader_text, mods_count, &copied, deps.clone()).await;
        Ok(result)
    };
    let outcome = run.await;
    // Node's finally: asks whether the game runs (a process check) on every way out.
    // Under a test clock the work Node would have finished by now (microtasks) runs here.
    gs::drain_deferred().await;
    let _ = gs::is_game_running();
    match outcome {
        Ok(v) if v.get("$throw").is_none() => Ok(v),
        Ok(v) if !gs::is_launch_cancelled() => Err(js::to_string(&v["$throw"])),
        _ => {
            log("[X Client] Launch cancelled", "warn");
            progress(0.0, "Launch cancelled");
            Ok(gs::cancelled_launch_result(Some(&game_dir), "Launch cancelled"))
        }
    }
}

/// Start Java through minecraft-launcher-core and settle the Play button: started, still
/// booting after 8 s, crashed early, cancelled, or the official launcher as a last resort.
/// Like the Node promise chain, the launch keeps going after the button settles: a game that
/// takes longer than 8 s to start is still tracked once Java runs.
async fn start_and_watch(opts: Value, game_dir: &str, mc_version: &str, loader: &str, mods_count: usize, copied: &Value, deps: Arc<dyn LaunchDeps>) -> Value {
    let (close_tx, close_rx) = tokio::sync::mpsc::unbounded_channel::<Option<i64>>();
    let on_debug: Log = Arc::new(|e: String| {
        if !js::trim(&e).is_empty() {
            let level = if js::regex("error|fail|unable", true).is_match(&e) { "error" } else { "debug" };
            game_log::append_log(Some(&json!(e)), Some(level));
        }
    });
    let gd = game_dir.to_string();
    let on_close = Arc::new(move |code: Option<i64>| {
        if gs::get_game_pid().is_some() {
            gs::handle_game_exit(code, Some(&gd));
        }
        let _ = close_tx.send(code);
    });
    let (tx, rx) = tokio::sync::oneshot::channel::<Value>();
    let w = Watch {
        settle: Mutex::new(Some(tx)),
        game_dir: game_dir.to_string(),
        mc_version: mc_version.to_string(),
        loader: loader.to_string(),
        mods_count,
        copied: copied.clone(),
        deps: deps.clone(),
        base: (crate::clock::now_ms(), tokio::time::Instant::now()),
    };
    let launch = deps.launch(opts, on_debug, on_close);
    tokio::spawn(w.run(launch, close_rx));
    rx.await.unwrap_or(Value::Null)
}

struct Watch {
    settle: Mutex<Option<tokio::sync::oneshot::Sender<Value>>>,
    game_dir: String,
    mc_version: String,
    loader: String,
    mods_count: usize,
    copied: Value,
    deps: Arc<dyn LaunchDeps>,
    /// Under a test clock, the virtual time moves with tokio's (paused) clock.
    base: (f64, tokio::time::Instant),
}

impl Watch {
    fn settled(&self) -> bool {
        self.settle.lock().unwrap().is_none()
    }

    fn done(&self, result: Value) {
        let Some(tx) = self.settle.lock().unwrap().take() else { return };
        if truthy(result.get("cancelled")) {
            progress(0.0, "Launch cancelled");
        } else if truthy(result.get("ok")) {
            progress(100.0, "Minecraft started");
        }
        let _ = tx.send(result);
    }

    fn sync_clock(&self) {
        if crate::clock::is_test() {
            let elapsed = tokio::time::Instant::now().duration_since(self.base.1).as_millis() as f64;
            crate::clock::set_test_now(Some(self.base.0 + elapsed));
        }
    }

    fn cancelled(&self) -> Value {
        gs::cancelled_launch_result(Some(&self.game_dir), "Launch cancelled")
    }

    async fn run(self, mut launch: BoxFuture<Result<Option<u32>, String>>, mut close_rx: tokio::sync::mpsc::UnboundedReceiver<Option<i64>>) {
        let timer = tokio::time::sleep(Duration::from_secs(8));
        tokio::pin!(timer);
        let mut cancel_watch = tokio::time::interval_at(tokio::time::Instant::now() + Duration::from_millis(200), Duration::from_millis(200));
        // Both stop when either fires to settle the button (Node clears them together).
        let mut timers_on = true;
        let mut closes_on = true;
        loop {
            tokio::select! {
                biased;
                Some(code) = close_rx.recv(), if closes_on => {
                    self.sync_clock();
                    self.on_close(code);
                }
                res = &mut launch => {
                    self.sync_clock();
                    // A close sent while the launch finished comes first, as Node's emit does.
                    while let Ok(code) = close_rx.try_recv() {
                        self.on_close(code);
                    }
                    self.on_launched(res);
                    return;
                }
                _ = &mut timer, if timers_on => {
                    self.sync_clock();
                    timers_on = false;
                    if gs::is_launch_cancelled() {
                        self.done(self.cancelled());
                    } else {
                        self.done(json!({
                            "ok": true, "gameDir": self.game_dir, "running": gs::is_game_running(), "pid": gs::get_game_pid(),
                            "message": format!("Starting Minecraft {} with {} mod(s)\u{2026}", self.mc_version, self.mods_count),
                        }));
                    }
                }
                _ = cancel_watch.tick(), if timers_on => {
                    self.sync_clock();
                    if gs::is_launch_cancelled() {
                        timers_on = false;
                        if gs::get_game_pid().is_some() {
                            gs::close_game();
                        }
                        self.done(self.cancelled());
                    }
                }
            }
            if self.settled() {
                closes_on = false;
            }
        }
    }

    /// minecraft-launcher-core's `close` before the button settled: an early crash.
    fn on_close(&self, code: Option<i64>) {
        if self.settled() || !code.is_some_and(|c| c != 0) {
            return;
        }
        if gs::is_launch_cancelled() {
            return self.done(self.cancelled());
        }
        let incompatible = gs::collect_incompatible(Some(&self.game_dir));
        let message = if incompatible.is_null() {
            format!("Minecraft exited early (code {}). Check the Logs tab for the crash report.", code.map_or("null".into(), |c| c.to_string()))
        } else {
            "Incompatible mods. Minecraft could not start.".into()
        };
        self.done(json!({ "ok": false, "gameDir": self.game_dir, "running": false, "crashed": true, "incompatible": incompatible, "message": message }));
    }

    fn on_launched(&self, res: Result<Option<u32>, String>) {
        let game_dir = self.game_dir.as_str();
        if gs::is_launch_cancelled() {
            if let Ok(Some(pid)) = res {
                gs::set_active_pid(pid);
                gs::close_game();
            }
            return self.done(self.cancelled());
        }
        match res {
            Ok(Some(pid)) => {
                let pid = gs::track_process(pid, Some(game_dir));
                gs::broadcast_games();
                log(&format!("[X Client] Minecraft started (pid {pid})"), "info");
                let copied_text = if truthy(Some(&self.copied)) { format!(" \u{b7} {} file(s) synced", js::to_string(&self.copied)) } else { String::new() };
                self.done(json!({
                    "ok": true, "gameDir": game_dir, "running": true, "pid": pid,
                    "message": format!("Minecraft started with X Client ({}, {}) \u{b7} {} mod(s){copied_text}", self.mc_version, self.loader, self.mods_count),
                }));
            }
            Ok(None) => self.done(json!({ "ok": false, "gameDir": game_dir, "running": false, "message": "Failed to start Minecraft process." })),
            Err(e) => match self.deps.find_official_launcher() {
                Some(official) => {
                    let pid = self.deps.spawn_official_launcher(&official, game_dir);
                    gs::track_official_launcher_fallback(pid, Some(game_dir));
                    self.done(json!({ "ok": true, "gameDir": game_dir, "running": true, "pid": null, "message": format!("Opened Minecraft Launcher in X Client folder. Click Play. ({e})") }));
                }
                None => self.done(json!({
                    "ok": false, "gameDir": game_dir, "running": false,
                    "message": format!("Could not launch Minecraft: {e}. Install Minecraft: Java Edition, add mods in X Client, then try again."),
                })),
            },
        }
    }
}


/// Another account's game next to the running one, with the same setup and its own mods folder.
pub async fn launch_second_instance(app_data: &str, payload: &Value, deps: Arc<dyn LaunchDeps>) -> Value {
    let fail = |message: String, extra: Value| merge(json!({ "ok": false, "running": false, "secondInstance": true, "message": message }), extra);
    let Some(setup) = gs::launch_setup() else {
        return fail("Close the other Minecraft once and start it from X Client, then both accounts can play.".into(), json!({}));
    };
    let requested = js::or_empty(setup.get("requestedMc"));
    if truthy(payload.get("mcVersion")) && !requested.is_empty() && js::to_string(&payload["mcVersion"]) != requested {
        return fail(format!("Both games need the same Minecraft version. The open one is {requested}, so pick a {requested} profile."), json!({}));
    }
    let account = gs::plain_uuid(payload.get("accountId"));
    if !gs::launching_second(&account, true) {
        return fail("That account is already starting.".into(), json!({}));
    }
    gs::reset_cancel();
    let cancelled = || fail("Launch cancelled".into(), json!({ "cancelled": true }));
    let tag = Arc::new(Mutex::new("[X Client]".to_string()));
    let run = async {
        progress(10.0, "Checking Microsoft account\u{2026}");
        let ms = deps.get_launch_auth(payload.get("accountId").cloned()).await;
        if !truthy(ms.get("ok")) || !truthy(ms.get("auth")) {
            let m = if truthy(ms.get("message")) { js::to_string(&ms["message"]) } else { "Sign in with that account again.".into() };
            return Ok(fail(m, json!({})));
        }
        if gs::is_launch_cancelled() {
            return Ok(cancelled());
        }
        let auth = ms["auth"].clone();
        let name = [auth.get("name"), ms.get("profile").and_then(|p| p.get("name"))].into_iter().find(|v| truthy(*v)).flatten().map_or("account".to_string(), js::to_string);
        let uuid = gs::plain_uuid(auth.get("uuid"));
        if gs::route_launch(Some(&json!(uuid))) == "running" {
            return Ok(fail(format!("{name} is already playing."), json!({})));
        }
        let join = deps.normalize_address(payload.get("serverAddress"));
        let t = format!("[X Client \u{b7} {name}]");
        *tag.lock().unwrap() = t.clone();
        log(&format!("{t} Starting another Minecraft with this account"), "info");
        static MODS_DIR: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| js::regex(r"^-D(fabric\.modsFolder|loader\.modsDir)=", false));
        let mut custom_args: Vec<Value> = setup.get("customArgs").and_then(Value::as_array).cloned().unwrap_or_default().into_iter().filter(|a| !MODS_DIR.is_match(&js::to_string(a))).collect();
        let loader = js::or_empty(setup.get("loader"));
        if loader == "fabric" || loader == "quilt" {
            progress(35.0, "Preparing mods\u{2026}");
            let mods = gs::prepare_account_mods(&setup, &uuid, payload, app_data, &|l| log(&l, "info"))?;
            let dir = js::or_empty(mods.get("dir"));
            custom_args.push(json!(if loader == "quilt" { format!("-Dloader.modsDir={dir}") } else { format!("-Dfabric.modsFolder={dir}") }));
            log(&format!("{t} {} mods in its own mods folder", js::template(mods.get("count"))), "info");
        }
        if gs::is_launch_cancelled() {
            return Ok(cancelled());
        }
        progress(70.0, &format!("Starting Minecraft as {name}\u{2026}"));
        let memory = gs::second_heap(&setup, deps.free_memory());
        log(&format!("{t} RAM {}-{}", js::to_string(&memory["min"]), js::to_string(&memory["max"])), "info");
        static XM: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| js::regex(r"^-Xm[sx]", false));
        let args: Vec<Value> = custom_args.into_iter().filter(|a| {
            let s = js::to_string(a);
            s != "-XX:+AlwaysPreTouch" && !XM.is_match(&s)
        }).collect();
        let mc_root = js::or_empty(setup.get("mcRoot"));
        let mut version = json!({ "number": setup.get("versionNumber"), "type": setup.get("versionType") });
        if truthy(setup.get("customVersion")) {
            version["custom"] = setup["customVersion"].clone();
        }
        let mut overrides = json!({ "detached": true });
        if deps.exists(&js::path_join(&mc_root, "assets")) {
            overrides["assetRoot"] = json!(js::path_join(&mc_root, "assets"));
        }
        if deps.exists(&js::path_join(&mc_root, "libraries")) {
            overrides["libraryRoot"] = json!(js::path_join(&mc_root, "libraries"));
        }
        let mut opts = Map::new();
        opts.insert("authorization".into(), auth);
        opts.insert("root".into(), setup.get("gameDir").cloned().unwrap_or(Value::Null));
        opts.insert("version".into(), version);
        opts.insert("memory".into(), memory);
        opts.insert("javaPath".into(), setup.get("javaPath").cloned().unwrap_or(Value::Null));
        if let Some(addr) = &join
            && let Some(q) = deps.quick_play_for_version(&js::or_empty(setup.get("mcVersion")), addr)
        {
            opts.insert("quickPlay".into(), q);
        }
        if !args.is_empty() {
            opts.insert("customArgs".into(), json!(args));
        }
        opts.insert("customEnv".into(), setup.get("customEnv").cloned().unwrap_or(Value::Null));
        opts.insert("wrapperCommand".into(), setup.get("wrapperCommand").cloned().unwrap_or(Value::Null));
        opts.insert("overrides".into(), overrides);
        let tag2 = t.clone();
        let on_debug: Log = Arc::new(move |e: String| {
            if js::regex("error|fail|unable", true).is_match(&e) {
                log(&format!("{tag2} {e}"), "error");
            }
        });
        let ended: Arc<Mutex<Option<u32>>> = Arc::new(Mutex::new(None));
        let (e2, tag3) = (ended.clone(), t.clone());
        let on_close = Arc::new(move |code: Option<i64>| {
            if let Some(pid) = *e2.lock().unwrap() {
                gs::on_second_end(pid, code, &tag3);
            }
        });
        let pid = deps.launch(Value::Object(opts), on_debug, on_close).await?;
        let Some(pid) = pid else { return Ok(fail("Failed to start the second Minecraft.".into(), json!({}))) };
        if gs::is_launch_cancelled() {
            deps.kill(pid);
            return Ok(cancelled());
        }
        let mut stored = payload.as_object().cloned().unwrap_or_default();
        stored.insert("accountId".into(), payload.get("accountId").cloned().unwrap_or(Value::Null));
        gs::register_second_game(pid, gs::SecondGame { name: name.clone(), uuid: uuid.clone(), payload: Some(Value::Object(stored)), uses_main_mods: false });
        *ended.lock().unwrap() = Some(pid);
        progress(100.0, "Minecraft started");
        log(&format!("{t} Minecraft started (pid {pid})"), "info");
        Ok::<Value, String>(json!({ "ok": true, "running": true, "secondInstance": true, "pid": pid, "message": format!("Started Minecraft as {name}") }))
    };
    let result = match run.await {
        Ok(v) => v,
        Err(msg) => {
            let t = tag.lock().unwrap().clone();
            log(&format!("{t} Could not start: {msg}"), "error");
            fail(format!("Could not start a second Minecraft: {msg}"), json!({}))
        }
    };
    gs::launching_second(&account, false);
    result
}
