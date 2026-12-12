//! The Totem/discs page (src/components/TotemsView.tsx, TotemStudio, DiscStudio): replace the
//! totem of undying's texture and pop sound, and the music discs' songs. First pass: apply the
//! X Client totem or a PNG / resource pack, reset it; pick the pop sound (built-in, saved, a new
//! file with a clip start); per disc, choose a song file or a YouTube link, jukebox / ears, reset.
//! Disc icons come from the game's client jar. (the Video HUD card is here).

use crate::input::{InputEvent, TextInput};
use crate::ui::{Btn, DISPLAY, button, rem};
use crate::shell::Shell;
use crate::theme::*;
use gpui::{AnyElement, Context, Entity, FontWeight, IntoElement, ObjectFit, PathPromptOptions, SharedString, div, img, prelude::*};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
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
    /// Totems found in your resource packs (totem::list_pack_totems).
    pub packs: Vec<Value>,
    /// The volume slider while it moves, and a counter so only the last move is saved.
    pub volume: Option<f32>,
    vol_seq: u64,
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
        Self { loaded: false, totem: None, discs: None, busy: false, clip: None, selected_disc: "13".into(), youtube, video, video_note: String::new(), packs: vec![], volume: None, vol_seq: 0 }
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

fn dirs_home() -> PathBuf {
    PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default())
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
        self.totems.packs = totem::list_pack_totems(&totem_paths()).get("packs").and_then(Value::as_array).cloned().unwrap_or_default();
        // Use my skin needs the account skin.
        if self.data.account.is_some() && self.skins.profile.is_none() && !cfg!(test) {
            self.reload_profile(true, cx);
        }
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
    pub(crate) fn totem_task(&mut self, work: impl FnOnce() -> Result<Value, String> + Send + 'static, cx: &mut Context<Self>) {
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

    /// A totem from one of your resource packs.
    fn totem_pack(&mut self, file: String, title: String, cx: &mut Context<Self>) {
        self.totem_task(move || totem::apply_texture(&totem_paths(), &json!({ "filePath": file, "title": title })), cx);
    }

    /// Use my skin: the account skin turned into a totem.
    fn totem_from_skin(&mut self, url: String, cx: &mut Context<Self>) {
        if self.totems.busy {
            return;
        }
        self.totems.busy = true;
        cx.notify();
        let title = format!("{} skin", self.data.account.as_ref().map(|a| a.name.clone()).unwrap_or_else(|| "account".into()));
        cx.spawn(async move |this, cx| {
            let task = http::runtime().spawn(async move { totem::apply_texture_from_url(&totem_paths(), &json!({ "url": url, "title": title })).await });
            let r = task.await.unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |this, cx| this.finish_totem_task(r, cx));
        })
        .detach();
    }

    /// Export: save the totem texture as a PNG where you choose.
    fn export_totem(&mut self, cx: &mut Context<Self>) {
        use base64::Engine;
        let url = self.totems.totem.as_ref().map(|t| js::or_empty(t.get("texturePreview"))).unwrap_or_default();
        let Some(bytes) = url.split_once("base64,").and_then(|(_, b)| base64::engine::general_purpose::STANDARD.decode(b.trim()).ok()) else { return };
        let name = self.totems.totem.as_ref().map(|t| js::or_empty(t.get("textureName"))).filter(|n| !n.is_empty()).unwrap_or_else(|| "totem".into());
        let dir = dirs_home().join("Downloads");
        let picked = cx.prompt_for_new_path(&dir, Some(&format!("{name}.png")));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = picked.await {
                let r = std::fs::write(&path, &bytes);
                let _ = this.update(cx, |this, cx| {
                    this.status = match r {
                        Ok(()) => format!("Saved the totem to {}", path.display()).into(),
                        Err(e) => e.to_string().into(),
                    };
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Save the volume a moment after the slider stops.
    fn commit_volume(&mut self, disc: String, cx: &mut Context<Self>) {
        self.totems.vol_seq += 1;
        let seq = self.totems.vol_seq;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(300)).await;
            let _ = this.update(cx, |this, cx| {
                if this.totems.vol_seq != seq || this.totems.busy {
                    return;
                }
                if let Some(v) = this.totems.volume.take() {
                    this.disc_volume(disc, v.round() as f64, cx);
                }
            });
        })
        .detach();
    }

    /// Preview: play the disc's song (the replacement or the in-ears copy).
    fn disc_preview(&mut self, disc: String, cx: &mut Context<Self>) {
        use base64::Engine;
        let r = discs::preview_disc(&disc_paths(), &json!({ "discId": disc }));
        let url = match r {
            Ok(v) if js::truthy(v.get("ok")) => js::or_empty(v.get("preview")),
            Ok(v) => {
                self.status = js::or_empty(v.get("message")).into();
                cx.notify();
                return;
            }
            Err(e) => {
                self.status = e.into();
                cx.notify();
                return;
            }
        };
        let Some(bytes) = url.split_once("base64,").and_then(|(_, b)| base64::engine::general_purpose::STANDARD.decode(b.trim()).ok()) else { return };
        let file = std::env::temp_dir().join(format!("xclient-disc-{disc}.ogg"));
        if std::fs::write(&file, bytes).is_err() || cfg!(test) {
            return;
        }
        let f = file.to_string_lossy().into_owned();
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { crate::record::play_clip(&f, 0.0, 30.0) }).await;
            if let Err(e) = r {
                let _ = this.update(cx, |this, cx| {
                    this.status = e.into();
                    cx.notify();
                });
            }
        })
        .detach();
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
    pub(crate) fn disc_volume(&mut self, disc: String, volume: f64, cx: &mut Context<Self>) {
        self.totem_task(move || discs::set_volume(&disc_paths(), &json!({ "discId": disc, "volume": volume })), cx);
    }

    fn disc_reset(&mut self, disc: String, cx: &mut Context<Self>) {
        self.totem_task(move || discs::clear_disc(&disc_paths(), &json!({ "discId": disc })), cx);
    }

    pub(crate) fn discs_reset_all(&mut self, cx: &mut Context<Self>) {
        self.totem_task(|| discs::clear_all(&disc_paths()), cx);
    }
}

