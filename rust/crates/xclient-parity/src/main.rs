//! Parity runner: reads a JSON array of `{ "fn": "...", "args": [...] }` calls on stdin and
//! prints a JSON array of results. rust/parity/run.cjs sends the same calls to the Node
//! original and compares the two answers.

use serde_json::{Value, json};
use std::io::Read;
use std::path::Path;
use std::time::Duration;
use xclient_core::http::{self, NetError};
use xclient_core::modrinth_jar;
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
        name if name.starts_with("httpGet.") || name.starts_with("modrinthJar.") => {
            return net_call(name, args).map_err(|e| net_error_class(&e));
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
