//! The Shaders page (src/components/ShadersView.tsx): the packs in shaderpacks with the active
//! one marked, Iris install, add / remove packs, and a Modrinth search to download more.

use crate::data;
use crate::input::{InputEvent, TextInput};
use crate::mods::btn;
use crate::shell::Shell;
use crate::theme::*;
use gpui::{Context, Entity, FontWeight, IntoElement, PathPromptOptions, SharedString, div, prelude::*, relative, rgba};
use serde_json::{Value, json};
use std::time::Duration;
use xclient_core::{game_log, http, js, shaders};

#[derive(Clone, Debug, Default)]
pub struct Pack {
    pub name: String,
    pub size: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Hit {
    pub project_id: String,
    pub title: String,
    pub description: String,
    pub author: String,
    pub downloads: f64,
    /// featured_gallery, else the first gallery picture, else the icon.
    pub thumb: String,
}

pub struct ShadersState {
    pub loaded: bool,
    pub dir: String,
    pub packs: Vec<Pack>,
    pub active: Option<String>,
    pub iris: Option<String>,
    /// "Last launch: …" from the loader problem file, for this version.
    pub problem: Option<(String, String)>,
    pub busy: Option<String>,
    pub search: Entity<TextInput>,
    pub hits: Vec<Hit>,
    pub search_error: String,
    pub searching: bool,
    generation: u64,
}

impl ShadersState {
    pub fn new(cx: &mut Context<Shell>) -> Self {
        let search = cx.new(|cx| TextInput::new("Search Modrinth shaders\u{2026}", cx));
        cx.subscribe(&search, |this: &mut Shell, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Changed) {
                this.search_shaders(cx);
            }
        })
        .detach();
        Self {
            loaded: false,
            dir: String::new(),
            packs: vec![],
            active: None,
            iris: None,
            problem: None,
            busy: None,
            search,
            hits: vec![],
            search_error: String::new(),
            searching: false,
            generation: 0,
        }
    }
}

pub fn format_size(bytes: f64) -> String {
    if bytes <= 0.0 {
        return "Folder".into();
    }
    if bytes < 1024.0 * 1024.0 {
        return format!("{} KB", (bytes / 1024.0).round().max(1.0));
    }
    format!("{:.1} MB", bytes / (1024.0 * 1024.0))
}

pub fn format_downloads(n: f64) -> String {
    if n >= 1e6 {
        format!("{:.1}M", n / 1e6)
    } else if n >= 1e3 {
        format!("{:.1}K", n / 1e3)
    } else {
        js::number_to_string(n)
    }
}

/// Pack names carry versions and underscores; something friendlier for the card.
pub fn pretty_name(name: &str) -> String {
    let n = if name.to_lowercase().ends_with(".zip") { &name[..name.len() - 4] } else { name };
    n.replace(['_', '+'], " ").split_whitespace().collect::<Vec<_>>().join(" ")
}

/// encodeURIComponent for the query string.
fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn search_url(query: &str) -> String {
    let q = query.trim();
    format!(
        "https://api.modrinth.com/v2/search?query={}&limit=24&index={}&facets={}",
        encode(q),
        if q.is_empty() { "downloads" } else { "relevance" },
        encode(&json!([["project_type:shader"], ["categories:iris"]]).to_string())
    )
}

fn app() -> String {
    data::app_data().to_string_lossy().into_owned()
}

