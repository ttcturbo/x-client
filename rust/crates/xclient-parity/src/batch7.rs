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
