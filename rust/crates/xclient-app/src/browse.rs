//! Browse Mods (src/components/ModBrowser.tsx, data/modrinth.ts, data/categories.ts): source and
//! category chips, the top bar's search, curated CurseForge / Fabric entries plus live Modrinth
//! results (50 at a time), and Install / Installed. Installing is useLibrary's installMod:
//! the item joins the profile, Modrinth downloads it with its dependencies into the game's mods
//! folder (or a resource pack into resourcepacks), and the library points at the files.

use crate::data;
use crate::library;
use crate::mods::{btn, note};
use crate::shell::Shell;
use crate::theme::*;
use crate::ui::DISPLAY;
use gpui::{Context, FontWeight, IntoElement, ObjectFit, SharedString, div, img, prelude::*, relative, rgb, rgba};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::sync::LazyLock;
use std::time::Duration;
use xclient_core::{game_log, http, js, library_sync, mod_download, mod_ops};

const PAGE_SIZE: usize = 50;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    All,
    Modrinth,
    CurseForge,
    Fabric,
}

impl Source {
    const ALL: [Source; 4] = [Source::All, Source::Modrinth, Source::CurseForge, Source::Fabric];
    fn label(self) -> &'static str {
        match self {
            Source::All => "All Sources",
            Source::Modrinth => "Modrinth",
            Source::CurseForge => "CurseForge",
            Source::Fabric => "Fabric",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Source::All => "all",
            Source::Modrinth => "modrinth",
            Source::CurseForge => "curseforge",
            Source::Fabric => "fabric",
        }
    }
}

pub struct Category {
    pub id: &'static str,
    pub label: &'static str,
    pub source: &'static str,
    pub modrinth_slug: Option<&'static str>,
    pub resource_pack: bool,
}

const fn cat(id: &'static str, label: &'static str, source: &'static str, slug: Option<&'static str>) -> Category {
    Category { id, label, source, modrinth_slug: slug, resource_pack: false }
}

pub const CATEGORIES: [Category; 24] = [
    Category { id: "mr-resourcepacks", label: "Resource Packs", source: "modrinth", modrinth_slug: None, resource_pack: true },
    cat("mr-optimization", "Optimization", "modrinth", Some("optimization")),
    cat("mr-utility", "Utility", "modrinth", Some("utility")),
    cat("mr-decoration", "Decoration", "modrinth", Some("decoration")),
    cat("mr-magic", "Magic", "modrinth", Some("magic")),
    cat("mr-adventure", "Adventure", "modrinth", Some("adventure")),
    cat("mr-technology", "Technology", "modrinth", Some("technology")),
    cat("mr-library", "Library", "modrinth", Some("library")),
    cat("mr-misc", "Miscellaneous", "modrinth", Some("misc")),
    cat("mr-qosl", "QoL", "modrinth", Some("utility")),
    cat("cf-performance", "Performance", "curseforge", None),
    cat("cf-map-info", "Map & Information", "curseforge", None),
    cat("cf-cosmetic", "Cosmetic", "curseforge", None),
    cat("cf-armor", "Armor & Tools", "curseforge", None),
    cat("cf-world-gen", "World Gen", "curseforge", None),
    cat("cf-storage", "Storage", "curseforge", None),
    cat("cf-magic", "Magic & Spells", "curseforge", None),
    cat("cf-player", "Player Transport", "curseforge", None),
    cat("fb-api", "Fabric API", "fabric", None),
    cat("fb-sodium", "Rendering", "fabric", None),
    cat("fb-hud", "HUD & Overlay", "fabric", None),
    cat("fb-controls", "Controls", "fabric", None),
    cat("fb-visual", "Visual Tweaks", "fabric", None),
    cat("fb-audio", "Audio", "fabric", None),
];

/// CatalogMod.
#[derive(Clone, Debug, Default)]
pub struct CatalogMod {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub source: String,
    pub kind: String,
    pub categories: Vec<String>,
    pub downloads: f64,
    pub versions: Vec<String>,
    pub loaders: Vec<String>,
    pub client_side: String,
    /// Modrinth icon_url (empty: the initial is shown).
    pub icon_url: String,
}

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).map(|a| a.iter().map(|x| js::or_empty(Some(x))).collect()).unwrap_or_default()
}

static CURATED: LazyLock<Vec<CatalogMod>> = LazyLock::new(|| {
    let v: Value = serde_json::from_str(include_str!("curated_mods.json")).unwrap_or(Value::Null);
    v.as_array()
        .map(|a| {
            a.iter()
                .map(|m| CatalogMod {
                    id: js::or_empty(m.get("id")),
                    slug: js::or_empty(m.get("slug")),
                    title: js::or_empty(m.get("title")),
                    description: js::or_empty(m.get("description")),
                    source: js::or_empty(m.get("source")),
                    kind: "mod".into(),
                    categories: strings(m.get("categories")),
                    downloads: js::to_number(m.get("downloads")),
                    versions: strings(m.get("versions")),
                    loaders: strings(m.get("loaders")),
                    client_side: js::or_empty(m.get("clientSide")),
                    icon_url: js::or_empty(m.get("iconUrl")),
                })
                .collect()
        })
        .unwrap_or_default()
});

