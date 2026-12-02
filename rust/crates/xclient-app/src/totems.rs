//! The Totem/discs page (src/components/TotemsView.tsx, TotemStudio, DiscStudio): replace the
//! totem of undying's texture and pop sound, and the music discs' songs. First pass: apply the
//! X Client totem or a PNG / resource pack, reset it; pick the pop sound (built-in, saved, a new
//! file with a clip start); per disc, choose a song file or a YouTube link, jukebox / ears, reset.
//! Disc icons come from the game's client jar. (the Video HUD card is here).

use crate::input::{InputEvent, TextInput};
use crate::mods::{btn, note};
use crate::shell::Shell;
use crate::theme::*;
use gpui::{Context, Entity, FontWeight, IntoElement, PathPromptOptions, SharedString, div, prelude::*, px};
use serde_json::{Value, json};
use std::path::PathBuf;
use xclient_core::{discs, http, js, totem};

/// A long sound waiting for its clip: the file, its name, its length and the chosen start (s).
#[derive(Clone, Debug)]
pub struct ClipPick {
    pub file: String,
    pub name: String,
    pub duration: f64,
    pub start: f64,
    /// Loudness across the file (0..1), filled in the background.
    pub peaks: Vec<f32>,
}

pub struct TotemsState {
    pub loaded: bool,
    pub totem: Option<Value>,
    pub discs: Option<Value>,
    pub busy: bool,
    pub clip: Option<ClipPick>,
    /// The disc the YouTube link applies to.
    pub selected_disc: String,
    pub youtube: Entity<TextInput>,
    /// The Video HUD link.
    pub video: Entity<TextInput>,
    pub video_note: String,
}

impl TotemsState {
    pub fn new(cx: &mut Context<Shell>) -> Self {
        let youtube = cx.new(|cx| TextInput::new("Paste a YouTube link", cx));
        cx.subscribe(&youtube, |this: &mut Shell, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Submit) {
                this.disc_from_youtube(cx);
            }
        })
        .detach();
        let video = cx.new(|cx| TextInput::new("YouTube link or direct video URL", cx));
        cx.subscribe(&video, |this: &mut Shell, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Submit) {
                this.play_video(cx);
            }
        })
        .detach();
        Self { loaded: false, totem: None, discs: None, busy: false, clip: None, selected_disc: "13".into(), youtube, video, video_note: String::new() }
    }
}

fn totem_paths() -> totem::Paths {
    totem::Paths { app_data: crate::data::app_data().to_string_lossy().into_owned(), electron_dir: crate::game::electron_dir(), bundled_ffmpeg: crate::game::bundled_ffmpeg() }
}

fn disc_paths() -> discs::Paths {
    discs::Paths {
        app_data: crate::data::app_data().to_string_lossy().into_owned(),
        home: std::env::var("USERPROFILE").unwrap_or_default(),
        bundled_ffmpeg: crate::game::bundled_ffmpeg(),
        resources_dir: String::new(),
        temp_dir: std::env::temp_dir().to_string_lossy().into_owned(),
    }
}

/// The disc's texture (a data URL from the client jar) as a PNG file the image element can load.
fn disc_icon_file(id: &str, data_url: &str) -> Option<PathBuf> {
    use base64::Engine;
    let b64 = data_url.strip_prefix("data:image/png;base64,")?;
    let dir = PathBuf::from(std::env::var("LOCALAPPDATA").ok()?).join("xclient-rs").join("discicons");
    let file = dir.join(format!("{id}.png"));
    if !file.exists() {
        let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
        std::fs::create_dir_all(&dir).ok()?;
        std::fs::write(&file, bytes).ok()?;
    }
    Some(file)
}

fn hex(c: &str) -> gpui::Rgba {
    u32::from_str_radix(c.trim_start_matches('#'), 16).map(gpui::rgb).unwrap_or_else(|_| text_dim())
}