// ---- rendering (TotemsView.tsx, TotemStudio.tsx, VideoHudCard.tsx, DiscStudio.tsx) -------

/// A data-URL PNG as an image; animated textures (frames stacked down) show their first frame.
fn data_png(url: &str, frames: u32) -> Option<Arc<gpui::Image>> {
    use base64::Engine;
    let b64 = url.split_once("base64,").map(|(_, b)| b)?;
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok()?;
    let key = crate::skins::fnv(b64) ^ frames as u64;
    thread_local! {
        static CACHE: std::cell::RefCell<std::collections::HashMap<u64, Arc<gpui::Image>>> = Default::default();
    }
    if let Some(i) = CACHE.with(|c| c.borrow().get(&key).cloned()) {
        return Some(i);
    }
    let bytes = if frames > 1 {
        let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
        let w = img.width();
        let first = image::imageops::crop_imm(&img, 0, 0, w, w.min(img.height())).to_image();
        let mut out = std::io::Cursor::new(Vec::new());
        first.write_to(&mut out, image::ImageFormat::Png).ok()?;
        out.into_inner()
    } else {
        bytes
    };
    let i = Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, bytes));
    CACHE.with(|c| c.borrow_mut().insert(key, i.clone()));
    Some(i)
}

/// public/totem-preview.png, the vanilla totem.
fn vanilla_totem() -> Arc<gpui::Image> {
    thread_local! {
        static IMG: Arc<gpui::Image> = Arc::new(gpui::Image::from_bytes(gpui::ImageFormat::Png, include_bytes!("../../../../public/totem-preview.png").to_vec()));
    }
    IMG.with(|i| i.clone())
}

