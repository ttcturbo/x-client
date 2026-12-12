//! The Skins page (src/components/SkinsView.tsx): a 3D stage on the left that plays skinview3d's
//! poses (drawn by `skin3d` every frame), what you are wearing under it, and on the right the
//! Skins / Capes panel with Favorites, Recent, Saved and Browse tabs of cards. Cards preview on
//! click and Wear with their button; the star saves a favourite.

use crate::input::{InputEvent, TextInput};
use crate::shell::Shell;
use crate::skin3d::{self, Pose, View};
use crate::theme::*;
use crate::ui::{BODY, Btn, DISPLAY, button, rem};
use gpui::{AnyElement, Context, Entity, FontWeight, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit, PathPromptOptions, RenderImage, ScrollWheelEvent, SharedString, canvas, div, img, prelude::*, rgba};
use serde_json::{Value, json};
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;
use xclient_core::{auth, cosmetics, http, js, skindex, skins};

#[derive(Clone, Debug, Default)]
pub struct Lib {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub source: String,
    pub file_path: String,
    pub favorite: bool,
    pub variant: String,
}

/// The four lists under each panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tab {
    Favorites,
    Recent,
    #[default]
    Saved,
    Browse,
}

impl Tab {
    const ALL: [(Tab, &'static str, &'static str); 4] = [(Tab::Favorites, "favorites", "Favorites"), (Tab::Recent, "recent", "Recent"), (Tab::Saved, "saved", "Saved"), (Tab::Browse, "browse", "Browse")];

    fn key(self) -> &'static str {
        Tab::ALL.iter().find(|t| t.0 == self).map(|t| t.1).unwrap_or("saved")
    }

    fn from_key(k: &str) -> Tab {
        Tab::ALL.iter().find(|t| t.1 == k).map(|t| t.0).unwrap_or_default()
    }
}

/// A skin being tried on the stage (not worn yet).
#[derive(Clone, Debug)]
pub struct Preview {
    pub path: PathBuf,
    pub title: String,
    pub source: String,
    pub lib_id: Option<String>,
}

pub struct SkinsState {
    pub loaded: bool,
    pub skins: Vec<Lib>,
    pub capes: Vec<Lib>,
    /// The account's Mojang profile (get_skin_profile), once fetched.
    pub profile: Option<Value>,
    pub profile_loading: bool,
    pub busy: bool,
    /// The card whose Delete was clicked once: (kind, id).
    pub confirming: Option<(String, String)>,
    /// Card art by texture file path.
    pub previews: HashMap<String, PathBuf>,
    /// Downloaded textures by URL, and the ones still on their way.
    pub remote: HashMap<String, PathBuf>,
    pending: HashSet<String>,
    /// Skins / Capes, each panel's tab, the arm width and the saved-list filter.
    pub cape_panel: bool,
    pub skin_tab: Tab,
    pub cape_tab: Tab,
    pub slim: bool,
    pub find: Option<Entity<TextInput>>,
    pub filter: Option<Entity<TextInput>>,
    /// Browse: the search box, results so far and paging (skins or capes, as `dex_cape` says).
    pub dex_input: Option<Entity<TextInput>>,
    pub dex_items: Vec<Value>,
    pub dex_cape: bool,
    pub dex_page: u32,
    pub dex_more: bool,
    pub dex_busy: bool,
    pub dex_note: String,
    pub find_busy: bool,
    /// What the stage tries on: a skin and a cape (`Some(None)` previews no cape).
    pub preview: Option<Preview>,
    pub cape_preview: Option<Option<PathBuf>>,
    /// The stage: pose, spin, elytra, the user's turn / tilt / zoom and the frame on show.
    pub pose: Pose,
    pub spin: bool,
    pub elytra: bool,
    pub turn: f32,
    pub tilt: f32,
    pub zoom: f32,
    drag: Option<(f32, f32)>,
    /// Where the drag and scroll want turn / tilt / zoom; the shown values ease after them, and a
    /// let-go drag keeps turning a little (fling, radians a second).
    turn_to: f32,
    tilt_to: f32,
    zoom_to: f32,
    fling: f32,
    last_move: Option<Instant>,
    spun: f32,
    last_tick: Option<Instant>,
    t0: Option<Instant>,
    anim_on: bool,
    pub frame: Option<Arc<RenderImage>>,
    /// Frames replaced since the last paint, freed from the GPU atlas there.
    pub old_frames: Vec<Arc<RenderImage>>,
    /// Stage size (logical px) and scale factor, and the card area's width, from the last paint.
    stage: Rc<Cell<(f32, f32, f32)>>,
    body_w: Rc<Cell<f32>>,
}

impl Default for SkinsState {
    fn default() -> Self {
        Self {
            loaded: false,
            skins: vec![],
            capes: vec![],
            profile: None,
            profile_loading: false,
            busy: false,
            confirming: None,
            previews: HashMap::new(),
            remote: HashMap::new(),
            pending: HashSet::new(),
            cape_panel: false,
            skin_tab: Tab::Saved,
            cape_tab: Tab::Saved,
            slim: false,
            find: None,
            filter: None,
            dex_input: None,
            dex_items: vec![],
            dex_cape: false,
            dex_page: 1,
            dex_more: false,
            dex_busy: false,
            dex_note: String::new(),
            find_busy: false,
            preview: None,
            cape_preview: None,
            pose: Pose::Walk,
            spin: false,
            elytra: false,
            turn: 0.0,
            tilt: 0.0,
            zoom: 1.0,
            drag: None,
            turn_to: 0.0,
            tilt_to: 0.0,
            zoom_to: 1.0,
            fling: 0.0,
            last_move: None,
            spun: 0.0,
            last_tick: None,
            t0: None,
            anim_on: false,
            frame: None,
            old_frames: vec![],
            stage: Rc::new(Cell::new((0.0, 0.0, 1.0))),
            body_w: Rc::new(Cell::new(0.0)),
        }
    }
}

pub fn paths() -> cosmetics::Paths {
    cosmetics::Paths { app_data: crate::data::app_data().to_string_lossy().into_owned(), electron_dir: crate::game::electron_dir() }
}

fn lib_of(v: &Value) -> Lib {
    Lib {
        id: js::or_empty(v.get("id")),
        kind: js::or_empty(v.get("kind")),
        title: js::or_empty(v.get("title")),
        source: js::or_empty(v.get("source")),
        file_path: js::or_empty(v.get("filePath")),
        favorite: v.get("favorite") == Some(&Value::Bool(true)),
        variant: js::or_empty(v.get("variant")),
    }
}

