//! Parity calls for servers. Calls that may start background icon refreshes wait for them, so
//! servers.dat is final before the harness compares files.

use serde_json::{Value, json};
use std::time::Duration;
use xclient_core::{clock, http, java_runtime as jr, js, servers};

const NOW: f64 = 1_760_000_000_000.0;

pub fn handles(name: &str) -> bool {
    name.starts_with("servers.") || name.starts_with("javaRuntime.")
}

fn timeout(opts: Option<&Value>, default: u64) -> Duration {
    Duration::from_millis(opts.and_then(|o| o.get("timeoutMs")).and_then(Value::as_u64).unwrap_or(default))
}

pub fn call(name: &str, args: &[Value]) -> Result<Value, String> {
    clock::set_test_now(Some(NOW));
    if name.starts_with("javaRuntime.") {
        return java_call(name, args);
    }
    let rt = http::runtime();
    let dir = js::or_empty(args.first());
    let r = match name {
        "servers.wait" => Ok(Value::Null),
        "servers.normalizeAddress" => Ok(json!(servers::normalize_address(args.first()))),
        "servers.parseHostPort" => Ok(servers::parse_host_port_json(args.first())),
        "servers.quickPlayForVersion" => Ok(json!(servers::quick_play_for_version(args.first(), args.get(1)))),
        "servers.pingServerStatus" => Ok(json!(rt.block_on(servers::ping_server_status(&js::or_empty(args.first()), timeout(args.get(1), 2500))))),
        "servers.measureServerLatency" => Ok(json!(rt.block_on(servers::measure_server_latency(args.first(), timeout(args.get(1), 2200))))),
        "servers.loadLastServer" => Ok(json!(servers::load_last_server(&dir))),
        "servers.saveLastServer" => Ok(json!(servers::save_last_server(&dir, args.get(1)))),
        "servers.listServers" => rt.block_on(servers::list_servers(&dir)),
        "servers.addServer" => rt.block_on(servers::add_server(&dir, args.get(1).unwrap_or(&json!({})))),
        "servers.ensureServerListed" => rt.block_on(servers::ensure_server_listed(&dir, args.get(1), args.get(2))).map(|_| Value::Null),
        other => return Err(format!("unknown fn {other}")),
    };
    servers::wait_background();
    r.map_err(|_| "threw".to_string())
}

/// `{ result | error, logs, progress }` for the installers; progress events in arrival order.
fn java_call(name: &str, args: &[Value]) -> Result<Value, String> {
    let rt = http::runtime();
    let s = |i: usize| js::or_empty(args.get(i));
    // The mock's answer for fixed URLs depends on a mode both sides set first.
    if let Some(url) = args.get(2).and_then(Value::as_str).filter(|u| u.contains("/mode/")) {
        let _ = rt.block_on(http::get_json_following(url, &[]));
    }
    let logs = std::sync::Mutex::new(Vec::new());
    let progress = std::sync::Mutex::new(Vec::new());
    let log = |l: String| logs.lock().unwrap().push(l);
    let prog = |p: Value| progress.lock().unwrap().push(p);
    let packed = |r: Result<Value, String>| {
        let (logs, progress) = (logs.lock().unwrap().clone(), progress.lock().unwrap().clone());
        match r {
            Ok(v) => json!({ "result": v, "logs": logs, "progress": progress }),
            Err(e) => json!({ "error": e, "logs": logs }),
        }
    };
    Ok(match name {
        "javaRuntime.wait" => Value::Null,
        "javaRuntime.requiredJavaMajor" => json!(jr::required_java_major(&s(0))),
        "javaRuntime.componentForMajor" => {
            let c = jr::component_for_major(js::to_number(args.first()));
            json!({ "min": c.min, "component": c.component, "label": c.label })
        }
        "javaRuntime.findJavaInDir" => json!(jr::find_java_in_dir(&s(0))),
        "javaRuntime.findJdk25" => json!(jr::find_jdk25_under(&s(0))),
        "javaRuntime.listInstalledRuntimes" => json!(jr::list_installed_runtimes(&s(0)).map_err(|_| "threw".to_string())?),
        "javaRuntime.getJavaRequirement" => {
            let system = args.get(3).cloned();
            let find = system.as_ref().map(|v| {
                let v = v.clone();
                move |major: i64| if v.as_str() == Some("$MAJOR") { json!(format!("system-java-{major}")) } else { v.clone() }
            });
            let f: Option<&dyn Fn(i64) -> Value> = find.as_ref().map(|f| f as &dyn Fn(i64) -> Value);
            jr::get_java_requirement(&s(0), args.get(1), &s(2), f).map_err(|_| "threw".to_string())?
        }
        "javaRuntime.install" => {
            let major = args.get(1).and_then(|o| o.get("major")).map(|m| js::to_number(Some(m)));
            packed(rt.block_on(jr::install_java_runtime(&s(0), major, &log, &prog)))
        }
        "javaRuntime.ensureTemurin" => packed(Ok(rt.block_on(jr::ensure_temurin25(&s(0), &log, &prog)))),
        other => return Err(format!("unknown fn {other}")),
    })
}
