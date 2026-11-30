//! Parity calls for videoModBridge: the same scripted fake mod as rust/parity/cases/
//! videoModBridge.cjs, run against the Rust server over a real socket.

use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use xclient_core::video_bridge::{Bridge, Event};
use xclient_core::{http, js};

pub fn handles(name: &str) -> bool {
    name.starts_with("videoModBridge.") || name.starts_with("capeProviderInject.") || name.starts_with("screenshots.") || name.starts_with("discs.")
        || name.starts_with("profileShareHost.")
        || name.starts_with("libraryExport.")
        || name.starts_with("capeReview.")
        || name.starts_with("capeSync.")
        || name.starts_with("auth.")
        || name.starts_with("skins.")
        || name.starts_with("gameCommands.")
        || name.starts_with("recording.")
        || name.starts_with("gameLog.")
        || name.starts_with("librarySync.")
        || name.starts_with("javaEnv.")
        || name.starts_with("mclc.")
        || name.starts_with("gameSession.")
}

/// discs: `[dir, opts, modeUrl]`, app data in `<dir>\appdata`, home in `<dir>\home`, the
/// repo's bundled ffmpeg. The mode URL picks what the fake github serves for yt-dlp.
fn discs_call(name: &str, args: &[Value]) -> Result<Value, String> {
    use xclient_core::discs;
    let s = |i: usize| js::or_empty(args.get(i));
    match name {
        "discs.cleanDisplayName" => return Ok(json!(discs::clean_display_name(&s(0)))),
        "discs.parseFfmpegDuration" => return Ok(json!(discs::parse_ffmpeg_duration(&s(0)))),
        "discs.isYoutubeUrl" => return Ok(json!(discs::is_youtube_url(&s(0)))),
        "discs.youtubeFailMessage" => return Ok(json!(discs::youtube_fail_message(&s(0)))),
        _ => {}
    }
    xclient_core::clock::set_test_now(Some(1_760_000_000_000.0));
    let rt = http::runtime();
    if let Some(url) = args.get(2).and_then(Value::as_str).filter(|u| u.contains("/mode/")) {
        let _ = rt.block_on(http::get_json_following(url, &[]));
    }
    let dir = s(0);
    let repo = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    let p = discs::Paths {
        app_data: js::path_join(&dir, "appdata"),
        home: js::path_join(&dir, "home"),
        bundled_ffmpeg: Some(js::path_join(&repo, r"node_modules\ffmpeg-static\ffmpeg.exe")),
        resources_dir: String::new(),
        temp_dir: std::env::var("TEMP").unwrap_or_default(),
    };
    let o = args.get(1).cloned().unwrap_or(json!({}));
    let threw = |_: String| "threw".to_string();
    match name {
        "discs.getDiscs" => rt.block_on(discs::get_discs(&p)).map_err(threw),
        "discs.applyFile" => discs::apply_file(&p, &o).map_err(threw),
        "discs.applyYoutube" => rt.block_on(discs::apply_youtube(&p, &o)).map_err(threw),
        "discs.setPlayback" => discs::set_playback(&p, &o).map_err(threw),
        "discs.setVolume" => discs::set_volume(&p, &o).map_err(threw),
        "discs.previewDisc" => discs::preview_disc(&p, &o).map_err(threw),
        "discs.clearDisc" => discs::clear_disc(&p, &o).map_err(threw),
        "discs.clearAll" => discs::clear_all(&p).map_err(threw),
        "discs.ensureDiscPack" => rt.block_on(discs::ensure_disc_pack(&p, &s(1))).map_err(threw),
        other => Err(format!("unknown fn {other}")),
    }
}

/// profileShareHost: `[modeUrl, payload?]` (no payload = undefined); the mode URL picks what
/// the fake paste services answer.
fn share_call(name: &str, args: &[Value]) -> Result<Value, String> {
    use xclient_core::profile_share as share;
    if name == "profileShareHost.cleanPasteId" {
        return Ok(json!(share::clean_paste_id(args.first())));
    }
    let rt = http::runtime();
    if let Some(url) = args.first().and_then(Value::as_str).filter(|u| u.contains("/mode/")) {
        let _ = rt.block_on(http::get_json_following(url, &[]));
    }
    match name {
        "profileShareHost.publishShare" => rt.block_on(share::publish_share(args.get(1))),
        "profileShareHost.fetchShare" => rt.block_on(share::fetch_share(args.get(1))),
        other => Err(format!("unknown fn {other}")),
    }
}

/// libraryExport: `[dir, opts?, dialogAnswer]`, app data in `<dir>appdata`, documents in
/// `<dir>docs`, temp in `<dir>	mp`. Answers { result, dialog, effects } like the Node stub.
fn library_export_call(name: &str, args: &[Value]) -> Result<Value, String> {
    use xclient_core::library_export as lx;
    match name {
        "libraryExport.isBridgeOrInjectedJar" => return Ok(json!(lx::is_bridge_or_injected_jar(&js::or_empty(args.first())))),
        "libraryExport.shouldSkipExportEntry" => return Ok(json!(lx::should_skip_export_entry(&js::or_empty(args.first())))),
        "libraryExport.exportLibraryZip" => {}
        other => return Err(format!("unknown fn {other}")),
    }
    xclient_core::clock::set_test_now(Some(1_760_000_000_000.0));
    let dir = js::or_empty(args.first());
    let p = lx::Paths { app_data: js::path_join(&dir, "appdata"), documents: js::path_join(&dir, "docs"), temp_dir: js::path_join(&dir, "tmp") };
    // JSON has no undefined: a missing opts is "$undefined".
    let opts = args.get(1).filter(|v| v.as_str() != Some("$undefined"));
    let answer = args.get(2).cloned().unwrap_or(Value::Null);
    let mut dialog = Value::Null;
    let mut effects = Vec::new();
    let result = lx::export_library_zip(
        &p,
        opts,
        |title, default_path| {
            dialog = json!({ "title": title, "defaultPath": default_path });
            if js::truthy(answer.get("canceled")) {
                return None;
            }
            answer.get("filePath").filter(|v| js::truthy(Some(v))).map(js::to_string)
        },
        |e| match e {
            lx::Effect::CopyPath(p) => effects.push(json!(["clipboard", p])),
            lx::Effect::ShowInFolder(p) => effects.push(json!(["show", p])),
        },
    )?;
    Ok(json!({ "result": result, "dialog": dialog, "effects": effects }))
}

fn cape_provider_call(name: &str, args: &[Value]) -> Result<Value, String> {
    use xclient_core::cape_provider as cp;
    let s = |i: usize| js::or_empty(args.get(i));
    Ok(match name {
        "capeProviderInject.reset" => {
            http::reset_net_state();
            Value::Null
        }
        "capeProviderInject.writeConfig" => json!(cp::write_cape_provider_config(&s(0)).map_err(|_| "threw".to_string())?),
        "capeProviderInject.ensure" => {
            let mut logs = Vec::new();
            match http::runtime().block_on(cp::ensure_cape_provider(&s(0), &s(1), args.get(2), &mut |l| logs.push(l))) {
                Ok(v) => json!({ "result": v, "logs": logs }),
                Err(cp::CapeError::Cancelled) => json!({ "error": "cancelled", "logs": logs }),
                Err(cp::CapeError::Fs(_)) => json!({ "error": "threw", "logs": logs }),
            }
        }
        other => return Err(format!("unknown fn {other}")),
    })
}

fn bitmap(w: i64, h: i64, seed: i64) -> Vec<u8> {
    (0..(w * h * 4)).map(|i| ((i * 31 + seed * 7) & 255) as u8).collect()
}

fn packet(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![kind];
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    out
}

