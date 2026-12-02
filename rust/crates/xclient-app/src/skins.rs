//! The Skins page (src/components/SkinsView.tsx), first pass: your saved skins and capes (the
//! cosmetics library) with Wear, favourite, Remove and Add file; the signed-in account's Mojang
//! capes (Equip / Hide) and Reset skin. Previews are flat front / back views cut from the PNG
//! (the React page has a 3D viewer; that is not ported yet).

use crate::input::{InputEvent, TextInput};
use crate::mods::{btn, note};
use crate::shell::Shell;
use crate::theme::*;
use gpui::{Context, Entity, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, IntoElement, ObjectFit, PathPromptOptions, SharedString, div, img, prelude::*, px};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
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

#[derive(Default)]
pub struct SkinsState {
    pub loaded: bool,
    pub skins: Vec<Lib>,
    pub capes: Vec<Lib>,
    /// The account's Mojang profile (get_skin_profile), once fetched.
    pub profile: Option<Value>,
    pub profile_loading: bool,
    pub busy: bool,
    /// The card whose Remove was clicked once: (kind, id).
    pub confirming: Option<(String, String)>,
    /// Flat previews by library file path.
    pub previews: HashMap<String, PathBuf>,
    /// Browse SkinDex (minecraftskins.com): the search box, results so far and paging.
    pub dex_input: Option<Entity<TextInput>>,
    pub dex_items: Vec<Value>,
    pub dex_cape: bool,
    pub dex_page: u32,
    pub dex_more: bool,
    pub dex_busy: bool,
    pub dex_note: String,
    /// Result preview images by item id.
    pub dex_previews: HashMap<String, PathBuf>,
    /// The 3D character: what it shows and how it is turned.
    pub v3: View3d,
}

pub struct View3d {
    /// (skin PNG, slim arms) and the cape PNG being shown.
    pub skin: Option<(PathBuf, bool)>,
    pub cape: Option<PathBuf>,
    pub show_cape: bool,
    /// Degrees; turning snaps to 10 so a handful of images cover every view and are kept.
    pub yaw: i32,
    pub pitch: i32,
    pub auto: bool,
    pub drag_x: Option<f32>,
    pub drag_y: Option<f32>,
    pub img: Option<PathBuf>,
    pub title: String,
}