impl Shell {
    pub(crate) fn ensure_totems(&mut self, cx: &mut Context<Self>) {
        if self.totems.loaded {
            return;
        }
        self.totems.loaded = true;
        self.totems.totem = totem::public_state(&totem_paths()).ok();
        // Discs scan the game's client jar for icons: off the UI thread.
        if cfg!(test) {
            self.totems.discs = http::runtime().block_on(discs::get_discs(&disc_paths())).ok();
            return;
        }
        cx.spawn(async move |this, cx| {
            let task = http::runtime().spawn(crate::game::off_thread(|| async { discs::get_discs(&disc_paths()).await }, Err));
            let r = task.await.unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |this, cx| {
                if let Ok(v) = r {
                    this.totems.discs = Some(v);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Run a blocking totem / disc change in the background, then show its message and state.
    fn totem_task(&mut self, work: impl FnOnce() -> Result<Value, String> + Send + 'static, cx: &mut Context<Self>) {
        if self.totems.busy {
            return;
        }
        self.totems.busy = true;
        cx.notify();
        if cfg!(test) {
            let r = work();
            self.finish_totem_task(r, cx);
            return;
        }
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { work() }).await;
            let _ = this.update(cx, |this, cx| this.finish_totem_task(r, cx));
        })
        .detach();
    }

    /// Decode the pending clip's waveform (ffmpeg) without blocking the window.
    fn load_peaks(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.totems.clip.as_ref() else { return };
        if cfg!(test) {
            return;
        }
        let file = c.file.clone();
        cx.spawn(async move |this, cx| {
            let f2 = file.clone();
            let p = cx.background_executor().spawn(async move { crate::record::peaks(&f2, 120) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Some(c) = this.totems.clip.as_mut().filter(|c| c.file == file) {
                    c.peaks = p;
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn finish_totem_task(&mut self, r: Result<Value, String>, cx: &mut Context<Self>) {
        self.totems.busy = false;
        match r {
            Err(e) => self.status = e.into(),
            Ok(v) => {
                let m = js::or_empty(v.get("message"));
                if js::truthy(v.get("needsClip")) {
                    self.totems.clip = Some(ClipPick {
                        file: js::or_empty(v.get("clipFile")),
                        name: js::or_empty(v.get("clipName")),
                        duration: js::to_number(v.get("duration")).max(0.0),
                        start: 0.0,
                        peaks: vec![],
                    });
                    self.load_peaks(cx);
                } else if js::truthy(v.get("ok")) {
                    self.totems.clip = None;
                }
                if !m.is_empty() {
                    self.status = m.into();
                }
                if v.get("discs").is_some() {
                    self.totems.discs = Some(v.clone());
                }
                if v.get("textureName").is_some() || v.get("sounds").is_some() {
                    self.totems.totem = Some(v.clone());
                }
            }
        }
        // The other half of the page may have changed too (the totem pack, the disc pack).
        self.totems.totem = totem::public_state(&totem_paths()).ok().or(self.totems.totem.take());
        crate::applog::info(&format!("totems: {}", self.status));
        cx.notify();
    }

    fn apply_x_totem(&mut self, cx: &mut Context<Self>) {
        self.totem_task(|| totem::apply_x_totem(&totem_paths()), cx);
    }

    fn reset_totem(&mut self, cx: &mut Context<Self>) {
        self.totem_task(|| totem::clear_totem(&totem_paths()), cx);
    }

    pub(crate) fn totem_texture_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let file = path.to_string_lossy().into_owned();
        self.totem_task(move || totem::apply_texture(&totem_paths(), &json!({ "filePath": file })), cx);
    }

    fn pick_one(&mut self, prompt: &'static str, then: impl FnOnce(&mut Shell, PathBuf, &mut Context<Shell>) + 'static, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: false, prompt: Some(prompt.into()) });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(files))) = picked.await
                && let Some(f) = files.into_iter().next()
            {
                let _ = this.update(cx, |this, cx| then(this, f, cx));
            }
        })
        .detach();
    }

    fn totem_sound(&mut self, builtin: String, cx: &mut Context<Self>) {
        self.totem_task(move || totem::apply_sound(&totem_paths(), &json!({ "builtin": builtin })), cx);
    }

    fn totem_sound_file(&mut self, path: PathBuf, clip_start: Option<f64>, cx: &mut Context<Self>) {
        let file = path.to_string_lossy().into_owned();
        self.totem_task(
            move || {
                let mut opts = json!({ "filePath": file });
                if let Some(s) = clip_start {
                    opts["clipStart"] = json!(s);
                }
                totem::apply_sound(&totem_paths(), &opts)
            },
            cx,
        );
    }

    fn disc_file(&mut self, disc: String, path: PathBuf, cx: &mut Context<Self>) {
        let file = path.to_string_lossy().into_owned();
        self.totem_task(move || discs::apply_file(&disc_paths(), &json!({ "discId": disc, "filePath": file })), cx);
    }

    fn play_video(&mut self, cx: &mut Context<Self>) {
        let url = self.totems.video.read(cx).text().trim().to_string();
        if url.is_empty() || cfg!(test) {
            return;
        }
        self.totems.video_note = "Starting the player…".into();
        cx.notify();
        let v = crate::overlay::host::video();
        cx.spawn(async move |this, cx| {
            let task = http::runtime().spawn(async move { v.play(&json!(url)).await });
            let r = match task.await {
                Ok(Ok(r)) => r,
                Ok(Err(e)) => json!({ "ok": false, "message": e }),
                Err(e) => json!({ "ok": false, "message": e.to_string() }),
            };
            let _ = this.update(cx, |this, cx| {
                this.totems.video_note = js::or_empty(r.get("message"));
                this.status = this.totems.video_note.clone().into();
                cx.notify();
            });
        })
        .detach();
    }

    fn stop_video(&mut self, cx: &mut Context<Self>) {
        let r = crate::overlay::host::stop_video();
        self.totems.video_note = js::or_empty(r.get("message"));
        cx.notify();
    }

    fn disc_from_youtube(&mut self, cx: &mut Context<Self>) {
        let url = self.totems.youtube.read(cx).text().trim().to_string();
        if url.is_empty() || self.totems.busy {
            return;
        }
        if !discs::is_youtube_url(&url) {
            self.status = "Paste a YouTube link.".into();
            cx.notify();
            return;
        }
        let disc = self.totems.selected_disc.clone();
        self.totems.busy = true;
        self.status = "Downloading the audio\u{2026}".into();
        cx.notify();
        if cfg!(test) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let task = http::runtime().spawn(crate::game::off_thread(
                move || async move { discs::apply_youtube(&disc_paths(), &json!({ "discId": disc, "url": url })).await },
                Err,
            ));
            let r = task.await.unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |this, cx| {
                this.totems.youtube.update(cx, |i, cx| i.set_text("", cx));
                this.finish_totem_task(r, cx);
            });
        })
        .detach();
    }

    fn disc_playback(&mut self, disc: String, mode: &'static str, cx: &mut Context<Self>) {
        self.totem_task(move || discs::set_playback(&disc_paths(), &json!({ "discId": disc, "playback": mode })), cx);
    }

    /// A disc's volume, 0 to 200 percent.
    fn disc_volume(&mut self, disc: String, volume: f64, cx: &mut Context<Self>) {
        self.totem_task(move || discs::set_volume(&disc_paths(), &json!({ "discId": disc, "volume": volume })), cx);
    }

    fn disc_reset(&mut self, disc: String, cx: &mut Context<Self>) {
        self.totem_task(move || discs::clear_disc(&disc_paths(), &json!({ "discId": disc })), cx);
    }

    fn discs_reset_all(&mut self, cx: &mut Context<Self>) {
        self.totem_task(|| discs::clear_all(&disc_paths()), cx);
    }
}

