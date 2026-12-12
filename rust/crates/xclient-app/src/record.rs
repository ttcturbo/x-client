//! Recording (src/components/RecordingPanel.tsx). The React panel uses the browser's screen
//! capture; the native app drives ffmpeg instead: gdigrab on a window (Minecraft first) or the
//! desktop, an optional microphone through dshow, H.264/AAC into `.xclient/recordings`.
//! In-game start/stop commands (recording-command.json) are polled through the core's watcher.

use crate::{data, ui_prefs};
use std::io::Write;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use xclient_core::{proc, recording};

pub const DESKTOP: &str = "Desktop";

#[derive(Default)]
pub struct Rec {
    pub sources: Vec<String>,
    pub mics: Vec<String>,
    pub scanned: bool,
    pub scanning: bool,
    pub source: String,
    pub mic: String,
    pub include_mic: bool,
    pub child: Option<Child>,
    pub file: String,
    pub started: Option<std::time::Instant>,
}

impl Rec {
    pub fn load_prefs() -> Self {
        Rec { source: ui_prefs::get_str("recSource"), mic: ui_prefs::get_str("recMic"), include_mic: ui_prefs::get_str("recIncludeMic") != "no", ..Default::default() }
    }
    pub fn recording(&self) -> bool {
        self.child.is_some()
    }
}

/// Commands the game wrote (start / stop / toggle), left for the window to pick up.
static COMMANDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn take_command() -> Option<String> {
    let mut c = COMMANDS.lock().unwrap();
    if c.is_empty() { None } else { Some(c.remove(0)) }
}

/// Start the core's watcher on recording-command.json.
pub fn watch_commands() {
    let app = data::app_data().to_string_lossy().into_owned();
    let _guard = xclient_core::http::runtime().enter();
    recording::register(
        &app,
        std::sync::Arc::new(|v: serde_json::Value| {
            let action = v.get("action").and_then(serde_json::Value::as_str).unwrap_or("toggle").to_string();
            COMMANDS.lock().unwrap().push(action);
        }),
    );
}

pub(crate) fn ffmpeg() -> Option<String> {
    let mut c: Vec<String> = crate::game::bundled_ffmpeg().into_iter().collect();
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    c.extend([r"C:\ffmpeg\bin\ffmpeg.exe".to_string(), format!(r"{local}\Microsoft\WinGet\Links\ffmpeg.exe"), r"C:\ProgramData\chocolatey\bin\ffmpeg.exe".to_string(), "ffmpeg".to_string()]);
    c.into_iter().find(|p| (!(p.contains('\\') || p.contains('/')) || std::path::Path::new(p).exists()) && proc::runs(p, "-version", std::time::Duration::from_millis(4000)))
}

/// Loudness of each of `buckets` equal slices of a sound file (0..1), decoded by ffmpeg to 4 kHz mono.
pub fn peaks(file: &str, buckets: usize) -> Vec<f32> {
    let Some(ff) = ffmpeg() else { return vec![] };
    let mut c = Command::new(ff);
    c.args(["-v", "error", "-i", file, "-ac", "1", "-ar", "4000", "-f", "s16le", "-"]);
    proc::hide_window(&mut c);
    let Ok(out) = c.output() else { return vec![] };
    peaks_of(&out.stdout, buckets)
}

/// The loudest sample per slice of little-endian 16-bit mono PCM, scaled so the loudest slice is 1.
pub fn peaks_of(pcm: &[u8], buckets: usize) -> Vec<f32> {
    let n = pcm.len() / 2;
    if n == 0 || buckets == 0 {
        return vec![];
    }
    let mut out = vec![0f32; buckets];
    for i in 0..n {
        let v = (i16::from_le_bytes([pcm[2 * i], pcm[2 * i + 1]]) as f32).abs() / 32768.0;
        let b = (i * buckets / n).min(buckets - 1);
        if v > out[b] {
            out[b] = v;
        }
    }
    let max = out.iter().cloned().fold(0.0, f32::max);
    if max > 0.0 {
        for v in &mut out {
            *v /= max;
        }
    }
    out
}