impl Default for View3d {
    fn default() -> Self {
        Self { skin: None, cape: None, show_cape: true, yaw: 340, pitch: 10, auto: false, drag_x: None, drag_y: None, img: None, title: String::new() }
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
    if img.width() < 64 || img.width() % 64 != 0 {
        return None;
    }
    let f = img.width() / 64;
    let mut out = Rgba::new(10, 16);
    blit(&mut out, &img, f, (1, 1, 10, 16), (0, 0), false, false);
    Some(image::imageops::resize(&out, 100, 160, image::imageops::FilterType::Nearest))
}

fn preview_dir() -> PathBuf {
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
        let input = cx.new(|cx| TextInput::new("Search minecraftskins.com", cx));
        cx.subscribe(&input, |this: &mut Shell, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Submit) {
                this.dex_search(1, cx);
            }
        })
        .detach();
        self.skins.dex_input = Some(input);
        self.reload_library(cx);
        if self.data.account.is_some() && !cfg!(test) {
            self.reload_profile(true, cx);
        }
    }

    /// The first time a skin exists, show the one you wear (or the first) with your cape.
    fn v3_autostart(&mut self, cx: &mut Context<Self>) {
        if self.skins.v3.skin.is_some() || self.skins.skins.is_empty() {
            return;
        }
        let worn = crate::ui_prefs::get_str("equippedSkin");
        let skin = self.skins.skins.iter().find(|s| s.id == worn).or_else(|| self.skins.skins.first()).cloned();
        let cape = crate::ui_prefs::get_str("equippedCape");
        self.skins.v3.cape = self.skins.capes.iter().find(|c| c.id == cape).map(|c| PathBuf::from(&c.file_path));
        if let Some(sk) = skin {
            self.v3_show(&sk, cx);
        }
    }

    /// Show a skin (and the chosen cape) in the 3D view.
    pub(crate) fn v3_show(&mut self, lib: &Lib, cx: &mut Context<Self>) {
        self.skins.v3.skin = Some((PathBuf::from(&lib.file_path), lib.variant.eq_ignore_ascii_case("slim")));
        self.skins.v3.title = lib.title.clone();
        self.v3_render(cx);
    }

    fn v3_turn(&mut self, dyaw: i32, dpitch: i32, cx: &mut Context<Self>) {
        let v = &mut self.skins.v3;
        v.yaw = (v.yaw + dyaw).rem_euclid(360) / 10 * 10;
        v.pitch = (v.pitch + dpitch).clamp(-30, 30) / 10 * 10;
        self.v3_render(cx);
    }

    /// Draw the current view (a file per skin, cape and angle, made once) and show it.
    pub(crate) fn v3_render(&mut self, cx: &mut Context<Self>) {
        let v = &self.skins.v3;
        let Some((skin, slim)) = v.skin.clone() else {
            cx.notify();
            return;
        };
        let cape = if v.show_cape { v.cape.clone() } else { None };
        let (yaw, pitch) = (v.yaw, v.pitch);
        let stamp = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        let key = format!(
            "v3-{:016x}-{yaw}-{pitch}.png",
            fnv(&format!("{}|{}|{slim}|{}|{}", skin.display(), stamp(&skin), cape.as_ref().map(|c| c.display().to_string()).unwrap_or_default(), cape.as_deref().map(stamp).unwrap_or(0)))
        );
        let dest = preview_dir().join(key);
        let job = move || -> Option<PathBuf> {
            if !dest.exists() {
                let s = image::open(&skin).ok()?.to_rgba8();
                let c = cape.as_ref().and_then(|p| image::open(p).ok()).map(|i| i.to_rgba8());
                let out = crate::skin3d::render(&s, c.as_ref(), slim, (yaw as f32).to_radians(), (pitch as f32).to_radians());
                std::fs::create_dir_all(dest.parent()?).ok()?;
                out.save(&dest).ok()?;
            }
            Some(dest)
        };
        if cfg!(test) {
            self.skins.v3.img = job();
            cx.notify();
            return;
        }
        cx.spawn(async move |this, cx| {
            if let Some(p) = cx.background_executor().spawn(async move { job() }).await {
                let _ = this.update(cx, |this, cx| {
                    this.skins.v3.img = Some(p);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Keep turning while Auto-rotate is on.
    fn v3_auto(&mut self, on: bool, cx: &mut Context<Self>) {
        self.skins.v3.auto = on;
        cx.notify();
        if !on || cfg!(test) {
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(110)).await;
                let go = this.update(cx, |this, cx| {
                    if this.skins.v3.auto && this.page == crate::shell::Page::Skins {
                        this.v3_turn(10, 0, cx);
                    }
                    this.skins.v3.auto
                });
                if !go.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Search SkinDex: page 1 replaces the results, later pages add to them.
    pub(crate) fn dex_search(&mut self, page: u32, cx: &mut Context<Self>) {
        if self.skins.dex_busy {
            return;
        }
        let query = self.skins.dex_input.as_ref().map(|i| i.read(cx).text().trim().to_string()).unwrap_or_default();
        let kind = if self.skins.dex_cape { "cape" } else { "skin" };
        self.skins.dex_busy = true;
        self.skins.dex_note = "Searching\u{2026}".into();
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

    /// Find a player's current skin by Minecraft username (Mojang lookup); it joins the results to Save.
    pub(crate) fn dex_player(&mut self, cx: &mut Context<Self>) {
        if self.skins.dex_busy {
            return;
        }
        let name = self.skins.dex_input.as_ref().map(|i| i.read(cx).text().trim().to_string()).unwrap_or_default();
        self.skins.dex_busy = true;
        self.skins.dex_cape = false;
        self.skins.dex_note = format!("Looking up {name}…");
        cx.notify();
        if cfg!(test) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let task = http::runtime().spawn(async move {
                let app = crate::data::app_data().to_string_lossy().into_owned();
                xclient_core::skins::fetch_skin_by_username(&app, &paths(), &json!({ "name": name, "apply": false })).await
            });
            let r = task.await.unwrap_or_else(|e| Err(e.to_string())).and_then(|v| {
                if v["ok"] != Value::Bool(true) {
                    return Err(js::or_empty(v.get("message")));
                }
                let (uuid, name, url) = (js::or_empty(v.get("uuid")), js::or_empty(v.get("playerName")), js::or_empty(v.get("skinUrl")));
                Ok(json!({ "items": [{ "id": format!("player-{uuid}"), "title": format!("{name}'s skin"), "iconUrl": url, "textureUrl": url, "kind": "skin" }], "hasMore": false }))
            });
            let _ = this.update(cx, |this, cx| this.finish_dex(r, 1, cx));
        })
        .detach();
    }

    pub(crate) fn finish_dex(&mut self, r: Result<Value, String>, page: u32, cx: &mut Context<Self>) {
        self.skins.dex_busy = false;
        match r {
            Err(e) => self.skins.dex_note = e,
            Ok(v) => {
                let items: Vec<Value> = v.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
                self.skins.dex_note = if items.is_empty() && page <= 1 { "Nothing found.".into() } else { String::new() };
                self.skins.dex_more = v.get("hasMore") == Some(&Value::Bool(true));
                self.skins.dex_page = page;
                if page <= 1 {
                    self.skins.dex_items.clear();
                }
                let new: Vec<Value> = items.into_iter().filter(|i| !self.skins.dex_items.iter().any(|o| o.get("id") == i.get("id"))).collect();
                self.skins.dex_items.extend(new.iter().cloned());
                for it in new {
                    let (id, url) = (js::or_empty(it.get("id")), js::or_empty(it.get("iconUrl")));
                    cx.spawn(async move |this, cx| {
                        let id2 = id.clone();
                        let task = http::runtime().spawn(async move {
                            let (code, bytes) = http::get_bytes_following(&url, &[("User-Agent".into(), "X-Client (native launcher)".into())]).await?;
                            if code != 200 {
                                return Err(format!("preview {code}"));
                            }
                            let dir = preview_dir();
                            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                            let safe: String = id2.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
                            let dest = dir.join(format!("dex-{safe}.png"));
                            std::fs::write(&dest, bytes).map_err(|e| e.to_string())?;
                            Ok::<PathBuf, String>(dest)
                        });
                        if let Ok(Ok(p)) = task.await {
                            let _ = this.update(cx, |this, cx| {
                                this.skins.dex_previews.insert(id, p);
                                cx.notify();
                            });
                        }
                    })
                    .detach();
                }
            }
        }
        cx.notify();
    }

    /// Save a SkinDex result into your library.
    fn dex_save(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(it) = self.skins.dex_items.get(i).cloned() else { return };
        let kind = if js::or_empty(it.get("kind")) == "cape" { "cape" } else { "skin" };
        let opts = json!({ "url": it.get("textureUrl"), "kind": kind, "title": it.get("title"), "source": "skindex" });
        self.status = "Saving\u{2026}".into();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let task = http::runtime().spawn(async move { cosmetics::import_from_url(&paths(), &opts).await.unwrap_or_else(|e| json!({ "ok": false, "message": e })) });
            let r = task.await.unwrap_or_else(|e| json!({ "ok": false, "message": e.to_string() }));
            let _ = this.update(cx, |this, cx| {
                let m = js::or_empty(r.get("message"));
                this.status = if m.is_empty() { (if js::truthy(r.get("ok")) { "Saved to your library" } else { "Could not save that" }).into() } else { m.into() };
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
        self.v3_autostart(cx);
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
                    Ok(v) if js::truthy(v.get("ok")) => this.skins.profile = Some(v),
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
                self.skins.profile = Some(r.clone());
            }
            if let Some((kind, id)) = then_kind {
                crate::ui_prefs::set_str(if kind == "skin" { "equippedSkin" } else { "equippedCape" }, &id);
                push_recent(kind, &id);
            }
        }
        cx.notify();
    }

    fn wear_skin(&mut self, lib: Lib, cx: &mut Context<Self>) {
        let variant = if lib.variant.eq_ignore_ascii_case("slim") { "slim" } else { "classic" };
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
        self.skin_task(None, move |a| async move { skins::activate_cape(&a, Some(&json!(id))).await }, cx);
    }

    fn hide_cape(&mut self, cx: &mut Context<Self>) {
        self.skin_task(None, |a| async move { skins::hide_cape(&a).await }, cx);
    }

    fn reset_skin(&mut self, cx: &mut Context<Self>) {
        self.skin_task(None, |a| async move { skins::reset_skin(&a).await }, cx);
    }

    fn toggle_favorite(&mut self, lib: &Lib, cx: &mut Context<Self>) {
        let r = cosmetics::update_cosmetic(&paths(), &json!({ "id": lib.id, "kind": lib.kind, "favorite": !lib.favorite }));
        self.status = match r {
            Ok(v) => js::or_empty(v.get("message")).into(),
            Err(e) => e.into(),
        };
        self.reload_library(cx);
    }

    /// Remove asks twice (the card shows "Delete?" first).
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
        let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some("Add".into()) });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(files))) = picked.await {
                let _ = this.update(cx, |this, cx| this.add_cosmetic_files(kind, files, cx));
            }
        })
        .detach();
    }
}