impl Shell {
    pub(crate) fn refresh_shaders(&mut self, cx: &mut Context<Self>) {
        let mc = self.data.profile().mc_version.clone();
        let st = &mut self.shaders;
        st.loaded = true;
        match shaders::list_shaders(&app()) {
            Ok(v) => {
                st.dir = js::or_empty(v.get("dir"));
                st.packs = v.get("packs").and_then(Value::as_array).map(|a| a.iter().map(|p| Pack { name: js::or_empty(p.get("name")), size: js::to_number(p.get("size")) }).collect()).unwrap_or_default();
                st.active = Some(js::or_empty(v.get("active"))).filter(|s| !s.is_empty());
                st.iris = v.get("loader").and_then(|l| l.get("iris")).and_then(Value::as_str).filter(|s| !s.is_empty()).map(String::from);
                st.problem = v
                    .get("loaderProblem")
                    .filter(|p| js::or_empty(p.get("mcVersion")) == mc)
                    .map(|p| (js::or_empty(p.get("mcVersion")), js::or_empty(p.get("message"))));
            }
            Err(e) => {
                st.packs.clear();
                self.status = e.into();
            }
        }
        cx.notify();
    }

    /// Search Modrinth 300 ms after the last keystroke (an empty query lists the most downloaded).
    pub(crate) fn search_shaders(&mut self, cx: &mut Context<Self>) {
        self.shaders.generation += 1;
        let generation = self.shaders.generation;
        let query = self.shaders.search.read(cx).text().to_string();
        // Tests never reach Modrinth.
        if cfg!(test) {
            return;
        }
        self.shaders.searching = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(300)).await;
            if this.update(cx, |this, _| this.shaders.generation != generation).unwrap_or(true) {
                return;
            }
            let url = search_url(&query);
            let task = http::runtime().spawn(async move { http::get_json_following(&url, &[("User-Agent".into(), "X-Client (native launcher)".into()), ("Accept".into(), "application/json".into())]).await });
            let r = task.await.unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |this, cx| {
                if this.shaders.generation != generation {
                    return;
                }
                this.shaders.searching = false;
                match r {
                    Ok(v) => {
                        this.shaders.hits = v
                            .get("hits")
                            .and_then(Value::as_array)
                            .map(|a| {
                                a.iter()
                                    .map(|h| Hit {
                                        project_id: js::or_empty(h.get("project_id")),
                                        title: js::or_empty(h.get("title")),
                                        description: js::or_empty(h.get("description")),
                                        author: js::or_empty(h.get("author")),
                                        downloads: js::to_number(h.get("downloads")),
                                        thumb: [js::or_empty(h.get("featured_gallery")), h.get("gallery").and_then(Value::as_array).and_then(|g| g.first()).map(|v| js::or_empty(Some(v))).unwrap_or_default(), js::or_empty(h.get("icon_url"))].into_iter().find(|s| !s.is_empty()).unwrap_or_default(),
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        this.shaders.search_error.clear();
                    }
                    Err(e) => this.shaders.search_error = format!("Modrinth search failed ({e})"),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn select_shader(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        self.status = match shaders::set_active_shader(&app(), name.as_deref()) {
            Ok(r) => js::or_empty(r.get("message")).into(),
            Err(e) => e.into(),
        };
        crate::applog::info(&self.status);
        self.refresh_shaders(cx);
    }

    fn add_shader_packs(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some("Add shader packs".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let _ = this.update(cx, |this, cx| this.add_shader_files(paths, cx));
        })
        .detach();
    }

    pub(crate) fn add_shader_files(&mut self, paths: Vec<std::path::PathBuf>, cx: &mut Context<Self>) {
        let files: Vec<Value> = paths.iter().map(|p| json!(p.to_string_lossy())).collect();
        self.status = match shaders::add_shader_files(&app(), &files) {
            Ok(added) if added.is_empty() => "Only .zip shader packs can be added".into(),
            Ok(added) => format!("Added {} shader pack{}", added.len(), if added.len() == 1 { "" } else { "s" }).into(),
            Err(e) => e.into(),
        };
        self.refresh_shaders(cx);
    }

    fn remove_shader(&mut self, name: String, cx: &mut Context<Self>) {
        let dir = self.shaders.dir.clone();
        let full = js::path_join(&dir, &name);
        if !std::path::Path::new(&full).exists() {
            self.status = "Shader pack not found".into();
            cx.notify();
            return;
        }
        let was_active = self.shaders.active.as_deref() == Some(name.as_str());
        self.shaders.busy = Some(name.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { trash(&full) }).await;
            let _ = this.update(cx, |this, cx| {
                this.shaders.busy = None;
                this.status = match r {
                    Ok(()) => {
                        if was_active {
                            let _ = shaders::set_active_shader(&app(), None);
                        }
                        format!("Moved {name} to the Recycle Bin").into()
                    }
                    Err(e) => e.into(),
                };
                this.refresh_shaders(cx);
            });
        })
        .detach();
    }

    fn install_iris(&mut self, cx: &mut Context<Self>) {
        let p = self.data.profile().clone();
        self.shaders.busy = Some("iris".into());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let (mc, loader) = (p.mc_version.clone(), p.loader.clone());
            let task = http::runtime().spawn(crate::game::off_thread(
                move || async move {
                    let root = shaders::game_root(&app())?;
                    let mut log = |l: String| game_log::log(&l, "info");
                    shaders::ensure_shader_loader(&root, Some(&json!(mc)), Some(&json!(loader)), true, &mut log).await.map_err(|e| match e { shaders::LoaderError::Cancelled => "Cancelled".to_string(), shaders::LoaderError::Fs(m) => m })
                },
                Err,
            ));
            let r = task.await.unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |this, cx| {
                this.shaders.busy = None;
                this.status = match r {
                    Ok(v) if js::truthy(v.get("ok")) => format!("Iris and Sodium are ready for {}. Every shader pack will work.", p.mc_version).into(),
                    Ok(v) => {
                        let m = js::or_empty(v.get("message"));
                        if m.is_empty() { "Couldn't install Iris".into() } else { m.into() }
                    }
                    Err(e) => e.into(),
                };
                crate::applog::info(&this.status);
                this.refresh_shaders(cx);
            });
        })
        .detach();
    }