pub struct BrowseState {
    pub source: Source,
    pub category: Option<&'static str>,
    pub mods: Vec<CatalogMod>,
    pub total: usize,
    pub loading: bool,
    pub loading_more: bool,
    pub error: String,
    pub installing: HashSet<String>,
    /// Built-in optimizers turned on from the suggestions this session.
    pub optimizers_on: HashSet<String>,
    /// What the last search was for; a different key starts a new one.
    key: String,
    generation: u64,
}

impl Default for BrowseState {
    fn default() -> Self {
        Self {
            source: Source::All,
            category: None,
            mods: vec![],
            total: 0,
            loading: false,
            loading_more: false,
            error: String::new(),
            installing: HashSet::new(),
            optimizers_on: HashSet::new(),
            key: String::new(),
            generation: 0,
        }
    }
}

impl BrowseState {
    fn category_def(&self) -> Option<&'static Category> {
        CATEGORIES.iter().find(|c| Some(c.id) == self.category)
    }
    fn browsing_resource_packs(&self) -> bool {
        self.category_def().is_some_and(|c| c.resource_pack)
    }
    pub fn visible_categories(&self) -> Vec<&'static Category> {
        let all = self.source == Source::All;
        CATEGORIES
            .iter()
            .filter(|c| all || c.source == self.source.key())
            .filter(|c| !(matches!(self.source, Source::CurseForge | Source::Fabric) && c.resource_pack))
            .collect()
    }
}

/// encodeURIComponent.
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

/// searchModrinth's request: client-sided mods (or resource packs) for this version and loader.
pub fn search_url(query: &str, version: &str, loader: &str, category_slug: Option<&str>, resource_pack: bool, limit: usize, offset: usize) -> String {
    let mut facets: Vec<Vec<String>> = vec![vec![format!("project_type:{}", if resource_pack { "resourcepack" } else { "mod" })], vec![format!("versions:{version}")]];
    if !resource_pack {
        facets.push(vec!["client_side:required".into(), "client_side:optional".into()]);
        if !loader.is_empty() && loader != "vanilla" {
            facets.push(vec![format!("categories:{loader}")]);
        }
    }
    if let Some(slug) = category_slug {
        facets.push(vec![format!("categories:{slug}")]);
    }
    format!(
        "https://api.modrinth.com/v2/search?query={}&limit={limit}&offset={offset}&index=downloads&facets={}",
        encode(query.trim()),
        encode(&json!(facets).to_string())
    )
}

fn hit_to_mod(h: &Value, resource_pack: bool, version: &str) -> CatalogMod {
    let cats = strings(h.get("categories"));
    let pid = js::or_empty(h.get("project_id"));
    let versions: Vec<String> = strings(h.get("versions")).into_iter().take(8).collect();
    CatalogMod {
        id: format!("{}{pid}", if resource_pack { "mrrp-" } else { "mr-" }),
        slug: js::or_empty(h.get("slug")),
        title: js::or_empty(h.get("title")),
        description: js::or_empty(h.get("description")),
        source: "modrinth".into(),
        kind: if resource_pack { "resourcepack" } else { "mod" }.into(),
        categories: if resource_pack { std::iter::once("mr-resourcepacks".to_string()).chain(cats.iter().map(|c| format!("mr-{c}"))).collect() } else { cats.iter().map(|c| format!("mr-{c}")).collect() },
        downloads: js::to_number(h.get("downloads")),
        versions: if versions.is_empty() { vec![version.to_string()] } else { versions },
        loaders: if resource_pack { vec![] } else { cats.into_iter().filter(|c| ["fabric", "forge", "neoforge", "quilt", "liteloader"].contains(&c.as_str())).collect() },
        client_side: Some(js::or_empty(h.get("client_side"))).filter(|s| !s.is_empty()).unwrap_or("optional".into()),
        icon_url: js::or_empty(h.get("icon_url")),
    }
}

pub fn format_downloads(n: f64) -> String {
    if n >= 1e9 {
        format!("{:.1}B", n / 1e9)
    } else if n >= 1e6 {
        format!("{:.1}M", n / 1e6)
    } else if n >= 1e3 {
        format!("{:.1}K", n / 1e3)
    } else {
        js::number_to_string(n)
    }
}

