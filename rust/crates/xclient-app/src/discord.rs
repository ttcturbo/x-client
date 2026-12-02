//! "Playing X Client" on Discord: the core's presence controller on the real Discord pipe.
//!
//! The controller needs timers, the Local-only check and a connection; this is that host. Its
//! timers and connection live on the shared tokio runtime. Tests never start it (no Discord).

use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, Weak};
use xclient_core::discord_presence::{DiscordPresence, PresenceHost, RpcConn};
use xclient_core::mod_menu::{TimerFn, TimerId};
use xclient_core::video_overlay::BoxFuture;

struct Host {
    app_data: String,
    seq: Mutex<u64>,
    timers: Mutex<HashMap<u64, tokio::task::JoinHandle<()>>>,
    presence: OnceLock<Weak<DiscordPresence>>,
    conn: Mutex<u64>,
}

impl PresenceHost for Host {
    fn now(&self) -> f64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0)
    }

    fn set_timer(&self, ms: u64, repeat: bool, f: TimerFn) -> TimerId {
        let id = {
            let mut s = self.seq.lock().unwrap();
            *s += 1;
            *s
        };
        let task = xclient_core::http::runtime().spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(ms)).await;
                f();
                if !repeat {
                    break;
                }
            }
        });
        self.timers.lock().unwrap().insert(id, task);
        id
    }

    fn clear_timer(&self, id: TimerId) {
        if let Some(t) = self.timers.lock().unwrap().remove(&id) {
            t.abort();
        }
    }

    fn local_only(&self) -> bool {
        xclient_core::privacy::is_local_only(Some(std::path::Path::new(&self.app_data)))
    }

    fn register(&self, _id: &str) {}

    fn connect(&self, client_id: &str) -> BoxFuture<Result<(u64, Arc<dyn RpcConn>), String>> {
        let n = {
            let mut c = self.conn.lock().unwrap();
            *c += 1;
            *c
        };
        let presence = self.presence.get().cloned();
        let client_id = client_id.to_string();
        Box::pin(async move {
            let ipc = xclient_core::discord_presence::DiscordIpc::connect(&client_id, move || {
                if let Some(p) = presence.and_then(|w| w.upgrade()) {
                    p.on_disconnected(n);
                }
            })
            .await?;
            let conn: Arc<dyn RpcConn> = ipc;
            Ok((n, conn))
        })
    }
}

static PRESENCE: OnceLock<Arc<DiscordPresence>> = OnceLock::new();

/// The shared controller (created on first use; nothing connects until something asks).
pub fn presence() -> &'static Arc<DiscordPresence> {
    PRESENCE.get_or_init(|| {
        let app_data = crate::data::app_data().to_string_lossy().into_owned();
        let host = Arc::new(Host { app_data: app_data.clone(), seq: Mutex::new(0), timers: Mutex::new(HashMap::new()), presence: OnceLock::new(), conn: Mutex::new(0) });
        let p = DiscordPresence::new(&app_data, host.clone());
        let _ = host.presence.set(Arc::downgrade(&p));
        p
    })
}

/// Run a controller call inside the runtime (it spawns tasks).
fn enter<T>(f: impl FnOnce() -> T) -> T {
    let _g = xclient_core::http::runtime().enter();
    f()
}

/// Connect at launcher start when the player turned Discord on.
pub fn start() {
    if cfg!(test) {
        return;
    }
    enter(|| presence().start());
}

pub fn set_enabled(on: bool) -> Value {
    if cfg!(test) {
        return presence().save_settings(&serde_json::json!({ "enabled": on && !presence_local_only() }));
    }
    enter(|| presence().set_enabled(on))
}

fn presence_local_only() -> bool {
    xclient_core::privacy::is_local_only(Some(&crate::data::app_data()))
}

pub fn status() -> Value {
    presence().get_status()
}

/// Tell Discord the game started / stopped (best effort).
pub fn in_game(on: bool, profile: &str, mc: &str, loader: &str) {
    if cfg!(test) {
        return;
    }
    enter(|| presence().update_activity(&serde_json::json!({ "inGame": on, "profileName": profile, "mcVersion": mc, "loader": loader })));
}
