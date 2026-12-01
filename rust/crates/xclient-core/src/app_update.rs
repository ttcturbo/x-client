//! Port of electron/appUpdate.cjs: self-update for the portable X-Client.exe.
//!
//! On start (packaged portable builds only) the release feed at exorcism.site/xclient/latest.json
//! is read. When it lists a newer version, the new exe is downloaded next to the running one in
//! the background and checked against its SHA-256. When X Client closes, a tiny hidden
//! PowerShell script waits for it to exit, swaps the file in place and (if asked) starts the new
//! version.
//!
//! The app around it (packaged or not, version, folders, the window to tell, starting
//! PowerShell, quitting, timers) is the [`UpdateHost`].

use crate::js;
use crate::mod_menu::{TimerFn, TimerId};
use serde_json::{Map, Value, json};
use std::sync::{Arc, Mutex, Weak};

pub const DEFAULT_FEED_URL: &str = "https://exorcism.site/xclient/latest.json";
pub const CHECK_EVERY_MS: u64 = 6 * 60 * 60 * 1000;
const UA: &str = "X-Client-Updater";

pub trait UpdateHost: Send + Sync {
    /// Electron's `app.isPackaged`.
    fn is_packaged(&self) -> bool;
    /// The portable exe being run (`PORTABLE_EXECUTABLE_FILE`); "" when not the portable build.
    fn exe_path(&self) -> String;
    fn version(&self) -> String;
    /// `%APPDATA%` (the update log goes in `.xclient\logs\update.log` there).
    fn app_data(&self) -> String;
    /// Where to stage the download when the exe's folder can't be written.
    fn temp_dir(&self) -> String;
    /// Milliseconds since the epoch.
    fn now(&self) -> f64;
    /// This process, which the install script waits on.
    fn pid(&self) -> u32 {
        std::process::id()
    }
    /// The launcher window's `app-update` message.
    fn notify(&self, state: &Value);
    /// Start `powershell.exe <args>` hidden and detached.
    fn spawn_powershell(&self, args: &[String]) -> Result<(), String>;
    /// Quit the app (its quit runs [`AppUpdate::before_quit`]).
    fn quit(&self);
    fn set_timer(&self, ms: u64, repeat: bool, f: TimerFn) -> TimerId;
    /// `XCLIENT_UPDATE_FEED`: a test feed (which may also serve plain http).
    fn feed_override(&self) -> Option<String> {
        std::env::var("XCLIENT_UPDATE_FEED").ok().filter(|s| !s.is_empty())
    }
}

/// `parseVersion`: up to three numbers from "v1.2.3-beta" (missing or junk parts are 0).
pub fn parse_version(v: &Value) -> Vec<f64> {
    let s = if js::truthy(Some(v)) { js::to_string(v) } else { "0".into() };
    let s = s.strip_prefix('v').unwrap_or(&s);
    s.split(['.', '+', '-'])
        .take(3)
        .map(|n| {
            let x = js::parse_int(n);
            if x.is_nan() || x == 0.0 { 0.0 } else { x }
        })
        .collect()
}

pub fn is_newer(latest: &Value, current: &Value) -> bool {
    let a = parse_version(latest);
    let b = parse_version(current);
    for i in 0..3 {
        let x = a.get(i).copied().unwrap_or(0.0);
        let y = b.get(i).copied().unwrap_or(0.0);
        if x != y {
            return x > y;
        }
    }
    false
}

/// Throttle for download progress: report when it moved by at least a tenth.
pub fn progress_due(p: f64, last: f64) -> bool {
    p - last >= 0.1
}

fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The message V8 gives for `res.json()` on text that isn't JSON.
fn json_error(text: &str, e: &serde_json::Error) -> String {
    crate::v8_json::parse_error(text).unwrap_or_else(|| e.to_string())
}

fn ps_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

struct Staged {
    file: String,
    version: String,
}