fn packets(buf: &[u8]) -> Vec<Value> {
    let mut out = Vec::new();
    let mut off = 0;
    while off + 5 <= buf.len() {
        let kind = buf[off];
        let len = u32::from_be_bytes(buf[off + 1..off + 5].try_into().unwrap()) as usize;
        if off + 5 + len > buf.len() {
            break;
        }
        let body = &buf[off + 5..off + 5 + len];
        if kind == 1 {
            out.push(json!(["json", String::from_utf8_lossy(body)]));
        } else {
            let head: Vec<Value> = (0..6).map(|i| json!(u16::from_be_bytes([body[i * 2], body[i * 2 + 1]]))).collect();
            let hash: String = Sha1::digest(&body[12..]).iter().map(|b| format!("{b:02x}")).collect();
            let mut row = vec![json!("frame")];
            row.extend(head);
            row.push(json!(&hash[..16]));
            out.push(Value::Array(row));
        }
        off += 5 + len;
    }
    if off < buf.len() {
        out.push(json!(["partial", buf.len() - off]));
    }
    out
}

struct Conn {
    write: tokio::net::tcp::OwnedWriteHalf,
    got: Arc<Mutex<Vec<u8>>>,
    closed: Arc<AtomicBool>,
}

fn event_text(e: &Event) -> String {
    match e {
        Event::Connect => "connect".into(),
        Event::Message(m) => format!("message {}", js::stringify(m, 0)),
        Event::Disconnect => "disconnect".into(),
        Event::Drain => "drain".into(),
    }
}

fn unb64(text: &str) -> Vec<u8> {
    let val = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let digits: Vec<u32> = text.bytes().filter_map(val).collect();
    let mut out = Vec::new();
    for chunk in digits.chunks(4) {
        let mut n = 0u32;
        for (i, d) in chunk.iter().enumerate() {
            n |= d << (18 - 6 * i);
        }
        out.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8, n as u8][..chunk.len().saturating_sub(1)]);
    }
    out
}

pub fn call(name: &str, args: &[Value]) -> Result<Value, String> {
    if name.starts_with("capeProviderInject.") {
        return cape_provider_call(name, args);
    }
    if name.starts_with("discs.") {
        return discs_call(name, args);
    }
    if name.starts_with("profileShareHost.") {
        return share_call(name, args);
    }
    if name.starts_with("libraryExport.") {
        return library_export_call(name, args);
    }
    if name.starts_with("capeReview.") {
        return cape_review_call(name, args);
    }
    if name.starts_with("capeSync.") {
        return cape_sync_call(name, args);
    }
    if name.starts_with("auth.") {
        return auth_call(name, args);
    }
    if name.starts_with("skins.") {
        return skins_call(name, args);
    }
    if name.starts_with("gameCommands.") {
        return game_commands_call(name, args);
    }
    if name.starts_with("recording.") {
        return recording_call(name, args);
    }
    if name.starts_with("gameLog.") {
        return game_log_call(name, args);
    }
    if name.starts_with("librarySync.") {
        return library_sync_call(name, args);
    }
    if name.starts_with("javaEnv.") {
        return java_env_call(name, args);
    }
    if name.starts_with("mclc.") {
        return mclc_call(name, args);
    }
    if name.starts_with("gameSession.") {
        return game_session_call(name, args);
    }
    if name.starts_with("screenshots.") {
        use xclient_core::screenshots as shots;
        let dir = js::or_empty(args.first());
        return match name {
            "screenshots.list" => shots::list_screenshots(&dir).map_err(|_| "threw".to_string()),
            "screenshots.resolve" => {
                // Node compares String(name)'s basename with the raw value: non-strings never match.
                let name = args.get(1).and_then(Value::as_str).unwrap_or("");
                Ok(json!(shots::resolve_shot(&dir, name).map_err(|_| "threw".to_string())?))
            }
            other => Err(format!("unknown fn {other}")),
        };
    }
    if name != "videoModBridge.script" {
        return Err(format!("unknown fn {name}"));
    }
    let dir = js::or_empty(args.first());
    let ops = args.get(1).and_then(Value::as_array).cloned().unwrap_or_default();
    let (bridge, mut events) = Bridge::start(&dir).map_err(|e| e.to_string())?;
    let rt = http::runtime();
    let port = bridge.port();
    let token = bridge.token().to_string();
    let mut conns: BTreeMap<String, Conn> = BTreeMap::new();
    let mut transcript = Vec::new();
    let mut pending_events: Vec<String> = Vec::new();
    for op in ops {
        let a = op.as_array().cloned().unwrap_or_default();
        let kind = a.first().and_then(Value::as_str).unwrap_or_default();
        let k = a.get(1).map(js::to_string).unwrap_or_default();
        let i = |n: usize| a.get(n).and_then(Value::as_i64).unwrap_or(0);
        let write = |conns: &mut BTreeMap<String, Conn>, bytes: Vec<u8>| {
            if let Some(c) = conns.get_mut(&k) {
                let _ = rt.block_on(c.write.write_all(&bytes));
            }
        };
        match kind {
            "connect" => {
                let sock = rt.block_on(tokio::net::TcpStream::connect(("127.0.0.1", port))).map_err(|e| e.to_string())?;
                let (mut read, write_half) = sock.into_split();
                let got = Arc::new(Mutex::new(Vec::new()));
                let closed = Arc::new(AtomicBool::new(false));
                let (g, c) = (got.clone(), closed.clone());
                rt.spawn(async move {
                    let mut buf = vec![0u8; 1 << 16];
                    loop {
                        match read.read(&mut buf).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => g.lock().unwrap().extend_from_slice(&buf[..n]),
                        }
                    }
                    c.store(true, Ordering::SeqCst);
                });
                conns.insert(k.clone(), Conn { write: write_half, got, closed });
            }
            "hello" => {
                let good = a.get(2).and_then(Value::as_bool).unwrap_or(false);
                let msg = js::stringify(&json!({ "t": "hello", "token": if good { token.as_str() } else { "wrong" } }), 0);
                write(&mut conns, packet(1, msg.as_bytes()));
            }
            "json" => write(&mut conns, packet(1, js::or_empty(a.get(2)).as_bytes())),
            "raw" => write(&mut conns, unb64(&js::or_empty(a.get(2)))),
            "close" => {
                if let Some(c) = conns.get_mut(&k) {
                    let _ = rt.block_on(c.write.shutdown());
                }
            }
            "send" => bridge.send(a.get(1).unwrap_or(&Value::Null)),
            "frame" => {
                let (fw, fh) = (i(1), i(2));
                bridge.send_frame(&bitmap(fw, fh, i(7)), fw, fh, (i(3), i(4), i(5), i(6)));
            }
            "full" => bridge.needs_full_frame(),
            "settle" => std::thread::sleep(Duration::from_millis(100)),
            "wait" => {
                std::thread::sleep(Duration::from_millis(200));
                while let Ok(e) = events.try_recv() {
                    pending_events.push(event_text(&e));
                }
                let mut seen = serde_json::Map::new();
                for (id, c) in &conns {
                    let got = std::mem::take(&mut *c.got.lock().unwrap());
                    seen.insert(id.clone(), json!({ "packets": packets(&got), "closed": c.closed.load(Ordering::SeqCst) }));
                }
                transcript.push(json!({ "events": std::mem::take(&mut pending_events), "seen": seen, "connected": bridge.is_connected() }));
            }
            other => return Err(format!("unknown op {other}")),
        }
    }
    drop(conns);
    bridge.stop();
    let file_left = std::path::Path::new(&js::path_join(&dir, r".xclient\video-bridge.json")).exists();
    Ok(json!({ "transcript": transcript, "bridgeFileLeft": file_left }))
}

