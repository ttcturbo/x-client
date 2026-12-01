//! Port of electron/discordPresence.cjs: "Playing X Client" in Discord (Rich Presence), with
//! its own setting in `.xclient\discord.json` and Local-only privacy turning it off.
//!
//! The controller keeps Node's connect / retry (5 s) / heartbeat (15 s) behaviour and talks to
//! Discord through [`PresenceHost::connect`]. [`DiscordIpc`] is the real connection: the
//! `discord-ipc-N` named pipe, as the `discord-rpc` npm package used it.

use crate::js;
use crate::mod_menu::{TimerFn, TimerId};
use crate::video_overlay::{BoxFuture, num};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex, Weak};

pub const BUILT_IN_CLIENT_ID: &str = "1533672189042364478";
const RETRY_MS: u64 = 5000;
const HEARTBEAT_MS: u64 = 15_000;

/// One live connection to Discord.
pub trait RpcConn: Send + Sync {
    /// discord-rpc's `setActivity(payload)`: `{ details, state, startTimestamp, instance }`.
    fn set_activity(&self, payload: Value) -> BoxFuture<Result<(), String>>;
    fn clear_activity(&self) -> BoxFuture<Result<(), String>>;
    fn destroy(&self);
}

pub trait PresenceHost: Send + Sync {
    fn now(&self) -> f64;
    fn set_timer(&self, ms: u64, repeat: bool, f: TimerFn) -> TimerId;
    fn clear_timer(&self, id: TimerId);
    /// Privacy's Local-only mode (on until the player turns it off).
    fn local_only(&self) -> bool;
    /// Register X Client as the `discord-<id>` protocol handler (best effort).
    fn register(&self, id: &str);
    /// Connect and log in; Ok once Discord said READY. The connection reports going away
    /// through [`DiscordPresence::on_disconnected`] with the id this returns.
    fn connect(&self, client_id: &str) -> BoxFuture<Result<(u64, Arc<dyn RpcConn>), String>>;
    fn client_id(&self) -> String {
        std::env::var("XCLIENT_DISCORD_CLIENT_ID").map(|s| s.trim().to_string()).unwrap_or_else(|_| BUILT_IN_CLIENT_ID.to_string())
    }
}

struct State {
    rpc: Option<(u64, Arc<dyn RpcConn>)>,
    started_at: f64,
    connecting: bool,
    enabled: bool,
    in_game: bool,
    profile_name: String,
    mc_version: String,
    loader: String,
    retry: Option<TimerId>,
    heartbeat: Option<TimerId>,
    last_error: String,
}

pub struct DiscordPresence {
    host: Arc<dyn PresenceHost>,
    file: String,
    st: Mutex<State>,
    me: Weak<DiscordPresence>,
}

impl DiscordPresence {
    pub fn new(app_data: &str, host: Arc<dyn PresenceHost>) -> Arc<Self> {
        let root = js::path_join(app_data, ".xclient");
        let _ = std::fs::create_dir_all(&root);
        let now = host.now();
        Arc::new_cyclic(|me| Self {
            host,
            file: js::path_join(&root, "discord.json"),
            me: me.clone(),
            st: Mutex::new(State {
                rpc: None,
                started_at: now,
                connecting: false,
                enabled: true,
                in_game: false,
                profile_name: "X Client".into(),
                mc_version: String::new(),
                loader: String::new(),
                retry: None,
                heartbeat: None,
                last_error: String::new(),
            }),
        })
    }