    fn download_shader(&mut self, hit: Hit, then_use: bool, cx: &mut Context<Self>) {
        self.shaders.busy = Some(hit.project_id.clone());
        self.status = format!("Downloading {}\u{2026}", hit.title).into();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let id = hit.project_id.clone();
            let task = http::runtime().spawn(async move { shaders::download_shader(&app(), &id).await });
            let r = task.await.unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |this, cx| {
                this.shaders.busy = None;
                match r {
                    Err(e) => {
                        this.status = e.into();
                        this.refresh_shaders(cx);
                    }
                    Ok(v) => {
                        this.status = js::or_empty(v.get("message")).into();
                        let name = js::or_empty(v.get("name"));
                        if js::truthy(v.get("ok")) && !name.is_empty() && then_use {
                            this.select_shader(Some(name), cx);
                        } else {
                            this.refresh_shaders(cx);
                        }
                    }
                }
            });
        })
        .detach();
    }
}

/// shell.trashItem: to the Recycle Bin, not deleted.
fn trash(path: &str) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    let script = "Add-Type -AssemblyName Microsoft.VisualBasic; $p = $env:XC_TRASH; if (Test-Path -LiteralPath $p -PathType Container) { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteDirectory($p, 'OnlyErrorDialogs', 'SendToRecycleBin') } else { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($p, 'OnlyErrorDialogs', 'SendToRecycleBin') }";
    let out = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("XC_TRASH", path)
        .creation_flags(0x0800_0000)
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

fn open_folder(dir: &str) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer.exe").arg(dir).creation_flags(0x0800_0000).spawn();
}

