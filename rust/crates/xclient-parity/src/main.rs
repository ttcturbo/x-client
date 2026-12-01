//! Parity runner: reads a JSON array of `{ "fn": "...", "args": [...] }` calls on stdin and
//! prints a JSON array of results. rust/parity/run.cjs sends the same calls to the Node
//! original and compares the two answers.

mod batch3;
mod batch4;
mod batch5;
mod batch6;
mod batch7;
mod batch8;
mod batch9;
mod batch10;
mod batch11;
mod batch12;

use serde_json::{Value, json};
use std::io::Read;
use std::path::Path;
use std::time::Duration;
use xclient_core::http::{self, NetError};
use xclient_core::{incompatible_mods, launcher_store, mod_ops, modrinth_jar, options_vault, playtime};
use xclient_core::resource_packs as rp;

fn arg_str(args: &[Value], i: usize) -> String {
    match args.get(i) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(v) => xclient_core::js::to_string(v),
    }
}

fn arg_strings(args: &[Value], i: usize) -> Vec<String> {
    match args.get(i) {
        Some(Value::Array(items)) => items.iter().map(xclient_core::js::to_string).collect(),
        _ => Vec::new(),
    }
}

fn arg_bool(args: &[Value], i: usize) -> bool {
    match args.get(i) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Null) | None => false,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|x| x != 0.0 && !x.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

fn call(name: &str, args: &[Value]) -> Result<Value, String> {
    Ok(match name {
        "resourcePacks.packEntryName" => json!(rp::pack_entry_name(&arg_str(args, 0))),
        "resourcePacks.setPackInList" => {
            json!(rp::set_pack_in_list(&arg_strings(args, 0), &arg_str(args, 1), arg_bool(args, 2)))
        }
        "resourcePacks.setPackSelected" => {
            json!(rp::set_pack_selected(&arg_str(args, 0), &arg_str(args, 1), arg_bool(args, 2)))
        }
        "resourcePacks.ensurePackMetaCompatible" => {
            json!(rp::ensure_pack_meta_compatible(Path::new(&arg_str(args, 0))))
        }
        "resourcePacks.enableResourcePacksInOptions" => {
            let n = rp::enable_resource_packs_in_options(Path::new(&arg_str(args, 0)), &arg_strings(args, 1))
                .map_err(|e| e.to_string())?;
            json!({ "enabled": n })
        }
        "resourcePacks.ensureResourcePacksReady" => {
            let (fixed, logs) = rp::ensure_resource_packs_ready(Path::new(&arg_str(args, 0)), &arg_strings(args, 1));
            json!({ "result": { "fixed": fixed, "enabled": 0 }, "logs": logs })
        }
        name if name.starts_with("optionsVault.")
            || name.starts_with("launcherStore.")
            || name.starts_with("playtime.")
            || name.starts_with("modOps.")
            || name.starts_with("incompatibleMods.") =>
        {
            leaf_call(name, args)?
        }
        name if name.starts_with("httpGet.") || name.starts_with("modrinthJar.") => {
            return net_call(name, args).map_err(|e| net_error_class(&e));
        }
        name if batch4::handles(name) => return batch4::call(name, args),
        name if batch5::handles(name) => return batch5::call(name, args),
        name if batch6::handles(name) => return batch6::call(name, args),
        name if batch7::handles(name) => return batch7::call(name, args),
        name if batch8::handles(name) => return batch8::call(name, args),
        name if batch9::handles(name) => return batch9::call(name, args),
        name if batch10::handles(name) => return batch10::call(name, args),
        name if batch11::handles(name) => return batch11::call(name, args),
        name if batch12::handles(name) => return batch12::call(name, args),
        other => return batch3::call(other, args),
    })
}

static PLAYTIME: std::sync::LazyLock<std::sync::Mutex<playtime::Playtime>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(playtime::Playtime::new()));

fn io<T>(r: std::io::Result<T>) -> Result<T, String> {
    r.map_err(|e| format!("IO: {e}"))
}