    fn s(&self) -> std::sync::MutexGuard<'_, State> {
        self.st.lock().unwrap()
    }

    pub fn load_settings(&self) -> Value {
        let from_file = std::fs::read_to_string(&self.file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).unwrap_or(Value::Null);
        let enabled = from_file.get("enabled") == Some(&json!(true));
        self.s().enabled = enabled;
        json!({ "enabled": enabled, "clientId": self.host.client_id() })
    }

    pub fn save_settings(&self, patch: &Value) -> Value {
        self.load_settings();
        if let Some(Value::Bool(b)) = patch.get("enabled") {
            self.s().enabled = *b;
        }
        let enabled = self.s().enabled;
        let _ = std::fs::write(&self.file, js::stringify(&json!({ "enabled": enabled }), 2));
        json!({ "enabled": enabled, "clientId": self.host.client_id() })
    }

    fn clear_retry(&self) {
        if let Some(t) = self.s().retry.take() {
            self.host.clear_timer(t);
        }
    }

    fn clear_heartbeat(&self) {
        if let Some(t) = self.s().heartbeat.take() {
            self.host.clear_timer(t);
        }
    }

    fn schedule_retry(&self) {
        self.clear_retry();
        if !self.s().enabled || self.host.client_id().is_empty() {
            return;
        }
        let me = self.me.clone();
        let id = self.host.set_timer(
            RETRY_MS,
            false,
            Arc::new(move || {
                if let Some(me) = me.upgrade() {
                    me.s().retry = None;
                    crate::mod_menu::spawn_eager(async move {
                        me.connect().await;
                    });
                }
            }),
        );
        self.s().retry = Some(id);
    }

    fn ensure_heartbeat(&self) {
        if self.s().heartbeat.is_some() {
            return;
        }
        let me = self.me.clone();
        let id = self.host.set_timer(
            HEARTBEAT_MS,
            true,
            Arc::new(move || {
                if let Some(me) = me.upgrade()
                    && me.s().rpc.is_some()
                    && me.s().enabled
                {
                    me.push_activity();
                }
            }),
        );
        self.s().heartbeat = Some(id);
    }

    fn clear_activity(&self) {
        let Some((_, rpc)) = self.s().rpc.clone() else { return };
        let fut = rpc.clear_activity();
        tokio::spawn(async move {
            let _ = fut.await;
        });
    }

    fn push_activity(&self) {
        let (rpc, payload) = {
            let s = self.s();
            let Some((_, rpc)) = s.rpc.clone() else { return };
            if !s.enabled || self.host.client_id().is_empty() {
                return;
            }
            let mut parts: Vec<String> = vec![];
            if !s.profile_name.is_empty() {
                parts.push(s.profile_name.clone());
            }
            if !s.mc_version.is_empty() {
                parts.push(if s.loader.is_empty() { s.mc_version.clone() } else { format!("{} \u{b7} {}", s.mc_version, s.loader) });
            }
            let state = parts.join(" \u{b7} ");
            (
                rpc,
                json!({
                    "details": if s.in_game { "Playing Minecraft" } else { "In the launcher" },
                    "state": if state.is_empty() { "X Client".to_string() } else { state },
                    "startTimestamp": num(s.started_at),
                    "instance": false,
                }),
            )
        };
        let fut = rpc.set_activity(payload);
        let me = self.me.clone();
        crate::mod_menu::spawn_eager(async move {
            let r = fut.await;
            crate::mod_menu::tick().await;
            if let Some(me) = me.upgrade() {
                me.s().last_error = match r {
                    Ok(()) => String::new(),
                    Err(m) => m,
                };
            }
        });
    }

    fn disconnect(&self) {
        self.clear_heartbeat();
        let prev = {
            let mut s = self.s();
            s.connecting = false;
            s.rpc.take()
        };
        if let Some((_, prev)) = prev {
            prev.destroy();
        }
    }

    /// Discord closed the connection `conn` (discord-rpc's `disconnected`).
    pub fn on_disconnected(&self, conn: u64) {
        let hit = {
            let mut s = self.s();
            if s.rpc.as_ref().is_some_and(|(id, _)| *id == conn) || s.connecting {
                s.rpc = None;
                s.connecting = false;
                s.last_error = "disconnected".into();
                true
            } else {
                false
            }
        };
        if hit {
            self.clear_heartbeat();
            if self.s().enabled {
                self.schedule_retry();
            }
        }
    }

    pub async fn connect(&self) -> Value {
        self.load_settings();
        if self.host.local_only() {
            self.s().enabled = false;
            self.clear_retry();
            self.disconnect();
            self.s().last_error.clear();
            return json!({ "ok": false, "connected": false, "reason": "local_only" });
        }
        let id = self.host.client_id();
        if !self.s().enabled || id.is_empty() {
            self.clear_retry();
            self.disconnect();
            self.s().last_error = if id.is_empty() { "missing_application_id".into() } else { String::new() };
            return json!({ "ok": false, "connected": false, "reason": "disabled_or_missing_id" });
        }
        if self.s().rpc.is_some() {
            self.push_activity();
            self.ensure_heartbeat();
            return json!({ "ok": true, "connected": true });
        }
        if self.s().connecting {
            return json!({ "ok": true, "connected": false, "reason": "connecting" });
        }
        self.s().connecting = true;
        self.clear_retry();
        self.host.register(&id);
        let r = self.host.connect(&id).await;
        if r.is_err() {
            crate::mod_menu::tick().await;
        }
        match r {
            Ok((conn, client)) => {
                // `ready` (emitted inside login)…
                let take = {
                    let s = self.s();
                    s.rpc.is_none() || s.rpc.as_ref().is_some_and(|(c, _)| *c == conn)
                };
                if take {
                    {
                        let mut s = self.s();
                        s.rpc = Some((conn, client.clone()));
                        s.connecting = false;
                        s.started_at = self.host.now();
                        s.last_error.clear();
                    }
                    self.push_activity();
                    self.ensure_heartbeat();
                }
                crate::mod_menu::tick().await;
                // …then login resolving.
                {
                    let mut s = self.s();
                    s.rpc = Some((conn, client));
                    s.connecting = false;
                    s.last_error.clear();
                }
                self.push_activity();
                self.ensure_heartbeat();
                json!({ "ok": true, "connected": true })
            }
            Err(m) => {
                self.disconnect();
                self.s().last_error = m.clone();
                if self.s().enabled {
                    self.schedule_retry();
                }
                json!({ "ok": false, "connected": false, "reason": "login_failed", "error": m })
            }
        }
    }

    fn connect_soon(&self) {
        let me = self.me.upgrade().expect("presence alive");
        crate::mod_menu::spawn_eager(async move {
            me.connect().await;
        });
    }

    pub fn start(&self) {
        self.load_settings();
        self.connect_soon();
    }

    pub fn update_activity(&self, partial: &Value) {
        {
            let mut s = self.s();
            if let Some(Value::Bool(b)) = partial.get("inGame") {
                s.in_game = *b;
            }
            if let Some(Value::String(n)) = partial.get("profileName")
                && !js::trim(n).is_empty()
            {
                s.profile_name = js::trim(n).to_string();
            }
            if let Some(Value::String(v)) = partial.get("mcVersion") {
                s.mc_version = v.clone();
            }
            if let Some(Value::String(l)) = partial.get("loader") {
                s.loader = l.clone();
            }
        }
        let (no_rpc, enabled) = {
            let s = self.s();
            (s.rpc.is_none(), s.enabled)
        };
        if no_rpc && enabled {
            self.connect_soon();
        } else {
            self.push_activity();
        }
    }

    pub fn set_enabled(&self, enabled: bool) -> Value {
        if enabled && self.host.local_only() {
            self.save_settings(&json!({ "enabled": false }));
            self.clear_retry();
            self.clear_activity();
            self.disconnect();
            self.s().last_error.clear();
            return self.get_status();
        }
        self.save_settings(&json!({ "enabled": enabled }));
        if self.s().enabled {
            self.s().last_error.clear();
            self.connect_soon();
        } else {
            self.clear_retry();
            self.clear_activity();
            self.disconnect();
            self.s().last_error.clear();
        }
        self.get_status()
    }

    pub fn get_status(&self) -> Value {
        self.load_settings();
        let blocked = self.host.local_only();
        let s = self.s();
        let mut out = json!({
            "ok": true,
            "enabled": if blocked { false } else { s.enabled },
            "clientId": self.host.client_id(),
            "connected": if blocked { false } else { s.rpc.is_some() },
            "inGame": s.in_game,
            "localOnly": blocked,
        });
        if !s.last_error.is_empty() {
            out["error"] = json!(s.last_error);
        }
        out
    }

    pub fn stop(&self) {
        self.clear_retry();
        self.clear_activity();
        self.disconnect();
    }
}