fn card() -> gpui::Div {
    div().flex().flex_col().gap(px(12.)).p(px(16.)).rounded(px(8.)).bg(bg_panel()).border_1().border_color(line_subtle())
}

fn title(text: &'static str) -> impl IntoElement {
    div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(text)
}

fn chip(id: SharedString, label: impl Into<SharedString>, on: bool) -> gpui::Stateful<gpui::Div> {
    let sel = id.to_string();
    div()
        .id(id)
        .debug_selector(move || sel.clone())
        .flex_none()
        .px(px(12.))
        .py(px(6.))
        .rounded(px(6.))
        .text_size(px(12.))
        .cursor_pointer()
        .border_1()
        .when(on, |d| d.bg(accent_soft()).border_color(accent()).text_color(text()))
        .when(!on, |d| d.border_color(line()).text_color(text_dim()).hover(|s| s.bg(bg_hover())))
        .child(label.into())
}

fn dim(shell: &Shell, d: gpui::Div) -> gpui::Div {
    d.when(shell.totems.busy, |d| d.opacity(0.5))
}

pub fn render(shell: &mut Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    shell.ensure_totems(cx);
    let mut page = div().id("totems-page").debug_selector(|| "totems-page".into()).flex().flex_col().gap(px(18.)).max_w(px(860.)).pb(px(24.));
    page = page.child(
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(div().text_size(px(22.)).font_weight(FontWeight::BOLD).child("Totem/discs"))
            .child(div().text_size(px(13.)).text_color(text_dim()).child("Replace the totem of undying and music disc songs in-game. Press F3+T if Minecraft is already open.")),
    );

    // ---- Totem
    let t = shell.totems.totem.clone().unwrap_or(Value::Null);
    let enabled = t.get("enabled") == Some(&Value::Bool(true));
    let tex = js::or_empty(t.get("textureName"));
    let snd = js::or_empty(t.get("soundName"));
    let sound_id = js::or_empty(t.get("soundId"));
    let frames = js::to_number(t.get("textureFrames"));
    let mut tcard = card()
        .child(title("Totem"))
        .child(div().text_size(px(12.)).text_color(text_dim()).child(format!(
            "Texture: {}{} \u{b7} Pop sound: {} \u{b7} {}",
            if tex.is_empty() { "vanilla".to_string() } else { tex },
            if frames > 1.0 { format!(" ({} frames)", frames as u32) } else { String::new() },
            if snd.is_empty() { "vanilla".to_string() } else { snd },
            if enabled { "pack on" } else { "pack off" }
        )))
        .child(
            dim(
                shell,
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(btn("totem-x".into(), "X Client totem", true, false).on_click(cx.listener(|this, _, _, cx| this.apply_x_totem(cx))))
                    .child(btn("totem-texture".into(), "Choose PNG or pack\u{2026}", false, false).on_click(cx.listener(|this, _, _, cx| this.pick_one("Use as totem", |s, f, cx| s.totem_texture_file(f, cx), cx))))
                    .child(btn("totem-draw".into(), "Draw one\u{2026}", false, false).on_click(cx.listener(|this, _, _, cx| this.open_paint(cx))))
                    .child(btn("totem-reset".into(), "Reset texture", false, true).on_click(cx.listener(|this, _, _, cx| this.reset_totem(cx)))),
            ),
        )
        .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("Pop sound"));
    let mut sounds = div().flex().flex_wrap().gap(px(8.));
    sounds = sounds.child(chip("sound-vanilla".into(), "Vanilla", sound_id.is_empty()).on_click(cx.listener(|this, _, _, cx| this.totem_sound("vanilla".into(), cx))));
    let list: Vec<Value> = t.get("sounds").and_then(Value::as_array).cloned().unwrap_or_default();
    for (i, s) in list.iter().enumerate() {
        let (id, name) = (js::or_empty(s.get("id")), js::or_empty(s.get("name")));
        let on = id == sound_id;
        sounds = sounds.child(chip(format!("sound-{i}").into(), name, on).on_click(cx.listener(move |this, _, _, cx| this.totem_sound(id.clone(), cx))));
    }
    sounds = sounds.child(btn("sound-add".into(), "Add sound file\u{2026}", false, false).on_click(cx.listener(|this, _, _, cx| this.pick_one("Use as pop sound", |s, f, cx| s.totem_sound_file(f, None, cx), cx))));
    tcard = tcard.child(dim(shell, sounds));
    if let Some(c) = shell.totems.clip.clone() {
        let max = (c.duration - 3.42).max(0.0);
        let file = PathBuf::from(&c.file);
        tcard = tcard.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .p(px(12.))
                .rounded(px(6.))
                .bg(bg_elevated())
                .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(format!("{} is {:.1}s. Pick the 3.42s clip.", c.name, c.duration)))
                .child({
                    // the waveform: click a bar to start the clip there; the purple bars are the 3.42 s that play
                    let n = c.peaks.len();
                    let mut bars = div().flex().items_center().gap(px(1.)).h(px(56.));
                    for (i, p) in c.peaks.iter().enumerate() {
                        let t = i as f64 / n.max(1) as f64 * c.duration;
                        let inside = t >= c.start && t < c.start + 3.42;
                        let at = t.min(max);
                        bars = bars.child(
                            div()
                                .id(SharedString::from(format!("wave-{i}")))
                                .debug_selector(move || format!("wave-{i}"))
                                .cursor_pointer()
                                .h_full()
                                .w(px(4.))
                                .flex()
                                .items_center()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    if let Some(c) = this.totems.clip.as_mut() {
                                        c.start = at;
                                    }
                                    cx.notify();
                                }))
                                .child(div().w_full().h(px((p * 52.0).max(2.0))).rounded(px(1.)).bg(if inside { accent() } else { text_mute() })),
                        );
                    }
                    if n == 0 { div().text_size(px(12.)).text_color(text_mute()).child("Drawing the waveform… (needs ffmpeg)").into_any_element() } else { bars.into_any_element() }
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(btn("clip-back".into(), "\u{2212} 1s", false, false).on_click(cx.listener(|this, _, _, cx| {
                            if let Some(c) = this.totems.clip.as_mut() {
                                c.start = (c.start - 1.0).max(0.0);
                            }
                            cx.notify();
                        })))
                        .child(div().text_size(px(13.)).child(format!("Start at {:.1}s", c.start)))
                        .child(btn("clip-forward".into(), "+ 1s", false, false).on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(c) = this.totems.clip.as_mut() {
                                c.start = (c.start + 1.0).min(max);
                            }
                            cx.notify();
                        })))
                        .child(btn("clip-play".into(), "Play clip", false, false).on_click(cx.listener(move |this, _, _, cx| {
                            let (f, st) = this.totems.clip.as_ref().map(|c| (c.file.clone(), c.start)).unwrap_or_default();
                            if cfg!(test) {
                                return;
                            }
                            cx.spawn(async move |this, cx| {
                                let r = cx.background_executor().spawn(async move { crate::record::play_clip(&f, st, 3.42) }).await;
                                if let Err(e) = r {
                                    let _ = this.update(cx, |this, cx| {
                                        this.status = e.into();
                                        cx.notify();
                                    });
                                }
                            })
                            .detach();
                        })))
                        .child(btn("clip-use".into(), "Use this clip", true, false).on_click(cx.listener(move |this, _, _, cx| {
                            let start = this.totems.clip.as_ref().map(|c| c.start).unwrap_or(0.0);
                            this.totem_sound_file(file.clone(), Some(start), cx);
                        })))
                        .child(btn("clip-cancel".into(), "Cancel", false, false).on_click(cx.listener(|this, _, _, cx| {
                            this.totems.clip = None;
                            cx.notify();
                        }))),
                ),
        );
    }
    page = page.child(tcard);

    // ---- Discs
    let d = shell.totems.discs.clone();
    let mut dcard = card().child(title("Discs"));
    match &d {
        None => dcard = dcard.child(note("Loading discs\u{2026}")),
        Some(d) => {
            let list: Vec<Value> = d.get("discs").and_then(Value::as_array).cloned().unwrap_or_default();
            let custom = js::to_number(d.get("customCount"));
            dcard = dcard.child(div().text_size(px(12.)).text_color(text_dim()).child(format!("{} of {} discs replaced. Pick a disc, then a song file or a YouTube link.", custom as u32, list.len())));
            for (i, disc) in list.iter().enumerate() {
                let (id, name, artist, color) = (js::or_empty(disc.get("id")), js::or_empty(disc.get("name")), js::or_empty(disc.get("artist")), js::or_empty(disc.get("color")));
                let is_custom = disc.get("custom") == Some(&Value::Bool(true));
                let source = js::or_empty(disc.get("sourceName"));
                let ears = js::or_empty(disc.get("playback")) == "ears";
                let selected = shell.totems.selected_disc == id;
                let (a, b2, c2, e2) = (id.clone(), id.clone(), id.clone(), id.clone());
                let mut actions = div().flex().gap(px(6.)).child(btn(format!("disc-file-{i}").into(), "Song\u{2026}", false, false).on_click(cx.listener(move |this, _, _, cx| {
                    let disc = a.clone();
                    this.pick_one("Use as song", move |s, f, cx| s.disc_file(disc, f, cx), cx);
                })));
                if selected {
                    let vol = js::to_number(disc.get("volume")).max(0.0);
                    let vol = if vol.is_finite() { vol } else { 100.0 };
                    let (v1, v2) = (id.clone(), id.clone());
                    actions = actions
                        .child(div().text_size(px(12.)).text_color(text_dim()).child(format!("Volume {vol:.0}%")))
                        .child(btn(format!("disc-vol-dec-{i}").into(), "−", false, false).on_click(cx.listener(move |this, _, _, cx| this.disc_volume(v1.clone(), (vol - 10.0).max(0.0), cx))))
                        .child(btn(format!("disc-vol-inc-{i}").into(), "+", false, false).on_click(cx.listener(move |this, _, _, cx| this.disc_volume(v2.clone(), (vol + 10.0).min(200.0), cx))));
                }
                if is_custom {
                    actions = actions
                        .child(btn(format!("disc-mode-{i}").into(), if ears { "Ears" } else { "Jukebox" }, false, false).on_click(cx.listener(move |this, _, _, cx| this.disc_playback(b2.clone(), if ears { "jukebox" } else { "ears" }, cx))))
                        .child(btn(format!("disc-reset-{i}").into(), "Reset", false, true).on_click(cx.listener(move |this, _, _, cx| this.disc_reset(c2.clone(), cx))));
                }
                dcard = dcard.child(
                    div()
                        .id(SharedString::from(format!("disc-row-{i}")))
                        .debug_selector({
                            let s = format!("disc-row-{i}");
                            move || s.clone()
                        })
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .px(px(8.))
                        .py(px(6.))
                        .rounded(px(6.))
                        .cursor_pointer()
                        .when(selected, |d| d.bg(accent_soft()))
                        .hover(|s| s.bg(bg_hover()))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.totems.selected_disc = e2.clone();
                            cx.notify();
                        }))
                        .child(match disc_icon_file(&id, &js::or_empty(disc.get("icon"))) {
                            Some(f) => gpui::img(f).size(px(20.)).flex_none().into_any_element(),
                            None => div().flex_none().size(px(14.)).rounded_full().bg(hex(&color)).into_any_element(),
                        })
                        .child(div().flex_1().min_w_0().flex().flex_col().child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(name)).child(div().text_size(px(11.)).text_color(text_mute()).child(if is_custom { format!("{artist} \u{b7} replaced by {source}") } else { artist })))
                        .child(dim(shell, actions)),
                );
            }
            let selected_name = list.iter().find(|x| js::or_empty(x.get("id")) == shell.totems.selected_disc).map(|x| js::or_empty(x.get("name"))).unwrap_or_default();
            dcard = dcard
                .child(div().h(px(1.)).bg(line_subtle()))
                .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(format!("YouTube link for disc \u{201c}{selected_name}\u{201d}")))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(div().flex_1().child(shell.totems.youtube.clone()))
                        .child(btn("disc-youtube".into(), "Use link", true, false).on_click(cx.listener(|this, _, _, cx| this.disc_from_youtube(cx)))),
                )
                .child(div().flex().child(btn("discs-reset-all".into(), "Reset all discs", false, true).on_click(cx.listener(|this, _, _, cx| this.discs_reset_all(cx)))));
        }
    }
    let vnote = shell.totems.video_note.clone();
    let vcard = card()
        .child(title("Video HUD"))
        .child(div().text_size(px(12.)).text_color(text_dim()).child("Plays in a small window at the top right of your screen, on top of Minecraft. It clicks straight through. Open chat and hover it to pause, skip, scrub, drag or resize it. No relog needed."))
        .child(div().flex().items_center().gap(px(8.)).child(div().flex_1().child(shell.totems.video.clone())).child(btn("video-play".into(), "Play", true, false).on_click(cx.listener(|this, _, _, cx| this.play_video(cx)))).child(btn("video-stop".into(), "Stop", false, false).on_click(cx.listener(|this, _, _, cx| this.stop_video(cx)))))
        .when(!vnote.is_empty(), |x| x.child(div().text_size(px(12.)).text_color(text_mute()).child(vnote.clone())));
    page = page.child(dcard);
    page.child(vcard)
}