/// Parse the audio device names out of `ffmpeg -list_devices true -f dshow -i dummy`.
pub fn parse_audio_devices(text: &str) -> Vec<String> {
    let re = regex::Regex::new(r#""([^"]+)"\s+\(audio\)"#).unwrap();
    let mut out: Vec<String> = vec![];
    for c in re.captures_iter(text) {
        let n = c[1].to_string();
        if !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

/// Titles of the open windows, Minecraft's first, then X Client's, then the rest by name.
pub fn sort_titles(mut t: Vec<String>) -> Vec<String> {
    t.sort_by(|a, b| {
        let score = |s: &str| {
            let l = s.to_lowercase();
            if l.contains("minecraft") { 0 } else if l.contains("x client") { 1 } else { 2 }
        };
        score(a).cmp(&score(b)).then_with(|| a.to_lowercase().cmp(&b.to_lowercase()))
    });
    t.dedup();
    t
}

/// Look for capture sources and microphones (blocking: run off the UI thread).
pub fn scan() -> (Vec<String>, Vec<String>) {
    let mut ps = Command::new("powershell");
    ps.args(["-NoProfile", "-NonInteractive", "-Command", "Get-Process | Where-Object { $_.MainWindowTitle } | ForEach-Object { $_.MainWindowTitle }"]);
    proc::hide_window(&mut ps);
    let titles: Vec<String> = ps.output().ok().map(|o| String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect()).unwrap_or_default();
    let mut sources = vec![DESKTOP.to_string()];
    sources.extend(sort_titles(titles));
    let mics = ffmpeg()
        .map(|f| {
            let mut c = Command::new(f);
            c.args(["-hide_banner", "-list_devices", "true", "-f", "dshow", "-i", "dummy"]);
            proc::hide_window(&mut c);
            c.output().ok().map(|o| parse_audio_devices(&String::from_utf8_lossy(&o.stderr))).unwrap_or_default()
        })
        .unwrap_or_default();
    (sources, mics)
}

/// The ffmpeg arguments for one recording.
pub fn args(source: &str, mic: Option<&str>, out: &str) -> Vec<String> {
    let mut a: Vec<String> = ["-y", "-f", "gdigrab", "-framerate", "60"].iter().map(|s| s.to_string()).collect();
    a.push("-i".into());
    a.push(if source == DESKTOP || source.is_empty() { "desktop".into() } else { format!("title={source}") });
    if let Some(m) = mic {
        a.extend(["-f".into(), "dshow".into(), "-i".into(), format!("audio={m}")]);
    }
    a.extend(["-c:v", "libx264", "-preset", "veryfast", "-crf", "23", "-pix_fmt", "yuv420p"].iter().map(|s| s.to_string()));
    if mic.is_some() {
        a.extend(["-c:a", "aac", "-b:a", "160k"].iter().map(|s| s.to_string()));
    }
    a.push(out.into());
    a
}

/// Start ffmpeg; returns the child and the file.
pub fn start(source: &str, mic: Option<&str>) -> Result<(Child, String), String> {
    let app = data::app_data().to_string_lossy().into_owned();
    let dir = recording::recordings_dir(&app)?;
    let stamp = chrono_stamp();
    let out = format!("{dir}\\X-Client-{stamp}.mp4");
    let ff = ffmpeg().ok_or("ffmpeg was not found, so recording is not available")?;
    let mut c = Command::new(ff);
    c.args(args(source, mic, &out)).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    proc::hide_window(&mut c);
    let child = c.spawn().map_err(|e| format!("Could not start ffmpeg: {e}"))?;
    recording::write_recording_state(&app, &serde_json::json!({ "recording": true, "source": "launcher" }));
    Ok((child, out))
}

/// Ask ffmpeg to finish (q on stdin) so the mp4 is closed properly.
pub fn stop(mut child: Child) {
    if let Some(mut si) = child.stdin.take() {
        let _ = si.write_all(b"q\n");
        let _ = si.flush();
    }
    std::thread::spawn(move || {
        for _ in 0..50 {
            if matches!(child.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let _ = child.kill();
    });
    let app = data::app_data().to_string_lossy().into_owned();
    recording::write_recording_state(&app, &serde_json::json!({ "recording": false, "source": "launcher" }));
}

fn chrono_stamp() -> String {
    let ms = xclient_core::clock::now_ms() as u64;
    let secs = ms / 1000;
    let (d, rem) = (secs / 86400, secs % 86400);
    // civil from days (UTC): good enough for a unique readable file name
    let z = d as i64 + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    format!("{y:04}-{mo:02}-{day:02}-{:02}{:02}{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_devices_and_builds_args() {
        let txt = "[dshow @ 0x1] DirectShow audio devices\n[dshow @ 0x1]  \"Microphone (USB)\" (audio)\n[dshow @ 0x1]     Alternative name \"@device_cm_x\"\n[dshow @ 0x1]  \"Cam\" (video)\n";
        assert_eq!(parse_audio_devices(txt), vec!["Microphone (USB)".to_string()]);
        let a = args("Minecraft 26.3", Some("Mic"), "o.mp4");
        assert!(a.windows(2).any(|w| w[0] == "-i" && w[1] == "title=Minecraft 26.3"));
        assert!(a.contains(&"audio=Mic".to_string()) && a.contains(&"aac".to_string()));
        assert!(args(DESKTOP, None, "o.mp4").contains(&"desktop".to_string()));
        assert_eq!(sort_titles(vec!["Zed".into(), "Minecraft 1.21".into(), "X Client".into()])[0], "Minecraft 1.21");
        assert_eq!(chrono_stamp().len(), 17);
        let pcm: Vec<u8> = [0i16, 16384, -32768, 100].iter().flat_map(|v| v.to_le_bytes()).collect();
        assert_eq!(peaks_of(&pcm, 2), vec![0.5, 1.0]);
        assert!(peaks_of(&[], 4).is_empty());
    }
}

// ---- the window side ----

use crate::mods::btn;
use crate::settings::{card, chip, row_copy, section, toggle};
use crate::shell::Shell;
use crate::theme::px;
use gpui::{Context, div, prelude::*};

impl Shell {
    /// Look for windows and microphones once per visit (ffmpeg and PowerShell, off the UI thread).
    pub(crate) fn scan_recording(&mut self, cx: &mut Context<Self>) {
        if self.rec.scanned || self.rec.scanning {
            return;
        }
        if cfg!(test) {
            self.rec.scanned = true;
            self.rec.sources = vec![DESKTOP.into(), "Minecraft 26.3".into()];
            self.rec.mics = vec!["Mic A".into()];
            return;
        }
        self.rec.scanning = true;
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async { scan() }).await;
            let _ = this.update(cx, |this, cx| {
                this.rec.scanning = false;
                this.rec.scanned = true;
                let (s, m) = r;
                if this.rec.source.is_empty() || !s.contains(&this.rec.source) {
                    this.rec.source = s.first().cloned().unwrap_or_default();
                    // Minecraft's window first when it is open
                    if let Some(mc) = s.iter().find(|t| t.to_lowercase().contains("minecraft")) {
                        this.rec.source = mc.clone();
                    }
                }
                if this.rec.mic.is_empty() || !m.contains(&this.rec.mic) {
                    this.rec.mic = m.first().cloned().unwrap_or_default();
                }
                this.rec.sources = s;
                this.rec.mics = m;
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn toggle_recording(&mut self, cx: &mut Context<Self>) {
        if let Some(child) = self.rec.child.take() {
            stop(child);
            self.status = format!("Saved recording \u{b7} {}", self.rec.file).into();
        } else {
            let mic = (self.rec.include_mic && !self.rec.mic.is_empty()).then(|| self.rec.mic.clone());
            if cfg!(test) {
                self.status = "Recording (test)".into();
            } else {
                match start(&self.rec.source, mic.as_deref()) {
                    Ok((child, file)) => {
                        self.rec.child = Some(child);
                        self.rec.file = file;
                        self.rec.started = Some(std::time::Instant::now());
                        self.status = "Recording started".into();
                    }
                    Err(e) => self.status = e.into(),
                }
            }
        }
        crate::applog::info(&self.status);
        cx.notify();
    }

    /// Poll the game's start / stop commands twice a second.
    pub(crate) fn watch_recording_commands(&mut self, cx: &mut Context<Self>) {
        if cfg!(test) {
            return;
        }
        watch_commands();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(500)).await;
                let Some(action) = take_command() else { continue };
                let ok = this
                    .update(cx, |s, cx| {
                        let on = s.rec.recording();
                        if (action == "start" && on) || (action == "stop" && !on) {
                            return;
                        }
                        s.toggle_recording(cx);
                    })
                    .is_ok();
                if !ok {
                    break;
                }
            }
        })
        .detach();
    }
}

/// Settings' Recording section: RecordingPanel `devicesOnly` (source, microphone, save folder).
pub fn settings_card(shell: &mut Shell, cx: &mut Context<Shell>) -> gpui::Div {
    use crate::chrome::Menu;
    use crate::ui::rem;
    shell.scan_recording(cx);
    let r = &shell.rec;
    let inc = r.include_mic;
    let src = if r.sources.is_empty() { "No sources found. Refresh".to_string() } else { r.source.chars().take(40).collect() };
    let mic = if r.mic.is_empty() { "No microphone".to_string() } else { r.mic.chars().take(40).collect() };
    let dir = recording::recordings_dir(&data::app_data().to_string_lossy()).unwrap_or_default();
    let shown_dir = if dir.is_empty() { "%APPDATA%\\.xclient\\recordings".to_string() } else { dir.clone() };
    let sep = |d: gpui::Div| d.flex().flex_col().mt(px(12.)).pt(px(12.)).border_t_1().border_color(crate::theme::line_subtle());
    let line = |copy: gpui::Div, ctl: gpui::Div| div().flex().items_center().justify_between().gap(px(16.)).child(copy.flex_1()).child(ctl);
    section("Recording", "Device options for capture. Start/Stop lives in the title bar (and in-game Mod Menu).").child(
        card()
            .child(line(
                row_copy("Capture source", "Prefer the Minecraft window when the game is open."),
                div().flex().items_center().gap(px(8.)).child(shell.picker("rec-source", "", src, Menu::RecSource, cx)).child(btn("rec-rescan".into(), "Refresh", false, false).on_click(cx.listener(|this, _, _, cx| {
                    this.rec.scanned = false;
                    this.scan_recording(cx);
                    cx.notify();
                }))),
            ))
            .child(sep(div()).child(line(
                row_copy("Microphone", "Included in the recording audio track."),
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        div()
                            .id("rec-mic-on")
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .cursor_pointer()
                            .text_size(rem(0.8))
                            .child(div().size(px(14.)).rounded(px(3.)).border_1().border_color(crate::theme::line_strong()).when(inc, |d| d.bg(crate::theme::accent())))
                            .child("Use mic")
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.rec.include_mic = !inc;
                                ui_prefs::set_str("recIncludeMic", if inc { "no" } else { "yes" });
                                cx.notify();
                            })),
                    )
                    .child(div().when(!inc, |d| d.opacity(0.5)).child(shell.picker("rec-mic", "", mic, Menu::RecMic, cx))),
            )))
            .child(sep(div()).child(
                div().flex().flex_col().items_start().gap(px(10.)).child(row_copy("Save folder", "").child(div().font_family("Consolas").text_size(rem(0.76)).text_color(crate::theme::accent_bright()).child(shown_dir))).child(btn("rec-open".into(), "Open folder", false, false).on_click(move |_, _, _| {
                    let _ = Command::new("explorer").arg(&dir).spawn();
                })),
            )),
    )
}

