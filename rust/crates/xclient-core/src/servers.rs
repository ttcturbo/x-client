//! Port of electron/servers.cjs: the multiplayer server list (`.xclient\servers.dat`, NBT),
//! Minecraft status pings (icon, players, latency), Quick Play arguments and the last server.
//!
//! `list_servers` fills in missing icons in the background like the Node code; the tasks are
//! kept so a caller (the parity harness) can wait for them with `wait_background`.

use crate::nbt::{self, Field, Val};
use crate::{clock, http, js, privacy};
use serde_json::{Map, Value, json};
use std::path::Path;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn xclient_dir(app_data: &str) -> String {
    js::path_join(app_data, ".xclient")
}

fn mkdir_p(dir: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| js::fs_error_message(&e, "mkdir", dir))
}

/// `.xclient\servers.dat`, creating the game folders first.
fn servers_dat_path(app_data: &str) -> Result<String, String> {
    let root = xclient_dir(app_data);
    mkdir_p(&root)?;
    for sub in ["mods", "resourcepacks", "saves", "logs"] {
        mkdir_p(&js::path_join(&root, sub))?;
    }
    Ok(js::path_join(&root, "servers.dat"))
}

pub fn icon_to_data_url(icon: &str) -> Option<String> {
    let trimmed = js::trim(icon);
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("data:") {
        return Some(trimmed.to_string());
    }
    let compact: String = trimmed.chars().filter(|c| !js::is_js_whitespace(*c)).collect();
    Some(format!("data:image/png;base64,{compact}"))
}

fn icon_from_data_url(data_url: &str) -> String {
    static FULL: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^data:image/[^;]+;base64,(.+)$", true));
    static PREFIX: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^data:[^;]+;base64,", true));
    match FULL.captures(data_url) {
        Some(c) => c[1].to_string(),
        None => PREFIX.replace(data_url, "").into_owned(),
    }
}

/// A server address as typed: no scheme or path, no spaces. None when nothing usable is left.
pub fn normalize_address(raw: Option<&Value>) -> Option<String> {
    static SCHEME: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^https?://", true));
    static PATH: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"/.*$", false));
    let s = js::trim(&js::or_empty(raw)).to_string();
    if s.is_empty() {
        return None;
    }
    let cleaned = SCHEME.replace(&s, "");
    let cleaned = js::trim(&PATH.replace(&cleaned, "")).to_string();
    if cleaned.is_empty() || cleaned.chars().any(js::is_js_whitespace) {
        return None;
    }
    Some(cleaned)
}

fn normalize_str(raw: &str) -> Option<String> {
    normalize_address(Some(&Value::String(raw.to_string())))
}

/// Host and port; the port is whatever positive number was typed (validated when connecting).
pub fn parse_host_port(address: &str) -> Option<(String, f64)> {
    let addr = normalize_str(address)?;
    if let Some(rest) = addr.strip_prefix('[') {
        // Node's `indexOf(']') > 0` holds for any `]` after the `[`, even "[]".
        if let Some(end) = rest.find(']') {
            let host = rest[..end].to_string();
            let after = &rest[end + 1..];
            let port = after.strip_prefix(':').map_or(25565.0, js::string_to_number);
            return Some((host, if port.is_finite() && port > 0.0 { port } else { 25565.0 }));
        }
    }
    if let Some(idx) = addr.rfind(':').filter(|i| *i > 0) {
        let host = &addr[..idx];
        let port = js::string_to_number(&addr[idx + 1..]);
        if !host.is_empty() && port.is_finite() && port > 0.0 {
            return Some((host.to_string(), port));
        }
    }
    Some((addr, 25565.0))
}

fn host_port_json(addr: &str) -> Value {
    match parse_host_port(addr) {
        Some((host, port)) => json!({ "host": host, "port": port }),
        None => Value::Null,
    }
}

pub fn parse_host_port_json(address: Option<&Value>) -> Value {
    host_port_json(&js::or_empty(address))
}

#[derive(Clone, Debug)]
pub struct Server {
    pub id: Option<String>,
    pub name: String,
    pub ip: String,
    pub icon: Option<String>,
    /// As read from servers.dat (written back as a byte when present).
    pub accept_textures: Option<Val>,
}