impl Shell {
    fn browse_params(&self, cx: &gpui::App) -> (String, String, String, Option<&'static str>, bool) {
        let p = self.data.profile();
        let b = &self.browse;
        let rp = b.browsing_resource_packs();
        let slug = if !rp { b.category_def().filter(|c| c.source == "modrinth").and_then(|c| c.modrinth_slug) } else { None };
        let loader = if b.source == Source::Fabric { "fabric".to_string() } else { p.loader.clone() };
        (self.search.read(cx).text().to_string(), p.mc_version.clone(), loader, slug, rp)
    }

    /// A different query, version, loader, source or category: start over (after 280 ms).
    fn ensure_browse(&mut self, cx: &mut Context<Self>) {
        let (query, mc, loader, slug, rp) = self.browse_params(cx);
        let key = format!("{query}|{mc}|{loader}|{}|{:?}", self.browse.source.key(), self.browse.category);
        if key == self.browse.key {
            return;
        }
        self.browse.key = key;
        self.browse.generation += 1;
        let generation = self.browse.generation;
        self.browse.mods.clear();
        self.browse.total = 0;
        self.browse.error.clear();
        if cfg!(test) {
            return;
        }
        self.browse.loading = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(280)).await;
            if this.update(cx, |this, _| this.browse.generation != generation).unwrap_or(true) {
                return;
            }
            let url = search_url(&query, &mc, &loader, slug, rp, PAGE_SIZE, 0);
            let r = fetch(url).await;
            let _ = this.update(cx, |this, cx| {
                if this.browse.generation != generation {
                    return;
                }
                this.browse.loading = false;
                match r {
                    Ok((hits, total)) => {
                        this.browse.mods = hits.iter().map(|h| hit_to_mod(h, rp, &mc)).collect();
                        this.browse.total = total;
                    }
                    Err(e) => this.browse.error = e,
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        if self.browse.loading || self.browse.loading_more || self.browse.mods.len() >= self.browse.total {
            return;
        }
        let (query, mc, loader, slug, rp) = self.browse_params(cx);
        let offset = self.browse.mods.len();
        let generation = self.browse.generation;
        self.browse.loading_more = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let r = fetch(search_url(&query, &mc, &loader, slug, rp, PAGE_SIZE, offset)).await;
            let _ = this.update(cx, |this, cx| {
                this.browse.loading_more = false;
                if this.browse.generation != generation {
                    return;
                }
                match r {
                    Ok((hits, total)) => {
                        this.browse.total = total;
                        for m in hits.iter().map(|h| hit_to_mod(h, rp, &mc)) {
                            if !this.browse.mods.iter().any(|x| x.id == m.id) {
                                this.browse.mods.push(m);
                            }
                        }
                    }
                    Err(e) => this.browse.error = e,
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// useLibrary.installMod: add to the profile now, then download from Modrinth.
    pub(crate) fn install_catalog_mod(&mut self, m: CatalogMod, cx: &mut Context<Self>) {
        let p = self.data.profile().clone();
        let (mc, loader) = (p.mc_version.clone(), p.loader.clone());
        let kind = if m.kind == "resourcepack" { "resourcepack" } else { "mod" };
        let now = xclient_core::clock::now_ms();
        if let Err(e) = self.edit_state(|st| library::add_catalog_entry(st, &m.id, &m.title, &m.source, kind, &mc, &loader, &m.description, now)) {
            self.status = e.into();
            cx.notify();
            return;
        }
        let modrinth = m.source == "modrinth" || m.id.starts_with("mr-") || m.id.starts_with("mrrp-");
        if !modrinth {
            self.status = format!("Added {}", m.title).into();
            cx.notify();
            return;
        }
        self.browse.installing.insert(m.id.clone());
        self.status = format!("Installing {}\u{2026}", m.title).into();
        crate::applog::info(&self.status);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let app = data::app_data().to_string_lossy().into_owned();
            let project = if m.slug.is_empty() { m.id.trim_start_matches("mrrp-").trim_start_matches("mr-").to_string() } else { m.slug.clone() };
            let (a2, mc2, loader2, m2) = (app.clone(), mc.clone(), loader.clone(), m.clone());
            let task = http::runtime().spawn(crate::game::off_thread(move || async move { download(&a2, &project, &mc2, &loader2, kind, &m2).await }, Err));
            let r = task.await.unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |this, cx| {
                this.browse.installing.remove(&m.id);
                this.status = match r {
                    Err(e) => format!("Could not download {}: {e}", m.title).into(),
                    Ok(d) if !d.ok => if d.message.is_empty() { format!("Could not download {}", m.title) } else { d.message.clone() }.into(),
                    Ok(d) => {
                        let now = xclient_core::clock::now_ms();
                        let saved = this.edit_state(|st| library::apply_download(st, &m.id, &m.title, &mc, &loader, &d.file_path, &d.file_name, &d.files, now));
                        let root = library_sync::x_client_dir(&app);
                        let project = if m.slug.is_empty() { m.id.trim_start_matches("mrrp-").trim_start_matches("mr-").to_string() } else { m.slug.clone() };
                        let _ = mod_ops::forget_removed(std::path::Path::new(&root), &json!({ "id": m.id, "title": m.title, "projectId": project, "fileName": d.file_name }));
                        if !d.missing.is_empty() {
                            let fixes: Vec<Value> = d.missing.iter().map(|x| {
                                let title = js::or_empty(x.get("title"));
                                let pid = js::or_empty(x.get("projectId"));
                                json!({ "kind": "install", "modId": if pid.is_empty() { title.clone() } else { pid.clone() }, "label": if title.is_empty() { pid.clone() } else { title } })
                            }).collect();
                            let info = json!({ "title": "Missing dependencies", "subtitle": format!("{} needs more mods. Install them below, then Play again.", m.title), "mods": [], "fixes": fixes });
                            this.set_incompatible(Some(&info), cx);
                        }
                        match saved {
                            Err(e) => e.into(),
                            Ok(()) => d.message.clone().into(),
                        }
                    }
                };
                crate::applog::info(&this.status);
                cx.notify();
            });
        })
        .detach();
    }
}

/// X Client's built-in optimizers, suggested when someone searches for one (id, title, pattern, description).
const OPTIMIZERS: [(&str, &str, &str, &str); 2] = [
    ("crystal_optimizer", "X Client Crystal Optimizer", r"(?i)crystals*opt|marlow|fasts*crystal|crystals*speed", "Built into X Client. Crystals vanish the instant you break them, so your next crystal places sooner. No download."),
    ("anchor_optimizer", "X Client Anchor Optimizer", r"(?i)anchors*opt|anker|fasts*anchor|anchors*speed", "Built into X Client. Charged anchors clear the instant you blow them up, so you can place again sooner. No download."),
];

/// What a Modrinth download left: the files and the message the React handler shows.
pub struct Downloaded {
    pub ok: bool,
    pub message: String,
    pub file_path: String,
    pub file_name: String,
    pub files: Vec<Value>,
    /// Dependencies Modrinth listed that could not be downloaded.
    pub missing: Vec<Value>,
}

/// The `library-download-mod` handler.
async fn download(app: &str, project: &str, mc: &str, loader: &str, kind: &str, m: &CatalogMod) -> Result<Downloaded, String> {
    let t = mod_download::Target { mc_version: Some(json!(mc)), loader: Some(json!(if loader.is_empty() { "fabric" } else { loader })), kind: Some(json!(kind)) };
    let mut log = |l: String| game_log::log(&l, "info");
    let result = mod_download::download_modrinth_with_deps(app, project, &t, &mut vec![], 0, &mut log).await.map_err(|e| e.message())?;
    let ok = js::truthy(result.get("ok"));
    let (fp, fname) = (js::or_empty(result.get("filePath")), js::or_empty(result.get("fileName")));
    let mut out = Downloaded { ok, message: js::or_empty(result.get("message")), file_path: fp.clone(), file_name: fname.clone(), files: vec![], missing: vec![] };
    out.missing = result.get("missingDeps").and_then(Value::as_array).cloned().unwrap_or_default();
    if !ok || fp.is_empty() {
        out.ok = false;
        return Ok(out);
    }
    let root = library_sync::x_client_dir(app);
    if kind == "resourcepack" {
        let placed = library_sync::install_resource_pack_to_game(&root, Some(&fp), Some(&fname), true).map_err(|e| e.message())?;
        let pm = js::or_empty(placed.get("message"));
        if !pm.is_empty() {
            out.message = pm;
        }
        if out.message.is_empty() {
            out.message = format!("Added resource pack \u{b7} {}", m.title);
        }
        return Ok(out);
    }
    let mut files: Vec<Value> = result.get("files").and_then(Value::as_array).cloned().unwrap_or_default();
    if files.is_empty() {
        files.push(json!({ "filePath": fp, "fileName": fname, "isDependency": false }));
    }
    mod_download::place_files_in_mods_dir(&js::path_join(&root, "mods"), &files, false, &mut log).map_err(|e| e.message())?;
    let dep_names: Vec<String> = files.iter().filter(|f| js::truthy(f.get("isDependency"))).map(|f| [js::or_empty(f.get("title")), js::or_empty(f.get("fileName"))].into_iter().find(|s| !s.is_empty()).unwrap_or_default()).filter(|s| !s.is_empty()).collect();
    let title = [js::or_empty(result.get("title")), fname.clone(), "mod".into()].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
    let missing = result.get("missingDeps").and_then(Value::as_array).cloned().unwrap_or_default();
    out.message = if !missing.is_empty() {
        let names: Vec<String> = missing.iter().map(|d| [js::or_empty(d.get("title")), js::or_empty(d.get("projectId"))].into_iter().find(|s| !s.is_empty()).unwrap_or_default()).filter(|s| !s.is_empty()).collect();
        format!("Downloaded {title}, but missing {}", if names.is_empty() { format!("{} dependency(ies)", missing.len()) } else { names.join(", ") })
    } else if !dep_names.is_empty() {
        format!("Downloaded {title} + {} {} ({})", dep_names.len(), if dep_names.len() == 1 { "dependency" } else { "dependencies" }, dep_names.join(", "))
    } else {
        format!("Downloaded {title}")
    };
    out.files = files;
    Ok(out)
}

async fn fetch(url: String) -> Result<(Vec<Value>, usize), String> {
    let task = http::runtime().spawn(async move { http::get_json_following(&url, &[("User-Agent".into(), "X-Client (native launcher)".into()), ("Accept".into(), "application/json".into())]).await });
    let v = task.await.map_err(|e| e.to_string())?.map_err(|e| format!("Modrinth search failed ({e})"))?;
    let hits = v.get("hits").and_then(Value::as_array).cloned().unwrap_or_default();
    Ok((hits, js::to_number(v.get("total_hits")) as usize))
}

/// index.css `.chip` (+ `.chip.source-*.active`, `.chip-resourcepack`).
fn chip(id: String, label: &str, active: bool, source: &str, resource_pack: bool, shrink: bool) -> gpui::Stateful<gpui::Div> {
    let sel = id.clone();
    // A shrunk flex item breaks at its min-content width: pack words no wider than the longest one.
    let longest = if shrink { label.split(' ').map(|w| w.chars().count()).max().unwrap_or(0) } else { usize::MAX };
    let mut lines: Vec<String> = vec![];
    for w in label.split(' ') {
        match lines.last_mut() {
            Some(l) if l.chars().count() + 1 + w.chars().count() <= longest => {
                l.push(' ');
                l.push_str(w);
            }
            _ => lines.push(w.to_string()),
        }
    }
    let (fill, ink) = match source {
        _ if resource_pack => (rgb(0xd97706), rgb(0x1a1205)),
        "modrinth" => (rgb(0x1aa35a), rgb(0x04140a)),
        "curseforge" => (rgb(0xe85d04), rgb(0xffffff)),
        "fabric" => (rgb(0xc4a484), rgb(0x1a120c)),
        _ => (accent(), on_accent()),
    };
    div()
        .id(SharedString::from(id))
        .debug_selector(move || sel.clone())
        .flex_none()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .px(px(12.))
        .py(px(6.))
        .rounded(px(R_SM))
        .text_size(crate::ui::rem(0.78))
        .line_height(crate::ui::rem(1.1))
        .cursor_pointer()
        .border_1()
        .when(active, |d| d.bg(fill).border_color(gpui::transparent_black()).text_color(ink).font_weight(FontWeight::SEMIBOLD))
        .when(!active && resource_pack, |d| d.bg(bg_panel()).border_color(rgba(0xfbbf2459)).text_color(rgb(0xfbbf24)).font_weight(FontWeight::MEDIUM))
        .when(!active && !resource_pack, |d| d.bg(bg_panel()).border_color(line()).text_color(text_dim()).font_weight(FontWeight::MEDIUM).hover(|s| s.border_color(line_strong()).bg(bg_elevated()).text_color(text())))
        .children(lines.into_iter().map(|l| div().whitespace_nowrap().child(l)))
}

/// `.mod-grid`'s `repeat(auto-fill, minmax(280px, 1fr))` with a 12px gap: (columns, card width).
fn grid_cols(shell: &Shell) -> (usize, f32) {
    let inner = shell.viewport.0 / ui_scale() - SIDEBAR_W - 41.0;
    let cols = (((inner + 12.0) / 292.0).floor() as usize).max(1);
    (cols, ((inner - 12.0 * (cols as f32 - 1.0)) / cols as f32).floor())
}

/// The mods this page lists (curated entries first on All Sources, then Modrinth's).
pub fn listed(b: &BrowseState, mc: &str, loader: &str, query: &str) -> Vec<CatalogMod> {
    if b.browsing_resource_packs() || b.source != Source::All {
        return b.mods.clone();
    }
    let q = query.trim().to_lowercase();
    let mut curated: Vec<&CatalogMod> = CURATED
        .iter()
        .filter(|m| m.versions.iter().any(|v| v == mc))
        .filter(|m| loader == "vanilla" || m.loaders.iter().any(|l| l == loader))
        .filter(|m| b.category.is_none_or(|c| m.categories.iter().any(|x| x == c)))
        .filter(|m| q.is_empty() || m.title.to_lowercase().contains(&q) || m.description.to_lowercase().contains(&q) || m.slug.contains(&q))
        .collect();
    curated.sort_by(|a, c| c.downloads.partial_cmp(&a.downloads).unwrap_or(std::cmp::Ordering::Equal));
    let slugs: HashSet<&str> = curated.iter().map(|m| m.slug.as_str()).collect();
    let rest: Vec<CatalogMod> = b.mods.iter().filter(|m| !slugs.contains(m.slug.as_str())).cloned().collect();
    curated.into_iter().cloned().chain(rest).collect()
}

pub fn render(shell: &mut Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    shell.ensure_browse(cx);
    let p = shell.data.profile().clone();
    let query = shell.search.read(cx).text().to_string();
    let installed: HashSet<String> = {
        let id = p.id.clone();
        shell.mods.items(&id).into_iter().map(|i| i.id).collect()
    };
    let (cols, card_w) = grid_cols(shell);
    let mods = listed(&shell.browse, &p.mc_version, &p.loader, &query);
    shell.ensure_images(mods.iter().map(|m| m.icon_url.clone()).collect(), 80, cx);
    let icons = &shell.mods.icons;
    let b = &shell.browse;
    let rp = b.browsing_resource_packs();

    let mut sources = div().flex().flex_wrap().gap(px(6.)).mb(px(14.));
    for s in Source::ALL {
        sources = sources.child(chip(format!("source-{}", s.key()), s.label(), b.source == s, s.key(), false, false).on_click(cx.listener(move |this, _, _, cx| {
            this.browse.source = s;
            this.browse.category = None;
            cx.notify();
        })));
    }
    let mut cats = div().id("cat-scroll").flex().gap(px(6.)).pb(px(10.)).mb(px(14.)).overflow_x_scroll();
    cats = cats.child(chip("cat-all".into(), "All categories", b.category.is_none(), "", false, true).on_click(cx.listener(|this, _, _, cx| {
        this.browse.category = None;
        cx.notify();
    })));
    for c in b.visible_categories() {
        let id = c.id;
        cats = cats.child(chip(format!("cat-{id}"), c.label, b.category == Some(id), c.source, c.resource_pack, true).on_click(cx.listener(move |this, _, _, cx| {
            this.browse.category = Some(id);
            cx.notify();
        })));
    }

    let mut page = div().flex().flex_col().child(sources).child(cats);
    if !rp {
        for (id, title, re, desc) in OPTIMIZERS {
            if !regex::Regex::new(re).map(|r| r.is_match(&query)).unwrap_or(false) {
                continue;
            }
            let on = b.optimizers_on.contains(id) || crate::settings::live_feature_on(id);
            page = page.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .p(px(12.))
                    .mb(px(14.))
                    .rounded(px(10.))
                    .bg(accent_soft())
                    .border_1()
                    .border_color(accent())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(div().text_size(px(11.)).text_color(accent_bright()).child("Suggested"))
                            .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(title))
                            .child(div().text_size(px(12.)).text_color(text_dim()).child(desc))
                            .child(div().text_size(px(11.)).text_color(text_mute()).child("In game: Right Shift → PvP. Only use it on servers that allow optimizer mods.")),
                    )
                    .child(btn(format!("optimizer-{id}").into(), if on { "On" } else { "Turn on" }, !on, false).on_click(cx.listener(move |this, _, _, cx| {
                        crate::settings::set_live_feature(id, true);
                        this.browse.optimizers_on.insert(id.to_string());
                        this.status = format!("{title} enabled. Works instantly.").into();
                        cx.notify();
                    }))),
            );
        }
    }
    if b.loading {
        page = page.child(div().mb(px(12.)).child(note(if rp { "Fetching resource packs from Modrinth\u{2026}" } else { "Fetching client-sided mods from Modrinth\u{2026}" })));
    }
    if !b.error.is_empty() {
        page = page.child(div().mb(px(12.)).px(px(12.)).py(px(8.)).rounded(px(8.)).border_1().border_color(danger()).text_size(px(12.)).text_color(danger()).child(b.error.clone()));
    }
    if !b.loading && mods.is_empty() {
        return page.child(div().p(px(24.)).text_size(px(13.)).text_color(text_mute()).child(if rp {
            "No resource packs match this version. Try another MC version or search."
        } else {
            "No client mods match this version / loader / category. Try another MC version or source. Resource packs are under the Resource Packs category."
        }));
    }
    let item_label = if rp { "resource packs" } else { "client-sided mods" };
    page = page.child(div().mb(px(12.)).child(note(format!(
        "Showing {} of {} {item_label} \u{b7} {}{}{}",
        mods.len(),
        b.total.max(mods.len()),
        p.mc_version,
        if rp { String::new() } else { format!(" \u{b7} {}", p.loader) },
        if rp { " \u{b7} Resource Packs category only" } else { "" }
    ))));