// ---------------------------------------------------------------- the Discord IPC pipe

const OP_HANDSHAKE: u32 = 0;
const OP_FRAME: u32 = 1;
const OP_CLOSE: u32 = 2;
const OP_PING: u32 = 3;
const OP_PONG: u32 = 4;

/// discord-rpc's `uuid()`: 32 hex digits in 8-4-4-4-12, version 4.
fn nonce() -> String {
    let mut b = [0u8; 16];
    let _ = getrandom::fill(&mut b);
    let mut s = String::new();
    for (i, byte) in b.iter().enumerate() {
        if [4, 6, 8, 10].contains(&i) {
            s.push('-');
        }
        let n = match i {
            6 => 0x40 | (byte & 0x0f),
            8 => byte & 0x3f,
            _ => *byte,
        };
        s.push_str(&format!("{n:02x}"));
    }
    s
}

/// The SET_ACTIVITY arguments discord-rpc builds from a `setActivity` payload.
pub fn activity_args(payload: &Value, pid: u32) -> Result<Value, String> {
    let mut activity = serde_json::Map::new();
    let p = |k: &str| payload.get(k).cloned().filter(|v| !v.is_null());
    if let Some(v) = p("state") {
        activity.insert("state".into(), v);
    }
    if let Some(v) = p("details") {
        activity.insert("details".into(), v);
    }
    if js::truthy(payload.get("startTimestamp")) || js::truthy(payload.get("endTimestamp")) {
        let mut ts = serde_json::Map::new();
        for (k, out) in [("startTimestamp", "start"), ("endTimestamp", "end")] {
            if let Some(v) = p(k) {
                if js::to_number(Some(&v)) > 2147483647000.0 {
                    return Err(format!("timestamps.{out} must fit into a unix timestamp"));
                }
                ts.insert(out.into(), v);
            }
        }
        activity.insert("timestamps".into(), Value::Object(ts));
    }
    activity.insert("instance".into(), json!(js::truthy(payload.get("instance"))));
    Ok(json!({ "pid": pid, "activity": activity }))
}