/// capeReview: `[dir, modeUrl, steps, now?]`, app data in `<dir>\appdata`, a fresh module (no cached
/// certificate) per case. Steps: { op: submit (png as hex, auth) | status | withdraw (auth) |
/// state | template }; auth is getLaunchAuth's answer, "$undefined", or { "$throw": message }.
fn cape_review_call(name: &str, args: &[Value]) -> Result<Value, String> {
    use xclient_core::cape_review as cr;
    if name != "capeReview.run" {
        return Err(format!("unknown fn {name}"));
    }
    xclient_core::clock::set_test_now(Some(args.get(3).and_then(Value::as_f64).unwrap_or(1_760_000_000_000.0)));
    let rt = http::runtime();
    if let Some(url) = args.get(1).and_then(Value::as_str).filter(|u| u.contains("/mode/")) {
        let _ = rt.block_on(http::get_json_following(url, &[]));
    }
    let proxy = std::env::var("XCLIENT_HOST_PROXY").unwrap_or_default();
    // SAFETY: the parity exe runs one call at a time; nothing else reads the environment now.
    unsafe { std::env::set_var("XCLIENT_CAPE_API", format!("{proxy}/exorcism.site/xclient")) };
    cr::reset_cert_cache();
    let app_data = js::path_join(&js::or_empty(args.first()), "appdata");
    let steps = args.get(2).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for step in steps {
        let answer = step.get("auth").cloned();
        let auth = async move || -> Result<Value, String> {
            match answer {
                Some(Value::Object(m)) if m.contains_key("$throw") => Err(js::to_string(&m["$throw"])),
                Some(Value::String(s)) if s == "$undefined" => Ok(Value::Null),
                Some(v) => Ok(v),
                None => Ok(Value::Null),
            }
        };
        let r = match step.get("op").and_then(Value::as_str).unwrap_or("") {
            "submit" => {
                let hex = js::or_empty(step.get("png"));
                let png: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap_or(0)).collect();
                rt.block_on(cr::submit_for_review(&app_data, &png, auth))
            }
            "status" => rt.block_on(cr::refresh_status(&app_data)),
            "withdraw" => rt.block_on(cr::withdraw(&app_data, auth)),
            "state" => cr::review_state(&app_data),
            "template" => json!(cr::cape_provider_uri_template()),
            other => return Err(format!("unknown op {other}")),
        };
        out.push(r);
    }
    Ok(Value::Array(out))
}

/// A stubbed sign-in answer: a value, "$undefined", or `{ "$throw": message }`.
fn stub_answer(answer: Option<Value>) -> Result<Value, String> {
    match answer {
        Some(Value::Object(m)) if m.contains_key("$throw") => Err(js::to_string(&m["$throw"])),
        Some(Value::String(s)) if s == "$undefined" => Ok(Value::Null),
        Some(v) => Ok(v),
        None => Ok(Value::Null),
    }
}

/// capeSync: `[dir, modeUrl, steps, opts]`, app data in `<dir>\appdata`, a packaged build's
/// resources in `<dir>\res`. `opts` is `{ now, envKey }`. Each step's result, or
/// `{ threw: message }` where Node throws.
fn cape_sync_call(name: &str, args: &[Value]) -> Result<Value, String> {
    use xclient_core::cape_sync as cs;
    if name != "capeSync.run" {
        return Err(format!("unknown fn {name}"));
    }
    let opts = args.get(3).cloned().unwrap_or(Value::Null);
    xclient_core::clock::set_test_now(Some(opts.get("now").and_then(Value::as_f64).unwrap_or(1_760_000_000_000.0)));
    let rt = http::runtime();
    if let Some(url) = args.get(1).and_then(Value::as_str).filter(|u| u.contains("/mode/")) {
        let _ = rt.block_on(http::get_json_following(url, &[]));
    }
    let proxy = std::env::var("XCLIENT_HOST_PROXY").unwrap_or_default();
    // SAFETY: the parity exe runs one call at a time; nothing else reads the environment now.
    unsafe {
        std::env::set_var("XCLIENT_CAPE_API", format!("{proxy}/exorcism.site/xclient"));
        std::env::set_var("XCLIENT_PRESENCE_API", format!("{proxy}/exorcism.site/xclient/presence"));
        match opts.get("envKey").and_then(Value::as_str) {
            Some(k) => std::env::set_var("XCLIENT_CAPE_UPLOAD_KEY", k),
            None => std::env::remove_var("XCLIENT_CAPE_UPLOAD_KEY"),
        }
    }
    xclient_core::cape_review::reset_cert_cache();
    cs::set_test_random_byte(Some(0xab));
    let dir = js::or_empty(args.first());
    let app_data = js::path_join(&dir, "appdata");
    let res_dirs = vec![std::path::PathBuf::from(js::path_join(&dir, "res"))];
    let steps = args.get(2).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for step in steps {
        let s = |k: &str| step.get(k);
        let text = |k: &str| js::or_empty(step.get(k));
        let answer = step.get("auth").cloned();
        let auth = async move || stub_answer(answer);
        let account_answer = step.get("account").cloned();
        let account = move || stub_answer(account_answer);
        let o = s("o").cloned().unwrap_or(json!({}));
        let threw = |r: Result<Value, String>| r.unwrap_or_else(|m| json!({ "threw": m }));
        let r = match s("op").and_then(Value::as_str).unwrap_or("") {
            "wear" => threw(rt.block_on(cs::wear_custom_cape(&app_data, &o, auth, account))),
            "clear" => threw(rt.block_on(cs::clear_custom_cape(&app_data, &o, auth))),
            "republish" => threw(rt.block_on(cs::republish_active_cape(&app_data, s("uuid"), s("gameDir"), s("playerName"), auth, account))),
            "state" => cs::get_cape_sync_state(&app_data),
            "heartbeat" => rt.block_on(cs::heartbeat_presence(&app_data, s("uuid"), &res_dirs)),
            "start" => {
                let logs = std::sync::Arc::new(Mutex::new(Vec::<Value>::new()));
                let l = logs.clone();
                let on_log: cs::LogFn = std::sync::Arc::new(move |line: &str, level: &str| l.lock().unwrap().push(json!([line, level])));
                cs::start_presence_heartbeat(&app_data, s("uuid"), res_dirs.clone(), Some(on_log));
                let until = std::time::Instant::now() + Duration::from_millis(800);
                while logs.lock().unwrap().is_empty() && std::time::Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Value::Array(logs.lock().unwrap().clone())
            }
            "stop" => {
                let uuid = s("uuid").cloned().unwrap_or(Value::Null);
                let with_app = js::truthy(s("app"));
                cs::stop_presence_heartbeat(with_app.then(|| (app_data.as_str(), &uuid, res_dirs.clone())));
                std::thread::sleep(Duration::from_millis(300));
                Value::Null
            }
            "writeLocal" => {
                let hex = text("png");
                let png: Vec<u8> = (0..hex.len() / 2).map(|i| u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).unwrap_or(0)).collect();
                threw(cs::write_local_cape_provider_files(&text("gameDir"), s("uuid"), &png, s("playerName")).map(|r| json!(r)))
            }
            "clearLocal" => {
                cs::clear_local_cape_provider_files(&text("gameDir"));
                Value::Null
            }
            "clearCache" => {
                cs::clear_cape_provider_texture_cache(&text("gameDir"));
                Value::Null
            }
            "essential" => cs::set_essential_cosmetics_disabled(&text("gameDir"), s("disabled") == Some(&Value::Bool(true))),
            "clearPublished" => rt.block_on(cs::clear_published_cape(&app_data, s("uuid"), auth)),
            "ensureKey" => threw(cs::ensure_upload_key(&app_data, &text("key")).map(|()| Value::Null)),
            "pure" => {
                let v = s("v");
                json!([cs::normalize_uuid(v), cs::format_uuid(v), cs::public_cape_url(v), cs::public_presence_url(v), cs::cape_provider_uri_template()])
            }
            other => return Err(format!("unknown op {other}")),
        };
        out.push(r);
    }
    cs::stop_presence_heartbeat(None);
    Ok(Value::Array(out))
}