// ---- rendering -------------------------------------------------------------------------

fn card(shell: &Shell, lib: &Lib, i: usize, wearing: bool, cx: &mut Context<Shell>) -> impl IntoElement {
    let kind = if lib.kind == "cape" { "cape" } else { "skin" };
    let confirming = shell.skins.confirming.as_ref() == Some(&(lib.kind.clone(), lib.id.clone()));
    let (l1, l2, l3, l4) = (lib.clone(), lib.clone(), lib.clone(), lib.clone());
    let art = match shell.skins.previews.get(&lib.file_path) {
        Some(p) => img(p.clone()).w(px(150.)).h(px(170.)).object_fit(ObjectFit::Contain).into_any_element(),
        None => div().w(px(150.)).h(px(170.)).into_any_element(),
    };
    let builtin = lib.source == "builtin";
    let sub: SharedString = match lib.source.as_str() {
        "" => "".into(),
        "local" => "Imported".into(),
        s => s.to_string().into(),
    };
    div()
        .id(SharedString::from(format!("{kind}-card-{i}")))
        .debug_selector({
            let s = format!("{kind}-card-{i}");
            move || s.clone()
        })
        .relative()
        .flex_none()
        .w(px(150.))
        .rounded(px(8.))
        .bg(bg_panel())
        .border_1()
        .border_color(if wearing { accent() } else { line_subtle() })
        .overflow_hidden()
        .child(div().bg(bg_elevated()).child(art))
        .child(
            btn(format!("{kind}-star-{i}").into(), if lib.favorite { "\u{2605}" } else { "\u{2606}" }, lib.favorite, false)
                .absolute()
                .top(px(6.))
                .left(px(6.))
                .px(px(8.))
                .py(px(2.))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_favorite(&l1, cx))),
        )
        .children((!builtin).then(|| {
            btn(format!("{kind}-remove-{i}").into(), if confirming { "Delete?" } else { "\u{d7}" }, false, confirming)
                .absolute()
                .top(px(6.))
                .right(px(6.))
                .px(px(8.))
                .py(px(2.))
                .on_click(cx.listener(move |this, _, _, cx| this.remove_cosmetic(&l2, cx)))
        }))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .p(px(8.))
                .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).truncate().child(lib.title.clone()))
                .child(div().text_size(px(11.)).text_color(text_mute()).child(sub))
                .child(btn(format!("{kind}-view-{i}").into(), "3D view", false, false).on_click(cx.listener(move |this, _, _, cx| {
                    if l4.kind == "cape" {
                        this.skins.v3.cape = Some(PathBuf::from(&l4.file_path));
                        this.skins.v3.show_cape = true;
                        this.v3_render(cx);
                    } else {
                        this.v3_show(&l4, cx);
                    }
                })))
                .child(if wearing {
                    div().text_size(px(11.)).text_color(accent()).child("Wearing").into_any_element()
                } else {
                    let busy = shell.skins.busy;
                    div()
                        .when(busy, |d| d.opacity(0.4))
                        .child(btn(format!("{kind}-wear-{i}").into(), "Wear", true, false).on_click(cx.listener(move |this, _, _, cx| {
                            if this.skins.busy {
                                return;
                            }
                            if l3.kind == "cape" { this.wear_cape(l3.clone(), cx) } else { this.wear_skin(l3.clone(), cx) }
                        })))
                        .into_any_element()
                }),
        )
}