/// `.skins-recent-label` after handmade.css: 0.74rem semibold, muted, sentence case.
fn label(t: &'static str) -> gpui::Div {
    div().text_size(rem(0.74)).font_weight(FontWeight::SEMIBOLD).text_color(text_mute()).child(t)
}

/// `.skins-url-label`.
fn url_label(t: impl Into<SharedString>) -> gpui::Div {
    div().text_size(rem(0.85)).text_color(text_dim()).child(t.into())
}

/// `.totems-page-card`: label on top, 20px 18px padding, max 720 (920 wide).
fn page_card(title: &'static str, wide: bool) -> gpui::Div {
    div().flex().flex_col().w_full().max_w(px(if wide { 920. } else { 720. })).py(px(20.)).px(px(18.)).rounded(px(R_XL)).border_1().border_color(line()).bg(bg_panel()).child(label(title).mb(px(14.)))
}

fn section(title: &'static str) -> gpui::Div {
    div().flex().flex_col().gap(px(10.)).child(label(title))
}

/// `.skins-totem-hero`: an 88px picture box and the name with a line under it.
fn hero(art: AnyElement, name: String, sub: String) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(14.))
        .child(div().flex_none().size(px(88.)).rounded(px(R_MD)).border_1().border_color(line()).bg(bg_void()).flex().items_center().justify_center().overflow_hidden().child(art))
        .child(div().flex().flex_col().gap(px(4.)).min_w_0().flex_1().child(div().text_size(rem(1.0)).font_weight(FontWeight::BOLD).text_color(text()).child(name)).child(div().text_size(rem(0.8)).text_color(text_mute()).line_height(rem(1.12)).child(sub)))
}

/// `repeat(auto-fill, minmax(min, 1fr))` for a card of `max_card` px (padding 18 + border).
fn tiles(shell: &Shell, min: f32, gap: f32, max_card: f32, items: Vec<AnyElement>) -> gpui::Div {
    let content = shell.viewport.0 - crate::theme::SIDEBAR_W - 40.0;
    let inner = content.min(max_card) - 38.0;
    let cols = (((inner + gap) / (min + gap)).floor() as usize).max(1);
    // Definite widths, so wrapped labels measure right.
    let cell_w = ((inner - gap * (cols as f32 - 1.0)) / cols as f32).floor();
    let mut out = div().flex().flex_col().gap(px(gap)).w_full();
    let mut it = items.into_iter().peekable();
    while it.peek().is_some() {
        let mut row = div().flex().gap(px(gap)).w_full();
        for _ in 0..cols {
            let cell = div().flex_none().w(px(cell_w)).flex().flex_col();
            row = row.child(match it.next() {
                Some(c) => cell.child(c),
                None => cell,
            });
        }
        out = out.child(row);
    }
    out
}

/// `.pack-totem-chip`, `.skins-sound-chip`, `.disc-card`: a bordered tile that lights up.
fn tile(id: String, active: bool, busy: bool) -> gpui::Stateful<gpui::Div> {
    let sel = id.clone();
    div()
        .id(SharedString::from(id))
        .debug_selector(move || sel.clone())
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .rounded(px(R_SM))
        .border_1()
        .border_color(if active { accent() } else { line() })
        .bg(if active { accent_soft() } else { bg_elevated() })
        .text_color(text())
        .when(busy, |d| d.opacity(0.55))
        .when(!busy, |d| d.cursor_pointer().hover(|s| s.border_color(accent()).bg(accent_soft())))
}

/// `.skins-sound-wave`: three rows of little bars.
fn wave_glyph(active: bool) -> gpui::Div {
    let c = if active { accent_bright() } else { text_mute() };
    let mut d = div().flex().items_center().gap(px(3.)).h(px(16.)).opacity(0.85);
    for (i, h) in [0.4f32, 0.8, 0.55, 0.8, 0.4, 0.8].iter().enumerate() {
        let _ = i;
        d = d.child(div().w(px(3.)).h(px(16. * h)).bg(c));
    }
    d
}