fn read_servers_file(file: &str) -> Vec<Server> {
    if file.is_empty() || !Path::new(file).exists() {
        return Vec::new();
    }
    let Ok(buf) = std::fs::read(file) else { return Vec::new() };
    let Ok(root) = nbt::parse_simplified(&buf) else { return Vec::new() };
    let Some(Val::Arr(list)) = root.get("servers") else { return Vec::new() };
    list.iter()
        .enumerate()
        .filter_map(|(index, s)| {
            let pick = |a: &str, b: Option<&str>| -> Option<&Val> {
                let first = s.get(a).filter(|v| v.truthy());
                first.or_else(|| b.and_then(|b| s.get(b)))
            };
            let ip_val = pick("ip", Some("address"));
            let ip = js::trim(&ip_val.filter(|v| v.truthy()).map_or(String::new(), Val::to_js_string)).to_string();
            if ip.is_empty() {
                return None;
            }
            let name_val = s.get("name").filter(|v| v.truthy());
            let name = js::trim(&name_val.map_or_else(|| ip.clone(), Val::to_js_string)).to_string();
            let name = if name.is_empty() { ip.clone() } else { name };
            let icon = match s.get("icon") {
                Some(Val::Str(i)) => icon_to_data_url(i),
                _ => None,
            };
            Some(Server { id: Some(format!("{index}:{ip}")), name, ip, icon, accept_textures: s.get("acceptTextures").cloned() })
        })
        .collect()
}

/// `Number(x) || 0` written with `buffer.writeInt8`, which throws outside -128..127.
fn accept_byte(v: &Val) -> Result<i8, String> {
    let n = v.to_number();
    let n = if n.is_nan() || n == 0.0 { 0.0 } else { n };
    if !(-128.0..=127.0).contains(&n) {
        return Err(format!("RangeError: The value of \"value\" is out of range. Received {}", js::number_to_string(n)));
    }
    Ok(n.trunc() as i8)
}

fn write_servers_file(file: &str, servers: &[Server]) -> Result<(), String> {
    let mut list = Vec::new();
    for s in servers {
        let name = if !s.name.is_empty() { s.name.clone() } else if !s.ip.is_empty() { s.ip.clone() } else { "Server".into() };
        let mut fields = vec![("name".to_string(), Field::Str(name)), ("ip".to_string(), Field::Str(s.ip.clone()))];
        if let Some(icon) = s.icon.as_deref() {
            let raw = icon_from_data_url(icon);
            if !raw.is_empty() {
                fields.push(("icon".into(), Field::Str(raw)));
            }
        }
        if let Some(v) = s.accept_textures.as_ref().filter(|v| **v != Val::Undef) {
            fields.push(("acceptTextures".into(), Field::Byte(accept_byte(v)?)));
        }
        list.push(fields);
    }
    let bytes = nbt::write_server_list(&list)?;
    mkdir_p(&js::dirname(file))?;
    std::fs::write(file, bytes).map_err(|e| js::fs_error_message(&e, "open", file))
}

// ---------------------------------------------------------------------------------------
// Status ping

fn write_varint(value: i64) -> Vec<u8> {
    let mut v = value as u32;
    let mut out = Vec::new();
    loop {
        let mut b = (v & 0x7f) as u8;
        v >>= 7;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            return out;
        }
    }
}

fn packet(id: i64, data: &[u8]) -> Vec<u8> {
    let mut body = write_varint(id);
    body.extend_from_slice(data);
    let mut out = write_varint(body.len() as i64);
    out.extend(body);
    out
}

/// servers.cjs's own varint reader: at most 5 bytes, JS 32-bit arithmetic.
fn read_varint(buf: &[u8], offset: i64) -> Option<(i32, i64)> {
    let (mut result, mut n) = (0i32, 0i64);
    loop {
        let at = offset + n;
        if at < 0 || at >= buf.len() as i64 {
            return None;
        }
        let read = buf[at as usize];
        result |= ((read & 0x7f) as i32).wrapping_shl((7 * n) as u32);
        n += 1;
        if n > 5 {
            return None;
        }
        if read & 0x80 == 0 {
            return Some((result, n));
        }
    }
}

