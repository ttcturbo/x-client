//! Running helper programs (ffmpeg, yt-dlp) the way the Node code does with `spawn` and
//! `spawnSync`: no console window, a time limit, and stdout/stderr collected as text.

use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub struct Output {
    /// Exited with status 0.
    pub ok: bool,
    /// The exit code; `None` when it couldn't start, timed out or was killed.
    pub status: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    /// Why it couldn't start (Node's `error` event).
    pub spawn_error: Option<String>,
}

/// Hide the console window a console program would otherwise flash up.
pub fn hide_window(c: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let _ = c;
}

/// Keep at most the last 40 000 characters once past 80 000, as runCmd does chunk by chunk.
fn read_capped(mut r: impl Read) -> String {
    let mut text = String::new();
    let mut buf = [0u8; 8192];
    loop {
        match r.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                text.push_str(&String::from_utf8_lossy(&buf[..n]));
                if text.len() > 80_000 {
                    let mut cut = text.len() - 40_000;
                    while !text.is_char_boundary(cut) {
                        cut += 1;
                    }
                    text.drain(..cut);
                }
            }
        }
    }
    text
}

/// Run `cmd args`, killing it after `timeout`.
pub fn run(cmd: &str, args: &[String], timeout: Duration) -> Output {
    let mut c = Command::new(cmd);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    hide_window(&mut c);
    let mut child = match c.spawn() {
        Ok(child) => child,
        Err(e) => {
            return Output { ok: false, status: None, stdout: String::new(), stderr: String::new(), timed_out: false, spawn_error: Some(e.to_string()) };
        }
    };
    let out = child.stdout.take().map(|s| std::thread::spawn(move || read_capped(s)));
    let err = child.stderr.take().map(|s| std::thread::spawn(move || read_capped(s)));
    let deadline = Instant::now() + timeout;
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.code(),
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                timed_out = true;
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(5)),
            Err(_) => break None,
        }
    };
    let stdout = out.and_then(|h| h.join().ok()).unwrap_or_default();
    let stderr = err.and_then(|h| h.join().ok()).unwrap_or_default();
    Output { ok: status == Some(0), status, stdout, stderr, timed_out, spawn_error: None }
}

/// Whether `cmd flag` runs and exits 0 (how the Node code tests for ffmpeg and yt-dlp).
pub fn runs(cmd: &str, flag: &str, timeout: Duration) -> bool {
    run(cmd, &[flag.to_string()], timeout).ok
}
