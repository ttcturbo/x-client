//! Port of electron/videoModBridge.cjs: the local socket to the X Client Video Fabric mod.
//! The mod finds it through `%APPDATA%\.xclient\video-bridge.json` (port + token).
//!
//! Wire format, both ways: `[u8 type][u32 length][payload]`.
//! - type 1: UTF-8 JSON message
//! - type 2 (to the mod only): frame `u16 fullW, fullH, x, y, w, h` then BGRA rows
//!
//! While the mod is behind (more than 8 MB unsent), frames are skipped instead of queued; the
//! next one goes out whole, and a `Drain` event asks for a repaint once the socket catches up.

use crate::{http, js};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

const TYPE_JSON: u8 = 1;
const TYPE_FRAME: u8 = 2;
const MAX_PENDING: usize = 8 << 20;
const MAX_INCOMING: u32 = 1 << 20;

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Connect,
    Message(Value),
    Disconnect,
    Drain,
}

struct Client {
    id: u64,
    tx: mpsc::UnboundedSender<Vec<u8>>,
    pending: Arc<AtomicUsize>,
    /// Closing this ends the connection (a newer game replaced it).
    kill: tokio::sync::watch::Sender<bool>,
}

pub struct Bridge {
    token: String,
    file: String,
    port: u16,
    client: Mutex<Option<Client>>,
    dropped_frame: AtomicBool,
    want_repaint: AtomicBool,
    events: mpsc::UnboundedSender<Event>,
    next_id: AtomicUsize,
}