/// auth: `[dir, modeUrl, steps, opts]`, app data in `<dir>\appdata`. `opts` is `{ now }`. A
/// login step's `code` is the code Microsoft's window answers, or `{ "$reject": code }`.
fn auth_call(name: &str, args: &[Value]) -> Result<Value, String> {
    use xclient_core::auth as au;
    if name != "auth.run" {
        return Err(format!("unknown fn {name}"));
    }
    let opts = args.get(3).cloned().unwrap_or(Value::Null);
    xclient_core::clock::set_test_now(Some(opts.get("now").and_then(Value::as_f64).unwrap_or(1_760_000_000_000.0)));
    au::set_test_random(Some(0.5));
    let rt = http::runtime();
    if let Some(url) = args.get(1).and_then(Value::as_str).filter(|u| u.contains("/mode/")) {
        let _ = rt.block_on(http::get_json_following(url, &[]));
    }
    let app_data = js::path_join(&js::or_empty(args.first()), "appdata");
    let steps = args.get(2).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for step in steps {
        let s = |k: &str| step.get(k);
        let threw = |r: Result<Value, String>| r.unwrap_or_else(|m| json!({ "threw": m }));
        let r = match s("op").and_then(Value::as_str).unwrap_or("") {
            "login" => {
                let code = s("code").cloned();
                let get_code = async move || match code {
                    Some(Value::Object(m)) if m.contains_key("$reject") => Err(js::to_string(&m["$reject"])),
                    Some(Value::String(c)) => Ok(c),
                    other => Ok(other.map(|v| js::to_string(&v)).unwrap_or_else(|| "undefined".into())),
                };
                threw(rt.block_on(au::login_with_microsoft(&app_data, get_code)))
            }
            "launch" => rt.block_on(au::get_launch_auth(&app_data, s("accountId"))),
            "parallel" => {
                let (a, b) = rt.block_on(async { tokio::join!(au::get_launch_auth(&app_data, None), au::get_launch_auth(&app_data, None)) });
                json!([a, b])
            }
            "cached" => au::get_cached_auth(&app_data),
            "info" => au::get_account_info(&app_data),
            "switch" => threw(au::switch_account(&app_data, s("uuid"))),
            "remove" => threw(au::remove_account(&app_data, s("uuid"))),
            "logout" => threw(au::logout_microsoft(&app_data)),
            "path" => json!(au::account_path(&app_data)),
            other => return Err(format!("unknown op {other}")),
        };
        out.push(r);
    }
    Ok(Value::Array(out))
}

/// skins: `[dir, modeUrl, steps, opts]`, app data in `<dir>\appdata`; `opts.electronDir` is the
/// repo's electron folder (cosmetics' built-in cape).
fn skins_call(name: &str, args: &[Value]) -> Result<Value, String> {
    use xclient_core::skins as sk;
    if name != "skins.run" {
        return Err(format!("unknown fn {name}"));
    }
    let opts = args.get(3).cloned().unwrap_or(Value::Null);
    xclient_core::clock::set_test_now(Some(opts.get("now").and_then(Value::as_f64).unwrap_or(1_760_000_000_000.0)));
    xclient_core::auth::set_test_random(Some(0.5));
    let rt = http::runtime();
    if let Some(url) = args.get(1).and_then(Value::as_str).filter(|u| u.contains("/mode/")) {
        let _ = rt.block_on(http::get_json_following(url, &[]));
    }
    let app_data = js::path_join(&js::or_empty(args.first()), "appdata");
    let paths = xclient_core::cosmetics::Paths { app_data: app_data.clone(), electron_dir: js::or_empty(opts.get("electronDir")) };
    let steps = args.get(2).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for step in steps {
        let s = |k: &str| step.get(k);
        let o = s("o").cloned().unwrap_or(json!({}));
        let threw = |r: Result<Value, String>| r.unwrap_or_else(|m| json!({ "threw": m }));
        let r = match s("op").and_then(Value::as_str).unwrap_or("") {
            "profile" => threw(rt.block_on(sk::get_skin_profile(&app_data, js::truthy(s("cached"))))),
            "upload" => threw(rt.block_on(sk::upload_skin(&app_data, &o))),
            "url" => rt.block_on(sk::set_skin_from_url(&app_data, &o)),
            "reset" => rt.block_on(sk::reset_skin(&app_data)),
            "activate" => rt.block_on(sk::activate_cape(&app_data, s("capeId"))),
            "hide" => rt.block_on(sk::hide_cape(&app_data)),
            "byName" => threw(rt.block_on(sk::fetch_skin_by_username(&app_data, &paths, &o))),
            other => return Err(format!("unknown op {other}")),
        };
        out.push(r);
    }
    Ok(Value::Array(out))
}

/// gameCommands' scripted launcher and hooks: every call is recorded as an event.
struct FakeGame {
    game: Value,
    events: Mutex<Vec<Value>>,
    running: std::sync::atomic::AtomicUsize,
    alive: std::sync::atomic::AtomicUsize,
    closed: AtomicBool,
}

impl FakeGame {
    fn push(&self, e: Value) {
        self.events.lock().unwrap().push(e);
    }
    fn count(&self, key: &str) -> usize {
        self.game.get(key).and_then(Value::as_f64).unwrap_or(0.0) as usize
    }
    fn answer(&self, key: &str) -> xclient_core::game_commands::BoxFuture {
        let a = self.game.get(key).cloned();
        Box::pin(async move {
            match a {
                Some(Value::Object(m)) if m.contains_key("$reject") => Err(js::to_string(&m["$reject"])),
                Some(Value::Object(m)) if m.contains_key("$rejectRaw") => Err(js::to_string(&m["$rejectRaw"])),
                Some(v) => Ok(v),
                None => Ok(Value::Null),
            }
        })
    }
}

impl xclient_core::game_commands::Launcher for FakeGame {
    fn is_game_running(&self) -> bool {
        let n = self.running.fetch_add(1, Ordering::SeqCst) + 1;
        let closes = js::truthy(self.game.get("closeStops")) && self.closed.load(Ordering::SeqCst);
        let r = !closes && n <= self.count("runningFor");
        self.push(json!(["running", r]));
        r
    }
    fn close_game(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.push(json!(["close"]));
    }
    fn is_process_alive(&self, pid: &Value) -> bool {
        let n = self.alive.fetch_add(1, Ordering::SeqCst) + 1;
        let r = n <= self.count("aliveFor");
        self.push(json!(["alive", pid, r]));
        r
    }
    fn get_second_game(&self, pid: &Value) -> Option<Value> {
        self.push(json!(["second", pid]));
        self.game.get("second").cloned()
    }
    fn list_second_games(&self) {
        self.push(json!(["list"]));
    }
}

impl xclient_core::game_commands::Hooks for FakeGame {
    fn get_last_launch(&self) -> Value {
        self.push(json!(["last"]));
        self.game.get("last").cloned().unwrap_or(Value::Null)
    }
    fn relaunch(&self, payload: Value) -> xclient_core::game_commands::BoxFuture {
        self.push(json!(["relaunch", payload]));
        self.answer("relaunch")
    }
    fn relaunch_second(&self, payload: Value) -> xclient_core::game_commands::BoxFuture {
        self.push(json!(["relaunch2", payload]));
        self.answer("relaunch2")
    }
    fn log(&self, line: &str, level: &str) {
        self.push(json!(["log", line, level]));
    }
}