fn leaf_call(name: &str, args: &[Value]) -> Result<Value, String> {
    let dir = || std::path::PathBuf::from(arg_str(args, 0));
    let arg = |i: usize| args.get(i).cloned().unwrap_or(Value::Null);
    Ok(match name {
        "optionsVault.parseOptions" => {
            json!(options_vault::parse_options(&arg_str(args, 0)).into_iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>())
        }
        "optionsVault.captureOptions" | "optionsVault.restoreOptions" => {
            let mut logs = Vec::new();
            xclient_core::clock::set_test_now(Some(1_750_000_000_000.0));
            if name.ends_with("captureOptions") {
                options_vault::capture_options(&dir(), &mut logs);
            } else {
                options_vault::restore_options(&dir(), &mut logs);
            }
            xclient_core::clock::set_test_now(None);
            json!({ "logs": logs })
        }
        "launcherStore.loadLauncherState" => launcher_store::load_launcher_state(&dir()).unwrap_or(Value::Null),
        "launcherStore.saveLauncherState" => {
            xclient_core::clock::set_test_now(Some(1_750_000_000_000.0));
            let r = io(launcher_store::save_launcher_state(&dir(), &arg(1)));
            xclient_core::clock::set_test_now(None);
            r?
        }
        // A sequence of playtime calls against one module state, with a fake clock.
        "playtime.script" => {
            let app = dir();
            let mut pt = PLAYTIME.lock().unwrap();
            let mut out = Vec::new();
            for op in arg(1).as_array().cloned().unwrap_or_default() {
                let name = op[0].as_str().unwrap_or_default();
                let s = op.get(1).map(xclient_core::js::to_string).unwrap_or_default();
                out.push(match name {
                    "setNow" => {
                        xclient_core::clock::set_test_now(op[1].as_f64());
                        Value::Null
                    }
                    "setLaunchProfile" => {
                        pt.set_launch_profile(&app, &s);
                        Value::Null
                    }
                    "startSession" => {
                        pt.start_session(&app, &s);
                        Value::Null
                    }
                    "endSession" => json!(pt.end_session(&app)),
                    "getPlaytime" => pt.get_playtime(&app, &s),
                    "hasActiveSession" => json!(pt.has_active_session()),
                    "flush" => json!(pt.flush(&app)),
                    "checkpoint" => {
                        pt.checkpoint(&app);
                        Value::Null
                    }
                    other => return Err(format!("unknown playtime op {other}")),
                });
            }
            xclient_core::clock::set_test_now(None);
            json!(out)
        }
        // Several modOps calls in order (the blocklist cache and pending queue carry over).
        "modOps.script" => json!(
            arg(1)
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|op| {
                    let a = op.as_array().cloned().unwrap_or_default();
                    let f = format!("modOps.{}", a.first().and_then(Value::as_str).unwrap_or_default());
                    match leaf_call(&f, &a[1..]) {
                        Ok(v) => json!({ "ok": v }),
                        Err(e) if e.starts_with("IO") => json!({ "error": "IO" }),
                        Err(e) => json!({ "error": e }),
                    }
                })
                .collect::<Vec<_>>()
        ),
        "modOps.loadPending" => json!(mod_ops::load_pending(&dir())),
        "modOps.enqueuePending" => {
            io(mod_ops::enqueue_pending(&dir(), &arg(1)))?;
            Value::Null
        }
        "modOps.isPendingDelete" => json!(mod_ops::is_pending_delete(&dir(), &arg_str(args, 1))),
        "modOps.applyPendingModOps" => {
            let (applied, remaining, logs) = mod_ops::apply_pending_mod_ops(&dir());
            json!({ "result": { "applied": applied, "remaining": remaining }, "logs": logs })
        }
        "modOps.collectFileNames" => json!(mod_ops::collect_file_names(&arg(0))),
        "modOps.tryUnlink" => json!(mod_ops::try_unlink(&dir())),
        "modOps.tryRename" => json!(mod_ops::try_rename(&dir(), Path::new(&arg_str(args, 1)))),
        "modOps.rememberRemoved" => {
            io(mod_ops::remember_removed(&dir(), &arg(1)))?;
            Value::Null
        }
        "modOps.forgetRemoved" => {
            io(mod_ops::forget_removed(&dir(), &arg(1)))?;
            Value::Null
        }
        "modOps.isBlocked" => json!(mod_ops::is_blocked(&dir(), &arg(1))),
        "modOps.loadBlocklist" => mod_ops::blocklist_json(&mod_ops::load_blocklist(&dir())),
        "incompatibleMods.parseIncompatibleMods" => {
            let chunks: Vec<Option<String>> =
                args.iter().map(|v| if xclient_core::js::truthy(Some(v)) { Some(xclient_core::js::to_string(v)) } else { None }).collect();
            incompatible_mods::parse_incompatible_mods(&chunks)
        }
        other => return Err(format!("unknown fn {other}")),
    })
}

/// Error classes both sides agree on. Transport error wording differs between Node and
/// Rust (ECONNRESET vs hyper's text), so those compare as "TRANSPORT".
fn net_error_class(e: &NetError) -> String {
    match e {
        NetError::Json(_) => "JSON_PARSE".into(),
        NetError::Transport(_) => "TRANSPORT".into(),
        other => other.code().map(str::to_string).unwrap_or_else(|| other.to_string()),
    }
}