/// The pack's own picture (pack.png in the zip or folder), cached as a small PNG; None when it has none.
fn pack_icon(dir: &str, name: &str) -> Option<std::path::PathBuf> {
    let cache = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("xclient-rs").join("shader-icons");
    let key: u64 = name.bytes().fold(1469598103934665603, |h, b| (h ^ b as u64).wrapping_mul(1099511628211));
    let (png, none) = (cache.join(format!("{key:016x}.png")), cache.join(format!("{key:016x}.none")));
    if png.is_file() {
        return Some(png);
    }
    if none.is_file() || cfg!(test) {
        return None;
    }
    std::fs::create_dir_all(&cache).ok()?;
    let src = std::path::Path::new(dir).join(name);
    let bytes = if src.is_dir() {
        std::fs::read(src.join("pack.png")).ok()
    } else {
        use std::io::Read;
        let mut z = zip::ZipArchive::new(std::fs::File::open(&src).ok()?).ok()?;
        let mut f = z.by_name("pack.png").ok()?;
        let mut v = vec![];
        f.read_to_end(&mut v).ok().map(|_| v)
    };
    let img = bytes.and_then(|b| image::load_from_memory(&b).ok());
    match img {
        Some(i) => {
            i.resize(180, 180, image::imageops::FilterType::Triangle).save_with_format(&png, image::ImageFormat::Png).ok()?;
            Some(png)
        }
        None => {
            let _ = std::fs::write(none, b"");
            None
        }
    }
}

/// `.shaders-grid`: `repeat(auto-fill, minmax(200px, 1fr))`, gap 12 → (columns, card width).
fn grid_cols(shell: &Shell) -> (usize, f32) {
    let inner = shell.viewport.0 / ui_scale() - SIDEBAR_W - 45.0;
    let cols = (((inner + 12.0) / 212.0).floor() as usize).max(1);
    (cols, ((inner - 12.0 * (cols as f32 - 1.0)) / cols as f32).floor())
}

fn rows(cols: usize, cards: Vec<gpui::AnyElement>) -> gpui::Div {
    let mut grid = div().flex().flex_col().gap(px(12.)).w_full();
    let mut it = cards.into_iter().peekable();
    while it.peek().is_some() {
        let mut row = div().flex().gap(px(12.));
        for c in it.by_ref().take(cols) {
            row = row.child(c);
        }
        grid = grid.child(row);
    }
    grid
}

/// `.shaders-card`.
fn card(id: String, w: f32, active: bool) -> gpui::Stateful<gpui::Div> {
    let sel = id.clone();
    div()
        .id(SharedString::from(id))
        .debug_selector(move || sel.clone())
        .group("shader-card")
        .relative()
        .w(px(w))
        .flex_none()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(px(R_MD))
        .bg(bg_panel())
        .border_1()
        .border_color(if active { accent() } else { line() })
}

/// `.shaders-thumb`: 16:9, the picture or a big pixel-font letter on the accent glow.
fn thumb(w: f32, letter: &str, off: bool, badge: bool, pic: Option<std::path::PathBuf>) -> impl IntoElement {
    let base = div().relative().w_full().h(px((w * 9.0 / 16.0).floor())).flex_none().flex().items_center().justify_center().overflow_hidden();
    let base = if off {
        base.bg(bg_void())
    } else {
        base.bg(gpui::linear_gradient(160., gpui::linear_color_stop(bg_elevated(), 0.), gpui::linear_color_stop(bg_void(), 0.75)))
            .child(div().absolute().inset_0().bg(gpui::linear_gradient(150., gpui::linear_color_stop(accent_a(0.22), 0.), gpui::linear_color_stop(accent_a(0.0), 0.55))))
    };
    base.child(match pic {
        Some(p) => gpui::img(p).absolute().inset_0().size_full().object_fit(gpui::ObjectFit::Cover).into_any_element(),
        None => div()
            .relative()
            .font_family(crate::ui::DISPLAY)
            .font_weight(FontWeight::BOLD)
            .text_size(crate::ui::rem(if off { 1.1 } else { 2.0 }))
            .text_color(if off { text_mute() } else { rgba(0xffffffd9) })
            .child(letter.to_string())
            .into_any_element(),
    })
    .when(badge, |d| d.child(div().absolute().top(px(8.)).left(px(8.)).px(px(8.)).py(px(2.)).rounded(px(R_SM)).bg(accent()).text_color(on_accent()).text_size(crate::ui::rem(0.7)).font_weight(FontWeight::BOLD).child("Active")))
}