/// gameCommands: `[dir, steps, game]`, app data in `<dir>\appdata`, on a test clock.
fn game_commands_call(name: &str, args: &[Value]) -> Result<Value, String> {
    use xclient_core::game_commands as gc;
    if name != "gameCommands.run" {
        return Err(format!("unknown fn {name}"));
    }
    xclient_core::clock::set_test_now(Some(1_760_000_000_000.0));
    gc::reset_state();
    let dir = js::or_empty(args.first());
    let app_data = js::path_join(&dir, "appdata");
    let cmd_file = js::path_join(&js::path_join(&app_data, ".xclient"), "game-command.json");
    let steps = args.get(1).and_then(Value::as_array).cloned().unwrap_or_default();
    let fake = Arc::new(FakeGame {
        game: args.get(2).cloned().unwrap_or(json!({})),
        events: Mutex::new(Vec::new()),
        running: Default::default(),
        alive: Default::default(),
        closed: AtomicBool::new(false),
    });
    let rt = http::runtime();
    let handle = || {
        let h = gc::handle(&app_data, &cmd_file, fake.clone(), fake.clone());
        fake.push(json!(["returned"]));
        h
    };
    let mut out = Vec::new();
    for step in steps {
        match step.get("op").and_then(Value::as_str).unwrap_or("") {
            "cmd" => {
                let text = match step.get("value") {
                    Some(Value::String(s)) => s.clone(),
                    v => js::stringify(v.unwrap_or(&Value::Null), 0),
                };
                std::fs::create_dir_all(js::dirname(&cmd_file)).map_err(|e| e.to_string())?;
                std::fs::write(&cmd_file, text).map_err(|e| e.to_string())?;
            }
            "handle" => {
                if let Some(h) = handle() {
                    let _ = rt.block_on(h);
                }
            }
            "handle2" => {
                let a = handle();
                // A newer command arriving while the first restart is still under way.
                if let Some(next) = step.get("next") {
                    std::fs::write(&cmd_file, js::stringify(next, 0)).map_err(|e| e.to_string())?;
                }
                let b = handle();
                for h in [a, b].into_iter().flatten() {
                    let _ = rt.block_on(h);
                }
            }
            "register" => {
                match gc::register(&app_data, fake.clone(), fake.clone()) {
                    Ok(()) => fake.push(json!(["registered"])),
                    Err(e) => fake.push(json!(["threw", e])),
                }
                gc::stop_watching();
            }
            "advance" => {
                let ms = step.get("ms").and_then(Value::as_f64).unwrap_or(0.0);
                xclient_core::clock::set_test_now(Some(xclient_core::clock::now_ms() + ms));
            }
            other => return Err(format!("unknown op {other}")),
        }
        out.push(Value::Array(std::mem::take(&mut *fake.events.lock().unwrap())));
    }
    Ok(json!({ "steps": out, "now": xclient_core::clock::now_ms() }))
}

/// recording: `[dir, steps]`, app data in `<dir>\appdata`, on a test clock. Each step answers
/// `[result, events]` (what was sent to windows, folders opened).
fn recording_call(name: &str, args: &[Value]) -> Result<Value, String> {
    use xclient_core::recording as rec;
    if name != "recording.run" {
        return Err(format!("unknown fn {name}"));
    }
    xclient_core::clock::set_test_now(Some(1_760_000_000_000.0));
    rec::reset_for_tests();
    let dir = js::or_empty(args.first());
    let app_data = js::path_join(&dir, "appdata");
    let xdir = js::path_join(&app_data, ".xclient");
    let events: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    let broadcast: rec::Broadcast = Arc::new(move |payload| ev.lock().unwrap().push(json!(["send", "recording-command", payload])));
    let steps = args.get(1).and_then(Value::as_array).cloned().unwrap_or_default();
    let threw = |r: Result<Value, String>| r.unwrap_or_else(|m| json!({ "threw": m }));
    let obj = |v: Option<&Value>| v.filter(|v| !v.is_null()).cloned().unwrap_or(json!({}));
    let mut out = Vec::new();
    for s in steps {
        let p = s.get("payload");
        let op = s.get("op").and_then(Value::as_str).unwrap_or("");
        let ipc = ["dir", "open", "sources", "savePath", "write", "setState", "command", "getState"];
        // The IPC calls only exist once registerRecordingIpc ran.
        let op = if ipc.contains(&op) && !rec::is_registered() { "noHandler" } else { op };
        let r = match op {
            "noHandler" => json!("no handler"),
            "register" => {
                rec::register(&app_data, broadcast.clone());
                Value::Null
            }
            "watch" => {
                rec::start_command_watcher(&app_data, broadcast.clone());
                Value::Null
            }
            "dir" => threw(rec::recordings_dir(&app_data).map(|d| json!({ "ok": true, "path": d }))),
            "open" => threw(rec::recordings_dir(&app_data).map(|d| {
                events.lock().unwrap().push(json!(["open", d]));
                json!({ "ok": true, "path": d })
            })),
            "sources" => {
                let mut list: Vec<Value> = s
                    .get("list")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .map(|x| json!({ "id": x["id"], "name": x["name"], "displayId": x["displayId"], "thumbnailDataUrl": if js::truthy(x.get("thumb")) { x["thumb"].clone() } else { Value::Null } }))
                    .collect();
                rec::sort_sources(&mut list);
                json!({ "ok": true, "sources": list })
            }
            "savePath" => threw(rec::save_path(&app_data, &obj(p))),
            "write" => {
                let p = obj(p);
                let data = p.get("data").filter(|d| js::truthy(Some(d))).map(|d| match d {
                    Value::Array(items) => items.iter().map(|x| (js::to_number(Some(x)) as i64).rem_euclid(256) as u8).collect::<Vec<u8>>(),
                    _ => Vec::new(),
                });
                rec::write_recording(&app_data, p.get("path"), data.as_deref())
            }
            "setState" => {
                let mut out = json!({ "ok": true });
                for (k, v) in rec::write_recording_state(&app_data, &obj(p)).as_object().unwrap() {
                    out[k] = v.clone();
                }
                out
            }
            "state" => rec::write_recording_state(&app_data, &obj(s.get("partial"))),
            "command" => rec::write_command(&app_data, &obj(p), &broadcast),
            "getState" => rec::get_state(&app_data),
            "poll" => {
                if rec::is_watching() {
                    rec::poll_recording_command(&app_data, &broadcast);
                    json!("polled")
                } else {
                    json!("no watcher")
                }
            }
            "cmdFile" => {
                let f = js::path_join(&xdir, "recording-command.json");
                std::fs::create_dir_all(&xdir).map_err(|e| e.to_string())?;
                std::fs::write(&f, js::or_empty(s.get("text"))).map_err(|e| e.to_string())?;
                let ms = s.get("mtime").and_then(Value::as_f64).unwrap_or(0.0);
                let t = std::time::UNIX_EPOCH + Duration::from_millis(ms as u64);
                std::fs::File::options().write(true).open(&f).and_then(|h| h.set_modified(t)).map_err(|e| e.to_string())?;
                Value::Null
            }
            "dispose" => {
                rec::dispose();
                Value::Null
            }
            "advance" => {
                let ms = s.get("ms").and_then(Value::as_f64).unwrap_or(0.0);
                xclient_core::clock::set_test_now(Some(xclient_core::clock::now_ms() + ms));
                Value::Null
            }
            other => return Err(format!("unknown op {other}")),
        };
        out.push(json!([r, std::mem::take(&mut *events.lock().unwrap())]));
    }
    rec::reset_for_tests();
    Ok(Value::Array(out))
}

/// gameLog: `[dir, steps]` on a test clock; the app data folder is `<dir>\appdata`, the game
/// folder for crash reports and log tails `<dir>\game`. Each step answers `[result, events]`.
fn game_log_call(name: &str, args: &[Value]) -> Result<Value, String> {
    use xclient_core::game_log as gl;
    if name != "gameLog.run" {
        return Err(format!("unknown fn {name}"));
    }
    xclient_core::clock::set_test_now(Some(1_760_000_000_000.0));
    gl::set_broadcast(None);
    gl::clear_logs();
    gl::set_test_id_suffix(Some("i".into()));
    let dir = js::or_empty(args.first());
    let xdir = js::path_join(&js::path_join(&dir, "appdata"), ".xclient");
    let game = js::path_join(&dir, "game");
    let events: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let ev = events.clone();
    gl::set_broadcast(Some(Arc::new(move |ch: &str, payload: Value| ev.lock().unwrap().push(json!([ch, payload])))));
    let steps = args.get(1).and_then(Value::as_array).cloned().unwrap_or_default();
    let list = |s: &Value, k: &str| s.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for s in steps {
        let r = match s.get("op").and_then(Value::as_str).unwrap_or("") {
            "append" => {
                gl::append_log(s.get("text"), s.get("level").and_then(Value::as_str));
                Value::Null
            }
            "many" => {
                for i in 0..s.get("n").and_then(Value::as_u64).unwrap_or(0) {
                    gl::append_log(Some(&json!(format!("line {i}"))), None);
                }
                events.lock().unwrap().clear();
                Value::Null
            }
            "logs" => {
                let l = gl::get_logs();
                if l.len() > 50 { json!({ "count": l.len(), "first": l[..3], "last": l[l.len() - 3..] }) } else { json!(l) }
            }
            "clear" => {
                gl::clear_logs();
                Value::Null
            }
            "copy" => gl::copy_logs(&xdir, js::truthy(s.get("opts").and_then(|o| o.get("killOnly")))),
            "classify" => json!(list(&s, "texts").iter().map(|t| gl::classify_log_line(&js::or_empty(Some(t)))).collect::<Vec<_>>()),
            "redact" => json!(list(&s, "texts").iter().map(|t| gl::redact_secrets(&js::or_empty(Some(t)))).collect::<Vec<_>>()),
            "kill" => json!(list(&s, "texts").iter().map(|t| gl::is_kill_log_line(&js::or_empty(Some(t)))).collect::<Vec<_>>()),
            "args" => json!(list(&s, "raws").iter().map(|t| gl::parse_arg_string(Some(t))).collect::<Vec<_>>()),
            "env" => json!(list(&s, "raws").iter().map(|t| Value::Object(gl::parse_env_string(Some(t)))).collect::<Vec<_>>()),
            "crash" => gl::read_newest_crash_report(&game, s.get("since").and_then(Value::as_f64)).unwrap_or(Value::Null),
            "tail" => gl::read_latest_log_tail(&game, s.get("max").and_then(Value::as_f64).map_or(120, |m| m as usize)).unwrap_or(Value::Null),
            "progress" => {
                gl::broadcast_launch_progress(s.get("percent"), s.get("message"));
                Value::Null
            }
            "advance" => {
                let ms = s.get("ms").and_then(Value::as_f64).unwrap_or(0.0);
                xclient_core::clock::set_test_now(Some(xclient_core::clock::now_ms() + ms));
                Value::Null
            }
            other => return Err(format!("unknown op {other}")),
        };
        out.push(json!([r, std::mem::take(&mut *events.lock().unwrap())]));
    }
    gl::set_broadcast(None);
    gl::clear_logs();
    Ok(Value::Array(out))
}