#[cfg(windows)]
pub use ipc::DiscordIpc;

#[cfg(windows)]
mod ipc {
    use super::*;
    use std::collections::HashMap;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::windows::named_pipe::ClientOptions;
    use tokio::sync::{mpsc, oneshot};

    type Pending = Arc<Mutex<HashMap<String, oneshot::Sender<Result<Value, String>>>>>;

    /// A logged-in `discord-ipc-N` connection.
    pub struct DiscordIpc {
        tx: mpsc::UnboundedSender<(u32, Value)>,
        pending: Pending,
    }

    fn frame(op: u32, data: &Value) -> Vec<u8> {
        let body = data.to_string().into_bytes();
        let mut out = Vec::with_capacity(8 + body.len());
        out.extend_from_slice(&op.to_le_bytes());
        out.extend_from_slice(&(body.len() as u32).to_le_bytes());
        out.extend_from_slice(&body);
        out
    }

    impl DiscordIpc {
        /// Open the first `discord-ipc-0..10` pipe, shake hands and wait (10 s) for READY.
        /// `on_close` runs once when Discord goes away.
        pub async fn connect(client_id: &str, on_close: impl FnOnce() + Send + 'static) -> Result<Arc<Self>, String> {
            let mut pipe = None;
            for i in 0..=10 {
                if let Ok(p) = ClientOptions::new().open(format!(r"\\?\pipe\discord-ipc-{i}")) {
                    pipe = Some(p);
                    break;
                }
            }
            let pipe = pipe.ok_or_else(|| "Could not connect".to_string())?;
            let (mut rd, mut wr) = tokio::io::split(pipe);
            let (tx, mut rx) = mpsc::unbounded_channel::<(u32, Value)>();
            let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
            let (ready_tx, ready_rx) = oneshot::channel::<()>();
            tokio::spawn(async move {
                while let Some((op, data)) = rx.recv().await {
                    if wr.write_all(&frame(op, &data)).await.is_err() || op == OP_CLOSE {
                        break;
                    }
                }
            });
            let reader_pending = pending.clone();
            let ping_tx = tx.clone();
            tokio::spawn(async move {
                let mut ready = Some(ready_tx);
                loop {
                    let mut head = [0u8; 8];
                    if rd.read_exact(&mut head).await.is_err() {
                        break;
                    }
                    let op = u32::from_le_bytes(head[..4].try_into().unwrap());
                    let len = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
                    let mut body = vec![0u8; len];
                    if rd.read_exact(&mut body).await.is_err() {
                        break;
                    }
                    let data: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
                    match op {
                        OP_PING => {
                            let _ = ping_tx.send((OP_PONG, data));
                        }
                        OP_FRAME => {
                            if data["cmd"] == json!("DISPATCH") && data["evt"] == json!("READY") {
                                if let Some(r) = ready.take() {
                                    let _ = r.send(());
                                }
                            } else if let Some(nonce) = data["nonce"].as_str()
                                && let Some(waiter) = reader_pending.lock().unwrap().remove(nonce)
                            {
                                let r = if data["evt"] == json!("ERROR") { Err(js::to_string(&data["data"]["message"])) } else { Ok(data["data"].clone()) };
                                let _ = waiter.send(r);
                            }
                        }
                        OP_CLOSE => break,
                        _ => {}
                    }
                }
                for (_, w) in reader_pending.lock().unwrap().drain() {
                    let _ = w.send(Err("connection closed".into()));
                }
                on_close();
            });
            let _ = tx.send((OP_HANDSHAKE, json!({ "v": 1, "client_id": client_id })));
            match tokio::time::timeout(std::time::Duration::from_secs(10), ready_rx).await {
                Ok(Ok(())) => Ok(Arc::new(Self { tx, pending })),
                Ok(Err(_)) => Err("connection closed".into()),
                Err(_) => Err("RPC_CONNECTION_TIMEOUT".into()),
            }
        }