/// `buf.subarray(start, end)`: negative positions count from the end; clamped.
fn subarray(buf: &[u8], start: i64, end: i64) -> &[u8] {
    let len = buf.len() as i64;
    let fix = |x: i64| if x < 0 { (len + x).max(0) } else { x.min(len) };
    let (s, e) = (fix(start), fix(end));
    if e <= s { &[] } else { &buf[s as usize..e as usize] }
}

enum Parsed {
    NeedMore,
    Done(Option<Value>),
}

fn parse_status(buf: &[u8], started: f64, connected: f64) -> Parsed {
    let Some((len, len_size)) = read_varint(buf, 0) else { return Parsed::NeedMore };
    if (buf.len() as i64) < len_size + len as i64 {
        return Parsed::NeedMore;
    }
    let packet = subarray(buf, len_size, len_size + len as i64);
    let Some((pid, pid_size)) = read_varint(packet, 0).filter(|(v, _)| *v == 0) else { return Parsed::Done(None) };
    let Some((str_len, str_size)) = read_varint(packet, pid_size) else { return Parsed::Done(None) };
    let _ = pid;
    let start = pid_size + str_size;
    let json_buf = subarray(packet, start, start + str_len as i64);
    let Ok(json) = serde_json::from_str::<Value>(&String::from_utf8_lossy(json_buf)) else { return Parsed::Done(None) };
    if json.is_null() {
        return Parsed::Done(None); // `json.favicon` throws
    }
    let favicon = json.get("favicon").and_then(Value::as_str).and_then(icon_to_data_url);
    let description = match json.get("description") {
        Some(Value::String(s)) => s.clone(),
        Some(d) => d.get("text").and_then(Value::as_str).unwrap_or_default().to_string(),
        None => String::new(),
    };
    let or_null = |k: &str| json.get(k).filter(|v| js::truthy(Some(v))).cloned().unwrap_or(Value::Null);
    let latency = js::max(1.0, clock::now_ms() - started);
    let connect = if connected > 0.0 { js::max(1.0, connected - started) } else { latency };
    Parsed::Done(Some(json!({
        "online": true,
        "players": or_null("players"),
        "version": or_null("version"),
        "description": description,
        "icon": favicon,
        "latencyMs": latency,
        "connectMs": connect,
    })))
}

/// A port Node's `net.connect` accepts (an integer 0..65535).
fn valid_port(port: f64) -> Option<u16> {
    (port.fract() == 0.0 && (0.0..=65535.0).contains(&port)).then_some(port as u16)
}

async fn connect(host: &str, port: u16) -> std::io::Result<tokio::net::TcpStream> {
    tokio::net::TcpStream::connect((host, port)).await
}

/// Minecraft's status ping. None when the server can't be reached or answers oddly.
pub async fn ping_server_status(address: &str, timeout: Duration) -> Option<Value> {
    let (host, port) = parse_host_port(address)?;
    let port_num = port;
    let port = valid_port(port)?;
    let started = clock::now_ms();
    let work = async {
        let mut sock = connect(&host, port).await.ok()?;
        let connected = clock::now_ms();
        let mut hs = write_varint(760);
        hs.extend(write_varint(host.len() as i64));
        hs.extend_from_slice(host.as_bytes());
        let p = port_num as i64;
        hs.extend_from_slice(&[((p >> 8) & 0xff) as u8, (p & 0xff) as u8]);
        hs.extend(write_varint(1));
        let mut out = packet(0, &hs);
        out.extend(packet(0, &[]));
        sock.write_all(&out).await.ok()?;
        let mut buf = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            let n = sock.read(&mut chunk).await.ok()?;
            if n == 0 {
                return None; // closed before a full answer (Node waits out the timer, then null)
            }
            buf.extend_from_slice(&chunk[..n]);
            if let Parsed::Done(v) = parse_status(&buf, started, connected) {
                return v;
            }
        }
    };
    tokio::time::timeout(timeout, work).await.ok().flatten()
}