/// librarySync: `[dir, steps]`, app data in `<dir>\appdata`, the game folder its `.xclient`.
/// Each step answers `{ r, logs, game }` (the step's own log lines and game-log lines).
fn library_sync_call(name: &str, args: &[Value]) -> Result<Value, String> {
    use xclient_core::library_sync as ls;
    if name != "librarySync.run" {
        return Err(format!("unknown fn {name}"));
    }
    let dir = js::or_empty(args.first());
    let app_data = js::path_join(&dir, "appdata");
    let root = js::path_join(&app_data, ".xclient");
    let mods = js::path_join(&root, "mods");
    let game: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let g = game.clone();
    xclient_core::game_log::set_broadcast(Some(Arc::new(move |ch: &str, e: Value| {
        if ch == "game-log" {
            g.lock().unwrap().push(e["text"].clone());
        }
    })));
    let rt = http::runtime();
    let steps = args.get(1).and_then(Value::as_array).cloned().unwrap_or_default();
    let arr = |s: &Value, k: &str| s.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let threw = |r: Result<Value, String>| r.unwrap_or_else(|m| json!({ "threw": m }));
    let mut out = Vec::new();
    for s in steps {
        let logs: Mutex<Vec<String>> = Mutex::new(Vec::new());
        let log = |l: String| logs.lock().unwrap().push(l);
        let empty = json!({});
        let p = s.get("payload").unwrap_or(&empty);
        let r = match s.get("op").and_then(Value::as_str).unwrap_or("") {
            "sync" => threw(ls::ensure_game_dirs(&root).and_then(|_| {
                let lib = s.get("library").cloned().unwrap_or(json!([]));
                rt.block_on(ls::sync_library_files(&app_data, &root, &lib, s.get("mcVersion"), s.get("loader"), &log, &|| false)).map_err(|e| e.message())
            })),
            "syncGame" => threw(rt.block_on(ls::sync_game_library(&app_data, p, false)).map_err(|e| e.message())),
            "remove" => threw(ls::remove_game_library_files(&app_data, p)),
            "forget" => threw(ls::forget_removed_mods(&app_data, s.get("hints").unwrap_or(&empty))),
            "install" => {
                let enabled = s.get("opts").and_then(|o| o.get("enabled")) != Some(&Value::Bool(false));
                let fp = s.get("filePath").and_then(Value::as_str);
                let fname = s.get("fileName").and_then(Value::as_str);
                threw(ls::install_resource_pack_to_game(&root, fp, fname, enabled).map_err(|e| e.message()))
            }
            "scan" => threw(ls::scan_game_library_files(&app_data)),
            "normalize" => threw(ls::normalize_launch_payload(&app_data, p)),
            "enforce" => {
                let wanted = arr(&s, "wanted");
                let gd = js::truthy(s.get("withGameDir")).then_some(root.as_str());
                ls::disable_unlisted_mod_jars(&mods, &wanted, gd, &app_data, &log)
            }
            "findJars" => json!(arr(&s, "raws").iter().map(|r| ls::find_disk_jars_for_item(&mods, r)).collect::<Vec<_>>()),
            "cached" => json!(arr(&s, "items")
                .iter()
                .map(|pair| ls::find_cached_library_file(&app_data, &pair[0], pair.get(1).filter(|v| !v.is_null()).or(pair.get(1))))
                .collect::<Vec<_>>()),
            "pure" => {
                let names = arr(&s, "names");
                json!({
                    "stems": names.iter().map(|n| ls::file_stem(&js::or_empty(Some(n)))).collect::<Vec<_>>(),
                    "hasMc": arr(&s, "pairs").iter().map(|p| ls::name_has_mc_version(&js::or_empty(p.get(0)), &js::or_empty(p.get(1)))).collect::<Vec<_>>(),
                    "rp": arr(&s, "items").iter().map(|p| ls::looks_like_resource_pack(&p[0], p.get(1))).collect::<Vec<_>>(),
                    "loader": arr(&s, "loaders").iter().map(|p| {
                        let lib = p.get(1).and_then(Value::as_array).cloned().unwrap_or_default();
                        ls::resolve_launch_loader(p.get(0), &lib, p.get(2).and_then(Value::as_u64).unwrap_or(0) as usize)
                    }).collect::<Vec<_>>(),
                    "protected": names.iter().map(|n| ls::is_protected_game_mod(&js::or_empty(Some(n)), &app_data)).collect::<Vec<_>>(),
                })
            }
            "state" => {
                let (mods_m, packs_m) = ls::load_managed_manifest(&root);
                json!({ "manifest": { "mods": mods_m, "resourcepacks": packs_m }, "selected": ls::selected_resource_packs(&root).into_iter().collect::<Vec<_>>() })
            }
            other => return Err(format!("unknown op {other}")),
        };
        let logs = logs.into_inner().unwrap();
        out.push(json!({ "r": r, "logs": logs, "game": std::mem::take(&mut *game.lock().unwrap()) }));
    }
    xclient_core::game_log::set_broadcast(None);
    xclient_core::game_log::clear_logs();
    Ok(Value::Array(out))
}