struct State {
    state: Map<String, Value>,
    staged: Option<Staged>,
    apply_queued: bool,
    timer: Option<TimerId>,
}

pub struct AppUpdate {
    host: Arc<dyn UpdateHost>,
    st: Mutex<State>,
    client: reqwest::Client,
    me: Weak<AppUpdate>,
}

impl AppUpdate {
    pub fn new(host: Arc<dyn UpdateHost>) -> Arc<Self> {
        let mut state = Map::new();
        state.insert("status".into(), json!("idle"));
        state.insert("current".into(), Value::Null);
        state.insert("latest".into(), Value::Null);
        state.insert("message".into(), json!(""));
        let client = reqwest::Client::builder()
            // fetch follows up to 20 redirects and ignores HTTP_PROXY.
            .redirect(reqwest::redirect::Policy::limited(20))
            .no_proxy()
            .build()
            .expect("http client");
        Arc::new_cyclic(|me| Self { host, st: Mutex::new(State { state, staged: None, apply_queued: false, timer: None }), client, me: me.clone() })
    }

    fn s(&self) -> std::sync::MutexGuard<'_, State> {
        self.st.lock().unwrap()
    }

    pub fn state(&self) -> Value {
        Value::Object(self.s().state.clone())
    }

    fn feed_url(&self) -> String {
        self.host.feed_override().unwrap_or_else(|| DEFAULT_FEED_URL.into())
    }

    fn set_state(&self, patch: Value) {
        let snapshot = {
            let mut s = self.s();
            if let Value::Object(p) = patch {
                for (k, v) in p {
                    s.state.insert(k, v);
                }
            }
            Value::Object(s.state.clone())
        };
        self.host.notify(&snapshot);
    }

    fn log(&self, line: &str) {
        let file = js::path_join(&self.host.app_data(), r".xclient\logs\update.log");
        let _ = std::fs::create_dir_all(js::dirname(&file));
        let stamp = chrono::DateTime::from_timestamp_millis(self.host.now() as i64).unwrap_or_default().format("%Y-%m-%dT%H:%M:%S%.3fZ");
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&file) {
            let _ = write!(f, "[{stamp}] {line}\n");
        }
    }

    /// Download `url` to `<dest>.part`, then rename it to `dest`. A failure part-way leaves the
    /// `.part` file, as Node does.
    async fn download(&self, url: &str, dest: &str, mut on_progress: impl FnMut(f64)) -> Result<(), String> {
        let mut res = self.client.get(url).header("User-Agent", UA).send().await.map_err(|_| "fetch failed".to_string())?;
        let status = res.status().as_u16();
        // fetch has no body for 204 / 205.
        if !(200..300).contains(&status) || status == 204 || status == 205 {
            return Err(format!("Download failed (HTTP {status})"));
        }
        let total = res.headers().get("content-length").and_then(|v| v.to_str().ok()).map(js::string_to_number).filter(|n| n.is_finite() && *n != 0.0).unwrap_or(0.0);
        let tmp = format!("{dest}.part");
        let mut out = std::fs::File::create(&tmp).map_err(|e| js::fs_error_message(&e, "open", &tmp))?;
        let mut got = 0usize;
        use std::io::Write;
        loop {
            let chunk = res.chunk().await.map_err(|_| "terminated".to_string())?;
            let Some(chunk) = chunk else { break };
            got += chunk.len();
            out.write_all(&chunk).map_err(|e| e.to_string())?;
            if total != 0.0 {
                on_progress(got as f64 / total);
            }
        }
        drop(out);
        js::node_rename(&tmp, dest).map_err(|e| format!("{}, rename '{tmp}' -> '{dest}'", js::fs_error_message(&e, "rename", &tmp).split(", rename").next().unwrap_or_default()))
    }

    async fn check_inner(&self, current: &str) -> Result<(), String> {
        let feed_url = self.feed_url();
        let res = self
            .client
            .get(format!("{feed_url}?t={}", js::number_to_string(self.host.now())))
            .header("User-Agent", UA)
            .header("Cache-Control", "no-cache")
            .send()
            .await
            .map_err(|_| "fetch failed".to_string())?;
        let status = res.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(format!("Feed HTTP {status}"));
        }
        let bytes = res.bytes().await.map_err(|_| "terminated".to_string())?;
        let text = String::from_utf8_lossy(&bytes);
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let feed: Value = serde_json::from_str(text).map_err(|e| json_error(text, &e))?;
        let field = |k: &str| if feed.is_object() { feed.get(k).cloned().unwrap_or(Value::Null) } else { Value::Null };
        let (version, url) = (field("version"), field("url"));
        if !js::truthy(Some(&version)) || !js::truthy(Some(&url)) || !is_newer(&version, &json!(current)) {
            self.set_state(json!({ "status": "current", "latest": if js::truthy(Some(&version)) { version } else { Value::Null }, "message": "" }));
            return Ok(());
        }
        // Never install a file we can't verify: no checksum or a plain-http link means skip it.
        let sha = field("sha256");
        let sha = if js::truthy(Some(&sha)) { js::to_string(&sha) } else { String::new() };
        if !is_sha256(&sha) {
            return Err("Release feed has no valid SHA-256; skipping this update".into());
        }
        let url = reqwest::Url::parse(&feed_url).and_then(|b| b.join(&js::to_string(&url))).map_err(|_| "Invalid URL".to_string())?.to_string();
        if !url.starts_with("https://") && self.host.feed_override().is_none() {
            return Err("Release download is not HTTPS; skipping this update".into());
        }
        // Stage next to the exe so the final swap is a same-drive rename; fall back to temp.
        let target = self.host.exe_path();
        let mut dir = js::dirname(&target);
        if !std::path::Path::new(&dir).exists() {
            dir = self.host.temp_dir();
        }
        let v = js::to_string(&version);
        let dest = js::path_join(&dir, &format!("X-Client.update-{v}.exe"));
        self.set_state(json!({ "status": "downloading", "latest": version, "message": format!("Downloading X Client {v}\u{2026}") }));
        self.log(&format!("update {current} \u{2192} {v} \u{b7} downloading {url}"));
        let mut last = 0.0;
        self.download(&url, &dest, |p| {
            if progress_due(p, last) {
                last = p;
                self.set_state(json!({ "progress": p }));
            }
        })
        .await?;
        let got = {
            use sha2::Digest;
            let bytes = std::fs::read(&dest).map_err(|e| js::fs_error_message(&e, "open", &dest))?;
            sha2::Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>()
        };
        if got != sha.to_lowercase() {
            let _ = std::fs::remove_file(&dest);
            return Err("Downloaded file did not match the release checksum".into());
        }
        self.s().staged = Some(Staged { file: dest.clone(), version: v.clone() });
        self.log(&format!("update {v} ready at {dest}"));
        self.set_state(json!({
            "status": "ready",
            "progress": 1,
            "message": format!("X Client {v} is ready. It installs when you close X Client."),
        }));
        Ok(())
    }

    /// Read the feed and download a newer release (the state afterwards).
    pub async fn check_for_update(&self) -> Value {
        let target = self.host.exe_path();
        if !self.host.is_packaged() || target.is_empty() {
            return self.state();
        }
        let status = self.s().state.get("status").cloned().unwrap_or(Value::Null);
        if status == json!("downloading") || status == json!("ready") {
            return self.state();
        }
        let current = self.host.version();
        self.set_state(json!({ "status": "checking", "current": current }));
        if let Err(msg) = self.check_inner(&current).await {
            self.log(&format!("update check failed \u{b7} {msg}"));
            self.set_state(json!({ "status": "error", "message": msg }));
        }
        self.state()
    }

    /// Swap the staged exe in after this process exits; optionally start it again.
    pub fn apply_on_exit(&self, relaunch: bool) -> bool {
        let (file, version) = {
            let s = self.s();
            match &s.staged {
                Some(st) if !s.apply_queued => (st.file.clone(), st.version.clone()),
                _ => return false,
            }
        };
        let target = self.host.exe_path();
        if target.is_empty() || !std::path::Path::new(&file).exists() {
            return false;
        }
        self.s().apply_queued = true;
        let script = [
            "$ErrorActionPreference = 'SilentlyContinue'".to_string(),
            format!("$pidWait = {}", self.host.pid()),
            format!("$src = {}", ps_quote(&file)),
            format!("$dst = {}", ps_quote(&target)),
            "while (Get-Process -Id $pidWait) { Start-Sleep -Milliseconds 300 }".into(),
            // The portable wrapper unlocks the exe a moment after the app exits.
            "for ($i = 0; $i -lt 120; $i++) {".into(),
            "  try { Move-Item -LiteralPath $src -Destination $dst -Force -ErrorAction Stop; break }".into(),
            "  catch { Start-Sleep -Milliseconds 500 }".into(),
            "}".into(),
            if relaunch { "if (Test-Path -LiteralPath $dst) { Start-Process -FilePath $dst }".into() } else { String::new() },
        ]
        .join("\n");
        let args: Vec<String> = ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-Command"].iter().map(|s| s.to_string()).chain([script]).collect();
        match self.host.spawn_powershell(&args) {
            Ok(()) => {
                self.log(&format!("update {version} queued to install on exit{}", if relaunch { " (restart)" } else { "" }));
                true
            }
            Err(m) => {
                self.s().apply_queued = false;
                self.log(&format!("could not queue update \u{b7} {m}"));
                false
            }
        }
    }

    /// The `app-update-*` IPC channels; None for any other channel.
    pub async fn ipc(&self, channel: &str) -> Option<Value> {
        Some(match channel {
            "app-update-state" => {
                let mut s = self.s().state.clone();
                s.insert("current".into(), json!(self.host.version()));
                Value::Object(s)
            }
            "app-update-check" => self.check_for_update().await,
            "app-update-restart" => {
                if !self.apply_on_exit(true) {
                    return Some(json!({ "ok": false, "message": "No update is ready yet." }));
                }
                // setImmediate(() => app.quit()): after the reply is on its way.
                let host = self.host.clone();
                tokio::spawn(async move {
                    tokio::task::yield_now().await;
                    host.quit();
                });
                json!({ "ok": true })
            }
            _ => return None,
        })
    }

    /// The app is quitting: install a staged update after it exits.
    pub fn before_quit(&self) {
        self.apply_on_exit(false);
    }

    /// Check 8 s after start, then every 6 hours (packaged portable builds only).
    pub fn start(&self) {
        if !self.host.is_packaged() || self.host.exe_path().is_empty() {
            return;
        }
        let me = self.me.clone();
        let check: TimerFn = Arc::new(move || {
            if let Some(me) = me.upgrade() {
                crate::mod_menu::spawn_eager(async move {
                    me.check_for_update().await;
                });
            }
        });
        self.host.set_timer(8000, false, check.clone());
        let id = self.host.set_timer(CHECK_EVERY_MS, true, check);
        self.s().timer = Some(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert!(is_newer(&json!("1.2.10"), &json!("1.2.9")));
        assert!(is_newer(&json!("v2"), &json!("1.9.9")));
        assert!(!is_newer(&json!("1.2.3"), &json!("1.2.3-beta")));
        assert!(!is_newer(&json!(null), &json!("0.0.0")));
        assert!(is_newer(&json!(2), &json!("1.0")));
        assert_eq!(parse_version(&json!("1.x.3+7")), vec![1.0, 0.0, 3.0]);
        assert!(progress_due(0.1, 0.0) && !progress_due(0.15, 0.1));
        assert_eq!(ps_quote("C:\\it's"), "'C:\\it''s'");
    }
}
