//! Parity calls for perfMods, modMigrate and modDownload. Module calls that log return
//! `{ result, logs }` or `{ error, logs }`; any thrown error compares as "threw".

use serde_json::{Value, json};
use xclient_core::mod_download::{self as md, DlError, Target};
use xclient_core::{clock, http, js, mod_migrate, perf_mods};

/// Fixed clock for files that carry `updatedAt` (the Node side freezes Date.now the same way).
const NOW: f64 = 1_760_000_000_000.0;

pub fn handles(name: &str) -> bool {
    name.starts_with("perfMods.") || name.starts_with("modMigrate.") || name.starts_with("modDownload.")
}

fn mod_migrate(name: &str, args: &[Value]) -> Result<Value, String> {
    let rt = http::runtime();
    Ok(match name {
        "modMigrate.reset" => {
            http::reset_net_state();
            Value::Null
        }
        "modMigrate.isBundledXClientMod" => json!(mod_migrate::is_bundled_xclient_mod(&s(args, 0))),
        "modMigrate.check" => rt.block_on(mod_migrate::check_mods_for_version(args.first().unwrap_or(&Value::Null))),
        "modMigrate.migrate" => {
            let mut logs = Vec::new();
            match rt.block_on(mod_migrate::migrate_mods_to_version(&s(args, 0), args.get(1).unwrap_or(&json!({})), &mut |l| logs.push(l))) {
                Ok(v) => json!({ "result": v, "logs": logs }),
                Err(_) => json!({ "error": "threw", "logs": logs }),
            }
        }
        "modMigrate.removeOutdated" => {
            let names: Vec<String> = args.get(1).and_then(Value::as_array).map(|a| a.iter().map(js::to_string).collect()).unwrap_or_default();
            mod_migrate::remove_outdated_from_game(&s(args, 0), &names);
            Value::Null
        }
        other => return Err(format!("unknown fn {other}")),
    })
}

fn s(args: &[Value], i: usize) -> String {
    js::or_empty(args.get(i))
}

fn logged(r: Result<Value, perf_mods::PerfError>, logs: Vec<String>) -> Value {
    match r {
        Ok(v) => json!({ "result": v, "logs": logs }),
        Err(perf_mods::PerfError::Cancelled) => json!({ "error": "cancelled", "logs": logs }),
        Err(perf_mods::PerfError::Fs(_)) => json!({ "error": "threw", "logs": logs }),
    }
}

pub fn call(name: &str, args: &[Value]) -> Result<Value, String> {
    if name.starts_with("modMigrate.") {
        return mod_migrate(name, args);
    }
    if name.starts_with("modDownload.") {
        return mod_download(name, args);
    }
    clock::set_test_now(Some(NOW));
    let rt = http::runtime();
    let opts = args.get(2).cloned().unwrap_or(json!({}));
    let mut logs = Vec::new();
    Ok(match name {
        "perfMods.reset" => {
            http::reset_net_state();
            Value::Null
        }
        "perfMods.isPerfFamilyJar" => json!(perf_mods::is_perf_family_jar(&s(args, 0))),
        "perfMods.loadManaged" => json!({ "files": perf_mods::load_managed(&s(args, 0)) }),
        "perfMods.clearPerfModBlocklist" => {
            let files: Vec<String> = args.get(2).and_then(Value::as_array).map(|a| a.iter().map(js::to_string).collect()).unwrap_or_default();
            perf_mods::clear_perf_mod_blocklist(&s(args, 1), &files);
            Value::Null
        }
        "perfMods.park" => {
            let r = perf_mods::park_performance_mods(&s(args, 1), &mut |m| logs.push(m)).map_err(perf_mods::PerfError::Fs);
            logged(r, logs)
        }
        "perfMods.sync" => {
            let o = perf_mods::SyncOpts { mc_version: opts.get("mcVersion"), loader: opts.get("loader"), enabled: js::truthy(opts.get("enabled")) };
            let r = rt.block_on(perf_mods::sync_performance_mods(&s(args, 0), &s(args, 1), o, &mut |m| logs.push(m)));
            logged(r, logs)
        }
        "perfMods.ensureFabricApi" => {
            let r = rt.block_on(perf_mods::ensure_fabric_api_for_version(
                &s(args, 0),
                &s(args, 1),
                opts.get("mcVersion"),
                opts.get("loader"),
                &mut |m| logs.push(m),
            ));
            logged(r, logs)
        }
        other => return Err(format!("unknown fn {other}")),
    })
}