/// 24 random bytes as hex, like `crypto.randomBytes(24).toString('hex')`.
fn random_token() -> String {
    let mut bytes = [0u8; 24];
    getrandom::fill(&mut bytes).expect("OS random");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn packet(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(5 + payload.len());
    out.push(kind);
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    out
}

impl Bridge {
    /// Listen on 127.0.0.1 (any port) and write the bridge file. Events arrive on the receiver.
    pub fn start(app_data: &str) -> std::io::Result<(Arc<Bridge>, mpsc::UnboundedReceiver<Event>)> {
        let listener = http::runtime().block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))?;
        let port = listener.local_addr()?.port();
        let (events, rx) = mpsc::unbounded_channel();
        let file = js::path_join(app_data, r".xclient\video-bridge.json");
        let bridge = Arc::new(Bridge {
            token: random_token(),
            file: file.clone(),
            port,
            client: Mutex::new(None),
            dropped_frame: AtomicBool::new(false),
            want_repaint: AtomicBool::new(false),
            events,
            next_id: AtomicUsize::new(1),
        });
        if let Some(dir) = std::path::Path::new(&file).parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&file, js::stringify(&json!({ "port": port, "token": bridge.token }), 0));
        let b = bridge.clone();
        http::runtime().spawn(async move {
            while let Ok((sock, _)) = listener.accept().await {
                let b = b.clone();
                tokio::spawn(async move { b.attach(sock).await });
            }
        });
        Ok((bridge, rx))
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn token(&self) -> &str {
        &self.token
    }

    /// The app is quitting: remove the bridge file.
    pub fn stop(&self) {
        let _ = std::fs::remove_file(&self.file);
    }

    pub fn is_connected(&self) -> bool {
        self.client.lock().unwrap().is_some()
    }

    fn write_packet(&self, kind: u8, payload: &[u8]) -> bool {
        let guard = self.client.lock().unwrap();
        let Some(c) = guard.as_ref() else { return false };
        let bytes = packet(kind, payload);
        c.pending.fetch_add(bytes.len(), Ordering::SeqCst);
        c.tx.send(bytes).is_ok()
    }

    pub fn send(&self, msg: &Value) {
        self.write_packet(TYPE_JSON, js::stringify(msg, 0).as_bytes());
    }

    /// Ask for a full frame on the next paint.
    pub fn needs_full_frame(&self) {
        self.dropped_frame.store(true, Ordering::SeqCst);
    }

    /// One painted frame: `bitmap` is the whole BGRA image; only the dirty rect is sent.
    pub fn send_frame(&self, bitmap: &[u8], full_w: i64, full_h: i64, rect: (i64, i64, i64, i64)) {
        let pending = {
            let guard = self.client.lock().unwrap();
            let Some(c) = guard.as_ref() else { return };
            c.pending.load(Ordering::SeqCst)
        };
        if pending > MAX_PENDING {
            self.dropped_frame.store(true, Ordering::SeqCst);
            self.want_repaint.store(true, Ordering::SeqCst);
            return;
        }
        let (mut x, mut y, mut w, mut h) = rect;
        if self.dropped_frame.swap(false, Ordering::SeqCst) {
            (x, y, w, h) = (0, 0, full_w, full_h);
        }
        x = x.clamp(0, full_w.max(0));
        y = y.clamp(0, full_h.max(0));
        w = w.min(full_w - x).max(0);
        h = h.min(full_h - y).max(0);
        if w == 0 || h == 0 || full_w > 0xffff || full_h > 0xffff {
            return;
        }
        let mut payload = Vec::with_capacity(12 + (w * h * 4) as usize);
        for v in [full_w, full_h, x, y, w, h] {
            payload.extend_from_slice(&(v as u16).to_be_bytes());
        }
        for r in 0..h {
            let src = (((y + r) * full_w + x) * 4) as usize;
            let end = src + (w * 4) as usize;
            payload.extend_from_slice(bitmap.get(src..end.min(bitmap.len())).unwrap_or(&[]));
        }
        self.write_packet(TYPE_FRAME, &payload);
    }

    async fn attach(self: Arc<Self>, sock: tokio::net::TcpStream) {
        let _ = sock.set_nodelay(true);
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) as u64;
        let (mut reader, mut writer) = sock.into_split();
        let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
        let pending = Arc::new(AtomicUsize::new(0));
        let (kill, mut killed) = tokio::sync::watch::channel(false);
        // Writer: sends queued packets; repaint request once a backed-up socket drains.
        let me = self.clone();
        let pend = pending.clone();
        tokio::spawn(async move {
            while let Some(bytes) = rx.recv().await {
                if writer.write_all(&bytes).await.is_err() {
                    break;
                }
                let left = pend.fetch_sub(bytes.len(), Ordering::SeqCst) - bytes.len();
                if left == 0 && me.is_current(id) && me.want_repaint.swap(false, Ordering::SeqCst) {
                    let _ = me.events.send(Event::Drain);
                }
            }
            let _ = writer.shutdown().await;
        });
        let mut buf: Vec<u8> = Vec::new();
        let mut authed = false;
        let mut chunk = vec![0u8; 64 * 1024];
        'read: loop {
            let n = tokio::select! {
                r = reader.read(&mut chunk) => match r { Ok(0) | Err(_) => break 'read, Ok(n) => n },
                _ = killed.changed() => break 'read,
            };
            buf.extend_from_slice(&chunk[..n]);
            while buf.len() >= 5 {
                let len = u32::from_be_bytes(buf[1..5].try_into().unwrap());
                if len > MAX_INCOMING {
                    break 'read;
                }
                if buf.len() < 5 + len as usize {
                    break;
                }
                let kind = buf[0];
                let body: Vec<u8> = buf[5..5 + len as usize].to_vec();
                buf.drain(..5 + len as usize);
                if kind != TYPE_JSON {
                    continue;
                }
                let Ok(msg) = serde_json::from_str::<Value>(&String::from_utf8_lossy(&body)) else { continue };
                if !authed {
                    let hello = msg.get("t").and_then(Value::as_str) == Some("hello") && msg.get("token").and_then(Value::as_str) == Some(self.token.as_str());
                    if !hello {
                        break 'read;
                    }
                    authed = true;
                    // One game at a time: a new connection replaces the old one.
                    let old = self.client.lock().unwrap().replace(Client { id, tx: tx.clone(), pending: pending.clone(), kill: kill.clone() });
                    if let Some(old) = old {
                        let _ = old.kill.send(true);
                    }
                    self.dropped_frame.store(true, Ordering::SeqCst);
                    self.want_repaint.store(false, Ordering::SeqCst);
                    let _ = self.events.send(Event::Connect);
                    continue;
                }
                let _ = self.events.send(Event::Message(msg));
            }
        }
        drop(tx);
        let mut guard = self.client.lock().unwrap();
        if guard.as_ref().is_some_and(|c| c.id == id) {
            *guard = None;
            drop(guard);
            let _ = self.events.send(Event::Disconnect);
        }
    }

    fn is_current(&self, id: u64) -> bool {
        self.client.lock().unwrap().as_ref().is_some_and(|c| c.id == id)
    }
}