/// A short stable hash for cache file names.
fn fnv(s: &str) -> u64 {
    s.bytes().fold(1469598103934665603, |h, b| (h ^ b as u64).wrapping_mul(1099511628211))
}

fn viewer(shell: &Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    let v = &shell.skins.v3;
    let art = match &v.img {
        Some(p) => img(p.clone()).w(px(210.)).h(px(255.)).object_fit(ObjectFit::Contain).into_any_element(),
        None => div().w(px(210.)).h(px(255.)).flex().items_center().justify_center().text_size(px(12.)).text_color(text_mute()).child("Pick a skin with 3D view").into_any_element(),
    };
    let stage = div()
        .id("skin-3d")
        .debug_selector(|| "skin-3d".into())
        .flex_none()
        .w(px(210.))
        .h(px(255.))
        .cursor_pointer()
        .child(art)
        .on_mouse_down(MouseButton::Left, cx.listener(|this, ev: &MouseDownEvent, _, _| {
            this.skins.v3.drag_x = Some(f32::from(ev.position.x));
            this.skins.v3.drag_y = Some(f32::from(ev.position.y));
        }))
        .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
            if ev.pressed_button != Some(MouseButton::Left) {
                this.skins.v3.drag_x = None;
                this.skins.v3.drag_y = None;
                return;
            }
            let (x, y) = (f32::from(ev.position.x), f32::from(ev.position.y));
            if let (Some(lx), Some(ly)) = (this.skins.v3.drag_x, this.skins.v3.drag_y) {
                // About 6 px per 10 degrees sideways, 12 px per step up and down.
                let (dx, dy) = (((x - lx) / 6.0) as i32, ((y - ly) / 12.0) as i32);
                if dx != 0 || dy != 0 {
                    if dx != 0 {
                        this.skins.v3.drag_x = Some(x);
                    }
                    if dy != 0 {
                        this.skins.v3.drag_y = Some(y);
                    }
                    this.v3_turn(dx * 10, -dy * 10, cx);
                }
            }
        }));
    let auto = v.auto;
    let cape_on = v.show_cape;
    let mut side = div().flex().flex_col().gap(px(10.)).min_w_0();
    side = side
        .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child("3D preview"))
        .child(note(if v.title.is_empty() { "Turn your skin around and check it with a cape. Press 3D view on a card.".to_string() } else { format!("{} \u{b7} drag to turn", v.title) }))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .child(btn("v3-left".into(), "\u{25c0} Turn", false, false).on_click(cx.listener(|this, _, _, cx| this.v3_turn(-30, 0, cx))))
                .child(btn("v3-right".into(), "Turn \u{25b6}", false, false).on_click(cx.listener(|this, _, _, cx| this.v3_turn(30, 0, cx))))
                .child(btn("v3-auto".into(), if auto { "Stop turning" } else { "Auto-rotate" }, auto, false).on_click(cx.listener(move |this, _, _, cx| this.v3_auto(!auto, cx))))
                .child(btn("v3-cape".into(), if cape_on { "Cape on" } else { "Cape off" }, cape_on, false).on_click(cx.listener(move |this, _, _, cx| {
                    this.skins.v3.show_cape = !cape_on;
                    this.v3_render(cx);
                })))
                .child(btn("v3-reset".into(), "Reset view", false, false).on_click(cx.listener(|this, _, _, cx| {
                    this.skins.v3.yaw = 340;
                    this.skins.v3.pitch = 10;
                    this.v3_render(cx);
                }))),
        );
    div().flex().items_center().gap(px(18.)).p(px(14.)).rounded(px(8.)).bg(bg_panel()).border_1().border_color(line_subtle()).child(stage).child(side)
}