/// javaEnv: `[dir, steps, env, modeUrl]`. The environment variables are set for the call and put
/// back afterwards; the game folder is `<dir>\game`.
fn java_env_call(name: &str, args: &[Value]) -> Result<Value, String> {
    use xclient_core::launch_env as le;
    if name != "javaEnv.run" {
        return Err(format!("unknown fn {name}"));
    }
    const KEYS: [&str; 6] = ["APPDATA", "LOCALAPPDATA", "PROGRAMFILES", "PROGRAMFILES(X86)", "JAVA_HOME", "PATH"];
    let rt = http::runtime();
    if let Some(url) = args.get(3).and_then(Value::as_str).filter(|u| u.contains("/mode/")) {
        let _ = rt.block_on(http::get_json_following(url, &[]));
    }
    let dir = js::or_empty(args.first());
    let game = js::path_join(&dir, "game");
    let env = args.get(2).cloned().unwrap_or(json!({}));
    let saved: Vec<(&str, Option<String>)> = KEYS.iter().map(|k| (*k, std::env::var(k).ok())).collect();
    // SAFETY: the parity exe runs one call at a time; nothing else reads the environment now.
    unsafe {
        for k in KEYS {
            match env.get(k).and_then(Value::as_str) {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
    }
    let steps = args.get(1).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut out = Vec::new();
    for s in steps {
        let mc = js::or_empty(s.get("mc"));
        let r = match s.get("op").and_then(Value::as_str).unwrap_or("") {
            "guess" => json!(s
                .get("paths")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|p| {
                    let p = js::or_empty(Some(p));
                    json!([le::guess_java_major_from_path(&p), le::java_major_version(&p)])
                })
                .collect::<Vec<_>>()),
            "candidates" => json!(le::collect_java_candidates()),
            "find" => json!(s
                .get("majors")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|n| le::find_java(n.as_f64().map_or(0, |n| n as u32)))
                .collect::<Vec<_>>()),
            "localFabric" => le::find_local_fabric_profile(&game, &mc).map(|v| v.unwrap_or(Value::Null)).unwrap_or_else(|m| json!({ "threw": m })),
            "fabric" => rt.block_on(le::ensure_fabric_profile(&game, &mc)).unwrap_or_else(|m| json!({ "threw": m })),
            "launcher" => json!(le::find_official_minecraft_launcher()),
            other => return Err(format!("unknown op {other}")),
        };
        out.push(r);
    }
    // SAFETY: as above.
    unsafe {
        for (k, v) in saved {
            match v {
                Some(v) => std::env::set_var(k, v),
                None => std::env::remove_var(k),
            }
        }
    }
    Ok(Value::Array(out))
}

/// mclc: `[dir, modeUrl, opts]`: one launch with minecraft-launcher-core's options. Answers
/// `{ debug, data, closes, started, downloaded }` once the fake Java has exited.
fn mclc_call(name: &str, args: &[Value]) -> Result<Value, String> {
    if name != "mclc.run" {
        return Err(format!("unknown fn {name}"));
    }
    let rt = http::runtime();
    if let Some(url) = args.get(1).and_then(Value::as_str).filter(|u| u.contains("/mode/")) {
        let _ = rt.block_on(http::get_json_following(url, &[]));
    }
    let opts = args.get(2).cloned().unwrap_or(json!({}));
    let debug: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let data: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
    let closes: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let tx = Mutex::new(tx);
    let (d, da, c) = (debug.clone(), data.clone(), closes.clone());
    let emit: xclient_core::mclc::Emit = Arc::new(move |ev: &str, payload: Value| match ev {
        "debug" => d.lock().unwrap().push(payload),
        "data" => da.lock().unwrap().push_str(payload.as_str().unwrap_or("")),
        "close" => {
            c.lock().unwrap().push(payload);
            let _ = tx.lock().unwrap().send(());
        }
        _ => {}
    });
    let pid = rt.block_on(xclient_core::mclc::launch(&opts, emit));
    if pid.is_some() || !closes.lock().unwrap().is_empty() {
        let _ = rx.recv_timeout(Duration::from_secs(15));
    }
    std::thread::sleep(Duration::from_millis(100));
    let out = json!({
        "debug": *debug.lock().unwrap(),
        "data": *data.lock().unwrap(),
        "closes": *closes.lock().unwrap(),
        "started": pid.is_some(),
        "downloaded": xclient_core::mclc::last_launch_downloaded(),
        "runs": take_fake_java_runs(&opts),
    });
    xclient_core::game_log::clear_logs();
    Ok(out)
}

/// The fake Java's launch records from the game's working folder, read and removed.
fn take_fake_java_runs(opts: &Value) -> Value {
    let cwd = opts.get("overrides").and_then(|o| o.get("cwd")).filter(|c| js::truthy(Some(c))).or(opts.get("root"));
    let cwd = js::resolve(&js::or_empty(cwd));
    let mut runs = vec![];
    for n in 0.. {
        let f = js::path_join(&cwd, &format!("fake-java-run-{n}.json"));
        let Ok(text) = std::fs::read_to_string(&f) else { break };
        runs.push(serde_json::from_str::<Value>(&text).unwrap_or(Value::Null));
        let _ = std::fs::remove_file(&f);
    }
    Value::Array(runs)
}

/// gameSession: the recorded outside world.
pub(crate) struct SessionWorld {
    world: Value,
    events: Arc<Mutex<Vec<Value>>>,
    alive: Mutex<std::collections::HashMap<u32, i64>>,
    find_java: Mutex<std::collections::VecDeque<Value>>,
    find_pids: Mutex<std::collections::VecDeque<Value>>,
}

impl SessionWorld {
    fn push(&self, e: Value) {
        self.events.lock().unwrap().push(e);
    }
}

impl xclient_core::game_session::Host for SessionWorld {
    fn is_alive(&self, pid: u32) -> bool {
        self.push(json!(["alive", pid]));
        let mut a = self.alive.lock().unwrap();
        match a.get(&pid).copied() {
            Some(-1) => true,
            Some(n) if n > 0 => {
                a.insert(pid, n - 1);
                true
            }
            _ => false,
        }
    }
    fn kill_tree(&self, pid: u32) -> Result<(), String> {
        self.push(json!(["kill", pid]));
        Ok(())
    }
    fn find_java_pid(&self, _dir: &str, launcher: Option<u32>) -> xclient_core::game_session::BoxFuture<Option<u32>> {
        self.push(json!(["findJava", launcher]));
        let v = self.find_java.lock().unwrap().pop_front().and_then(|v| v.as_u64()).map(|p| p as u32);
        Box::pin(async move { v.filter(|p| *p > 0) })
    }
    fn find_game_pids(&self, _dir: &str) -> xclient_core::game_session::BoxFuture<Vec<u32>> {
        self.push(json!(["findPids"]));
        let v: Vec<u32> = self
            .find_pids
            .lock()
            .unwrap()
            .pop_front()
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|p| p.as_u64())
            .map(|p| p as u32)
            .filter(|p| *p > 0)
            .collect();
        Box::pin(async move { v })
    }
    fn run_hook(&self, command: &str) -> Result<(), String> {
        self.push(json!(["hook", command]));
        Ok(())
    }
    fn boost_game_priority(&self, pid: u32) -> Option<String> {
        self.push(json!(["boost", pid]));
        self.world.get("boost").and_then(Value::as_str).map(String::from)
    }
    fn pin_launcher_to_quiet_cores(&self) -> xclient_core::game_session::BoxFuture<Option<Vec<u32>>> {
        self.push(json!(["pin"]));
        let cores = self.world.get("pin").and_then(Value::as_array).map(|a| a.iter().filter_map(|c| c.as_u64()).map(|c| c as u32).collect());
        Box::pin(async move { cores })
    }
    fn idle_launcher_priority(&self) {
        self.push(json!(["idle"]));
    }
    fn minimize_launcher_if_boosted(&self) -> Result<bool, String> {
        let m = js::truthy(self.world.get("minimize"));
        if m {
            self.push(json!(["minimize"]));
        }
        Ok(m)
    }
    fn keep_launcher_open(&self) {
        self.push(json!(["keepOpen"]));
    }
    fn restore_launcher(&self) {
        self.push(json!(["restorePriority"]));
        self.push(json!(["restoreWindows"]));
    }
    fn unpin_launcher(&self) {
        self.push(json!(["unpin"]));
    }
    fn presence_start(&self, uuid: &str) {
        self.push(json!(["presenceStart", uuid]));
    }
    fn presence_stop(&self, uuid: &str) {
        self.push(json!(["presenceStop", uuid]));
    }
    fn mod_menu_started(&self) {
        self.push(json!(["modMenuStarted"]));
    }
    fn mod_menu_closed(&self) {
        self.push(json!(["modMenuClosed"]));
    }
    fn discord_in_game(&self, in_game: bool) {
        self.push(json!(["discord", in_game]));
    }
    fn send(&self, channel: &str, payload: Value) {
        self.push(json!(["send", channel, payload]));
    }
}

