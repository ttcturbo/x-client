//! A stand-in for java.exe / javaw.exe in the launch parity cases (rust/parity/cases/mclc.cjs),
//! so both sides can "start Minecraft" without a JDK or a real game.
//!
//! - `-version` prints a Temurin 21 banner on stderr (what minecraft-launcher-core's Java check
//!   reads) and exits 0.
//! - Anything else is a launch: the arguments, working directory and the environment variables
//!   that start with `FJ_`, `__GL` or `_JAVA` are written to `fake-java-run-<n>.json` in the
//!   working directory; a few game-like lines go to stdout (one with "Sound engine started"),
//!   and it exits with `FJ_EXIT` (default 0) after `FJ_SLEEP_MS` (default 50 ms).

use std::io::Write;

fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-version") {
        eprintln!("openjdk version \"21.0.4\" 2024-07-16 LTS");
        eprintln!("OpenJDK Runtime Environment Temurin-21.0.4+7 (build 21.0.4+7-LTS)");
        eprintln!("OpenJDK 64-Bit Server VM Temurin-21.0.4+7 (build 21.0.4+7-LTS, mixed mode, sharing)");
        return;
    }
    let cwd = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    let mut env: Vec<(String, String)> = std::env::vars().filter(|(k, _)| k.starts_with("FJ_") || k.starts_with("__GL") || k.starts_with("_JAVA")).collect();
    env.sort();
    let record = format!(
        "{{\"args\":[{}],\"cwd\":{},\"env\":{{{}}}}}",
        args.iter().map(|a| json_str(a)).collect::<Vec<_>>().join(","),
        json_str(&cwd),
        env.iter().map(|(k, v)| format!("{}:{}", json_str(k), json_str(v))).collect::<Vec<_>>().join(",")
    );
    let mut n = 0;
    let file = loop {
        let f = std::path::Path::new(&cwd).join(format!("fake-java-run-{n}.json"));
        if !f.exists() {
            break f;
        }
        n += 1;
    };
    let _ = std::fs::write(file, record);
    let mut out = std::io::stdout();
    let _ = writeln!(out, "[12:00:00] [main/INFO]: Loading Minecraft (fake)");
    let _ = writeln!(out, "[12:00:01] [Render thread/INFO]: Sound engine started");
    let _ = out.flush();
    let sleep = std::env::var("FJ_SLEEP_MS").ok().and_then(|s| s.parse().ok()).unwrap_or(50);
    std::thread::sleep(std::time::Duration::from_millis(sleep));
    let code = std::env::var("FJ_EXIT").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    std::process::exit(code);
}