        async fn request(&self, cmd: &str, args: Value) -> Result<Value, String> {
            let n = nonce();
            let (tx, rx) = oneshot::channel();
            self.pending.lock().unwrap().insert(n.clone(), tx);
            self.tx.send((OP_FRAME, json!({ "cmd": cmd, "args": args, "nonce": n }))).map_err(|_| "connection closed".to_string())?;
            rx.await.map_err(|_| "connection closed".to_string())?
        }
    }

    impl RpcConn for DiscordIpc {
        fn set_activity(&self, payload: Value) -> BoxFuture<Result<(), String>> {
            let args = activity_args(&payload, std::process::id());
            let tx = self.tx.clone();
            let pending = self.pending.clone();
            Box::pin(async move {
                let me = DiscordIpc { tx, pending };
                me.request("SET_ACTIVITY", args?).await.map(|_| ())
            })
        }
        fn clear_activity(&self) -> BoxFuture<Result<(), String>> {
            let tx = self.tx.clone();
            let pending = self.pending.clone();
            Box::pin(async move {
                let me = DiscordIpc { tx, pending };
                me.request("SET_ACTIVITY", json!({ "pid": std::process::id() })).await.map(|_| ())
            })
        }
        fn destroy(&self) {
            let _ = self.tx.send((OP_CLOSE, json!({})));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_shape() {
        let a = activity_args(&json!({ "details": "In the launcher", "state": "X Client", "startTimestamp": 1760000000000_i64, "instance": false }), 42).unwrap();
        assert_eq!(a, json!({ "pid": 42, "activity": { "state": "X Client", "details": "In the launcher", "timestamps": { "start": 1760000000000_i64 }, "instance": false } }));
        assert!(activity_args(&json!({ "startTimestamp": 9e15 }), 1).is_err());
        let n = nonce();
        assert_eq!(n.len(), 36);
        assert_eq!(&n[14..15], "4");
    }
}