/// The Settings card.
pub fn card_view(shell: &mut Shell, cx: &mut Context<Shell>) -> gpui::Div {
    shell.scan_recording(cx);
    let r = &shell.rec;
    let on = r.recording();
    let mut srcs = div().flex().flex_wrap().gap(px(8.));
    for (i, s) in r.sources.iter().enumerate() {
        let s2 = s.clone();
        srcs = srcs.child(chip(format!("rec-src-{i}").into(), s.chars().take(48).collect::<String>(), *s == r.source).on_click(cx.listener(move |this, _, _, cx| {
            this.rec.source = s2.clone();
            ui_prefs::set_str("recSource", &s2);
            cx.notify();
        })));
    }
    let mut mics = div().flex().flex_wrap().gap(px(8.));
    for (i, m) in r.mics.iter().enumerate() {
        let m2 = m.clone();
        mics = mics.child(chip(format!("rec-mic-{i}").into(), m.chars().take(48).collect::<String>(), *m == r.mic).on_click(cx.listener(move |this, _, _, cx| {
            this.rec.mic = m2.clone();
            ui_prefs::set_str("recMic", &m2);
            cx.notify();
        })));
    }
    let inc = r.include_mic;
    let elapsed = r.started.map(|t| t.elapsed().as_secs()).unwrap_or(0);
    let dir = recording::recordings_dir(&data::app_data().to_string_lossy()).unwrap_or_default();
    let status = if on { format!("Recording\u{2026} {}:{:02}", elapsed / 60, elapsed % 60) } else if r.scanning { "Looking for windows and microphones\u{2026}".to_string() } else { "Ready. Start here, or press the record key in game.".to_string() };
    section("Recording", "Capture Minecraft (or your desktop) to an mp4. Needs ffmpeg.").child(
        card()
            .child(row_copy("Capture", status))
            .child(srcs)
            .child(div().flex().items_center().justify_between().gap(px(12.)).child(div().min_w_0().child(row_copy("Record microphone", "Mixes the selected microphone into the video."))).child(toggle("rec-mic-on", inc).on_click(cx.listener(move |this, _, _, cx| {
                this.rec.include_mic = !inc;
                ui_prefs::set_str("recIncludeMic", if inc { "no" } else { "yes" });
                cx.notify();
            }))))
            .child(mics)
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(btn("rec-toggle".into(), if on { "Stop recording" } else { "Start recording" }, !on, false).on_click(cx.listener(|this, _, _, cx| this.toggle_recording(cx))))
                    .child(btn("rec-rescan".into(), "Refresh devices", false, false).on_click(cx.listener(|this, _, _, cx| {
                        this.rec.scanned = false;
                        this.scan_recording(cx);
                        cx.notify();
                    })))
                    .child(btn("rec-open".into(), "Open recordings", false, false).on_click(move |_, _, _| {
                        let _ = Command::new("explorer").arg(&dir).spawn();
                    })),
            ),
    )
}

