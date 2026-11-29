//! Parity calls for servers. Calls that may start background icon refreshes wait for them, so
//! servers.dat is final before the harness compares files.

use serde_json::{Value, json};
use std::time::Duration;
use xclient_core::{clock, http, js, servers};

const NOW: f64 = 1_760_000_000_000.0;

pub fn handles(name: &str) -> bool {
    name.starts_with("servers.")
}

fn timeout(opts: Option<&Value>, default: u64) -> Duration {
    Duration::from_millis(opts.and_then(|o| o.get("timeoutMs")).and_then(Value::as_u64).unwrap_or(default))
}

pub fn call(name: &str, args: &[Value]) -> Result<Value, String> {
    clock::set_test_now(Some(NOW));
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