/// gameSession's recorded outside world, also used by gameLaunch.
pub(crate) fn session_world(world: Value, events: Arc<Mutex<Vec<Value>>>) -> Arc<SessionWorld> {
    let alive = world
        .get("alive")
        .and_then(Value::as_object)
        .map(|m| m.iter().map(|(k, v)| (k.parse().unwrap_or(0), v.as_i64().unwrap_or(0))).collect())
        .unwrap_or_default();
    let queue = |k: &str| world.get(k).and_then(Value::as_array).cloned().unwrap_or_default().into_iter().collect();
    let (find_java, find_pids) = (queue("findJava"), queue("findPids"));
    Arc::new(SessionWorld { world, events, alive: Mutex::new(alive), find_java: Mutex::new(find_java), find_pids: Mutex::new(find_pids) })
}

/// gameSession: `[dir, steps, world]` on a test clock: app data `<dir>\appdata`, game folder
/// `<dir>\game`. Each step answers `[result, events]`.
fn game_session_call(name: &str, args: &[Value]) -> Result<Value, String> {
    use xclient_core::game_session as gs;
    if name != "gameSession.run" {
        return Err(format!("unknown fn {name}"));
    }
    xclient_core::clock::set_test_now(Some(1_760_000_000_000.0));
    let dir = js::or_empty(args.first());
    let app_data = js::path_join(&dir, "appdata");
    let game = js::path_join(&dir, "game");
    let world = args.get(2).cloned().unwrap_or(json!({}));
    let events: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let alive = world
        .get("alive")
        .and_then(Value::as_object)
        .map(|m| m.iter().map(|(k, v)| (k.parse().unwrap_or(0), v.as_i64().unwrap_or(0))).collect())
        .unwrap_or_default();
    let queue = |k: &str| world.get(k).and_then(Value::as_array).cloned().unwrap_or_default().into_iter().collect();
    let host = Arc::new(SessionWorld { world: world.clone(), events: events.clone(), alive: Mutex::new(alive), find_java: Mutex::new(queue("findJava")), find_pids: Mutex::new(queue("findPids")) });
    gs::reset();
    gs::set_host(host);
    xclient_core::game_log::set_broadcast(None);
    xclient_core::game_log::clear_logs();
    xclient_core::game_log::set_on_game_loaded(None);
    xclient_core::game_log::set_test_id_suffix(Some("i".into()));
    let ev = events.clone();
    xclient_core::game_log::set_broadcast(Some(Arc::new(move |ch: &str, p: Value| {
        if ch == "game-log" {
            ev.lock().unwrap().push(json!(["log", p["text"], p["level"]]));
        }
    })));
    let rt = http::runtime();
    let mut handled: std::collections::HashMap<u32, bool> = std::collections::HashMap::new();
    let steps = args.get(1).and_then(Value::as_array).cloned().unwrap_or_default();
    let pid_of = |s: &Value| s.get("pid").and_then(Value::as_u64).map(|p| p as u32);
    let code_of = |s: &Value| s.get("code").and_then(Value::as_i64);
    let empty = json!({});
    let mut out = Vec::new();
    for s in steps {
        let r = match s.get("op").and_then(Value::as_str).unwrap_or("") {
            "set" => {
                let o = s.get("o").cloned().unwrap_or(json!({}));
                if js::truthy(o.get("app")) {
                    gs::set_app(&app_data);
                }
                if let Some(v) = o.get("profileId") {
                    gs::set_profile_id(&js::to_string(v));
                }
                if let Some(v) = o.get("presenceUuid") {
                    gs::set_presence_uuid(&js::to_string(v));
                }
                if let Some(v) = o.get("mainAccount") {
                    gs::set_main_account(&js::or_empty(v.get("uuid")), &js::or_empty(v.get("name")));
                }
                if js::truthy(o.get("gameDir")) {
                    gs::set_last_game_dir(&game);
                }
                if let Some(v) = o.get("setup") {
                    gs::set_launch_setup(Some(v.clone()));
                }
                if let Some(v) = o.get("postExitHook") {
                    gs::set_post_exit_hook(&js::to_string(v));
                }
                if let Some(v) = o.get("startedAt").and_then(Value::as_f64) {
                    gs::set_launch_started_at(v);
                }
                Value::Null
            }
            "track" => {
                let pid = pid_of(&s).unwrap_or(0);
                handled.insert(pid, false);
                json!(gs::track_process(pid, Some(&game)))
            }
            "exit" => {
                let pid = pid_of(&s).unwrap_or(0);
                if handled.get(&pid) == Some(&false) {
                    handled.insert(pid, true);
                    gs::on_process_end(pid, code_of(&s), Some(&game));
                }
                Value::Null
            }
            "official" => {
                gs::track_official_launcher_fallback(s.get("launcherPid").and_then(Value::as_u64).map(|p| p as u32), Some(&game));
                Value::Null
            }
            "running" => json!(gs::is_game_running()),
            "pid" => json!(gs::get_game_pid()),
            "close" => gs::close_game(),
            "cancel" => gs::cancel_launch(),
            "finalize" => json!(gs::finalize_playtime()),
            "gameExit" => {
                gs::handle_game_exit(code_of(&s), js::truthy(s.get("useDir")).then_some(game.as_str()));
                Value::Null
            }
            "tick" => {
                gs::watch_tick();
                gs::second_watch_tick();
                Value::Null
            }
            "fireBoost" => {
                gs::apply_game_boost();
                Value::Null
            }
            "log" => {
                xclient_core::game_log::append_log(s.get("text"), None);
                Value::Null
            }
            "leftover" => json!(rt.block_on(gs::wait_for_leftover_minecraft(&game))),
            "busy" => json!(gs::main_mods_busy()),
            "games" => gs::list_games(),
            "seconds" => gs::list_second_games(),
            "addSecond" => {
                let g = s.get("g").cloned().unwrap_or(json!({}));
                gs::register_second_game(
                    pid_of(&s).unwrap_or(0),
                    gs::SecondGame { name: js::or_empty(g.get("name")), uuid: js::or_empty(g.get("uuid")), payload: None, uses_main_mods: js::truthy(g.get("usesMainMods")) },
                );
                Value::Null
            }
            "secondEnd" => {
                gs::on_second_end(pid_of(&s).unwrap_or(0), code_of(&s), &js::or_empty(s.get("tag")));
                Value::Null
            }
            "route" => json!(gs::route_launch(s.get("uuid"))),
            "closeAccount" => gs::close_account_game(s.get("uuid")),
            "adopt" => {
                rt.block_on(gs::adopt_running_games(&app_data));
                Value::Null
            }
            "prepare" => {
                let mut setup = s.get("setup").cloned().unwrap_or(json!({}));
                setup["gameDir"] = json!(game);
                let ev = events.clone();
                let log = move |l: String| ev.lock().unwrap().push(json!(["prep", l]));
                gs::prepare_account_mods(&setup, &js::or_empty(s.get("uuid")), s.get("payload").unwrap_or(&empty), &app_data, &log).unwrap_or_else(|m| json!({ "threw": m }))
            }
            "heap" => gs::second_heap(s.get("setup").unwrap_or(&empty), world.get("freemem").and_then(Value::as_f64).unwrap_or(8.0 * 1024f64.powi(3))),
            "pure" => {
                let ms: Vec<String> = s.get("ms").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(|m| gs::format_playtime_short(m.as_f64().unwrap_or(0.0))).collect();
                let mem: Vec<String> = s.get("mem").and_then(Value::as_array).cloned().unwrap_or_default().iter().map(|m| gs::normalize_memory(Some(m), "FB")).collect();
                json!({ "fmt": ms, "mem": mem })
            }
            "advance" => {
                let ms = s.get("ms").and_then(Value::as_f64).unwrap_or(0.0);
                xclient_core::clock::set_test_now(Some(xclient_core::clock::now_ms() + ms));
                Value::Null
            }
            other => return Err(format!("unknown op {other}")),
        };
        gs::run_deferred();
        out.push(json!([r, std::mem::take(&mut *events.lock().unwrap())]));
    }
    xclient_core::game_log::set_broadcast(None);
    xclient_core::game_log::set_on_game_loaded(None);
    xclient_core::game_log::clear_logs();
    Ok(Value::Array(out))
}