/// Remember what was worn last ("kind:id", newest first, 8 kept).
pub(crate) fn push_recent(kind: &str, id: &str) {
    let entry = format!("{kind}:{id}");
    let mut l: Vec<String> = crate::ui_prefs::get_str("recentCosmetics").split('|').filter(|x| !x.is_empty() && *x != entry).map(String::from).collect();
    l.insert(0, entry);
    l.truncate(8);
    crate::ui_prefs::set_str("recentCosmetics", &l.join("|"));
}

fn section_title(text: &'static str) -> impl IntoElement {
    div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(text)
}

pub fn render(shell: &mut Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    shell.ensure_skins(cx);
    let eq_skin = crate::ui_prefs::get_str("equippedSkin");
    let eq_cape = crate::ui_prefs::get_str("equippedCape");
    let who = shell.data.account.as_ref().map(|a| a.name.clone());

    let mut page = div().id("skins-page").debug_selector(|| "skins-page".into()).flex().flex_col().gap(px(18.)).pb(px(24.));
    page = page.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_size(px(22.)).font_weight(FontWeight::BOLD).child("Skins"))
                    .child(div().text_size(px(13.)).text_color(text_dim()).child(match &who {
                        Some(n) => format!("Signed in as {n}. Wear a saved skin or cape, or add your own PNG."),
                        None => "Sign in with Microsoft to wear skins and capes. You can still save PNGs here.".to_string(),
                    })),
            )
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(btn("skins-add-skin".into(), "Add skin", false, false).on_click(cx.listener(|this, _, _, cx| this.pick_cosmetic("skin", cx))))
                    .child(btn("skins-add-cape".into(), "Add cape", false, false).on_click(cx.listener(|this, _, _, cx| this.pick_cosmetic("cape", cx)))),
            ),
    );

    // 3D character
    page = page.child(viewer(shell, cx));

    // Skins
    let mut grid = div().flex().flex_wrap().gap(px(12.));
    let skins = shell.skins.skins.clone();
    for (i, s) in skins.iter().enumerate() {
        grid = grid.child(card(shell, s, i, eq_skin == s.id, cx));
    }
    // Recently worn: one click to wear again
    {
        let recent = crate::ui_prefs::get_str("recentCosmetics");
        let mut row = div().flex().flex_wrap().gap(px(8.));
        let mut any = false;
        for (n, e) in recent.split('|').filter(|x| !x.is_empty()).enumerate() {
            let Some((kind, id)) = e.split_once(':') else { continue };
            if kind == "skin" {
                if let Some(l) = shell.skins.skins.iter().find(|l| l.id == id).cloned() {
                    any = true;
                    row = row.child(btn(format!("recent-{n}").into(), format!("Skin · {}", l.title), false, false).on_click(cx.listener(move |this, _, _, cx| this.wear_skin(l.clone(), cx))));
                }
            } else if let Some(l) = shell.skins.capes.iter().find(|l| l.id == id).cloned() {
                any = true;
                row = row.child(btn(format!("recent-{n}").into(), format!("Cape · {}", l.title), false, false).on_click(cx.listener(move |this, _, _, cx| this.wear_cape(l.clone(), cx))));
            }
        }
        if any {
            page = page.child(section_title("Recent")).child(row);
        }
    }
    page = page.child(section_title("Your skins"));
    page = page.child(if skins.is_empty() { div().child(note("No saved skins yet. Add a skin PNG.")).into_any_element() } else { grid.into_any_element() });
    // Cape review: where your last cape submission stands (the core keeps it in cape-review.json)
    {
        let rv = xclient_core::cape_review::review_state(&crate::data::app_data().to_string_lossy());
        if let Some(st) = rv["status"].as_str() {
            let reason = rv["reason"].as_str().unwrap_or_default();
            let label = match st {
                "pending" => "Your cape is waiting for review.".to_string(),
                "approved" => "Your cape was approved.".to_string(),
                "denied" => format!("Your cape was not approved{}", if reason.is_empty() { String::new() } else { format!(": {reason}") }),
                "revoked" => format!("Your cape approval was withdrawn{}", if reason.is_empty() { String::new() } else { format!(": {reason}") }),
                other => format!("Cape review: {other}"),
            };
            page = page.child(note(label));
        }
    }
    if who.is_some() {
        page = page.child(div().flex().child(btn("skins-reset".into(), "Reset skin to default", false, true).on_click(cx.listener(|this, _, _, cx| this.reset_skin(cx)))));
    }

    // Capes
    let mut grid = div().flex().flex_wrap().gap(px(12.));
    let capes = shell.skins.capes.clone();
    for (i, c) in capes.iter().enumerate() {
        grid = grid.child(card(shell, c, i, eq_cape == c.id, cx));
    }
    page = page.child(section_title("Your capes"));
    page = page.child(if capes.is_empty() { div().child(note("No saved capes yet. Add a cape PNG.")).into_any_element() } else { grid.into_any_element() });

    // Browse SkinDex
    page = page.child(section_title("Browse SkinDex"));
    let cape_mode = shell.skins.dex_cape;
    let mut bar = div().flex().items_center().gap(px(8.));
    if let Some(input) = &shell.skins.dex_input {
        bar = bar.child(div().flex_1().child(input.clone()));
    }
    bar = bar
        .child(btn("dex-kind-skin".into(), "Skins", !cape_mode, false).on_click(cx.listener(|this, _, _, cx| {
            this.skins.dex_cape = false;
            cx.notify();
        })))
        .child(btn("dex-kind-cape".into(), "Capes", cape_mode, false).on_click(cx.listener(|this, _, _, cx| {
            this.skins.dex_cape = true;
            cx.notify();
        })))
        .child(btn("dex-player".into(), "Find player", false, false).on_click(cx.listener(|this, _, _, cx| this.dex_player(cx))))
        .child(btn("dex-search".into(), if shell.skins.dex_busy { "Searching\u{2026}" } else { "Search" }, true, false).on_click(cx.listener(|this, _, _, cx| this.dex_search(1, cx))));
    page = page.child(bar);
    if !shell.skins.dex_note.is_empty() {
        page = page.child(note(shell.skins.dex_note.clone()));
    }
    if !shell.skins.dex_items.is_empty() {
        let mut grid = div().flex().flex_wrap().gap(px(12.));
        for (i, it) in shell.skins.dex_items.iter().enumerate() {
            let id = js::or_empty(it.get("id"));
            let art = match shell.skins.dex_previews.get(&id) {
                Some(p) => img(p.clone()).w(px(150.)).h(px(170.)).object_fit(ObjectFit::Contain).into_any_element(),
                None => div().w(px(150.)).h(px(170.)).into_any_element(),
            };
            grid = grid.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.))
                    .p(px(10.))
                    .w(px(172.))
                    .rounded(px(8.))
                    .bg(bg_panel())
                    .border_1()
                    .border_color(line_subtle())
                    .child(art)
                    .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).max_w(px(150.)).overflow_hidden().child(js::or_empty(it.get("title"))))
                    .child(btn(format!("dex-save-{i}").into(), "Save", false, false).on_click(cx.listener(move |this, _, _, cx| this.dex_save(i, cx)))),
            );
        }
        page = page.child(grid);
        if shell.skins.dex_more {
            let next = shell.skins.dex_page + 1;
            page = page.child(div().flex().child(btn("dex-more".into(), "More", false, false).on_click(cx.listener(move |this, _, _, cx| this.dex_search(next, cx)))));
        }
    }

    // The account's own capes from Mojang
    if who.is_some() {
        page = page.child(section_title("Capes on your account"));
        match &shell.skins.profile {
            None => {
                page = page.child(note(if shell.skins.profile_loading { "Loading your account\u{2026}" } else { "Couldn't load your account's capes. Check your connection." }));
            }
            Some(p) => {
                let list: Vec<Value> = p.get("capes").and_then(Value::as_array).cloned().unwrap_or_default();
                if list.is_empty() {
                    page = page.child(note("This account has no Mojang capes."));
                }
                let mut row = div().flex().flex_col().gap(px(8.));
                for (i, c) in list.iter().enumerate() {
                    let (id, alias, active) = (js::or_empty(c.get("id")), js::or_empty(c.get("alias")), c.get("state") == Some(&json!("ACTIVE")));
                    let id2 = id.clone();
                    row = row.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .p(px(12.))
                            .rounded(px(8.))
                            .bg(bg_panel())
                            .border_1()
                            .border_color(if active { accent() } else { line_subtle() })
                            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(format!("{alias}{}", if active { " \u{b7} Wearing" } else { "" })))
                            .child(if active {
                                btn(format!("mojang-hide-{i}").into(), "Hide cape", false, false).on_click(cx.listener(|this, _, _, cx| this.hide_cape(cx))).into_any_element()
                            } else {
                                btn(format!("mojang-equip-{i}").into(), "Equip", true, false).on_click(cx.listener(move |this, _, _, cx| this.equip_mojang_cape(id2.clone(), cx))).into_any_element()
                            }),
                    );
                }
                page = page.child(row);
            }
        }
    }
    page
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
}