// ---- in-game font (game_font) ----

fn font_paths() -> xclient_core::game_font::FontPaths {
    xclient_core::game_font::FontPaths { app_data: data::app_data().to_string_lossy().into_owned(), electron_dir: crate::game::electron_dir() }
}

impl Shell {
    pub(crate) fn apply_font(&mut self, id: &str, cx: &mut Context<Self>) {
        self.status = match xclient_core::game_font::apply_font(&font_paths(), Some(&serde_json::json!(id))) {
            Ok(v) => xclient_core::js::or_empty(v.get("message")).into(),
            Err(e) => e.into(),
        };
        crate::applog::info(&self.status);
        cx.notify();
    }
}

/// The Settings card: pick the font Minecraft draws text in.
pub fn font_card(cx: &mut Context<Shell>) -> gpui::Div {
    let st = xclient_core::game_font::get_font_state(&font_paths());
    let cur = st["id"].as_str().unwrap_or("").to_string();
    let mut chips = div().flex().flex_wrap().gap(px(8.));
    for f in st["fonts"].as_array().cloned().unwrap_or_default() {
        let id = f["id"].as_str().unwrap_or("").to_string();
        let title = f["title"].as_str().unwrap_or("").to_string();
        let avail = f["available"] == serde_json::Value::Bool(true);
        if !avail {
            continue;
        }
        let id2 = id.clone();
        chips = chips.child(chip(format!("font-{id}").into(), title, id == cur).on_click(cx.listener(move |this, _, _, cx| this.apply_font(&id2, cx))));
    }
    section("In-game font", "The font Minecraft uses for text. Press F3+T in game if it does not refresh.").child(card().child(row_copy("Font", "Fonts not installed on this PC are hidden.")).child(chips))
}

