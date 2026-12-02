//! The Shaders page (src/components/ShadersView.tsx): the packs in shaderpacks with the active
//! one marked, Iris install, add / remove packs, and a Modrinth search to download more.

use crate::data;
use crate::input::{InputEvent, TextInput};
use crate::mods::{btn, note};
use crate::shell::Shell;
use crate::theme::*;
use gpui::{Context, Entity, FontWeight, IntoElement, PathPromptOptions, SharedString, div, prelude::*, px};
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

fn card(id: String) -> gpui::Stateful<gpui::Div> {
    div().id(SharedString::from(id)).w(px(210.)).flex_none().flex().flex_col().gap(px(8.)).p(px(10.)).rounded(px(10.)).bg(bg_panel()).border_1()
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

fn thumb(letter: &str, badge: Option<&'static str>) -> impl IntoElement {
    thumb_with(letter, badge, None)
}

fn thumb_with(letter: &str, badge: Option<&'static str>, icon: Option<std::path::PathBuf>) -> impl IntoElement {
    div()
        .relative()
        .h(px(90.))
        .w_full()
        .rounded(px(8.))
        .bg(bg_elevated())
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(28.))
        .font_weight(FontWeight::BOLD)
        .text_color(text_mute())
        .overflow_hidden()
        .child(match icon {
            Some(p) => gpui::img(p).size_full().object_fit(gpui::ObjectFit::Cover).into_any_element(),
            None => div().child(letter.to_string()).into_any_element(),
        })
        .children(badge.map(|b| div().absolute().top(px(6.)).right(px(6.)).px(px(6.)).py(px(1.)).rounded(px(4.)).bg(accent()).text_color(on_accent()).text_size(px(10.)).child(b)))
}

fn heading(label: &'static str, count: Option<usize>) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(text_dim())
        .child(label)
        .children(count.map(|n| div().text_color(text_mute()).child(n.to_string())))
}

pub fn render(shell: &mut Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    if !shell.shaders.loaded {
        shell.refresh_shaders(cx);
        shell.search_shaders(cx);
    }
    let st = &shell.shaders;
    let p = shell.data.profile();
    let fabric = matches!(p.loader.to_lowercase().as_str(), "fabric" | "quilt");
    let active_label = st.active.as_deref().map(pretty_name).unwrap_or_else(|| "Off".into());

    let mut actions = div().flex().flex_none().items_center().gap(px(8.)).child(note(format!("Active: {active_label}")));
    if fabric {
        actions = match &st.iris {
            Some(_) => actions.child(note("Iris installed")),
            None => actions.child(
                btn("install-iris".into(), if st.busy.as_deref() == Some("iris") { "Installing Iris..." } else { "Install Iris" }, true, false)
                    .when(st.busy.as_deref() == Some("iris"), |d| d.opacity(0.6).cursor_default())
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

    let mut page = div().flex().flex_col().gap(px(14.)).child(
        div()
            .flex()
            .items_start()
            .justify_between()
            .gap(px(16.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(div().text_size(px(13.)).text_color(text_dim()).child("Pick a shader pack and it loads the next time you launch. Shaders run on Iris: press Install Iris once and every pack works. Add .zip packs with Add packs."))
                    .children((!st.dir.is_empty()).then(|| div().text_size(px(11.)).text_color(text_mute()).truncate().child(st.dir.clone()))),
            )
            .child(actions),
    );

    let banner = |t: String| div().px(px(12.)).py(px(8.)).rounded(px(8.)).bg(bg_elevated()).border_1().border_color(line()).text_size(px(12.)).text_color(text_dim()).child(t);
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
    let mut grid = div().flex().flex_wrap().gap(px(10.));
    let off = st.active.is_none();
    grid = grid.child(
        card("shader-off".into())
            .debug_selector(|| "shader-off".into())
            .border_color(if off { accent() } else { line_subtle() })
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| this.select_shader(None, cx)))
            .child(thumb("Off", None))
            .child(div().flex().flex_col().child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("No shaders")).child(note("Vanilla lighting"))),
    );
    for (n, pack) in st.packs.iter().enumerate() {
        let active = st.active.as_deref() == Some(pack.name.as_str());
        let (pick, rm) = (pack.name.clone(), pack.name.clone());
        let letter = pretty_name(&pack.name).chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
        grid = grid.child(
            card(format!("pack-{n}"))
                .debug_selector(move || format!("pack-{n}"))
                .border_color(if active { accent() } else { line_subtle() })
                .cursor_pointer()
                .on_click(cx.listener(move |this, _, _, cx| this.select_shader(Some(pick.clone()), cx)))
                .child(thumb_with(&letter, active.then_some("Active"), pack_icon(&st.dir, &pack.name)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(6.))
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).truncate().child(pretty_name(&pack.name)))
                                .child(note(format_size(pack.size))),
                        )
                        .child(
                            btn(format!("remove-pack-{n}").into(), "Remove", false, true)
                                .when(st.busy.as_deref() == Some(pack.name.as_str()), |d| d.opacity(0.5))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.remove_shader(rm.clone(), cx)
                                })),
                        ),
                ),
        );
    }
    page = page.child(heading("Installed", Some(st.packs.len()))).child(grid);
    if st.loaded && st.packs.is_empty() {
        page = page.child(note("No shader packs yet. Download one below, or add a .zip."));
    }

    // Get shaders.
    page = page.child(
        div().flex().items_center().justify_between().gap(px(12.)).child(heading("Get shaders", None)).child(div().w(px(280.)).child(st.search.clone())),
    );
    if !st.search_error.is_empty() {
        page = page.child(div().text_size(px(12.)).text_color(danger()).child(st.search_error.clone()));
    }
    let mut hits = div().flex().flex_wrap().gap(px(10.));
    for (n, hit) in st.hits.iter().enumerate() {
        let working = st.busy.as_deref() == Some(hit.project_id.as_str());
        let (h1, h2) = (hit.clone(), hit.clone());
        let desc: String = hit.description.chars().take(110).collect();
        hits = hits.child(
            card(format!("hit-{n}"))
                .border_color(line_subtle())
                .child(thumb(&hit.title.chars().next().map(|c| c.to_string()).unwrap_or_default(), None))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).truncate().child(hit.title.clone()))
                        .child(note(format!("{}{} downloads", if hit.author.is_empty() { String::new() } else { format!("{} \u{b7} ", hit.author) }, format_downloads(hit.downloads)))),
                )
                .child(div().text_size(px(11.)).text_color(text_dim()).child(desc))
                .child(
                    div()
                        .flex()
                        .gap(px(6.))
                        .child(btn(format!("dl-{n}").into(), "Download", false, false).when(working, |d| d.opacity(0.5)).on_click(cx.listener(move |this, _, _, cx| {
                            if this.shaders.busy.is_none() {
                                this.download_shader(h1.clone(), false, cx)
                            }
                        })))
                        .child(btn(format!("use-{n}").into(), if working { "Getting\u{2026}" } else { "Use" }, true, false).when(working, |d| d.opacity(0.6)).on_click(cx.listener(move |this, _, _, cx| {
                            if this.shaders.busy.is_none() {
                                this.download_shader(h2.clone(), true, cx)
                            }
                        }))),
                ),
        );
    }
    page = page.child(hits);
    if st.searching && st.hits.is_empty() && st.search_error.is_empty() {
        page = page.child(note("Loading shaders\u{2026}"));
    }
    page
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