fn totem_card(shell: &mut Shell, cx: &mut Context<Shell>) -> gpui::Div {
    let t = shell.totems.totem.clone().unwrap_or(Value::Null);
    let busy = shell.totems.busy;
    let enabled = js::truthy(t.get("enabled"));
    let x_on = js::truthy(t.get("xTotem"));
    let tex = js::or_empty(t.get("textureName"));
    let snd = js::or_empty(t.get("soundName"));
    let sound_id = js::or_empty(t.get("soundId"));
    let preview = js::or_empty(t.get("texturePreview"));
    let frames = js::to_number(t.get("textureFrames")).max(1.0) as u32;
    let art = match data_png(&preview, frames) {
        Some(i) => img(i).size(px(72.)).object_fit(ObjectFit::Contain).into_any_element(),
        None => img(vanilla_totem()).size(px(72.)).object_fit(ObjectFit::Contain).into_any_element(),
    };
    let sub = format!("{}{}", if snd.is_empty() { "Vanilla pop sound".to_string() } else { format!("Pop \u{b7} {snd}") }, if enabled { " \u{b7} Pack enabled" } else { "" });
    let skin_url = shell.skins.profile.as_ref().map(|p| js::or_empty(p.get("activeSkin").and_then(|s| s.get("url")))).unwrap_or_default();
    let has_tex = !preview.is_empty();
    let mut actions = div()
        .flex()
        .flex_wrap()
        .gap(px(8.))
        .child(button("totem-x", if x_on { "X Client totem on" } else { "X Client totem" }, if x_on { Btn::Ghost } else { Btn::Primary }, busy || x_on).debug_selector(|| "totem-x".into()).on_click(cx.listener(|this, _, _, cx| this.apply_x_totem(cx))))
        .child(button("totem-texture", "Import", Btn::Ghost, busy).debug_selector(|| "totem-texture".into()).on_click(cx.listener(|this, _, _, cx| this.pick_one("Use as totem", |s, f, cx| s.totem_texture_file(f, cx), cx))))
        .child(button("totem-export", "Export", Btn::Ghost, busy || !has_tex).when(!busy && has_tex, |d| d.on_click(cx.listener(|this, _, _, cx| this.export_totem(cx)))))
        .child(button("totem-skin", "Use my skin", Btn::Ghost, busy || skin_url.is_empty()).when(!busy && !skin_url.is_empty(), |d| d.on_click(cx.listener(move |this, _, _, cx| this.totem_from_skin(skin_url.clone(), cx)))));
    if has_tex {
        actions = actions.child(button("totem-reset", "Remove", Btn::Danger, busy).debug_selector(|| "totem-reset".into()).on_click(cx.listener(|this, _, _, cx| this.reset_totem(cx))));
    }
    let mut studio = div().flex().flex_col().gap(px(22.)).child(hero(art, if tex.is_empty() { "Vanilla totem".into() } else { tex.clone() }, sub)).child(section("Texture").child(actions));
    // From your resource packs
    let packs = shell.totems.packs.clone();
    if !packs.is_empty() {
        let mut items = vec![];
        for (i, p) in packs.iter().enumerate() {
            let (file, title) = (js::or_empty(p.get("filePath")), js::or_empty(p.get("title")));
            let frames = js::to_number(p.get("frames")).max(1.0) as u32;
            let active = tex == title;
            let art = data_png(&js::or_empty(p.get("preview")), frames).map(|i| img(i).size(px(48.)).object_fit(ObjectFit::Contain).into_any_element()).unwrap_or_else(|| div().size(px(48.)).into_any_element());
            let t2 = title.clone();
            items.push(
                tile(format!("pack-totem-{i}"), active, busy)
                    .gap(px(6.))
                    .py(px(8.))
                    .px(px(6.))
                    .child(art)
                    .child(div().w_full().text_center().overflow_hidden().whitespace_nowrap().text_size(rem(0.72)).child(title))
                    .when(!busy, |d| d.on_click(cx.listener(move |this, _, _, cx| this.totem_pack(file.clone(), t2.clone(), cx))))
                    .into_any_element(),
            );
        }
        studio = studio.child(section("From your resource packs").child(tiles(shell, 96., 8., 720., items)));
    }
    // Pop sound
    let mut sounds = vec![
        tile("sound-vanilla".into(), sound_id.is_empty(), busy)
            .justify_center()
            .gap(px(8.))
            .min_h(px(78.))
            .py(px(10.))
            .px(px(8.))
            .child(wave_glyph(sound_id.is_empty()))
            .child(div().w_full().text_center().text_size(rem(0.72)).font_weight(FontWeight::SEMIBOLD).child("Vanilla"))
            .when(!busy, |d| d.on_click(cx.listener(|this, _, _, cx| this.totem_sound("vanilla".into(), cx))))
            .into_any_element(),
    ];
    let list: Vec<Value> = t.get("sounds").and_then(Value::as_array).cloned().unwrap_or_default();
    for (i, s) in list.iter().enumerate() {
        let (id, name) = (js::or_empty(s.get("id")), js::or_empty(s.get("name")));
        let on = id == sound_id;
        sounds.push(
            tile(format!("sound-{i}"), on, busy)
                .justify_center()
                .gap(px(8.))
                .min_h(px(78.))
                .py(px(10.))
                .px(px(8.))
                .child(img(vanilla_totem()).size(px(28.)).object_fit(ObjectFit::Contain))
                .child(div().w_full().text_center().text_size(rem(0.72)).font_weight(FontWeight::SEMIBOLD).child(name))
                .when(!busy, |d| d.on_click(cx.listener(move |this, _, _, cx| this.totem_sound(id.clone(), cx))))
                .into_any_element(),
        );
    }
    sounds.push(
        tile("sound-add".into(), false, busy)
            .justify_center()
            .gap(px(8.))
            .min_h(px(78.))
            .py(px(10.))
            .px(px(8.))
            .child(img(vanilla_totem()).size(px(28.)).object_fit(ObjectFit::Contain))
            .child(div().w_full().text_center().text_size(rem(0.72)).font_weight(FontWeight::SEMIBOLD).child("Add sound\u{2026}"))
            .when(!busy, |d| d.on_click(cx.listener(|this, _, _, cx| this.pick_one("Use as pop sound", |s, f, cx| s.totem_sound_file(f, None, cx), cx))))
            .into_any_element(),
    );
    let mut pop = section("Pop sound").child(tiles(shell, 110., 8., 720., sounds));
    if !sound_id.is_empty() {
        pop = pop.child(div().flex().child(button("sound-remove", "Remove", Btn::Danger, busy).on_click(cx.listener(|this, _, _, cx| this.totem_task(|| totem::clear_sound(&totem_paths(), true), cx)))));
    }
    if let Some(c) = shell.totems.clip.clone() {
        pop = pop.child(clip_editor(c, cx));
    }
    studio = studio.child(pop);
    page_card("Totem", false).child(studio)
}