fn opt_headers(opts: Option<&Value>) -> Vec<(String, String)> {
    opts.and_then(|o| o.get("headers"))
        .and_then(Value::as_object)
        .map(|m| m.iter().map(|(k, v)| (k.clone(), xclient_core::js::to_string(v))).collect())
        .unwrap_or_default()
}

fn opt_ms(opts: Option<&Value>, key: &str, default: Duration) -> Duration {
    opts.and_then(|o| o.get(key))
        .and_then(Value::as_f64)
        .map_or(default, |ms| Duration::from_millis(ms as u64))
}

fn jar_json(r: &modrinth_jar::JarResult) -> Value {
    let mut m = serde_json::Map::new();
    m.insert("ok".into(), json!(r.ok));
    if let Some(p) = &r.jar_path {
        m.insert("jarPath".into(), json!(p.to_string_lossy()));
    }
    if let Some(v) = &r.version {
        m.insert("version".into(), json!(v));
    }
    if let Some(g) = &r.game_version {
        m.insert("gameVersion".into(), json!(g));
    }
    m.insert("projectSlug".into(), json!(r.project_slug));
    if r.from_cache {
        m.insert("fromCache".into(), json!(true));
    }
    if let Some(msg) = &r.message {
        m.insert("message".into(), json!(msg));
    }
    Value::Object(m)
}

fn net_call(name: &str, args: &[Value]) -> Result<Value, NetError> {
    let rt = http::runtime();
    match name {
        "httpGet.resetNetState" => {
            http::reset_net_state();
            Ok(Value::Null)
        }
        "httpGet.abortInflight" => {
            http::abort_inflight();
            Ok(Value::Null)
        }
        "httpGet.isModrinthOffline" => Ok(json!(http::is_modrinth_offline())),
        "httpGet.takeOfflineNotice" => Ok(json!(http::take_offline_notice())),
        "httpGet.requestJson" => {
            let (url, opts) = (arg_str(args, 0), args.get(1));
            rt.block_on(http::request_json(&url, &opt_headers(opts), opt_ms(opts, "timeoutMs", http::JSON_TIMEOUT)))
        }
        "httpGet.downloadFile" => {
            let (url, dest, opts) = (arg_str(args, 0), arg_str(args, 1), args.get(2));
            rt.block_on(http::download_file(&url, Path::new(&dest), &opt_headers(opts), opt_ms(opts, "idleMs", http::DOWNLOAD_IDLE)))
                .map(|p| json!(p.to_string_lossy()))
        }
        // Start a call, press Cancel after `ms`, and report how the call ended.
        "httpGet.cancelDuring" => {
            let (inner, inner_args, ms) = (arg_str(args, 0), args.get(1).and_then(Value::as_array).cloned().unwrap_or_default(), args.get(2).and_then(Value::as_u64).unwrap_or(0));
            let inner_name = format!("httpGet.{inner}");
            let task = std::thread::spawn(move || net_call(&inner_name, &inner_args));
            std::thread::sleep(Duration::from_millis(ms));
            http::abort_inflight();
            task.join().expect("inner call panicked")
        }
        "modrinthJar.reset" => {
            http::reset_net_state();
            Ok(Value::Null)
        }
        "modrinthJar.findCachedJar" => Ok(json!(
            modrinth_jar::find_cached_jar(Path::new(&arg_str(args, 0)), &arg_str(args, 1)).map(|p| p.to_string_lossy().into_owned())
        )),
        "modrinthJar.resolveModrinthJar" => {
            let r = rt.block_on(modrinth_jar::resolve_modrinth_jar(
                &arg_str(args, 0),
                &arg_strings(args, 1),
                &arg_strings(args, 2),
                Path::new(&arg_str(args, 3)),
            ))?;
            Ok(jar_json(&r))
        }
        other => Err(NetError::Transport(format!("unknown fn {other}"))),
    }
}

fn main() {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).expect("read stdin");
    let calls: Vec<Value> = serde_json::from_str(&input).expect("stdin must be a JSON array of calls");
    let results: Vec<Value> = calls
        .iter()
        .map(|c| {
            let name = c["fn"].as_str().unwrap_or_default();
            let args = c["args"].as_array().cloned().unwrap_or_default();
            match call(name, &args) {
                Ok(value) => json!({ "ok": value }),
                Err(err) => json!({ "error": err }),
            }
        })
        .collect();
    // JS-style number formatting, so 1.0 prints as 1 like it does from Node.
    println!("{}", xclient_core::js::stringify(&Value::Array(results), 0));
}