/// SkinsView.tsx sourceLabel.
fn source_label(source: &str) -> String {
    match source {
        "upload" | "local" => "Uploaded".into(),
        "account" => "Minecraft account".into(),
        "player" => "Player skin".into(),
        "skindex" | "minecraftskins" => "minecraftskins.com".into(),
        "gallery" => "X Client gallery".into(),
        "builtin" => "Built in".into(),
        "url" => "From a link".into(),
        "" => "Saved".into(),
        s => {
            let mut c = s.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

// ---- previews --------------------------------------------------------------------------

type Rgba = image::RgbaImage;

fn blit(out: &mut Rgba, src: &Rgba, f: u32, (sx, sy, w, h): (u32, u32, u32, u32), (dx, dy): (u32, u32), flip: bool, overlay: bool) {
    for y in 0..h {
        for x in 0..w {
            // one logical pixel = f source pixels; sample its top-left
            let px_src = (sx + if flip { w - 1 - x } else { x }) * f;
            let py_src = (sy + y) * f;
            if px_src >= src.width() || py_src >= src.height() {
                continue;
            }
            let p = *src.get_pixel(px_src, py_src);
            if overlay && p[3] == 0 {
                continue;
            }
            let mut p = p;
            if !overlay {
                p[3] = 255;
            }
            if dx + x < out.width() && dy + y < out.height() {
                out.put_pixel(dx + x, dy + y, p);
            }
        }
    }
}

/// A 16 x 32 front view of a skin PNG (arms, legs, body, head and the outer layers), x8.
pub fn skin_front(src: &Path) -> Option<Rgba> {
    let img = image::open(src).ok()?.to_rgba8();
    if img.width() < 64 || img.width() % 64 != 0 {
        return None;
    }
    let f = img.width() / 64;
    let legacy = img.height() == 32 * f;
    let mut out = Rgba::new(16, 32);
    blit(&mut out, &img, f, (4, 20, 4, 12), (4, 20), false, false); // right leg
    blit(&mut out, &img, f, (44, 20, 4, 12), (0, 8), false, false); // right arm
    blit(&mut out, &img, f, (20, 20, 8, 12), (4, 8), false, false); // body
    if legacy {
        blit(&mut out, &img, f, (4, 20, 4, 12), (8, 20), true, false);
        blit(&mut out, &img, f, (44, 20, 4, 12), (12, 8), true, false);
    } else {
        blit(&mut out, &img, f, (20, 52, 4, 12), (8, 20), false, false); // left leg
        blit(&mut out, &img, f, (36, 52, 4, 12), (12, 8), false, false); // left arm
        blit(&mut out, &img, f, (4, 36, 4, 12), (4, 20), false, true); // pants
        blit(&mut out, &img, f, (4, 52, 4, 12), (8, 20), false, true);
        blit(&mut out, &img, f, (20, 36, 8, 12), (4, 8), false, true); // jacket
        blit(&mut out, &img, f, (44, 36, 4, 12), (0, 8), false, true); // sleeves
        blit(&mut out, &img, f, (52, 52, 4, 12), (12, 8), false, true);
    }
    blit(&mut out, &img, f, (8, 8, 8, 8), (4, 0), false, false); // head
    blit(&mut out, &img, f, (40, 8, 8, 8), (4, 0), false, true); // hat
    Some(image::imageops::resize(&out, 128, 256, image::imageops::FilterType::Nearest))
}

/// The outside (back) panel of a cape texture, 10 x 16, x10.
pub fn cape_back(src: &Path) -> Option<Rgba> {
    let img = image::open(src).ok()?.to_rgba8();
    let f = if img.width() >= 64 && img.width() % 64 == 0 {
        img.width() / 64
    } else if img.width() % 22 == 0 && img.width() >= 22 {
        img.width() / 22
    } else {
        return None;
    };
    let mut out = Rgba::new(10, 16);
    blit(&mut out, &img, f, (1, 1, 10, 16), (0, 0), false, false);
    Some(image::imageops::resize(&out, 100, 160, image::imageops::FilterType::Nearest))
}

pub(crate) fn preview_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("xclient-rs").join("skin-previews")
}

/// The preview of `src` in `dir`, made once per file name.
pub fn ensure_preview(src: &Path, dir: &Path, cape: bool) -> Option<PathBuf> {
    let stem = src.file_stem()?.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' { c } else { '_' }).collect::<String>();
    let dest = dir.join(format!("{}-{stem}.png", if cape { "cape" } else { "skin" }));
    if dest.exists() {
        return Some(dest);
    }
    let img = if cape { cape_back(src)? } else { skin_front(src)? };
    std::fs::create_dir_all(dir).ok()?;
    let tmp = dir.join(format!("{stem}.part"));
    img.save_with_format(&tmp, image::ImageFormat::Png).ok()?;
    std::fs::rename(&tmp, &dest).ok()?;
    Some(dest)
}

/// A short stable hash for cache file names.
pub(crate) fn fnv(s: &str) -> u64 {
    s.bytes().fold(1469598103934665603, |h, b| (h ^ b as u64).wrapping_mul(1099511628211))
}

// ---- the stage -------------------------------------------------------------------------

/// One frame to draw off the UI thread.
struct FrameJob {
    skin: PathBuf,
    cape: Option<PathBuf>,
    slim: bool,
    elytra: bool,
    rig: skin3d::Rig,
    view: View,
    w: u32,
    h: u32,
    sf: f32,
    accent: [u8; 3],
}

type Bg = ((u32, u32, [u8; 3]), Arc<Vec<[u8; 3]>>);
static STAGE_BG: std::sync::Mutex<Option<Bg>> = std::sync::Mutex::new(None);

/// `.skins-preview-stage-3d`: the void, a white glow up top, the accent glow on the floor and the
/// perspective grid (`::after`), at `w` x `h` device pixels (`sf` per CSS px).
fn stage_bg(w: u32, h: u32, sf: f32, accent: [u8; 3]) -> Arc<Vec<[u8; 3]>> {
    let key = (w, h, accent);
    if let Some((k, bg)) = STAGE_BG.lock().ok().and_then(|g| g.clone())
        && k == key
    {
        return bg;
    }
    let (wf, hf) = (w as f32, h as f32);
    let acc = [accent[0] as f32, accent[1] as f32, accent[2] as f32];
    let band = 0.26 * hf / sf;
    let mut out = Vec::with_capacity((w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let mut c = [8.0f32, 8.0, 10.0];
            let mix = |c: &mut [f32; 3], to: [f32; 3], a: f32| {
                if a > 0.0 {
                    for i in 0..3 {
                        c[i] += (to[i] - c[i]) * a;
                    }
                }
            };
            // radial-gradient(ellipse at 50% 15%, rgba(255,255,255,.05), transparent 55%)
            let d = (((fx - wf * 0.5) / (wf * 0.707)).powi(2) + ((fy - hf * 0.15) / (hf * 1.2)).powi(2)).sqrt();
            mix(&mut c, [255.0; 3], 0.05 * (1.0 - d / 0.55).max(0.0));
            // radial-gradient(70% 45% at 50% 100%, accent 26%, transparent 70%)
            let d = (((fx - wf * 0.5) / (wf * 0.7)).powi(2) + ((fy - hf) / (hf * 0.45)).powi(2)).sqrt();
            mix(&mut c, acc, 0.26 * (1.0 - d / 0.7).max(0.0));
            // The floor grid: 40px cells on a plane tipped back 60deg (perspective 300px) from the bottom edge.
            let yup = (hf - fy) / sf;
            if yup < 170.0 {
                let plane_y = 300.0 * yup / (150.0 - 0.866 * yup);
                if plane_y <= band {
                    let s = 300.0 / (300.0 + 0.866 * plane_y);
                    let plane_x = (fx / sf - wf / sf * 0.5) / s + 0.7 * wf / sf;
                    let ey = band - plane_y;
                    let foot = (1.0 / (s * sf)).max(1.0);
                    let on = plane_x.rem_euclid(40.0) < foot || ey.rem_euclid(40.0) < foot;
                    if on {
                        let mask = (1.0 - (plane_y / band) / 0.9).clamp(0.0, 1.0);
                        mix(&mut c, acc, 0.28 * 0.24 * mask * (s * sf).min(1.0));
                    }
                }
            }
            out.push([c[0].round() as u8, c[1].round() as u8, c[2].round() as u8]);
        }
    }
    let bg = Arc::new(out);
    if let Ok(mut g) = STAGE_BG.lock() {
        *g = Some((key, bg.clone()));
    }
    bg
}

impl FrameJob {
    fn run(self) -> Option<RenderImage> {
        let skin = skin3d::texture(&self.skin)?;
        let cape = self.cape.as_ref().and_then(|p| skin3d::texture(p)).map(|i| skin3d::cape_frame(&i));
        let fg = skin3d::render_posed(&skin, cape.as_ref(),self.slim, self.elytra, &self.rig, self.view, self.w, self.h);
        let bg = stage_bg(self.w, self.h, self.sf, self.accent);
        // Over the stage, in the BGRA order GPUI uploads.
        let mut out = image::RgbaImage::new(self.w, self.h);
        for (i, (p, b)) in fg.pixels().zip(bg.iter()).enumerate() {
            let a = p[3] as f32 / 255.0;
            let m = |f: u8, b: u8| (f as f32 * a + b as f32 * (1.0 - a)).round() as u8;
            out.put_pixel(i as u32 % self.w, i as u32 / self.w, image::Rgba([m(p[2], b[2]), m(p[1], b[1]), m(p[0], b[0]), 255]));
        }
        Some(RenderImage::new(vec![image::Frame::new(out)]))
    }
}

fn rgb_of(c: gpui::Rgba) -> [u8; 3] {
    [(c.r * 255.0).round() as u8, (c.g * 255.0).round() as u8, (c.b * 255.0).round() as u8]
}

// ---- actions ---------------------------------------------------------------------------

fn app() -> String {
    crate::data::app_data().to_string_lossy().into_owned()
}

impl Shell {
    /// Load the library (and, when signed in, the Mojang profile) the first time the page shows.
    pub(crate) fn ensure_skins(&mut self, cx: &mut Context<Self>) {
        if self.skins.loaded {
            return;
        }
        self.skins.loaded = true;
        let st = &mut self.skins;
        st.cape_panel = crate::ui_prefs::get_str("skinsPanel") == "cape";
        st.skin_tab = Tab::from_key(&crate::ui_prefs::get_str("skinsTab.skin"));
        st.cape_tab = Tab::from_key(&crate::ui_prefs::get_str("skinsTab.cape"));
        st.pose = Pose::from_key(&crate::ui_prefs::get_str("skinsPose"));
        st.spin = crate::ui_prefs::get_bool("skinsSpin");
        let dex = cx.new(|cx| TextInput::new("Search minecraftskins.com", cx));
        cx.subscribe(&dex, |this: &mut Shell, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Submit) {
                this.dex_search(1, cx);
            }
        })
        .detach();
        let find = cx.new(|cx| TextInput::new("Player name or skin link", cx));
        cx.subscribe(&find, |this: &mut Shell, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Submit) {
                this.find_skin(cx);
            }
        })
        .detach();
        let filter = cx.new(|cx| TextInput::new("Filter by name", cx));
        cx.subscribe(&filter, |_: &mut Shell, _, _: &InputEvent, cx| cx.notify()).detach();
        self.skins.dex_input = Some(dex);
        self.skins.find = Some(find);
        self.skins.filter = Some(filter);
        self.reload_library(cx);
        if self.data.account.is_some() && !cfg!(test) {
            self.reload_profile(true, cx);
        }
    }

    // -- what the stage shows --

    fn equipped_skin(&self) -> Option<&Lib> {
        let id = crate::ui_prefs::get_str("equippedSkin");
        self.skins.skins.iter().find(|s| !id.is_empty() && s.id == id)
    }

    fn equipped_cape(&self) -> Option<&Lib> {
        let id = crate::ui_prefs::get_str("equippedCape");
        self.skins.capes.iter().find(|s| !id.is_empty() && s.id == id)
    }

    pub(crate) fn account_skin_url(&self) -> Option<String> {
        let p = self.skins.profile.as_ref()?;
        let u = js::or_empty(p.get("activeSkin").and_then(|s| s.get("url")));
        (!u.is_empty()).then_some(u)
    }

    /// The Mojang capes: (id, alias, url, active).
    pub(crate) fn account_capes(&self) -> Vec<(String, String, String, bool)> {
        let Some(p) = self.skins.profile.as_ref() else { return vec![] };
        p.get("capes")
            .and_then(Value::as_array)
            .map(|a| a.iter().map(|c| (js::or_empty(c.get("id")), js::or_empty(c.get("alias")), js::or_empty(c.get("url")), c.get("state") == Some(&json!("ACTIVE")))).collect())
            .unwrap_or_default()
    }

    /// The skin you wear: the library one you put on here, else the account's.
    fn worn_skin(&self) -> Option<PathBuf> {
        if let Some(l) = self.equipped_skin() {
            return Some(PathBuf::from(&l.file_path));
        }
        self.account_skin_url().and_then(|u| self.skins.remote.get(&u).cloned())
    }

    pub(crate) fn worn_cape(&self) -> Option<PathBuf> {
        if let Some(l) = self.equipped_cape() {
            return Some(PathBuf::from(&l.file_path));
        }
        let url = self.account_capes().into_iter().find(|c| c.3).map(|c| c.2)?;
        self.skins.remote.get(&url).cloned()
    }

    fn shown_skin(&self) -> Option<PathBuf> {
        self.skins.preview.as_ref().map(|p| p.path.clone()).or_else(|| self.worn_skin())
    }

    fn shown_cape(&self) -> Option<PathBuf> {
        match &self.skins.cape_preview {
            Some(c) => c.clone(),
            None => self.worn_cape(),
        }
    }

    /// Fetch a texture once (account skin and capes, Browse results) and make its card art.
    pub(crate) fn fetch_remote(&mut self, url: &str, cape: bool, cx: &mut Context<Self>) {
        if url.is_empty() || self.skins.remote.contains_key(url) || self.skins.pending.contains(url) || cfg!(test) {
            return;
        }
        self.skins.pending.insert(url.to_string());
        let url = url.to_string();
        cx.spawn(async move |this, cx| {
            let u2 = url.clone();
            let task = http::runtime().spawn(async move {
                let (code, bytes) = http::get_bytes_following(&u2, &[("User-Agent".into(), "X-Client (native launcher)".into())]).await?;
                if code != 200 {
                    return Err(format!("texture {code}"));
                }
                let dir = preview_dir();
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                let dest = dir.join(format!("remote-{:016x}.png", fnv(&u2)));
                std::fs::write(&dest, bytes).map_err(|e| e.to_string())?;
                let art = ensure_preview(&dest, &dir, cape);
                Ok::<(PathBuf, Option<PathBuf>), String>((dest, art))
            });
            let r = task.await.unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |this, cx| {
                this.skins.pending.remove(&url);
                if let Ok((file, art)) = r {
                    if let Some(a) = art {
                        this.skins.previews.insert(file.to_string_lossy().into_owned(), a);
                    }
                    this.skins.remote.insert(url, file);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Keep drawing the stage (60 frames a second) while the Skins page is open.
    fn skins_animate(&mut self, cx: &mut Context<Self>) {
        if self.skins.anim_on || cfg!(test) {
            return;
        }
        self.skins.anim_on = true;
        cx.spawn(async move |this, cx| {
            let mut due = Instant::now();
            loop {
                // 60 frames a second on a fixed beat, so the time spent drawing doesn't add up
                due = crate::skin3d::next_frame(due, std::time::Duration::from_micros(16_667));
                crate::skin3d::sleep(cx.background_executor(), due.saturating_duration_since(Instant::now())).await;
                let job = this.update(cx, |this, _| this.frame_job());
                let job = match job {
                    Ok(Some(j)) => j,
                    Ok(None) => continue,
                    Err(_) => break,
                };
                let Some(job) = job else { break };
                let drawn = std::time::Instant::now();
                let frame = cx.background_executor().spawn(async move { job.run() }).await;
                let draw = drawn.elapsed();
                let back = std::time::Instant::now();
                let _ = this.update(cx, |_, _| crate::skin3d::fps_tick("skins", draw, back.elapsed()));
                let _ = this.update(cx, |this, cx| {
                    if let Some(f) = frame {
                        if let Some(old) = this.skins.frame.replace(Arc::new(f)) {
                            this.skins.old_frames.push(old);
                        }
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    /// The next frame, or `Some(None)` to stop (the page closed); `None` when there is nothing to draw yet.
    fn frame_job(&mut self) -> Option<Option<FrameJob>> {
        if self.page != crate::shell::Page::Skins {
            self.skins.anim_on = false;
            self.skins.last_tick = None;
            return Some(None);
        }
        let now = Instant::now();
        let dt = self.skins.last_tick.map(|t| (now - t).as_secs_f32()).unwrap_or(0.0).min(0.2);
        self.skins.last_tick = Some(now);
        let st = &mut self.skins;
        if st.spin && st.drag.is_none() {
            st.spun += 0.1257 * dt;
        }
        // a let-go drag keeps turning and slows down
        if st.drag.is_none() && st.fling != 0.0 {
            st.turn_to += st.fling * dt;
            st.fling *= (-dt * 3.5).exp();
            if st.fling.abs() < 0.05 {
                st.fling = 0.0;
            }
        }
        // the shown turn, tilt and zoom glide after the pointer instead of jumping per event
        let k = (dt * 14.0).min(1.0);
        st.turn += (st.turn_to - st.turn) * k;
        st.tilt += (st.tilt_to - st.tilt) * k;
        st.zoom += (st.zoom_to - st.zoom) * k;
        // supersample only while nothing is being moved, so dragging stays smooth
        let busy = st.drag.is_some() || st.fling != 0.0 || (st.turn_to - st.turn).abs() > 0.002 || (st.zoom_to - st.zoom).abs() > 0.002 || (st.tilt_to - st.tilt).abs() > 0.002;
        let ss = if cfg!(debug_assertions) || busy || self.game_running { 1 } else { 2 };
        let t = self.skins.t0.get_or_insert(now).elapsed().as_secs_f32();
        let (sw, sh, sf) = self.skins.stage.get();
        let skin = self.shown_skin()?;
        if sw < 40.0 || sh < 40.0 {
            return None;
        }
        let cape = self.shown_cape();
        let elytra = self.skins.elytra && cape.is_some();
        // With a cape on, skinview3d turns the player round (a little angled) so the back shows.
        let base = if cape.is_some() { if elytra { std::f32::consts::PI } else { std::f32::consts::PI - 0.45 } } else { 0.0 };
        let (w, h) = ((sw * sf).round() as u32, (sh * sf).round() as u32);
        let scale = (h as f32 * 0.66 / 32.0).min(w as f32 * 0.9 / 22.0) * self.skins.zoom;
        Some(Some(FrameJob {
            skin,
            cape,
            slim: self.skins.slim,
            elytra,
            rig: self.skins.pose.rig(t),
            view: View { yaw: base + self.skins.turn + self.skins.spun, pitch: 0.12 + self.skins.tilt, scale, ss },
            w,
            h,
            sf,
            accent: rgb_of(accent()),
        }))
    }

    fn choose_pose(&mut self, p: Pose, cx: &mut Context<Self>) {
        self.skins.pose = p;
        self.skins.t0 = None;
        crate::ui_prefs::set_str("skinsPose", p.key());
        cx.notify();
    }

    fn choose_panel(&mut self, cape: bool, cx: &mut Context<Self>) {
        self.skins.cape_panel = cape;
        crate::ui_prefs::set_str("skinsPanel", if cape { "cape" } else { "skin" });
        cx.notify();
    }

    fn choose_tab(&mut self, cape: bool, tab: Tab, cx: &mut Context<Self>) {
        if cape {
            self.skins.cape_tab = tab;
        } else {
            self.skins.skin_tab = tab;
        }
        crate::ui_prefs::set_str(if cape { "skinsTab.cape" } else { "skinsTab.skin" }, tab.key());
        if tab == Tab::Browse && (self.skins.dex_cape != cape || self.skins.dex_items.is_empty()) {
            self.skins.dex_cape = cape;
            self.skins.dex_items.clear();
            if let Some(i) = &self.skins.dex_input {
                i.update(cx, |i, _| i.set_placeholder(if cape { "Search X Client capes" } else { "Search minecraftskins.com" }));
            }
            self.dex_search(1, cx);
        }
        cx.notify();
    }

    /// Try a library skin on the stage.
    fn preview_lib(&mut self, lib: &Lib, cx: &mut Context<Self>) {
        if lib.kind == "cape" {
            self.skins.cape_preview = Some(Some(PathBuf::from(&lib.file_path)));
        } else {
            self.skins.slim = lib.variant.eq_ignore_ascii_case("slim");
            self.skins.preview = Some(Preview { path: PathBuf::from(&lib.file_path), title: lib.title.clone(), source: lib.source.clone(), lib_id: Some(lib.id.clone()) });
        }
        cx.notify();
    }

    /// Try a downloaded texture (a Browse result or a found player) on the stage.
    fn preview_remote(&mut self, url: String, title: String, source: String, cape: bool, cx: &mut Context<Self>) {
        if let Some(path) = self.skins.remote.get(&url).cloned() {
            if cape {
                self.skins.cape_preview = Some(Some(path));
            } else {
                self.skins.preview = Some(Preview { path, title, source, lib_id: None });
            }
            cx.notify();
            return;
        }
        self.fetch_remote(&url, cape, cx);
        // Try again once it has arrived.
        cx.spawn(async move |this, cx| {
            for _ in 0..60 {
                cx.background_executor().timer(std::time::Duration::from_millis(250)).await;
                let done = this.update(cx, |this, cx| {
                    if this.skins.remote.contains_key(&url) {
                        this.preview_remote(url.clone(), title.clone(), source.clone(), cape, cx);
                        true
                    } else {
                        !this.skins.pending.contains(&url)
                    }
                });
                if done.unwrap_or(true) {
                    break;
                }
            }
        })
        .detach();
    }

    fn back_to_my_look(&mut self, cx: &mut Context<Self>) {
        self.skins.preview = None;
        self.skins.cape_preview = None;
        if let Some(v) = self.skins.profile.as_ref().map(|p| js::or_empty(p.get("activeSkin").and_then(|s| s.get("variant")))) {
            self.skins.slim = v.eq_ignore_ascii_case("slim");
        }
        cx.notify();
    }

    /// Find: a player's skin by name, or a skin PNG link, shown on the stage.
    fn find_skin(&mut self, cx: &mut Context<Self>) {
        let q = self.skins.find.as_ref().map(|i| i.read(cx).text().trim().to_string()).unwrap_or_default();
        if q.is_empty() || self.skins.find_busy {
            return;
        }
        if q.starts_with("http://") || q.starts_with("https://") {
            self.preview_remote(q.clone(), "Skin from a link".into(), "url".into(), false, cx);
            return;
        }
        self.skins.find_busy = true;
        cx.notify();
        if cfg!(test) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let task = http::runtime().spawn(async move { skins::fetch_skin_by_username(&app(), &paths(), &json!({ "name": q, "apply": false })).await });
            let r = task.await.unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |this, cx| {
                this.skins.find_busy = false;
                match r {
                    Ok(v) if v["ok"] == Value::Bool(true) => {
                        let (name, url) = (js::or_empty(v.get("playerName")), js::or_empty(v.get("skinUrl")));
                        this.skins.slim = js::or_empty(v.get("variant")).eq_ignore_ascii_case("slim");
                        this.preview_remote(url, format!("{name}'s skin"), "player".into(), false, cx);
                    }
                    Ok(v) => this.status = js::or_empty(v.get("message")).into(),
                    Err(e) => this.status = e.into(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Search Browse: page 1 replaces the results, later pages add to them.
    pub(crate) fn dex_search(&mut self, page: u32, cx: &mut Context<Self>) {
        if self.skins.dex_busy {
            return;
        }
        let query = self.skins.dex_input.as_ref().map(|i| i.read(cx).text().trim().to_string()).unwrap_or_default();
        let kind = if self.skins.dex_cape { "cape" } else { "skin" };
        self.skins.dex_busy = true;
        self.skins.dex_note.clear();
        cx.notify();
        if cfg!(test) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let r = cx
                .background_executor()
                .spawn(async move { skindex::search_skindex(&json!({ "query": query, "page": page, "kind": kind }), &|u| skindex::fetch_text(u)) })
                .await;
            let _ = this.update(cx, |this, cx| this.finish_dex(r, page, cx));
        })
        .detach();
    }

    pub(crate) fn finish_dex(&mut self, r: Result<Value, String>, page: u32, cx: &mut Context<Self>) {
        self.skins.dex_busy = false;
        match r {
            Err(e) => self.skins.dex_note = e,
            Ok(v) => {
                let items: Vec<Value> = v.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
                self.skins.dex_note.clear();
                self.skins.dex_more = v.get("hasMore") == Some(&Value::Bool(true));
                self.skins.dex_page = page;
                if page <= 1 {
                    self.skins.dex_items.clear();
                }
                let new: Vec<Value> = items.into_iter().filter(|i| !self.skins.dex_items.iter().any(|o| o.get("id") == i.get("id"))).collect();
                self.skins.dex_items.extend(new.iter().cloned());
                for it in new {
                    let cape = js::or_empty(it.get("kind")) == "cape";
                    let url = js::or_empty(it.get("iconUrl"));
                    let url = if url.is_empty() { js::or_empty(it.get("textureUrl")) } else { url };
                    self.fetch_remote(&url, cape, cx);
                }
            }
        }
        cx.notify();
    }

    /// Star on a Browse card: save it into your library as a favourite.
    fn dex_save(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(it) = self.skins.dex_items.get(i).cloned() else { return };
        let kind = if js::or_empty(it.get("kind")) == "cape" { "cape" } else { "skin" };
        let url = it.get("textureUrl").cloned().filter(|u| !js::or_empty(Some(u)).is_empty()).or_else(|| it.get("iconUrl").cloned());
        let opts = json!({ "url": url, "kind": kind, "title": it.get("title"), "source": "skindex", "favorite": true });
        self.status = "Saving\u{2026}".into();
        cx.notify();
        if cfg!(test) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let task = http::runtime().spawn(async move { cosmetics::import_from_url(&paths(), &opts).await.unwrap_or_else(|e| json!({ "ok": false, "message": e })) });
            let r = task.await.unwrap_or_else(|e| json!({ "ok": false, "message": e.to_string() }));
            let _ = this.update(cx, |this, cx| {
                if let Some(id) = r.get("entry").and_then(|e| e.get("id")).and_then(Value::as_str) {
                    let _ = cosmetics::update_cosmetic(&paths(), &json!({ "id": id, "kind": kind, "favorite": true }));
                }
                let m = js::or_empty(r.get("message"));
                this.status = if m.is_empty() { (if js::truthy(r.get("ok")) { "Saved to favorites" } else { "Could not save that" }).into() } else { m.into() };
                this.reload_library(cx);
            });
        })
        .detach();
    }

    fn reload_library(&mut self, cx: &mut Context<Self>) {
        if let Ok(v) = cosmetics::list_cosmetics(&paths()) {
            let of = |k: &str| -> Vec<Lib> { v.get(k).and_then(Value::as_array).map(|a| a.iter().map(lib_of).collect()).unwrap_or_default() };
            self.skins.skins = of("skins");
            self.skins.capes = of("capes");
        }
        let jobs: Vec<(String, bool)> = self.skins.skins.iter().map(|s| (s.file_path.clone(), false)).chain(self.skins.capes.iter().map(|c| (c.file_path.clone(), true))).filter(|(p, _)| !self.skins.previews.contains_key(p)).collect();
        for (file, cape) in jobs {
            if cfg!(test) {
                if let Some(p) = ensure_preview(Path::new(&file), &preview_dir(), cape) {
                    self.skins.previews.insert(file, p);
                }
                continue;
            }
            cx.spawn(async move |this, cx| {
                let f2 = file.clone();
                let made = cx.background_executor().spawn(async move { ensure_preview(Path::new(&f2), &preview_dir(), cape) }).await;
                if let Some(p) = made {
                    let _ = this.update(cx, |this, cx| {
                        this.skins.previews.insert(file, p);
                        cx.notify();
                    });
                }
            })
            .detach();
        }
        cx.notify();
    }

    pub(crate) fn reload_profile(&mut self, allow_cached: bool, cx: &mut Context<Self>) {
        self.skins.profile_loading = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let a = app();
            let task = http::runtime().spawn(async move { skins::get_skin_profile(&a, allow_cached).await });
            let r = task.await.unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |this, cx| {
                this.skins.profile_loading = false;
                match r {
                    Ok(v) if js::truthy(v.get("ok")) => this.set_profile(v, cx),
                    Ok(v) => {
                        let m = js::or_empty(v.get("message"));
                        if !m.is_empty() {
                            this.status = m.into();
                        }
                    }
                    Err(e) => this.status = e.into(),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// A fresh Mojang profile: fetch its skin and capes for the stage and the cards.
    fn set_profile(&mut self, v: Value, cx: &mut Context<Self>) {
        let first = self.skins.profile.is_none();
        self.skins.profile = Some(v);
        if first && self.skins.preview.is_none() {
            let variant = self.skins.profile.as_ref().map(|p| js::or_empty(p.get("activeSkin").and_then(|s| s.get("variant")))).unwrap_or_default();
            self.skins.slim = variant.eq_ignore_ascii_case("slim");
        }
        if let Some(u) = self.account_skin_url() {
            self.fetch_remote(&u, false, cx);
        }
        for (_, _, url, _) in self.account_capes() {
            self.fetch_remote(&url, true, cx);
        }
    }

    /// Run an account change (wear, equip, hide, reset) off the UI thread and show its message.
    fn skin_task<F, Fut>(&mut self, then_kind: Option<(&'static str, String)>, make: F, cx: &mut Context<Self>)
    where
        F: FnOnce(String) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Value> + 'static,
    {
        if self.skins.busy {
            return;
        }
        self.skins.busy = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let a = app();
            let task = http::runtime().spawn(crate::game::off_thread(move || make(a), |e| json!({ "ok": false, "message": e })));
            let r = task.await.unwrap_or_else(|e| json!({ "ok": false, "message": e.to_string() }));
            let _ = this.update(cx, |this, cx| {
                this.finish_skin_task(r, then_kind, cx);
            });
        })
        .detach();
    }

    pub(crate) fn finish_skin_task(&mut self, r: Value, then_kind: Option<(&'static str, String)>, cx: &mut Context<Self>) {
        self.skins.busy = false;
        let ok = js::truthy(r.get("ok"));
        let m = js::or_empty(r.get("message"));
        self.status = if m.is_empty() { (if ok { "Done" } else { "That didn't work" }).into() } else { m.into() };
        crate::applog::info(&format!("skins: {}", self.status));
        if ok {
            if r.get("name").is_some() && r.get("skins").is_some() {
                self.set_profile(r.clone(), cx);
            }
            if let Some((kind, id)) = then_kind {
                crate::ui_prefs::set_str(if kind == "skin" { "equippedSkin" } else { "equippedCape" }, &id);
                if !id.is_empty() {
                    push_recent(kind, &id);
                }
                if kind == "skin" {
                    self.skins.preview = None;
                } else {
                    self.skins.cape_preview = None;
                }
            }
        }
        cx.notify();
    }

    fn wear_skin(&mut self, lib: Lib, cx: &mut Context<Self>) {
        let variant = if self.skins.slim { "slim" } else { "classic" };
        let (id, title) = (lib.id.clone(), lib.title.clone());
        self.skin_task(
            Some(("skin", id)),
            move |a| async move {
                let mut r = skins::upload_skin(&a, &json!({ "filePath": lib.file_path, "variant": variant })).await.unwrap_or_else(|e| json!({ "ok": false, "message": e }));
                if js::truthy(r.get("ok")) {
                    r["message"] = json!(format!("Now wearing {title}"));
                }
                r
            },
            cx,
        );
    }

    /// Wear what the stage previews: library skins as they are, others saved to the library first.
    fn wear_preview(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.skins.preview.clone() else { return };
        if let Some(lib) = p.lib_id.as_ref().and_then(|id| self.skins.skins.iter().find(|s| &s.id == id)).cloned() {
            self.wear_skin(lib, cx);
            return;
        }
        let r = cosmetics::import_cosmetic_file(&paths(), &json!({ "filePath": p.path.to_string_lossy(), "kind": "skin", "source": p.source, "title": p.title, "variant": if self.skins.slim { "slim" } else { "classic" } }));
        match r {
            Ok(v) if js::truthy(v.get("ok")) => {
                let lib = v.get("entry").map(lib_of).unwrap_or_default();
                self.reload_library(cx);
                let lib = self.skins.skins.iter().find(|s| s.id == lib.id).cloned().unwrap_or(lib);
                self.wear_skin(lib, cx);
            }
            Ok(v) => self.status = js::or_empty(v.get("message")).into(),
            Err(e) => self.status = e.into(),
        }
        cx.notify();
    }

    fn wear_cape(&mut self, lib: Lib, cx: &mut Context<Self>) {
        let uuid = {
            let info = auth::get_account_info(&app());
            js::or_empty(info.get("profile").and_then(|p| p.get("uuid")))
        };
        let (id, title) = (lib.id.clone(), lib.title.clone());
        self.skin_task(
            Some(("cape", id.clone())),
            move |a| async move {
                let opts = json!({ "uuid": uuid, "filePath": lib.file_path, "capeId": id, "title": title });
                let a2 = a.clone();
                let r = xclient_core::cape_sync::wear_custom_cape(&a, &opts, async || Ok(auth::get_launch_auth(&a2, None).await), || Ok(auth::get_account_info(&a))).await;
                match r {
                    Ok(mut v) => {
                        if js::or_empty(v.get("message")).is_empty() && js::truthy(v.get("ok")) {
                            v["message"] = json!(format!("Wearing cape \u{b7} {title}"));
                        }
                        v
                    }
                    Err(e) => json!({ "ok": false, "message": e }),
                }
            },
            cx,
        );
    }

    fn equip_mojang_cape(&mut self, id: String, cx: &mut Context<Self>) {
        self.skin_task(Some(("cape", String::new())), move |a| async move { skins::activate_cape(&a, Some(&json!(id))).await }, cx);
    }

    fn hide_cape(&mut self, cx: &mut Context<Self>) {
        self.skin_task(Some(("cape", String::new())), |a| async move { skins::hide_cape(&a).await }, cx);
    }

    fn reset_skin(&mut self, cx: &mut Context<Self>) {
        self.skin_task(Some(("skin", String::new())), |a| async move { skins::reset_skin(&a).await }, cx);
    }

    /// Favorite on a skin that is not in the library yet: save it there, starred.
    fn save_favorite(&mut self, file: Option<PathBuf>, title: String, source: String, cx: &mut Context<Self>) {
        let Some(file) = file else { return };
        let r = cosmetics::import_cosmetic_file(&paths(), &json!({ "filePath": file.to_string_lossy(), "kind": "skin", "source": source, "title": title, "variant": if self.skins.slim { "slim" } else { "classic" } }));
        self.status = match r {
            Ok(v) => {
                if let Some(id) = v.get("entry").and_then(|e| e.get("id")).and_then(Value::as_str) {
                    let _ = cosmetics::update_cosmetic(&paths(), &json!({ "id": id, "kind": "skin", "favorite": true }));
                }
                if js::truthy(v.get("ok")) { "Saved to favorites".into() } else { js::or_empty(v.get("message")).into() }
            }
            Err(e) => e.into(),
        };
        self.reload_library(cx);
    }

    fn toggle_favorite(&mut self, lib: &Lib, cx: &mut Context<Self>) {
        let r = cosmetics::update_cosmetic(&paths(), &json!({ "id": lib.id, "kind": lib.kind, "favorite": !lib.favorite }));
        self.status = match r {
            Ok(v) => js::or_empty(v.get("message")).into(),
            Err(e) => e.into(),
        };
        self.reload_library(cx);
    }

    /// Delete asks twice (the card shows "Delete?" first).
    fn remove_cosmetic(&mut self, lib: &Lib, cx: &mut Context<Self>) {
        let key = (lib.kind.clone(), lib.id.clone());
        if self.skins.confirming.as_ref() != Some(&key) {
            self.skins.confirming = Some(key);
            cx.notify();
            return;
        }
        self.skins.confirming = None;
        let r = cosmetics::remove_cosmetic(&paths(), &json!({ "id": lib.id, "kind": lib.kind }));
        self.status = match r {
            Ok(v) => {
                let m = js::or_empty(v.get("message"));
                if m.is_empty() { format!("Removed {}", lib.title).into() } else { m.into() }
            }
            Err(e) => e.into(),
        };
        self.reload_library(cx);
    }

    pub(crate) fn add_cosmetic_files(&mut self, kind: &'static str, files: Vec<PathBuf>, cx: &mut Context<Self>) {
        let mut last = String::new();
        for f in files {
            last = match cosmetics::import_cosmetic_file(&paths(), &json!({ "filePath": f.to_string_lossy(), "kind": kind, "source": "local" })) {
                Ok(v) => js::or_empty(v.get("message")),
                Err(e) => e,
            };
        }
        if !last.is_empty() {
            self.status = last.into();
        }
        self.reload_library(cx);
    }

    fn pick_cosmetic(&mut self, kind: &'static str, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: kind == "cape", prompt: Some("Add".into()) });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(files))) = picked.await {
                let _ = this.update(cx, |this, cx| {
                    let first = files.first().cloned();
                    this.add_cosmetic_files(kind, files, cx);
                    // Upload PNG wears the skin straight away.
                    if kind == "skin"
                        && let Some(f) = first
                    {
                        let name = f.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                        if let Some(lib) = this.skins.skins.iter().rev().find(|s| Path::new(&s.file_path).file_stem().map(|x| x.to_string_lossy().contains(&name)).unwrap_or(false) || s.title == name).cloned() {
                            this.wear_skin(lib, cx);
                        }
                    }
                });
            }
        })
        .detach();
    }
}

/// Remember what was worn last ("kind:id", newest first, 12 kept).
pub(crate) fn push_recent(kind: &str, id: &str) {
    let entry = format!("{kind}:{id}");
    let mut l: Vec<String> = crate::ui_prefs::get_str("recentCosmetics").split('|').filter(|x| !x.is_empty() && *x != entry).map(String::from).collect();
    l.insert(0, entry);
    l.truncate(12);
    crate::ui_prefs::set_str("recentCosmetics", &l.join("|"));
}

fn recent_ids(kind: &str) -> Vec<String> {
    crate::ui_prefs::get_str("recentCosmetics").split('|').filter_map(|e| e.split_once(':')).filter(|(k, _)| *k == kind).map(|(_, id)| id.to_string()).collect()
}

// ---- rendering -------------------------------------------------------------------------

type Act = Rc<dyn Fn(&mut Shell, &mut Context<Shell>)>;

#[derive(Clone, Copy, PartialEq)]
enum CardState {
    None,
    Wearing,
    Previewing,
}

/// SkinsView.tsx ItemCard.
struct Card {
    id: String,
    art: AnyElement,
    title: String,
    sub: String,
    state: CardState,
    /// None: no star.
    favorite: Option<bool>,
    on_preview: Act,
    on_wear: Act,
    on_fav: Option<Act>,
    /// The ✕ in the corner, and whether it is asking "Delete?".
    on_remove: Option<(Act, bool)>,
}

fn amber(a: f32) -> gpui::Rgba {
    gpui::Rgba { r: 251.0 / 255.0, g: 191.0 / 255.0, b: 36.0 / 255.0, a }
}

fn card_el(c: Card, busy: bool, cx: &mut Context<Shell>) -> AnyElement {
    let id = c.id.clone();
    let group: SharedString = format!("sk-{id}").into();
    let (p, w) = (c.on_preview.clone(), c.on_wear.clone());
    let corner = |d: gpui::Stateful<gpui::Div>| d.absolute().top(px(6.)).size(px(26.)).flex().items_center().justify_center().rounded(px(R_XS)).border_1().border_color(rgba(0x00000000)).bg(rgba(0x08080aa6)).text_color(text_mute()).cursor_pointer();
    let mut el = div()
        .id(SharedString::from(id.clone()))
        .debug_selector({
            let s = id.clone();
            move || s.clone()
        })
        .group(group.clone())
        .relative()
        .flex()
        .flex_col()
        .min_w_0()
        .rounded(px(R_MD))
        .border_1()
        .border_color(match c.state {
            CardState::Wearing => accent(),
            CardState::Previewing => amber(0.55),
            CardState::None => line(),
        })
        .bg(bg_elevated())
        .hover(|s| s.bg(bg_hover()))
        .child(
            div()
                .id(SharedString::from(format!("{id}-art")))
                .debug_selector({
                    let s = format!("{id}-art");
                    move || s.clone()
                })
                .h(px(104.))
                .pt(px(8.))
                .pb(px(4.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(c.art)
                .on_click(cx.listener(move |this, _, _, cx| p(this, cx))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .pt(px(6.))
                .px(px(8.))
                .pb(px(8.))
                .min_w_0()
                .child(div().w_full().overflow_hidden().whitespace_nowrap().text_size(rem(0.8)).font_weight(FontWeight::BOLD).text_color(text()).child(c.title))
                .child(div().w_full().overflow_hidden().whitespace_nowrap().text_size(rem(0.68)).text_color(text_mute()).child(c.sub))
                .child(if c.state == CardState::Wearing {
                    div().mt(px(6.)).h(px(28.)).flex().items_center().justify_center().rounded(px(R_XS)).bg(accent_soft()).text_color(accent_bright()).text_size(rem(0.75)).font_weight(FontWeight::BOLD).child("Wearing").into_any_element()
                } else {
                    div()
                        .id(SharedString::from(format!("{id}-wear")))
                        .debug_selector({
                            let s = format!("{id}-wear");
                            move || s.clone()
                        })
                        .mt(px(6.))
                        .h(px(28.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(R_XS))
                        .border_1()
                        .border_color(line())
                        .bg(rgba(0xffffff0a))
                        .text_color(text())
                        .text_size(rem(0.75))
                        .font_weight(FontWeight::BOLD)
                        .child(if busy { "Working\u{2026}" } else { "Wear" })
                        .when(busy, |d| d.opacity(0.5))
                        .when(!busy, |d| d.cursor_pointer().hover(|s| s.bg(accent()).border_color(accent()).text_color(on_accent())).on_click(cx.listener(move |this, _, _, cx| w(this, cx))))
                        .into_any_element()
                }),
        );
    if let (Some(on), Some(f)) = (c.favorite, c.on_fav) {
        let star = corner(div().id(SharedString::from(id.replace("-card-", "-star-"))))
            .debug_selector({
                let s = id.replace("-card-", "-star-");
                move || s.clone()
            })
            .left(px(6.))
            .text_size(px(14.))
            .when(on, |d| d.text_color(warning()).border_color(amber(0.35)))
            .hover(|s| s.text_color(gpui::rgb(0xfcd34d)).bg(rgba(0x08080ae0)))
            .child(if on { "\u{2605}" } else { "\u{2606}" })
            .on_click(cx.listener(move |this, _, _, cx| f(this, cx)));
        el = el.child(star);
    }
    if let Some((f, confirming)) = c.on_remove {
        let rid = id.replace("-card-", "-remove-");
        let x = corner(div().id(SharedString::from(rid.clone())))
            .debug_selector(move || rid.clone())
            .right(px(6.))
            .text_size(px(13.))
            .when(!confirming, |d| d.opacity(0.).group_hover(group.clone(), |s| s.opacity(1.)).hover(|s| s.text_color(gpui::white()).bg(rgba(0xe11d48cc))))
            .when(confirming, |d| d.w_auto().px(px(8.)).text_color(gpui::white()).bg(gpui::rgb(0xb91c1c)).text_size(rem(0.68)).font_weight(FontWeight::BOLD))
            .child(if confirming { "Delete?" } else { "\u{2715}" })
            .on_click(cx.listener(move |this, _, _, cx| f(this, cx)));
        el = el.child(x);
    }
    el.into_any_element()
}

/// `.sk-grid`: auto-fill columns of at least 118px, 10px apart.
fn grid(shell: &Shell, cards: Vec<AnyElement>) -> AnyElement {
    let w = shell.skins.body_w.get();
    let w = if w < 50.0 { 480.0 } else { w };
    let cols = (((w + 10.0) / 128.0).floor() as usize).max(1);
    let mut out = div().flex().flex_col().gap(px(10.)).w_full();
    let mut it = cards.into_iter().peekable();
    while it.peek().is_some() {
        let mut row = div().flex().gap(px(10.)).w_full();
        for _ in 0..cols {
            let cell = div().flex_1().flex_basis(px(0.)).min_w_0().flex().flex_col();
            row = row.child(match it.next() {
                Some(c) => cell.child(c),
                None => cell,
            });
        }
        out = out.child(row);
    }
    out.into_any_element()
}

fn empty_note(title: &str, body: Option<&str>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(4.))
        .py(px(28.))
        .px(px(16.))
        .border_1()
        .border_dashed()
        .border_color(line_strong())
        .rounded(px(R_MD))
        .child(div().text_size(rem(0.9)).font_weight(FontWeight::BOLD).text_color(text()).child(title.to_string()))
        .children(body.map(|b| div().text_size(rem(0.8)).text_color(text_dim()).text_center().line_height(rem(1.15)).child(b.to_string())))
        .into_any_element()
}

fn section_label(t: &str) -> AnyElement {
    div().mt(px(4.)).mb(px(8.)).text_size(rem(0.74)).font_weight(FontWeight::SEMIBOLD).text_color(text_mute()).child(t.to_string()).into_any_element()
}

fn skin_art(shell: &Shell, file: &str) -> AnyElement {
    match shell.skins.previews.get(file) {
        Some(p) => img(p.clone()).w(px(40.)).h(px(80.)).object_fit(ObjectFit::Contain).into_any_element(),
        None => div().w(px(40.)).h(px(80.)).into_any_element(),
    }
}

fn cape_art(shell: &Shell, file: &str) -> AnyElement {
    match shell.skins.previews.get(file) {
        Some(p) => img(p.clone()).w(px(45.)).h(px(72.)).object_fit(ObjectFit::Contain).into_any_element(),
        None => div().w(px(45.)).h(px(72.)).flex().items_center().justify_center().text_color(text_mute()).child("?").into_any_element(),
    }
}

/// `.skin-model-toggle`: two buttons, the active one on the accent block.
fn toggle2(id: &'static str, labels: (&'static str, &'static str), second: bool, big: bool, on: impl Fn(&mut Shell, bool, &mut Context<Shell>) + 'static, cx: &mut Context<Shell>) -> gpui::Div {
    let on = Rc::new(on);
    let btn = |i: usize, label: &'static str, active: bool, cx: &mut Context<Shell>| {
        let on = on.clone();
        div()
            .id(SharedString::from(format!("{id}-{i}")))
            .debug_selector(move || format!("{id}-{i}"))
            .flex_1()
            .flex_basis(px(0.))
            .min_w_0()
            .flex()
            .justify_center()
            .px(px(12.))
            .py(px(if big { 9. } else { 8. }))
            .rounded(px(R_XS))
            .text_size(rem(if big { 0.88 } else { 0.8 }))
            .font_weight(FontWeight::BOLD)
            .when(active, |d| d.bg(accent()).text_color(on_accent()))
            .when(!active, |d| d.text_color(text_dim()).cursor_pointer())
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| on(this, i == 1, cx)))
    };
    div().flex().p(px(3.)).rounded(px(R_SM)).border_1().border_color(line()).bg(bg_void()).child(btn(0, labels.0, !second, cx)).child(btn(1, labels.1, second, cx))
}

fn chip(id: String, label: &'static str, active: bool) -> gpui::Stateful<gpui::Div> {
    let sel = id.clone();
    div()
        .id(SharedString::from(id))
        .debug_selector(move || sel.clone())
        .flex_none()
        .px(px(9.))
        .py(px(4.))
        .rounded(px(R_SM))
        .text_size(rem(0.73))
        .font_weight(FontWeight::SEMIBOLD)
        .whitespace_nowrap()
        .cursor_pointer()
        .when(active, |d| d.bg(accent()).text_color(on_accent()))
        .when(!active, |d| d.text_color(text_dim()).hover(|s| s.text_color(text()).bg(rgba(0xffffff0f))))
        .child(label)
}

fn stage(shell: &mut Shell, previewing: bool, cx: &mut Context<Shell>) -> AnyElement {
    let has_cape = shell.shown_cape().is_some();
    let elytra = shell.skins.elytra && has_cape;
    let size = shell.skins.stage.clone();
    let mut bar = div().flex().items_center().gap(px(2.)).p(px(4.)).rounded(px(R_SM)).bg(rgba(0x08080ac7)).border_1().border_color(line()).flex_wrap().justify_center();
    for (p, label) in Pose::ALL {
        bar = bar.child(chip(format!("pose-{}", p.key()), label, shell.skins.pose == p).on_click(cx.listener(move |this, _, _, cx| this.choose_pose(p, cx))));
    }
    bar = bar.child(div().flex_none().w(px(1.)).h(px(15.)).mx(px(2.)).bg(line_strong()));
    bar = bar.child(chip("pose-spin".into(), "Spin", shell.skins.spin).on_click(cx.listener(|this, _, _, cx| {
        this.skins.spin = !this.skins.spin;
        crate::ui_prefs::set_bool("skinsSpin", this.skins.spin);
        cx.notify();
    })));
    if has_cape {
        bar = bar.child(chip("pose-elytra".into(), "Elytra", elytra).on_click(cx.listener(|this, _, _, cx| {
            this.skins.elytra = !this.skins.elytra;
            cx.notify();
        })));
    }
    let shown = shell.shown_skin().is_some();
    div()
        .id("skin-stage")
        .debug_selector(|| "skin-stage".into())
        .relative()
        .flex_1()
        .min_h(px(220.))
        .rounded(px(4.))
        .border_1()
        .border_color(line_subtle())
        .bg(bg_void())
        .overflow_hidden()
        .cursor_grab()
        .child(
            canvas(
                move |bounds, window, _| {
                    size.set((f32::from(bounds.size.width), f32::from(bounds.size.height), window.scale_factor()));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
        .children(shell.skins.frame.clone().filter(|_| shown).map(|f| img(f).absolute().inset_0().size_full().object_fit(ObjectFit::Fill)))
        .when(!shown, |d| d.child(div().absolute().inset_0().flex().items_center().justify_center().font_family(DISPLAY).text_size(rem(3.0)).text_color(text_mute()).child("?")))
        .child(
            div()
                .absolute()
                .top(px(10.))
                .left(px(12.))
                .px(px(8.))
                .py(px(4.))
                .rounded(px(R_XS))
                .bg(rgba(0x08080ab8))
                .border_1()
                .border_color(line())
                .text_color(text_mute())
                .text_size(rem(0.68))
                .child(if elytra { "Elytra view \u{b7} drag to spin" } else { "Drag to spin \u{b7} scroll to zoom" }),
        )
        .when(previewing, |d| {
            d.child(
                div()
                    .absolute()
                    .top(px(10.))
                    .right(px(10.))
                    .px(px(9.))
                    .py(px(3.))
                    .rounded(px(R_SM))
                    .bg(amber(0.16))
                    .border_1()
                    .border_color(amber(0.45))
                    .text_color(gpui::rgb(0xfcd34d))
                    .text_size(rem(0.68))
                    .font_weight(FontWeight::BOLD)
                    .child("PREVIEW"),
            )
        })
        .child(div().absolute().left_0().right_0().bottom(px(10.)).flex().justify_center().px(px(8.)).child(bar))
        .on_mouse_down(MouseButton::Left, cx.listener(|this, ev: &MouseDownEvent, _, _| {
            this.skins.drag = Some((f32::from(ev.position.x), f32::from(ev.position.y)));
            this.skins.fling = 0.0;
            this.skins.last_move = Some(Instant::now());
        }))
        .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, _| {
            let st = &mut this.skins;
            let Some((lx, ly)) = st.drag else { return };
            if ev.pressed_button != Some(MouseButton::Left) {
                st.drag = None;
                return;
            }
            let (x, y) = (f32::from(ev.position.x), f32::from(ev.position.y));
            let d = (x - lx) * 0.012;
            st.turn_to += d;
            st.tilt_to = (st.tilt_to + (y - ly) * 0.008).clamp(-0.7, 0.9);
            let now = Instant::now();
            let dt = st.last_move.map_or(0.016, |t| (now - t).as_secs_f32()).max(0.004);
            st.fling = st.fling * 0.6 + (d / dt) * 0.4;
            st.last_move = Some(now);
            st.drag = Some((x, y));
        }))
        .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, _| {
            // held still before letting go: no fling
            if this.skins.last_move.is_some_and(|t| t.elapsed().as_millis() > 80) {
                this.skins.fling = 0.0;
            }
            this.skins.drag = None;
        }))
        .on_scroll_wheel(cx.listener(|this, ev: &ScrollWheelEvent, window, _| {
            let dy = f32::from(ev.delta.pixel_delta(window.line_height()).y);
            this.skins.zoom_to = (this.skins.zoom_to * (1.0 + dy * 0.0015)).clamp(0.5, 2.2);
        }))
        .into_any_element()
}

fn preview_card(shell: &mut Shell, cx: &mut Context<Shell>) -> AnyElement {
    let worn_id = shell.equipped_skin().map(|l| l.id.clone());
    let previewing_skin = shell.skins.preview.as_ref().is_some_and(|p| p.lib_id.is_none() || p.lib_id != worn_id);
    let worn_cape = shell.worn_cape();
    let previewing_cape = matches!(&shell.skins.cape_preview, Some(c) if *c != worn_cape);
    let title = if previewing_skin {
        shell.skins.preview.as_ref().map(|p| p.title.clone()).unwrap_or_default()
    } else {
        shell.equipped_skin().map(|l| l.title.clone()).or_else(|| shell.skins.profile.as_ref().map(|p| js::or_empty(p.get("name")))).filter(|s| !s.is_empty()).or_else(|| shell.data.account.as_ref().map(|a| a.name.clone())).unwrap_or_default()
    };
    let cape = shell.shown_cape();
    let cape_name = cape.as_ref().map(|c| {
        let c = c.to_string_lossy();
        shell
            .skins
            .capes
            .iter()
            .find(|l| l.file_path == c)
            .map(|l| l.title.clone())
            .or_else(|| shell.account_capes().into_iter().find(|a| shell.skins.remote.get(&a.2).is_some_and(|p| p.to_string_lossy() == c)).map(|a| a.1))
            .unwrap_or_else(|| "Cape".into())
    });
    let sub = format!(
        "{} \u{b7} {}",
        if shell.skins.slim { "Slim" } else { "Classic" },
        match cape_name {
            Some(n) => format!("{n}{}", if previewing_cape { " (preview)" } else { "" }),
            None => "No cape".into(),
        }
    );
    // The favourite button follows the skin on show when it is in the library.
    let shown_file = shell.shown_skin();
    let shown_lib = if previewing_skin { shell.skins.preview.as_ref().and_then(|p| p.lib_id.clone()) } else { worn_id.clone() }
        .and_then(|id| shell.skins.skins.iter().find(|s| s.id == id).cloned())
        .or_else(|| shown_file.as_ref().and_then(|f| shell.skins.skins.iter().find(|s| Path::new(&s.file_path) == f.as_path()).cloned()));
    let shown_source = if previewing_skin { shell.skins.preview.as_ref().map(|p| p.source.clone()).unwrap_or_default() } else { "account".to_string() };
    let rv = xclient_core::cape_review::review_state(&crate::data::app_data().to_string_lossy());
    let review = rv["status"].as_str().map(|st| {
        let reason = rv["reason"].as_str().unwrap_or_default();
        let r = if reason.is_empty() { String::new() } else { format!(": {reason}") };
        match st {
            "pending" => (warning(), "Cape in review: only you can see it until it is approved".to_string()),
            "approved" => (gpui::rgb(0x4ade80), "Cape approved: other X Client players can see it".to_string()),
            "denied" => (gpui::rgb(0xf87171), format!("Cape denied{r}")),
            "revoked" => (gpui::rgb(0xf87171), format!("Cape removed by a moderator{r}")),
            other => (text_dim(), format!("Cape review: {other}")),
        }
    });
    let busy = shell.skins.busy;
    let mut now = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .min_w_0()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(1.))
                .flex_1()
                .min_w_0()
                .child(div().text_size(rem(0.74)).font_weight(FontWeight::SEMIBOLD).text_color(text_mute()).child(if previewing_skin { "Previewing" } else { "Wearing" }))
                .child(div().w_full().font_family(DISPLAY).text_size(rem(0.98)).text_color(text()).truncate().child(title.clone()))
                .child(div().w_full().text_size(rem(0.79)).text_color(text_dim()).truncate().child(sub))
                .children(review.map(|(c, t)| div().mt(px(4.)).text_size(px(12.)).line_height(px(16.)).text_color(c).child(t))),
        );
    if shown_lib.is_some() || shown_file.is_some() {
        let on = shown_lib.as_ref().is_some_and(|l| l.favorite);
        let (file, fav_title) = (shown_file.clone(), title.clone());
        now = now.child(
            div()
                .id("sk-fav")
                .debug_selector(|| "sk-fav".into())
                .flex_none()
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(12.))
                .py(px(6.))
                .rounded(px(R_SM))
                .border_1()
                .border_color(if on { amber(0.55) } else { line() })
                .bg(if on { amber(0.1) } else { bg_elevated() })
                .text_color(if on { gpui::rgb(0xfcd34d).into() } else { text_dim() })
                .text_size(rem(0.78))
                .font_weight(FontWeight::SEMIBOLD)
                .cursor_pointer()
                .hover(|s| s.text_color(text()).border_color(amber(0.55)))
                .child(div().text_color(if on { warning() } else { text_dim() }).child(if on { "\u{2605}" } else { "\u{2606}" }))
                .child(if on { "Favorited" } else { "Favorite" })
                .on_click(cx.listener(move |this, _, _, cx| match &shown_lib {
                    Some(lib) => this.toggle_favorite(lib, cx),
                    None => this.save_favorite(file.clone(), fav_title.clone(), shown_source.clone(), cx),
                })),
        );
    }
    let mut card = div().flex().flex_col().gap(px(10.)).p(px(12.)).rounded(px(R_XL)).border_1().border_color(line()).bg(bg_panel()).size_full().min_h_0().child(stage(shell, previewing_skin || previewing_cape, cx)).child(now);
    if previewing_skin || previewing_cape {
        let mut row = div().flex().gap(px(8.));
        if previewing_skin {
            row = row.child(div().flex_1().flex().child(button("sk-wear-preview", if busy { "Working\u{2026}" } else { "Wear this skin" }, Btn::Primary, busy).debug_selector(|| "sk-wear-preview".into()).flex_1().when(!busy, |d| d.on_click(cx.listener(|this, _, _, cx| this.wear_preview(cx))))));
        }
        row = row.child(div().flex_1().flex().child(button("sk-back", "Back to my look", Btn::Ghost, busy).debug_selector(|| "sk-back".into()).flex_1().when(!busy, |d| d.on_click(cx.listener(|this, _, _, cx| this.back_to_my_look(cx))))));
        card = card.child(row);
    }
    card.into_any_element()
}

fn lib_card(shell: &Shell, lib: &Lib, i: usize, cx: &mut Context<Shell>) -> AnyElement {
    let cape = lib.kind == "cape";
    let kind = if cape { "cape" } else { "skin" };
    let worn = if cape { shell.equipped_cape().map(|l| l.id.clone()) } else { shell.equipped_skin().map(|l| l.id.clone()) };
    let previewing = if cape { matches!(&shell.skins.cape_preview, Some(Some(p)) if p.to_string_lossy() == lib.file_path) } else { shell.skins.preview.as_ref().and_then(|p| p.lib_id.as_ref()) == Some(&lib.id) };
    let confirming = shell.skins.confirming.as_ref() == Some(&(lib.kind.clone(), lib.id.clone()));
    let (l1, l2, l3, l4) = (lib.clone(), lib.clone(), lib.clone(), lib.clone());
    let sub = format!("{}{}", source_label(&lib.source), if !cape && lib.variant.eq_ignore_ascii_case("slim") { " \u{b7} Slim" } else { "" });
    card_el(
        Card {
            id: format!("{kind}-card-{i}"),
            art: if cape { cape_art(shell, &lib.file_path) } else { skin_art(shell, &lib.file_path) },
            title: lib.title.clone(),
            sub,
            state: if worn.as_ref() == Some(&lib.id) { CardState::Wearing } else if previewing { CardState::Previewing } else { CardState::None },
            favorite: Some(lib.favorite),
            on_preview: Rc::new(move |this, cx| this.preview_lib(&l1, cx)),
            on_wear: Rc::new(move |this, cx| {
                if l2.kind == "cape" {
                    this.wear_cape(l2.clone(), cx)
                } else {
                    this.skins.slim = l2.variant.eq_ignore_ascii_case("slim");
                    this.wear_skin(l2.clone(), cx)
                }
            }),
            on_fav: Some(Rc::new(move |this, cx| this.toggle_favorite(&l3, cx))),
            on_remove: (lib.source != "builtin").then(|| (Rc::new(move |this: &mut Shell, cx: &mut Context<Shell>| this.remove_cosmetic(&l4, cx)) as Act, confirming)),
        },
        shell.skins.busy,
        cx,
    )
}

fn browse(shell: &Shell, cape: bool, cx: &mut Context<Shell>) -> Vec<AnyElement> {
    let mut out = vec![];
    let busy = shell.skins.dex_busy;
    let mut bar = div().flex().gap(px(8.)).mb(px(10.));
    if let Some(i) = &shell.skins.dex_input {
        bar = bar.child(div().flex_1().min_w_0().child(i.clone()));
    }
    bar = bar.child(button("dex-search", if busy { "Searching\u{2026}" } else { "Search" }, Btn::Primary, busy).debug_selector(|| "dex-search".into()).on_click(cx.listener(|this, _, _, cx| this.dex_search(1, cx))));
    out.push(bar.into_any_element());
    if !shell.skins.dex_note.is_empty() {
        out.push(div().mb(px(10.)).text_size(rem(0.8)).text_color(danger()).child(shell.skins.dex_note.clone()).into_any_element());
    }
    let items: Vec<(usize, Value)> = shell.skins.dex_items.iter().cloned().enumerate().filter(|(_, it)| (js::or_empty(it.get("kind")) == "cape") == cape || js::or_empty(it.get("kind")).is_empty()).collect();
    if items.is_empty() {
        out.push(if busy { empty_note(if cape { "Loading capes\u{2026}" } else { "Loading skins\u{2026}" }, None) } else { empty_note("Nothing found", Some("Try another search.")) });
        return out;
    }
    let mut cards = vec![];
    for (i, it) in items {
        let title = js::or_empty(it.get("title"));
        let icon = js::or_empty(it.get("iconUrl"));
        let tex = js::or_empty(it.get("textureUrl"));
        let url = if tex.is_empty() { icon.clone() } else { tex.clone() };
        let art_url = if icon.is_empty() { tex.clone() } else { icon.clone() };
        let art = match shell.skins.remote.get(&art_url) {
            // Gallery capes show their back panel; other results show the site's picture.
            Some(p) if cape && shell.skins.previews.contains_key(&*p.to_string_lossy()) => cape_art(shell, &p.to_string_lossy()),
            Some(p) => img(p.clone()).max_w(px(76.)).max_h(px(88.)).object_fit(ObjectFit::Contain).into_any_element(),
            None => div().text_color(text_mute()).text_size(rem(1.2)).child("?").into_any_element(),
        };
        let source = js::or_empty(it.get("source"));
        let desc = js::or_empty(it.get("description"));
        let previewing = shell.skins.remote.get(&url).is_some_and(|p| if cape { matches!(&shell.skins.cape_preview, Some(Some(c)) if c == p) } else { shell.skins.preview.as_ref().is_some_and(|x| &x.path == p) });
        let (u1, t1, s1) = (url.clone(), title.clone(), if source.is_empty() { "skindex".to_string() } else { source.clone() });
        let (u2, t2, s2) = (u1.clone(), t1.clone(), s1.clone());
        let can_save = url.starts_with("https:");
        cards.push(card_el(
            Card {
                id: format!("dex-card-{i}"),
                art,
                title,
                sub: if source == "gallery" && !desc.is_empty() { desc } else { source_label(if source.is_empty() { "skindex" } else { &source }) },
                state: if previewing { CardState::Previewing } else { CardState::None },
                favorite: can_save.then_some(false),
                on_preview: Rc::new(move |this, cx| this.preview_remote(u1.clone(), t1.clone(), s1.clone(), cape, cx)),
                on_wear: Rc::new(move |this, cx| {
                    let (u, t, s) = (u2.clone(), t2.clone(), s2.clone());
                    // Download, then wear (skins) or put the cape on through the library.
                    this.preview_remote(u.clone(), t.clone(), s, cape, cx);
                    if let Some(path) = this.skins.remote.get(&u).cloned() {
                        let r = cosmetics::import_cosmetic_file(&paths(), &json!({ "filePath": path.to_string_lossy(), "kind": if cape { "cape" } else { "skin" }, "source": "skindex", "title": t }));
                        if let Ok(v) = r {
                            let lib = v.get("entry").map(lib_of).unwrap_or_default();
                            this.reload_library(cx);
                            if !lib.id.is_empty() {
                                if cape { this.wear_cape(lib, cx) } else { this.wear_skin(lib, cx) }
                            }
                        }
                    } else {
                        this.status = "Loading that one, try Wear again in a moment".into();
                    }
                }),
                on_fav: can_save.then(|| Rc::new(move |this: &mut Shell, cx: &mut Context<Shell>| this.dex_save(i, cx)) as Act),
                on_remove: None,
            },
            shell.skins.busy,
            cx,
        ));
    }
    // dex-save-N is the star; keep its old id for tests and scripts.
    out.push(grid(shell, cards));
    if shell.skins.dex_more {
        let next = shell.skins.dex_page + 1;
        out.push(
            div()
                .flex()
                .justify_center()
                .mt(px(12.))
                .child(button("dex-more", if busy { "Loading\u{2026}" } else { "Load more" }, Btn::Ghost, busy).debug_selector(|| "dex-more".into()).on_click(cx.listener(move |this, _, _, cx| this.dex_search(next, cx))))
                .into_any_element(),
        );
    }
    out
}

fn list_body(shell: &Shell, cx: &mut Context<Shell>) -> Vec<AnyElement> {
    let cape = shell.skins.cape_panel;
    let tab = if cape { shell.skins.cape_tab } else { shell.skins.skin_tab };
    let items: Vec<Lib> = if cape { shell.skins.capes.clone() } else { shell.skins.skins.clone() };
    let index = |l: &Lib| items.iter().position(|x| x.id == l.id).unwrap_or(0);
    match tab {
        Tab::Favorites => {
            let favs: Vec<&Lib> = items.iter().filter(|l| l.favorite).collect();
            if favs.is_empty() {
                return vec![if cape {
                    empty_note("No favorite capes yet", Some("Tap the star on a saved cape and it stays here, one click to wear."))
                } else {
                    empty_note("No favorite skins yet", Some("Tap the star on any skin (in Recent, Saved or Browse) and it stays here, one click to wear."))
                }];
            }
            vec![grid(shell, favs.iter().map(|l| lib_card(shell, l, index(l), cx)).collect())]
        }
        Tab::Recent => {
            let ids = recent_ids(if cape { "cape" } else { "skin" });
            let rec: Vec<&Lib> = ids.iter().filter_map(|id| items.iter().find(|l| &l.id == id)).collect();
            if rec.is_empty() {
                return vec![empty_note("Nothing here yet", Some(if cape { "Capes you wear show up here." } else { "Skins you wear show up here." }))];
            }
            vec![grid(shell, rec.iter().map(|l| lib_card(shell, l, index(l), cx)).collect())]
        }
        Tab::Saved => {
            let mut out = vec![];
            if cape {
                let acct = shell.account_capes();
                if !acct.is_empty() {
                    out.push(section_label("From your Minecraft account"));
                    let worn_lib = shell.equipped_cape().is_some();
                    let mut cards = vec![];
                    for (n, (id, alias, url, active)) in acct.into_iter().enumerate() {
                        let file = shell.skins.remote.get(&url).cloned();
                        let previewing = file.is_some() && matches!(&shell.skins.cape_preview, Some(c) if *c == file);
                        let f2 = file.clone();
                        cards.push(card_el(
                            Card {
                                id: format!("mojang-card-{n}"),
                                art: match &file {
                                    Some(f) => cape_art(shell, &f.to_string_lossy()),
                                    None => cape_art(shell, ""),
                                },
                                title: alias,
                                sub: "Official cape".into(),
                                state: if active && !worn_lib { CardState::Wearing } else if previewing { CardState::Previewing } else { CardState::None },
                                favorite: None,
                                on_preview: Rc::new(move |this, cx| {
                                    if let Some(f) = &f2 {
                                        this.skins.cape_preview = Some(Some(f.clone()));
                                        cx.notify();
                                    }
                                }),
                                on_wear: Rc::new(move |this, cx| this.equip_mojang_cape(id.clone(), cx)),
                                on_fav: None,
                                on_remove: None,
                            },
                            shell.skins.busy,
                            cx,
                        ));
                    }
                    out.push(grid(shell, cards));
                    out.push(div().mt(px(12.)).child(section_label("Saved capes")).into_any_element());
                }
            }
            let q = shell.skins.filter.as_ref().map(|f| f.read(cx).text().trim().to_lowercase()).unwrap_or_default();
            if items.len() > 8
                && let Some(f) = &shell.skins.filter
            {
                out.push(div().mb(px(10.)).child(f.clone()).into_any_element());
            }
            let shown: Vec<&Lib> = items.iter().filter(|l| q.is_empty() || l.title.to_lowercase().contains(&q)).collect();
            if items.is_empty() {
                out.push(if cape { empty_note("No saved capes", Some("Add a cape PNG or wear one from Browse.")) } else { empty_note("No saved skins yet", Some("Every skin you wear is saved here automatically. You can also upload a PNG.")) });
            } else if shown.is_empty() {
                out.push(empty_note(if cape { "No saved capes match that name" } else { "No saved skins match that name" }, None));
            } else {
                out.push(grid(shell, shown.iter().map(|l| lib_card(shell, l, index(l), cx)).collect()));
            }
            out
        }
        Tab::Browse => browse(shell, cape, cx),
    }
}

fn panel(shell: &Shell, cx: &mut Context<Shell>) -> AnyElement {
    let cape = shell.skins.cape_panel;
    let busy = shell.skins.busy;
    let loading = shell.skins.profile_loading;
    let top = div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(toggle2("sk-kind", ("Skins", "Capes"), cape, true, |this, c, cx| this.choose_panel(c, cx), cx).flex_1().max_w(px(260.)))
        .child(div().ml_auto().child(button("sk-refresh", if loading { "Loading\u{2026}" } else { "Refresh" }, Btn::Ghost, loading || busy).on_click(cx.listener(|this, _, _, cx| {
            this.reload_library(cx);
            if this.data.account.is_some() {
                this.reload_profile(false, cx);
            }
        }))));
    let toolbar = if !cape {
        let find_busy = shell.skins.find_busy;
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .children(shell.skins.find.clone().map(|f| div().flex_1().min_w_0().child(f)))
                    .child(button("sk-find", if find_busy { "Finding\u{2026}" } else { "Find" }, Btn::Ghost, busy || find_busy).on_click(cx.listener(|this, _, _, cx| this.find_skin(cx)))),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .child(toggle2("sk-model", ("Classic", "Slim"), shell.skins.slim, false, |this, s, cx| {
                        this.skins.slim = s;
                        cx.notify();
                    }, cx).w(px(190.)))
                    .child(button("sk-upload", "Upload PNG", Btn::Primary, busy).on_click(cx.listener(|this, _, _, cx| this.pick_cosmetic("skin", cx))))
                    .child(button("sk-default", "Default skin", Btn::Ghost, busy).on_click(cx.listener(|this, _, _, cx| this.reset_skin(cx)))),
            )
    } else {
        let can_hide = shell.worn_cape().is_some() || shell.skins.cape_preview.is_some();
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(button("sk-add-cape", "Add cape PNG", Btn::Primary, busy).on_click(cx.listener(|this, _, _, cx| this.pick_cosmetic("cape", cx))))
            .child(button("sk-hide-cape", "Hide cape", Btn::Ghost, busy || !can_hide).when(!busy && can_hide, |d| d.on_click(cx.listener(|this, _, _, cx| this.hide_cape(cx)))))
    };
    let tab = if cape { shell.skins.cape_tab } else { shell.skins.skin_tab };
    let items = if cape { &shell.skins.capes } else { &shell.skins.skins };
    let counts = |t: Tab| match t {
        Tab::Favorites => items.iter().filter(|l| l.favorite).count(),
        Tab::Saved => items.len() + if cape { shell.account_capes().len() } else { 0 },
        _ => 0,
    };
    let mut tabs = div().flex().gap(px(3.)).p(px(3.)).rounded(px(R_SM)).border_1().border_color(line()).bg(bg_void());
    for (t, key, label) in Tab::ALL {
        let active = t == tab;
        let n = counts(t);
        tabs = tabs.child(
            div()
                .id(SharedString::from(format!("sk-tab-{key}")))
                .debug_selector(move || format!("sk-tab-{key}"))
                .flex_1()
                .flex_basis(px(0.))
                .flex()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .pt(px(7.))
                .pb(px(if active { 5. } else { 7. }))
                .px(px(6.))
                .rounded(px(R_XS))
                .text_size(rem(0.8))
                .font_weight(FontWeight::SEMIBOLD)
                .whitespace_nowrap()
                .cursor_pointer()
                .when(active, |d| d.bg(bg_elevated()).text_color(text()).border_b_2().border_color(accent()))
                .when(!active, |d| d.text_color(text_dim()).hover(|s| s.text_color(text()).bg(rgba(0xffffff0b))))
                .when(t == Tab::Favorites, |d| d.child(div().text_color(warning()).child(if active { "\u{2605}" } else { "\u{2606}" })))
                .child(label)
                .when(n > 0, |d| d.child(div().min_w(px(18.)).px(px(5.)).rounded(px(R_SM)).bg(rgba(0xffffff14)).text_color(text_dim()).text_size(rem(0.68)).line_height(px(16.)).flex().justify_center().child(n.to_string())))
                .on_click(cx.listener(move |this, _, _, cx| this.choose_tab(cape, t, cx))),
        );
    }
    let body_w = shell.skins.body_w.clone();
    let loading_capes = loading && cape && tab == Tab::Saved && shell.account_capes().is_empty() && shell.skins.capes.is_empty();
    let body = div()
        .id("sk-body")
        .relative()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .pt(px(2.))
        .pr(px(4.))
        .pb(px(4.))
        .pl(px(2.))
        .child(canvas(move |b, _, _| body_w.set(f32::from(b.size.width)), |_, _, _, _| {}).absolute().top_0().left_0().right_0().h(px(1.)))
        .child(div().flex().flex_col().w_full().children(if loading_capes { vec![empty_note("Loading\u{2026}", None)] } else { list_body(shell, cx) }));
    div().flex().flex_col().gap(px(12.)).p(px(14.)).rounded(px(R_XL)).border_1().border_color(line()).bg(bg_panel()).size_full().min_h_0().overflow_hidden().child(top).child(toolbar).child(tabs).child(body).into_any_element()
}

pub fn render(shell: &mut Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    shell.ensure_skins(cx);
    if shell.data.account.is_none() {
        return div()
            .id("skins-page")
            .debug_selector(|| "skins-page".into())
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .max_w(px(420.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.))
                    .child(div().font_family(DISPLAY).text_size(rem(1.5)).text_color(text()).child("Skins & capes"))
                    .child(div().text_color(text_dim()).text_center().line_height(rem(1.3)).font_family(BODY).child("Sign in with Microsoft to change your Minecraft skin and equip owned capes."))
                    .child(button("skins-sign-in", "Sign in", Btn::Primary, false).on_click(cx.listener(|this, _, _, cx| this.sign_in(cx)))),
            )
            .into_any_element();
    }
    shell.skins_animate(cx);
    // .sk-layout: minmax(250px, .82fr) minmax(340px, 1.35fr), the panels' padding inside bare boxes.
    let mut left = div().flex_basis(px(0.)).min_w(px(250.)).min_h_0().flex().flex_col().child(preview_card(shell, cx));
    left.style().flex_grow = Some(0.82);
    let mut right = div().flex_basis(px(0.)).min_w(px(340.)).min_h_0().flex().flex_col().child(panel(shell, cx));
    right.style().flex_grow = Some(1.35);
    div().id("skins-page").debug_selector(|| "skins-page".into()).flex_1().min_h_0().h_full().flex().gap(px(14.)).child(left).child(right).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previews_are_flat_views() {
        let dir = std::env::temp_dir().join(format!("xclient-skinprev-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // A modern 64x64 skin: red head, blue body.
        let mut skin = Rgba::new(64, 64);
        for y in 8..16 {
            for x in 8..16 {
                skin.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
            }
        }
        for y in 20..32 {
            for x in 20..28 {
                skin.put_pixel(x, y, image::Rgba([0, 0, 255, 255]));
            }
        }
        skin.save(dir.join("s.png")).unwrap();
        let front = skin_front(&dir.join("s.png")).unwrap();
        assert_eq!(front.dimensions(), (128, 256));
        assert_eq!(front.get_pixel(64, 20).0, [255, 0, 0, 255], "head in the middle top");
        assert_eq!(front.get_pixel(64, 100).0, [0, 0, 255, 255], "body below it");
        // A cape: the back panel is green.
        let mut cape = Rgba::new(64, 32);
        for y in 1..17 {
            for x in 1..11 {
                cape.put_pixel(x, y, image::Rgba([0, 255, 0, 255]));
            }
        }
        cape.save(dir.join("c.png")).unwrap();
        let back = cape_back(&dir.join("c.png")).unwrap();
        assert_eq!(back.dimensions(), (100, 160));
        assert_eq!(back.get_pixel(50, 80).0, [0, 255, 0, 255]);
        let p = ensure_preview(&dir.join("s.png"), &dir.join("cache"), false).unwrap();
        assert_eq!(ensure_preview(&dir.join("s.png"), &dir.join("cache"), false).unwrap(), p);
        assert!(skin_front(&dir.join("nope.png")).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn stage_frames_draw_the_player_over_the_floor() {
        let dir = std::env::temp_dir().join(format!("xclient-stage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let skin = dir.join("s.png");
        image::RgbaImage::from_pixel(64, 64, image::Rgba([200, 30, 30, 255])).save(&skin).unwrap();
        let job = FrameJob { skin, cape: None, slim: false, elytra: false, rig: Pose::Walk.rig(0.2), view: View { yaw: 0.0, pitch: 0.1, scale: 6.0, ss: 1 }, w: 200, h: 260, sf: 1.0, accent: [255, 255, 255] };
        let f = job.run().expect("frame");
        let buf = f.as_bytes(0).expect("pixels");
        assert_eq!(buf.len(), 200 * 260 * 4);
        // Centre: the body (BGRA, shaded red); a top corner: the dark stage.
        let at = |x: usize, y: usize| &buf[(y * 200 + x) * 4..(y * 200 + x) * 4 + 4];
        assert!(at(100, 130)[2] > 120 && at(100, 130)[0] < 60, "player in the middle: {:?}", at(100, 130));
        assert!(at(2, 2)[2] < 30, "stage background in the corner: {:?}", at(2, 2));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