    // ModCard.tsx: icon + title / 2-line description, tags, then downloads and Install.
    let meta_w = card_w - 32.0 - 48.0 - 12.0;
    let mut cards: Vec<gpui::AnyElement> = vec![];
    for (n, m) in mods.iter().enumerate() {
        let is_installed = installed.contains(&m.id);
        let working = b.installing.contains(&m.id);
        let initial = m.title.chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
        let (inst, uninst_id, info_mod) = (m.clone(), m.id.clone(), m.clone());
        let mut tags = div().flex().flex_wrap().content_start().gap(px(5.)).h(px(48.)).overflow_hidden().flex_none().child(tag(&m.source, &m.source));
        tags = tags.child(tag(&if m.kind == "resourcepack" { "resource pack".to_string() } else { format!("client \u{b7} {}", m.client_side) }, ""));
        for l in m.loaders.iter().take(2) {
            tags = tags.child(tag(l, ""));
        }
        let icon = match icons.get(&m.icon_url).cloned().flatten() {
            Some(p) => div().size(px(48.)).flex_none().rounded(px(R_SM)).overflow_hidden().border_1().border_color(line()).bg(bg_elevated()).child(img(p).size_full().object_fit(ObjectFit::Cover)),
            None => div()
                .size(px(48.))
                .flex_none()
                .rounded(px(R_SM))
                .border_1()
                .border_color(line_accent())
                .bg(accent_a(0.10))
                .flex()
                .items_center()
                .justify_center()
                .font_family(DISPLAY)
                .font_weight(FontWeight::BOLD)
                .text_size(crate::ui::rem(1.05))
                .text_color(accent_bright())
                .child(initial),
        };
        cards.push(
            div()
                .id(SharedString::from(format!("mod-card-{n}")))
                .debug_selector(move || format!("mod-info-{n}"))
                .group("mod-card")
                .w(px(card_w))
                .min_h(px(168.))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(10.))
                .p(px(15.))
                .rounded(px(R_MD))
                .bg(bg_panel())
                .border_1()
                .border_color(line())
                .overflow_hidden()
                .cursor_pointer()
                .hover(|s| s.bg(bg_elevated()).border_color(accent_a(0.4)))
                .on_click(cx.listener(move |this, _, _, cx| this.open_detail(info_mod.clone(), cx)))
                .child(
                    div().flex().gap(px(12.)).flex_none().child(icon).child(
                        div()
                            .w(px(meta_w))
                            .flex_none()
                            .overflow_hidden()
                            .flex()
                            .flex_col()
                            .child(div().mb(px(4.)).text_size(crate::ui::rem(0.94)).line_height(relative(1.25)).font_weight(FontWeight::SEMIBOLD).text_color(text()).truncate().child(m.title.clone()))
                            .child(div().text_size(crate::ui::rem(0.78)).line_height(relative(1.42)).h(crate::ui::rem(0.78 * 1.42 * 2.0)).overflow_hidden().text_color(text_dim()).child(m.description.clone())),
                    ),
                )
                .child(tags)
                .child(
                    div()
                        .pt(px(10.))
                        .border_t_1()
                        .border_color(line_subtle())
                        .flex()
                        .flex_none()
                        .items_center()
                        .justify_between()
                        .gap(px(8.))
                        .child(div().min_w_0().text_size(crate::ui::rem(0.72)).text_color(text_mute()).truncate().child(format!("{} downloads", format_downloads(m.downloads))))
                        .child(if is_installed {
                            div()
                                .id(SharedString::from(format!("uninstall-{n}")))
                                .debug_selector(move || format!("uninstall-{n}"))
                                .flex_none()
                                .px(px(14.))
                                .py(px(6.))
                                .rounded(px(R_SM))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(crate::ui::rem(0.8))
                                .line_height(crate::ui::rem(1.0))
                                .whitespace_nowrap()
                                .cursor_pointer()
                                .bg(alpha(success(), 0.14))
                                .text_color(success())
                                .border_1()
                                .border_color(alpha(success(), 0.34))
                                .hover(|s| s.bg(alpha(success(), 0.22)))
                                .child("Installed \u{2713}")
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.remove_mod(&uninst_id, cx)
                                }))
                        } else {
                            btn(format!("install-{n}").into(), if working { "Installing\u{2026}" } else { "Install" }, true, false)
                                .when(working, |d| d.opacity(0.6))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if !this.browse.installing.contains(&inst.id) {
                                        this.install_catalog_mod(inst.clone(), cx)
                                    }
                                }))
                        }),
                )
                .into_any_element(),
        );
    }
    let mut grid = div().flex().flex_col().gap(px(12.)).w_full();
    let mut it = cards.into_iter().peekable();
    while it.peek().is_some() {
        let mut row = div().flex().gap(px(12.));
        for c in it.by_ref().take(cols) {
            row = row.child(c);
        }
        grid = grid.child(row);
    }
    page = page.child(grid);
    if !b.loading && b.mods.len() < b.total {
        page = page.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(
                    btn("load-more".into(), if b.loading_more { "Loading\u{2026}" } else if rp { "Load packs" } else { "Load mods" }, true, false)
                        .when(b.loading_more, |d| d.opacity(0.6))
                        .on_click(cx.listener(|this, _, _, cx| this.load_more(cx))),
                )
                .child(note(format!("Loads 50 more {}", if rp { "packs" } else { "mods" }))),
        );
    }
    page
}

