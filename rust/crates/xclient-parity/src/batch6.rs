//! Parity calls for performance (settings, JVM args, options.txt and Sodium tweaks).

use serde_json::{Value, json};
use xclient_core::{clock, js, performance as perf};

const NOW: f64 = 1_760_000_000_000.0;

pub fn handles(name: &str) -> bool {
    name.starts_with("performance.")
}

pub fn call(name: &str, args: &[Value]) -> Result<Value, String> {
    clock::set_test_now(Some(NOW));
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