/// `.shaders-meta`.
fn meta(w: f32, title: String, sub: String) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .px(px(10.))
        .pt(px(9.))
        .pb(px(6.))
        .min_w_0()
        .child(div().w(px(w - 22.)).text_size(crate::ui::rem(0.88)).font_weight(FontWeight::SEMIBOLD).text_color(text()).truncate().child(title))
        .child(div().text_size(crate::ui::rem(0.75)).text_color(text_mute()).child(sub))
}

/// `.shots-day-label` (+ its count pill).
pub(crate) fn heading(label: impl Into<SharedString>, count: Option<usize>) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .font_family(crate::ui::DISPLAY)
        .text_size(crate::ui::rem(0.95))
        .font_weight(FontWeight::BOLD)
        .text_color(text())
        .child(label.into())
        .children(count.map(|n| div().px(px(8.)).py(px(1.)).rounded(px(R_SM)).bg(accent_soft()).text_color(accent_bright()).font_family(crate::ui::BODY).text_size(crate::ui::rem(0.72)).font_weight(FontWeight::SEMIBOLD).child(n.to_string())))
}

/// .shots-head: the page note and folder on the left, its buttons on the right.
pub(crate) fn page_head(text: &'static str, dir: &str, actions: gpui::Div) -> gpui::Div {
    div()
        .flex()
        .flex_wrap()
        .items_end()
        .justify_between()
        .gap(px(16.))
        .child(
            div()
                .flex()
                .flex_col()
                .items_start()
                .child(div().max_w(px(430.)).text_size(crate::ui::rem(0.88)).line_height(relative(1.45)).text_color(text_mute()).child(text))
                .children((!dir.is_empty()).then(|| {
                    div()
                        .mt(px(8.))
                        .px(px(9.))
                        .py(px(3.))
                        .rounded(px(R_XS))
                        .border_1()
                        .border_color(line())
                        .bg(bg_panel())
                        .font_family("Consolas")
                        .text_size(crate::ui::rem(0.75))
                        .text_color(text_dim())
                        .whitespace_nowrap()
                        .child(dir.to_string())
                })),
        )
        .child(actions)
}

pub(crate) fn count_note(t: impl Into<SharedString>) -> impl IntoElement {
    div().flex_none().mr(px(4.)).text_size(crate::ui::rem(0.82)).text_color(text_mute()).whitespace_nowrap().child(t.into())
}