/// `.tag` (+ `.tag.mr` / `.cf` / `.fb` / `.local` by source).
pub(crate) fn tag(text: &str, source: &str) -> impl IntoElement {
    let (bg, ink, border) = match source {
        "modrinth" => (rgba(0x1bd96a1c), rgb(0x4ade80), rgba(0x1bd96a38)),
        "curseforge" => (rgba(0xf164361f), rgb(0xfb923c), rgba(0xf164363d)),
        "fabric" => (rgba(0xdbb69b1c), rgb(0xe8d0bc), rgba(0xdbb69b38)),
        "local" => (accent_soft(), accent_bright(), line_accent()),
        _ => (rgba(0xffffff0e), text_dim(), line_subtle()),
    };
    div()
        .flex_none()
        .px(px(7.))
        .py(px(3.))
        .rounded(px(R_XS))
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_size(crate::ui::rem(0.74))
        .line_height(relative(1.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(ink)
        .whitespace_nowrap()
        .child(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_request_matches_the_react_search() {
        let u = search_url(" sodium ", "1.21.4", "fabric", Some("optimization"), false, 50, 100);
        assert!(u.starts_with("https://api.modrinth.com/v2/search?query=sodium&limit=50&offset=100&index=downloads&facets="));
        let facets = js::to_string(&json!(u.split("facets=").nth(1).unwrap()));
        assert!(facets.contains("project_type%3Amod") && facets.contains("client_side%3Arequired") && facets.contains("categories%3Afabric") && facets.contains("categories%3Aoptimization"));
        let rp = search_url("", "1.21.4", "fabric", None, true, 50, 0);
        assert!(rp.contains("project_type%3Aresourcepack") && !rp.contains("client_side") && !rp.contains("categories%3Afabric"));
    }

    #[test]
    fn hits_become_catalog_mods() {
        let h = json!({ "project_id": "AANobbMI", "slug": "sodium", "title": "Sodium", "description": "d", "categories": ["fabric", "optimization"], "downloads": 5, "versions": ["1.21.4"], "client_side": "required", "author": "jellysquid" });
        let m = hit_to_mod(&h, false, "1.21.4");
        assert_eq!((m.id.as_str(), m.kind.as_str(), m.client_side.as_str()), ("mr-AANobbMI", "mod", "required"));
        assert_eq!(m.loaders, vec!["fabric"]);
        assert_eq!(m.categories, vec!["mr-fabric", "mr-optimization"]);
        let rp = hit_to_mod(&h, true, "1.21.4");
        assert_eq!(rp.id, "mrrp-AANobbMI");
        assert!(rp.loaders.is_empty() && rp.categories[0] == "mr-resourcepacks");
    }

    #[test]
    fn curated_list_and_categories() {
        assert_eq!(CURATED.len(), 19);
        let mut b = BrowseState::default();
        let all = listed(&b, "1.21.1", "fabric", "");
        assert!(all.iter().any(|m| m.slug == "jei") && all.windows(2).all(|w| w[0].downloads >= w[1].downloads));
        assert!(listed(&b, "1.21.1", "fabric", "jade").iter().all(|m| m.slug.contains("jade") || m.title.to_lowercase().contains("jade") || m.description.to_lowercase().contains("jade")));
        assert!(listed(&b, "1.8.9", "fabric", "").is_empty());
        b.source = Source::CurseForge;
        assert!(b.visible_categories().iter().all(|c| c.source == "curseforge"));
        b.source = Source::Modrinth;
        assert!(b.visible_categories().iter().any(|c| c.resource_pack));
        b.source = Source::Fabric;
        assert!(b.visible_categories().iter().all(|c| !c.resource_pack));
        assert_eq!(format_downloads(312_000_000.0), "312.0M");
    }
}