/// Status round trip, else the TCP connect time.
pub async fn measure_server_latency(address: Option<&Value>, timeout: Duration) -> Option<Value> {
    let ip = normalize_address(address)?;
    let (host, port) = parse_host_port(&ip)?;
    if let Some(status) = ping_server_status(&ip, timeout).await {
        if let Some(ms) = status["latencyMs"].as_f64().filter(|m| *m > 0.0) {
            return Some(json!({ "ms": js::round(ms), "source": "status", "address": ip }));
        }
    }
    let port = valid_port(port)?;
    let started = clock::now_ms();
    tokio::time::timeout(timeout, connect(&host, port)).await.ok()?.ok()?;
    Some(json!({ "ms": js::max(1.0, js::round(clock::now_ms() - started)), "source": "connect", "address": ip }))
}

// ---------------------------------------------------------------------------------------
// The list

static BACKGROUND: LazyLock<Mutex<Vec<tokio::task::JoinHandle<()>>>> = LazyLock::new(Default::default);

/// Wait for background icon refreshes started by `list_servers` (call outside the runtime).
pub fn wait_background() {
    let handles: Vec<_> = BACKGROUND.lock().unwrap().drain(..).collect();
    for h in handles {
        let _ = http::runtime().block_on(h);
    }
}

fn dedupe(list: &[Server]) -> Vec<Server> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for s in list {
        let key = js::trim(&s.ip).to_lowercase();
        if key.is_empty() || seen.contains(&key) {
            continue;
        }
        seen.push(key);
        out.push(s.clone());
    }
    out
}

fn refresh_icons(game_path: String, missing: Vec<Server>) {
    let task = http::runtime().spawn(async move {
        let pings: Vec<_> = missing
            .iter()
            .map(|s| {
                let ip = s.ip.clone();
                http::runtime().spawn(async move { (ip.clone(), ping_server_status(&ip, Duration::from_millis(1800)).await) })
            })
            .collect();
        let mut icons: Vec<(String, String)> = Vec::new();
        for p in pings {
            if let Ok((ip, Some(status))) = p.await {
                if let Some(icon) = status["icon"].as_str() {
                    let key = ip.to_lowercase();
                    match icons.iter_mut().find(|(k, _)| *k == key) {
                        Some(slot) => slot.1 = icon.to_string(),
                        None => icons.push((key, icon.to_string())),
                    }
                }
            }
        }
        if icons.is_empty() {
            return;
        }
        // Re-read first, so servers added meanwhile aren't lost.
        let current = read_servers_file(&game_path);
        let mut changed = false;
        let merged: Vec<Server> = current
            .into_iter()
            .map(|mut s| {
                if let Some((_, icon)) = icons.iter().find(|(k, _)| *k == s.ip.to_lowercase()) {
                    if s.icon.is_none() {
                        changed = true;
                        s.icon = Some(icon.clone());
                    }
                }
                s
            })
            .collect();
        if changed {
            let _ = write_servers_file(&game_path, &merged);
        }
    });
    BACKGROUND.lock().unwrap().push(task);
}

pub async fn list_servers(app_data: &str) -> Result<Value, String> {
    let game_path = servers_dat_path(app_data)?;
    let mut servers = read_servers_file(&game_path);
    if servers.is_empty() {
        let vanilla = read_servers_file(&js::path_join(app_data, r".minecraft\servers.dat"));
        if !vanilla.is_empty() {
            servers = vanilla;
            let _ = write_servers_file(&game_path, &servers);
        }
    }
    let missing: Vec<Server> = servers.iter().filter(|s| s.icon.is_none()).take(6).cloned().collect();
    if !missing.is_empty() {
        refresh_icons(game_path.clone(), missing);
    }
    let list: Vec<Value> = dedupe(&servers)
        .into_iter()
        .enumerate()
        .map(|(i, s)| {
            let id = s.id.clone().filter(|x| !x.is_empty()).unwrap_or_else(|| format!("{i}:{}", s.ip));
            json!({ "id": id, "name": s.name, "ip": s.ip, "icon": s.icon })
        })
        .collect();
    Ok(json!({ "ok": true, "gameDir": js::dirname(&game_path), "servers": list }))
}

fn name_or_ip(name: Option<&Value>, ip: &str) -> String {
    let n = if js::truthy(name) { js::to_string(name.unwrap()) } else { ip.to_string() };
    let n = js::trim(&n).to_string();
    if n.is_empty() { ip.to_string() } else { n }
}