/// Play `secs` seconds of a sound from `start` (ffmpeg to a wav, then Windows' SoundPlayer). Blocking.
pub fn play_clip(file: &str, start: f64, secs: f64) -> Result<(), String> {
    let ff = ffmpeg().ok_or("ffmpeg was not found, so the clip cannot be played")?;
    let tmp = std::env::temp_dir().join("xclient-clip-preview.wav");
    let mut c = Command::new(ff);
    c.args(["-y", "-v", "error", "-ss", &format!("{start:.2}"), "-t", &format!("{secs:.2}"), "-i", file, "-ac", "2", "-ar", "44100"]).arg(&tmp);
    proc::hide_window(&mut c);
    let ok = c.status().map(|s| s.success()).unwrap_or(false);
    if !ok {
        return Err("Could not read that sound".into());
    }
    let mut p = Command::new("powershell");
    p.args(["-NoProfile", "-NonInteractive", "-Command", &format!("(New-Object Media.SoundPlayer '{}').PlaySync()", tmp.display())]);
    proc::hide_window(&mut p);
    p.status().map_err(|e| e.to_string())?;
    Ok(())
}

/// The core's `broadcast`: what a start / stop / toggle command should do (queue it for the window).
pub fn command_broadcast() -> recording::Broadcast {
    std::sync::Arc::new(|v: serde_json::Value| {
        let action = v.get("action").and_then(serde_json::Value::as_str).unwrap_or("toggle").to_string();
        COMMANDS.lock().unwrap().push(action);
    })
}
