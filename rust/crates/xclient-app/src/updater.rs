//! Self-update of the packaged exe: the core's AppUpdate against exorcism.site/xclient/latest.json
//! (checks 8 s after start and every 6 hours; stages the new exe next to this one, verified by
//! SHA-256; a hidden PowerShell swaps it in after X Client closes).

use serde_json::Value;
use std::sync::{Arc, Mutex, OnceLock};
use xclient_core::app_update::{AppUpdate, UpdateHost};
use xclient_core::mod_menu::{TimerFn, TimerId};

static UPDATE: OnceLock<Arc<AppUpdate>> = OnceLock::new();
static STATE: Mutex<Option<Value>> = Mutex::new(None);

struct Host;

impl UpdateHost for Host {
    fn is_packaged(&self) -> bool {
        crate::payload::is_packaged()
    }
    fn exe_path(&self) -> String {
        std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
    }
    fn version(&self) -> String {
        env!("XCLIENT_VERSION").to_string()
    }
    fn app_data(&self) -> String {
        crate::data::app_data().to_string_lossy().into_owned()
    }
    fn temp_dir(&self) -> String {
        std::env::temp_dir().to_string_lossy().into_owned()
    }
    fn now(&self) -> f64 {
        xclient_core::clock::now_ms()
    }
    fn notify(&self, state: &Value) {
        *STATE.lock().unwrap() = Some(state.clone());
    }
    fn spawn_powershell(&self, args: &[String]) -> Result<(), String> {
        let mut c = std::process::Command::new("powershell.exe");
        c.args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW | DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
            c.creation_flags(0x0800_0000 | 0x0000_0008 | 0x0000_0200);
        }
        c.spawn().map(|_| ()).map_err(|e| e.to_string())
    }
    fn quit(&self) {
        std::process::exit(0);
    }
    fn set_timer(&self, ms: u64, repeat: bool, f: TimerFn) -> TimerId {
        let id = xclient_core::http::runtime().spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
                f();
                if !repeat {
                    break;
                }
            }
        });
        // The id only matters for clearing; the process lives as long as the timers.
        std::mem::forget(id);
        0
    }
}

/// Start the update checks (packaged builds only).
pub fn start() {
    let u = UPDATE.get_or_init(|| AppUpdate::new(Arc::new(Host)));
    let _g = xclient_core::http::runtime().enter();
    u.start();
}

/// The app is quitting: install a staged update once it has exited.
pub fn before_quit() {
    if let Some(u) = UPDATE.get() {
        u.before_quit();
    }
}

/// A line for the About page, or "" when there is nothing to say.
pub fn message() -> String {
    STATE.lock().unwrap().as_ref().map(|s| xclient_core::js::or_empty(s.get("message"))).unwrap_or_default()
}