/// payload: `{ ip | address, name?, icon? }` from the renderer.
pub async fn add_server(app_data: &str, payload: &Value) -> Result<Value, String> {
    let raw = if js::truthy(payload.get("ip")) { payload.get("ip") } else { payload.get("address") };
    let Some(ip) = normalize_address(raw) else {
        return Ok(json!({ "ok": false, "message": "Enter a valid server IP or address" }));
    };
    let name = name_or_ip(payload.get("name"), &ip);
    let file = servers_dat_path(app_data)?;
    let mut existing = read_servers_file(&file);
    let lower = ip.to_lowercase();
    if existing.iter().any(|s| s.ip.to_lowercase() == lower) {
        let listed = Box::pin(list_servers(app_data)).await?;
        return Ok(json!({ "ok": true, "alreadyExists": true, "message": "Server is already in your list", "servers": listed["servers"] }));
    }
    let mut icon = match payload.get("icon") {
        Some(v) if js::truthy(Some(v)) => v.as_str().and_then(icon_to_data_url),
        _ => None,
    };
    if icon.is_none() {
        icon = ping_server_status(&ip, Duration::from_millis(2500)).await.and_then(|s| s["icon"].as_str().map(str::to_string));
    }
    existing.push(Server { id: None, name: name.clone(), ip, icon, accept_textures: None });
    write_servers_file(&file, &existing)?;
    let listed = Box::pin(list_servers(app_data)).await?;
    Ok(json!({ "ok": true, "message": format!("Added {name}"), "servers": listed["servers"] }))
}

/// Add a server the player joined, if it isn't listed yet.
pub async fn ensure_server_listed(app_data: &str, address: Option<&Value>, name: Option<&Value>) -> Result<(), String> {
    let Some(ip) = normalize_address(address) else { return Ok(()) };
    let file = servers_dat_path(app_data)?;
    let mut existing = read_servers_file(&file);
    if existing.iter().any(|s| s.ip.to_lowercase() == ip.to_lowercase()) {
        return Ok(());
    }
    let icon = ping_server_status(&ip, Duration::from_millis(2500)).await.and_then(|s| s["icon"].as_str().map(str::to_string));
    existing.push(Server { id: None, name: name_or_ip(name, &ip), ip, icon, accept_textures: None });
    write_servers_file(&file, &existing)
}

/// Quick Play arguments: multiplayer from 1.20, `--server/--port` before.
pub fn quick_play_for_version(mc_version: Option<&Value>, address: Option<&Value>) -> Option<Value> {
    static VER: LazyLock<regex::Regex> = LazyLock::new(|| js::regex(r"^(\d+)\.(\d+)", false));
    let ip = normalize_address(address)?;
    let identifier = match parse_host_port(&ip) {
        Some((host, port)) => format!("{host}:{}", js::number_to_string(port)),
        None => ip,
    };
    let v = js::or_empty(mc_version);
    let (major, minor) = match VER.captures(&v) {
        Some(c) => (js::string_to_number(&c[1]), js::string_to_number(&c[2])),
        None => (1.0, 20.0),
    };
    let legacy = major < 1.0 || (major == 1.0 && minor < 20.0);
    Some(json!({ "type": if legacy { "legacy" } else { "multiplayer" }, "identifier": identifier }))
}

pub fn load_last_server(app_data: &str) -> Option<String> {
    let file = js::path_join(&xclient_dir(app_data), "last-server.json");
    let raw = privacy::parse_utf8_json(&std::fs::read(&file).ok()?)?;
    if raw.is_null() {
        return None;
    }
    let pick = ["address", "ip"].iter().find_map(|k| raw.get(*k).filter(|v| js::truthy(Some(v))));
    normalize_address(pick)
}

pub fn save_last_server(app_data: &str, address: Option<&Value>) -> Option<String> {
    let ip = normalize_address(address);
    let dir = xclient_dir(app_data);
    if mkdir_p(&dir).is_err() {
        return ip;
    }
    let file = js::path_join(&dir, "last-server.json");
    let Some(ip) = ip else {
        if !Path::new(&file).is_dir() {
            let _ = std::fs::remove_file(&file);
        }
        return None;
    };
    let mut m = Map::new();
    m.insert("address".into(), json!(ip));
    m.insert("updatedAt".into(), json!(clock::now_ms()));
    let _ = std::fs::write(&file, js::stringify(&Value::Object(m), 2));
    Some(ip)
}