pub fn render(shell: &mut Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    if !shell.shaders.loaded {
        shell.refresh_shaders(cx);
        shell.search_shaders(cx);
    }
    let (cols, card_w) = grid_cols(shell);
    shell.ensure_images(shell.shaders.hits.iter().map(|h| h.thumb.clone()).collect(), 480, cx);
    let pics = &shell.mods.icons;
    let st = &shell.shaders;
    let p = shell.data.profile();
    let fabric = matches!(p.loader.to_lowercase().as_str(), "fabric" | "quilt");
    let active_label = st.active.as_deref().map(pretty_name).unwrap_or_else(|| "Off".into());

    let mut actions = div().flex().flex_none().items_center().gap(px(8.)).child(count_note(format!("Active: {active_label}")));
    if fabric {
        actions = match &st.iris {
            Some(_) => actions.child(count_note("Iris installed")),
            None => actions.child(
                btn("install-iris".into(), if st.busy.as_deref() == Some("iris") { "Installing Iris..." } else { "Install Iris" }, true, false)
                    .when(st.busy.as_deref() == Some("iris"), |d| d.opacity(0.42).cursor_default())
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.shaders.busy.is_none() {
                            this.install_iris(cx)
                        }
                    })),
            ),
        };
    }
    actions = actions
        .child(btn("open-shaders-folder".into(), "Open folder", false, false).on_click(cx.listener(move |this, _, _, _| open_folder(&this.shaders.dir.clone()))))
        .child(btn("add-shaders".into(), "Add packs", true, false).on_click(cx.listener(|this, _, _, cx| this.add_shader_packs(cx))));

    let mut page = div().flex().flex_col().gap(px(20.)).pr(px(4.)).child(page_head("Pick a shader pack and it loads the next time you launch. Shaders run on Iris: press Install Iris once and every pack works. Add .zip packs with Add packs.", &st.dir, actions));

    let banner = |t: String| div().px(px(14.)).py(px(10.)).rounded(px(R_SM)).bg(accent_soft()).border_1().border_color(line_accent()).text_size(crate::ui::rem(0.85)).text_color(text_dim()).child(t);
    if !fabric {
        page = page.child(banner(format!(
            "Shaders run through Iris, which needs a Fabric profile. This profile uses {} on {}, so packs won't load until you switch it to Fabric.",
            if p.loader.is_empty() { "no loader" } else { &p.loader },
            p.mc_version
        )));
    } else if st.active.is_some() {
        if let Some((_, msg)) = &st.problem {
            page = page.child(banner(format!("Last launch: {msg}")));
        } else if st.iris.is_none() {
            page = page.child(banner(format!("Iris for {} gets downloaded the next time you press Play.", p.mc_version)));
        }
    }

    // Installed.
    let off = st.active.is_none();
    let mut cards: Vec<gpui::AnyElement> = vec![card("shader-off".into(), card_w, off)
        .cursor_pointer()
        .hover(|s| s.border_color(if off { accent() } else { line_accent() }).bg(bg_elevated()))
        .on_click(cx.listener(|this, _, _, cx| this.select_shader(None, cx)))
        .child(thumb(card_w, "Off", true, false, None))
        .child(meta(card_w, "No shaders".into(), "Vanilla lighting".into()))
        .into_any_element()];
    for (n, pack) in st.packs.iter().enumerate() {
        let active = st.active.as_deref() == Some(pack.name.as_str());
        let (pick, rm) = (pack.name.clone(), pack.name.clone());
        let letter = pretty_name(&pack.name).chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
        let busy = st.busy.as_deref() == Some(pack.name.as_str());
        cards.push(
            card(format!("pack-{n}"), card_w, active)
                .cursor_pointer()
                .hover(|s| s.border_color(if active { accent() } else { line_accent() }).bg(bg_elevated()))
                .on_click(cx.listener(move |this, _, _, cx| this.select_shader(Some(pick.clone()), cx)))
                .child(thumb(card_w, &letter, false, active, pack_icon(&st.dir, &pack.name)))
                .child(meta(card_w, pretty_name(&pack.name), format_size(pack.size)))
                .child(
                    div()
                        .id(SharedString::from(format!("remove-pack-{n}")))
                        .debug_selector(move || format!("remove-pack-{n}"))
                        .absolute()
                        .top(px(6.))
                        .right(px(6.))
                        .size(px(28.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(R_XS))
                        .border_1()
                        .border_color(line())
                        .bg(rgba(0x08080ac2))
                        .cursor_pointer()
                        .opacity(0.)
                        .group_hover("shader-card", |s| s.opacity(if busy { 0.5 } else { 1. }))
                        .child(crate::svgimg::icon(r#"<path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3"/>"#, 15., text_dim(), 1., false))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            if this.shaders.busy.is_none() {
                                this.remove_shader(rm.clone(), cx)
                            }
                        })),
                )
                .into_any_element(),
        );
    }
    let mut installed = div().flex().flex_col().gap(px(10.)).child(heading("Installed", Some(st.packs.len()))).child(rows(cols, cards));
    if st.loaded && st.packs.is_empty() {
        installed = installed.child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .px(px(20.))
                .py(px(28.))
                .rounded(px(R_MD))
                .border_1()
                .border_dashed()
                .border_color(line_strong())
                .bg(bg_panel())
                .child(div().text_size(crate::ui::rem(0.9)).font_weight(FontWeight::SEMIBOLD).text_color(text()).child("No shader packs yet"))
                .child(div().text_size(crate::ui::rem(0.82)).text_color(text_dim()).child("Download one below, or add a .zip with Add packs.")),
        );
    }
    page = page.child(installed);

    // Get shaders.
    let mut get = div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(div().flex().items_center().justify_between().gap(px(12.)).child(heading("Get shaders", None)).child(div().w(px(280.)).flex().flex_col().child(st.search.clone())));
    if !st.search_error.is_empty() {
        get = get.child(div().px(px(20.)).py(px(20.)).rounded(px(R_MD)).border_1().border_dashed().border_color(line_strong()).bg(bg_panel()).text_center().text_size(crate::ui::rem(0.85)).text_color(text_dim()).child(st.search_error.clone()));
    }
    let mut hit_cards: Vec<gpui::AnyElement> = vec![];
    for (n, hit) in st.hits.iter().enumerate() {
        let working = st.busy.as_deref() == Some(hit.project_id.as_str());
        let (h1, h2) = (hit.clone(), hit.clone());
        let pic = pics.get(&hit.thumb).cloned().flatten();
        hit_cards.push(
            card(format!("hit-{n}"), card_w, false)
                .child(thumb(card_w, &hit.title.chars().next().map(|c| c.to_string()).unwrap_or_default(), false, false, pic))
                .child(meta(card_w, hit.title.clone(), format!("{}{} downloads", if hit.author.is_empty() { String::new() } else { format!("{} \u{b7} ", hit.author) }, format_downloads(hit.downloads))))
                .child(div().px(px(10.)).h(crate::ui::rem(0.79 * 1.38 * 2.0)).overflow_hidden().text_size(crate::ui::rem(0.79)).line_height(relative(1.38)).text_color(text_dim()).child(hit.description.clone()))
                .child(div().flex_grow())
                .child(
                    div()
                        .flex()
                        .gap(px(6.))
                        .p(px(10.))
                        .child(btn(format!("dl-{n}").into(), "Download", false, false).flex_1().when(working, |d| d.opacity(0.42)).on_click(cx.listener(move |this, _, _, cx| {
                            if this.shaders.busy.is_none() {
                                this.download_shader(h1.clone(), false, cx)
                            }
                        })))
                        .child(btn(format!("use-{n}").into(), if working { "Getting\u{2026}" } else { "Use" }, true, false).flex_1().when(working, |d| d.opacity(0.42)).on_click(cx.listener(move |this, _, _, cx| {
                            if this.shaders.busy.is_none() {
                                this.download_shader(h2.clone(), true, cx)
                            }
                        }))),
                )
                .into_any_element(),
        );
    }
    get = get.child(rows(cols, hit_cards));
    if st.searching && st.hits.is_empty() && st.search_error.is_empty() {
        get = get.child(banner("Loading shaders\u{2026}".into()));
    }
    page.child(get)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_helpers() {
        assert_eq!(pretty_name("BSL_v8.2+Lite.zip"), "BSL v8.2 Lite");
        assert_eq!(format_size(0.0), "Folder");
        assert_eq!(format_size(100.0), "1 KB");
        assert_eq!(format_size(3.5 * 1024.0 * 1024.0), "3.5 MB");
        assert_eq!(format_downloads(950.0), "950");
        assert_eq!(format_downloads(12_300.0), "12.3K");
        assert_eq!(format_downloads(2_500_000.0), "2.5M");
    }

    #[test]
    fn search_url_like_the_react_view() {
        let u = search_url("  complementary ");
        assert!(u.starts_with("https://api.modrinth.com/v2/search?query=complementary&limit=24&index=relevance&facets="));
        assert!(u.ends_with("%5B%5B%22project_type%3Ashader%22%5D%2C%5B%22categories%3Airis%22%5D%5D"));
        assert!(search_url("").contains("index=downloads"));
    }
}