fn clip_editor(c: ClipPick, cx: &mut Context<Shell>) -> AnyElement {
    let max = (c.duration - 3.42).max(0.0);
    let file = PathBuf::from(&c.file);
    let n = c.peaks.len();
    let mut bars = div().flex().items_center().gap(px(1.)).h(px(64.)).px(px(6.)).rounded(px(R_SM)).bg(bg_void()).border_1().border_color(line());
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
                .flex_1()
                .flex()
                .items_center()
                .on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(c) = this.totems.clip.as_mut() {
                        c.start = at;
                    }
                    cx.notify();
                }))
                .child(div().w_full().h(px((p * 56.0).max(2.0))).rounded(px(1.)).bg(if inside { accent() } else { text_mute() })),
        );
    }
    let nudge = |id: &'static str, label: &'static str, d: f64, cx: &mut Context<Shell>| {
        button(id, label, Btn::Ghost, false).debug_selector(move || id.into()).on_click(cx.listener(move |this, _, _, cx| {
            if let Some(c) = this.totems.clip.as_mut() {
                c.start = (c.start + d).clamp(0.0, max);
            }
            cx.notify();
        }))
    };
    let fmt = |s: f64| format!("{}:{:04.1}", (s / 60.0) as u32, s % 60.0);
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .p(px(12.))
        .rounded(px(R_MD))
        .border_1()
        .border_color(line())
        .bg(bg_elevated())
        .child(label("Clip 3.42s").child(format!(" from {}", c.name)))
        .child(div().text_size(rem(0.8)).text_color(text_dim()).child(format!("{} to {} of {} \u{b7} only this 3.42s plays in-game. Click the waveform to move it.", fmt(c.start), fmt(c.start + 3.42), fmt(c.duration))))
        .child(if n == 0 { div().text_size(rem(0.8)).text_color(text_mute()).child("Drawing the waveform\u{2026} (needs ffmpeg)").into_any_element() } else { bars.into_any_element() })
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .child(nudge("clip-back", "\u{2212}1s", -1.0, cx))
                .child(nudge("clip-back-fine", "\u{2212}0.1s", -0.1, cx))
                .child(button("clip-play", "Play 3.42s", Btn::Ghost, false).debug_selector(|| "clip-play".into()).on_click(cx.listener(move |this, _, _, cx| {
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
                .child(nudge("clip-forward-fine", "+0.1s", 0.1, cx))
                .child(nudge("clip-forward", "+1s", 1.0, cx))
                .child(button("clip-use", "Add 3.42s clip", Btn::Primary, false).debug_selector(|| "clip-use".into()).on_click(cx.listener(move |this, _, _, cx| {
                    let start = this.totems.clip.as_ref().map(|c| c.start).unwrap_or(0.0);
                    this.totem_sound_file(file.clone(), Some(start), cx);
                })))
                .child(button("clip-cancel", "Cancel", Btn::Ghost, false).debug_selector(|| "clip-cancel".into()).on_click(cx.listener(|this, _, _, cx| {
                    this.totems.clip = None;
                    cx.notify();
                }))),
        )
        .into_any_element()
}

fn video_card(shell: &Shell, cx: &mut Context<Shell>) -> gpui::Div {
    let note = shell.totems.video_note.clone();
    page_card("Video HUD", true)
        .child(div().text_size(rem(0.8)).text_color(text_dim()).line_height(rem(1.16)).child("Plays in a small window at the top right of your screen, on top of Minecraft. It clicks straight through, so it never gets in the way of gameplay. Open chat and hover it to pause, skip \u{b1}5 seconds, scrub, drag it anywhere, or resize it from the bottom corners. No relog needed."))
        .child(
            div()
                .mt(px(10.))
                .flex()
                .items_center()
                .gap(px(10.))
                .child(div().flex_1().min_w_0().flex().flex_col().child(shell.totems.video.clone()))
                .child(button("video-play", "Play", Btn::Primary, false).debug_selector(|| "video-play".into()).on_click(cx.listener(|this, _, _, cx| this.play_video(cx))))
                .child(button("video-stop", "Stop", Btn::Ghost, false).debug_selector(|| "video-stop".into()).on_click(cx.listener(|this, _, _, cx| this.stop_video(cx)))),
        )
        .when(!note.is_empty(), |d| d.child(div().mt(px(8.)).text_size(rem(0.8)).text_color(text_dim()).child(note)))
}

fn disc_art(id: &str, disc: &Value, size: f32) -> AnyElement {
    match disc_icon_file(id, &js::or_empty(disc.get("icon"))) {
        Some(f) => img(f).size(px(size)).flex_none().object_fit(ObjectFit::Contain).into_any_element(),
        // .disc-vinyl: the label colour in the middle of a dark record
        None => div()
            .flex_none()
            .size(px(size))
            .rounded_full()
            .bg(gpui::rgb(0x161616))
            .flex()
            .items_center()
            .justify_center()
            .child(div().size(px(size * 0.64)).rounded_full().bg(gpui::rgb(0x0b0b0d)).flex().items_center().justify_center().child(div().size(px(size * 0.52)).rounded_full().bg(hex(&js::or_empty(disc.get("color"))))))
            .into_any_element(),
    }
}

fn discs_card(shell: &mut Shell, cx: &mut Context<Shell>) -> gpui::Div {
    let card = page_card("Discs", true);
    let Some(d) = shell.totems.discs.clone() else {
        return card.child(div().text_size(rem(0.8)).text_color(text_mute()).child("Loading discs\u{2026}"));
    };
    let busy = shell.totems.busy;
    let list: Vec<Value> = d.get("discs").and_then(Value::as_array).cloned().unwrap_or_default();
    let any_custom = list.iter().any(|x| js::truthy(x.get("custom")));
    let mut cards = vec![];
    for (i, disc) in list.iter().enumerate() {
        let id = js::or_empty(disc.get("id"));
        let custom = js::truthy(disc.get("custom"));
        let active = shell.totems.selected_disc == id;
        let ears = js::or_empty(disc.get("playback")) == "ears";
        let sub = if custom { Some(js::or_empty(disc.get("sourceName"))).filter(|s| !s.is_empty()).unwrap_or_else(|| "Custom".into()) } else { js::or_empty(disc.get("artist")) };
        let tint = if custom { accent_bright() } else { text() };
        let id2 = id.clone();
        cards.push(
            tile(format!("disc-row-{i}"), active, busy)
                .gap(px(7.))
                .min_h(px(108.))
                .pt(px(10.))
                .px(px(8.))
                .pb(px(12.))
                .child(disc_art(&id, disc, 48.))
                .child(div().w_full().text_size(rem(0.78)).font_weight(FontWeight::BOLD).line_height(rem(0.94)).text_center().text_color(tint).child(js::or_empty(disc.get("name"))))
                .child(div().w_full().text_size(rem(0.68)).line_height(rem(0.82)).text_center().text_color(if custom { accent_bright() } else { text_mute() }).child(sub))
                .when(ears, |d| d.child(div().text_size(rem(0.62)).text_color(accent_bright()).child("In ears")))
                .when(!busy, |d| {
                    d.on_click(cx.listener(move |this, _, _, cx| {
                        this.totems.selected_disc = id2.clone();
                        this.totems.volume = None;
                        cx.notify();
                    }))
                })
                .into_any_element(),
        );
    }
    let mut studio = div().flex().flex_col().gap(px(22.)).child(tiles(shell, 108., 8., 920., cards));
    if let Some((i, sel)) = list.iter().enumerate().find(|(_, x)| js::or_empty(x.get("id")) == shell.totems.selected_disc) {
        let id = shell.totems.selected_disc.clone();
        let custom = js::truthy(sel.get("custom"));
        let ears = js::or_empty(sel.get("playback")) == "ears";
        let src = js::or_empty(sel.get("sourceName"));
        let sub = format!(
            "{} \u{b7} {}",
            if custom { format!("Custom \u{b7} {}", if src.is_empty() { if js::or_empty(sel.get("source")) == "youtube" { "YouTube".into() } else { "MP3".into() } } else { src }) } else { format!("Vanilla \u{b7} {}", js::or_empty(sel.get("artist"))) },
            if ears { "In ears" } else { "Jukebox" }
        );
        let vol = js::to_number(sel.get("volume"));
        let vol = shell.totems.volume.unwrap_or(if vol.is_finite() && vol >= 0.0 { vol as f32 } else { 100.0 });
        let (a, b, c, e, f) = (id.clone(), id.clone(), id.clone(), id.clone(), id.clone());
        let toggle_btn = |n: &'static str, label: &'static str, on: bool, mode: &'static str, disc: String, cx: &mut Context<Shell>| {
            div()
                .id(n)
                .debug_selector(move || n.into())
                .flex_1()
                .flex_basis(px(0.))
                .flex()
                .justify_center()
                .py(px(7.))
                .px(px(10.))
                .rounded(px(R_XS))
                .text_size(rem(0.8))
                .font_weight(FontWeight::SEMIBOLD)
                .when(on, |d| d.bg(accent()).text_color(on_accent()))
                .when(!on, |d| d.text_color(text_dim()).hover(|s| s.text_color(text())))
                .when(!busy, |d| d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| this.disc_playback(disc.clone(), mode, cx))))
                .child(label)
        };
        let entity = cx.entity();
        let editor = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .pt(px(8.))
            .border_t_1()
            .border_color(line_subtle())
            .child(hero(disc_art(&id, sel, 64.), js::or_empty(sel.get("name")), sub))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(url_label("Play from"))
                    .child(div().flex().gap(px(4.)).p(px(4.)).rounded(px(R_SM)).bg(bg_void()).max_w(px(280.)).child(toggle_btn("disc-jukebox", "Jukebox", !ears, "jukebox", a, cx)).child(toggle_btn("disc-ears", "In ears", ears, "ears", b, cx))),
            )
            .child(
                div().flex().flex_col().gap(px(10.)).child(url_label(format!("Volume \u{b7} {}%", vol.round() as i32))).child(div().max_w(px(420.)).h(px(28.)).flex().items_center().child(crate::ui::slider("disc-volume", vol, 0.0, 200.0, 1.0, move |v, _, app| {
                    entity.update(app, |this, cx| {
                        this.totems.volume = Some(v);
                        this.commit_volume(c.clone(), cx);
                        cx.notify();
                    });
                }))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(url_label("YouTube URL"))
                    .child(div().flex().gap(px(10.)).child(div().flex_1().min_w_0().flex().flex_col().child(shell.totems.youtube.clone())).child(button("disc-youtube", if busy { "Working\u{2026}" } else { "Replace" }, Btn::Primary, busy).debug_selector(|| "disc-youtube".into()).min_w(px(108.)).on_click(cx.listener(|this, _, _, cx| this.disc_from_youtube(cx))))),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .child(button(SharedString::from(format!("disc-file-{i}")), "Import MP3", Btn::Ghost, busy).debug_selector(move || format!("disc-file-{i}")).when(!busy, |d| {
                        d.on_click(cx.listener(move |this, _, _, cx| {
                            let disc = e.clone();
                            this.pick_one("Use as song", move |s, f, cx| s.disc_file(disc, f, cx), cx);
                        }))
                    }))
                    .child(button("disc-preview", "Preview", Btn::Ghost, busy || (!custom && !ears)).when(!busy && (custom || ears), |d| d.on_click(cx.listener(move |this, _, _, cx| this.disc_preview(f.clone(), cx)))))
                    .child(button(SharedString::from(format!("disc-reset-{i}")), "Restore vanilla", Btn::Ghost, busy || !custom).when(!busy && custom, |d| d.on_click(cx.listener(move |this, _, _, cx| this.disc_reset(id.clone(), cx)))))
                    .child(button("discs-reset-all", "Restore all", Btn::Danger, busy || !any_custom).debug_selector(|| "discs-reset-all".into()).when(!busy && any_custom, |d| d.on_click(cx.listener(|this, _, _, cx| this.discs_reset_all(cx))))),
            );
        studio = studio.child(editor);
    }
    card.child(studio)
}

pub fn render(shell: &mut Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    shell.ensure_totems(cx);
    div()
        .id("totems-page")
        .debug_selector(|| "totems-page".into())
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(18.))
        .pr(px(4.))
        .pb(px(8.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(div().font_family(DISPLAY).text_size(rem(1.35)).text_color(text()).child("Totem/discs"))
                .child(div().max_w(px(400.)).text_size(rem(0.88)).line_height(rem(1.27)).text_color(text_mute()).child("Replace the totem of undying and music disc songs in-game. Press F3+T if Minecraft is already open.")),
        )
        .child(totem_card(shell, cx))
        .child(video_card(shell, cx))
        .child(discs_card(shell, cx))
}