/// `{ result, logs }`, or `{ error: message, logs }` when the call threw.
fn dl_logged(r: Result<Value, DlError>, logs: Vec<String>) -> Value {
    match r {
        Ok(v) => json!({ "result": v, "logs": logs }),
        Err(e) => json!({ "error": e.message(), "logs": logs }),
    }
}

fn mod_download(name: &str, args: &[Value]) -> Result<Value, String> {
    let rt = http::runtime();
    let empty = json!({});
    let o = args.get(1).unwrap_or(&empty);
    let t = Target::from_opts(o);
    let list = |k: &str| o.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut logs = Vec::new();
    Ok(match name {
        "modDownload.reset" => {
            http::reset_net_state();
            Value::Null
        }
        "modDownload.projectIdFromLibraryId" => json!(md::project_id_from_library_id(&js::to_string(args.first().unwrap_or(&json!(""))))),
        "modDownload.jarPresentInMods" => json!(md::jar_present_in_mods(&s(args, 0), &s(args, 1))),
        "modDownload.getProjectTitle" => dl_logged(rt.block_on(md::get_project_title(&s(args, 0))).map(|t| json!(t)), logs),
        "modDownload.resolveModrinthVersion" => dl_logged(rt.block_on(md::resolve_modrinth_version(&s(args, 0), &t)), logs),
        "modDownload.resolveProjectByModId" => dl_logged(rt.block_on(md::resolve_project_by_mod_id(&s(args, 0))), logs),
        "modDownload.downloadModrinthProject" => {
            dl_logged(rt.block_on(md::download_modrinth_project(&s(args, 0), &js::or_empty(o.get("projectId")), &t)), logs)
        }
        "modDownload.downloadModrinthWithDeps" => {
            let mut seen = Vec::new();
            let r = rt.block_on(md::download_modrinth_with_deps(&s(args, 0), &js::or_empty(o.get("projectId")), &t, &mut seen, 0, &mut |l| logs.push(l)));
            dl_logged(r, logs)
        }
        "modDownload.ensureRequiredDependencies" => {
            let skip_names = list("skipNames");
            let skip = move |f: &Value| f.get("fileName").is_some_and(|n| skip_names.contains(n));
            let mut seen = Vec::new();
            let r = rt.block_on(md::ensure_required_dependencies(&s(args, 0), &list("projectIds"), &t, &js::or_empty(o.get("modsDir")), &mut seen, &skip, &mut |l| logs.push(l)));
            dl_logged(r, logs)
        }
        "modDownload.placeFilesInModsDir" => {
            let files = args.get(1).and_then(Value::as_array).cloned().unwrap_or_default();
            let revive = js::truthy(args.get(2).and_then(|x| x.get("revive")));
            dl_logged(md::place_files_in_mods_dir(&s(args, 0), &files, revive, &mut |l| logs.push(l)).map(|n| json!(n)), logs)
        }
        "modDownload.installMissingModsByIds" => {
            let dir = js::or_empty(o.get("modsDir"));
            let r = rt.block_on(md::install_missing_mods_by_ids(&s(args, 0), &list("fixes"), &t, Some(dir.as_str()), &mut |l| logs.push(l)));
            dl_logged(r, logs)
        }
        other => return Err(format!("unknown fn {other}")),
    })
}
