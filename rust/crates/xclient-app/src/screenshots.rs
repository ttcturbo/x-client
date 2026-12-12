//! The Screenshots page (src/components/ScreenshotsView.tsx): shots by day, finished months and
//! years as folders, and a lightbox (arrows step, Esc closes). Images are read straight from the
//! screenshots folder.

use crate::data;
use crate::mods::{btn, note};
use crate::shell::Shell;
use crate::theme::*;
use chrono::{Datelike, Local, TimeZone};
use gpui::{Context, FocusHandle, FontWeight, IntoElement, KeyDownEvent, ObjectFit, SharedString, Window, div, img, prelude::*};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use xclient_core::{js, screenshots};

#[derive(Clone, Debug, Default)]
pub struct Shot {
    pub name: String,
    pub path: String,
    pub size: f64,
    pub taken_at: f64,
}

/// Where we are: the top level, a past year, or one month.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FolderPath {
    pub year: Option<i32>,
    pub month: Option<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Folder {
    pub label: String,
    pub sub: String,
    pub path: FolderPath,
    pub covers: Vec<usize>,
    pub count: usize,
}

pub struct ShotsState {
    pub loaded: bool,
    /// The folder watcher is running (it re-reads the list when a screenshot appears).
    pub watching: bool,
    pub dir: String,
    pub shots: Vec<Shot>,
    pub error: String,
    pub path: FolderPath,
    /// Index into the visible list.
    pub viewing: Option<usize>,
    pub focus: FocusHandle,
    /// Small copies for the grid, by shot name: the full images are several MB each.
    pub thumbs: HashMap<String, PathBuf>,
}

impl ShotsState {
    pub fn new(cx: &mut Context<Shell>) -> Self {
        Self { loaded: false, watching: false, dir: String::new(), shots: vec![], error: String::new(), path: FolderPath::default(), viewing: None, focus: cx.focus_handle(), thumbs: HashMap::new() }
    }
}

fn local(ms: f64) -> chrono::DateTime<Local> {
    Local.timestamp_millis_opt(ms as i64).single().unwrap_or_else(Local::now)
}

fn month_name(month0: u32) -> String {
    const NAMES: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    NAMES[(month0 as usize).min(11)].to_string()
}

fn plural(n: usize) -> String {
    format!("{n} screenshot{}", if n == 1 { "" } else { "s" })
}

pub fn format_size(bytes: f64) -> String {
    if bytes < 1024.0 * 1024.0 { format!("{} KB", (bytes / 1024.0).round().max(1.0)) } else { format!("{:.1} MB", bytes / (1024.0 * 1024.0)) }
}

pub struct View {
    /// Indexes into `shots`, newest first.
    pub visible: Vec<usize>,
    pub folders: Vec<Folder>,
}

/// Finished months become folders, and finished years folders of months. The current month stays
/// loose at the top level.
pub fn view_of(shots: &[Shot], path: FolderPath, this_year: i32, this_month0: u32) -> View {
    use std::collections::BTreeMap;
    let mut by_year: BTreeMap<i32, BTreeMap<u32, Vec<usize>>> = BTreeMap::new();
    for (i, s) in shots.iter().enumerate() {
        let d = local(s.taken_at);
        by_year.entry(d.year()).or_default().entry(d.month0()).or_default().push(i);
    }
    let month_folders = |year: i32, skip: Option<u32>| -> Vec<Folder> {
        let Some(months) = by_year.get(&year) else { return vec![] };
        months
            .iter()
            .rev()
            .filter(|(m, _)| Some(**m) != skip)
            .map(|(m, items)| Folder { label: month_name(*m), sub: plural(items.len()), path: FolderPath { year: Some(year), month: Some(*m) }, covers: items.iter().take(4).copied().collect(), count: items.len() })
            .collect()
    };
    if let (Some(y), Some(m)) = (path.year, path.month) {
        return View { visible: by_year.get(&y).and_then(|ms| ms.get(&m)).cloned().unwrap_or_default(), folders: vec![] };
    }
    if let Some(y) = path.year {
        return View { visible: vec![], folders: month_folders(y, None) };
    }
    let mut folders = month_folders(this_year, Some(this_month0));
    for (y, months) in by_year.iter().rev().filter(|(y, _)| **y != this_year) {
        let mut items: Vec<usize> = months.values().flatten().copied().collect();
        items.sort_by(|a, b| shots[*b].taken_at.partial_cmp(&shots[*a].taken_at).unwrap_or(std::cmp::Ordering::Equal));
        let n = months.len();
        folders.push(Folder {
            label: y.to_string(),
            sub: format!("{n} month{} \u{b7} {}", if n == 1 { "" } else { "s" }, plural(items.len())),
            path: FolderPath { year: Some(*y), month: None },
            covers: items.iter().take(4).copied().collect(),
            count: items.len(),
        });
    }
    View { visible: by_year.get(&this_year).and_then(|ms| ms.get(&this_month0)).cloned().unwrap_or_default(), folders }
}

/// The visible shots in runs of the same day: (label, indexes into the visible list).
pub fn day_groups(shots: &[Shot], visible: &[usize], now: chrono::DateTime<Local>) -> Vec<(String, Vec<usize>)> {
    let key = |d: chrono::DateTime<Local>| (d.year(), d.month0(), d.day());
    let mut out: Vec<((i32, u32, u32), String, Vec<usize>)> = vec![];
    for (pos, &i) in visible.iter().enumerate() {
        let d = local(shots[i].taken_at);
        let k = key(d);
        if out.last().is_none_or(|(lk, _, _)| *lk != k) {
            let label = if k == key(now) {
                "Today".to_string()
            } else if k == key(now - chrono::Duration::days(1)) {
                "Yesterday".to_string()
            } else {
                d.format("%A, %B %-d, %Y").to_string()
            };
            out.push((k, label, vec![]));
        }
        out.last_mut().unwrap().2.push(pos);
    }
    out.into_iter().map(|(_, l, v)| (l, v)).collect()
}

/// A 440 x 248 (at most) JPEG of `src` in `cache`, made once per file version.
pub fn ensure_thumb(src: &Path, cache: &Path, key: &str) -> Option<PathBuf> {
    let safe: String = key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' { c } else { '_' }).collect();
    let dest = cache.join(format!("{safe}.jpg"));
    if dest.exists() {
        return Some(dest);
    }
    let small = image::open(src).ok()?.thumbnail(440, 248).to_rgb8();
    std::fs::create_dir_all(cache).ok()?;
    let tmp = cache.join(format!("{safe}.part"));
    small.save_with_format(&tmp, image::ImageFormat::Jpeg).ok()?;
    std::fs::rename(&tmp, &dest).ok()?;
    Some(dest)
}

fn thumb_cache() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("xclient-rs").join("thumbs")
}

/// How many files the folder holds and the newest change time (ms): changes when anything is added,
/// removed or rewritten.
pub fn folder_signature(dir: &Path) -> (usize, u128) {
    let mut count = 0;
    let mut newest = 0;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            count += 1;
            if let Some(ms) = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis()) {
                newest = newest.max(ms);
            }
        }
    }
    (count, newest)
}

fn app() -> String {
    data::app_data().to_string_lossy().into_owned()
}

impl Shell {
    pub(crate) fn refresh_shots(&mut self, cx: &mut Context<Self>) {
        let st = &mut self.shots;
        st.loaded = true;
        match screenshots::list_screenshots(&app()) {
            Ok(v) => {
                st.dir = js::or_empty(v.get("dir"));
                st.error.clear();
                st.shots = v
                    .get("shots")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .map(|s| {
                                let name = js::or_empty(s.get("name"));
                                Shot { path: js::path_join(&js::or_empty(v.get("dir")), &name), name, size: js::to_number(s.get("size")), taken_at: js::to_number(s.get("takenAt")) }
                            })
                            .collect()
                    })
                    .unwrap_or_default();
            }
            Err(e) => {
                st.shots.clear();
                st.error = if e.is_empty() { "Could not read the screenshots folder".into() } else { e };
            }
        }
        cx.notify();
        let jobs: Vec<(String, String, String)> = self.shots.shots.iter().filter(|s| !self.shots.thumbs.contains_key(&s.name)).map(|s| (s.name.clone(), s.path.clone(), format!("{}-{}-{}", s.name, s.size, s.taken_at))).collect();
        for (name, path, key) in jobs {
            cx.spawn(async move |this, cx| {
                let made = cx.background_executor().spawn(async move { ensure_thumb(Path::new(&path), &thumb_cache(), &key) }).await;
                if let Some(t) = made {
                    let _ = this.update(cx, |this, cx| {
                        this.shots.thumbs.insert(name, t);
                        cx.notify();
                    });
                }
            })
            .detach();
        }
    }

    /// Poll the screenshots folder every 2 s and re-read the list when something was added,
    /// removed or changed (F2 in game, or a file dropped in).
    fn watch_shots(&mut self, cx: &mut Context<Self>) {
        self.shots.watching = true;
        if cfg!(test) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let mut last: Option<(usize, u128)> = None;
            loop {
                cx.background_executor().timer(std::time::Duration::from_secs(2)).await;
                let Ok(dir) = this.read_with(cx, |this, _| this.shots.dir.clone()) else { break };
                if dir.is_empty() {
                    continue;
                }
                let sig = cx.background_executor().spawn(async move { folder_signature(Path::new(&dir)) }).await;
                let changed = last.is_some_and(|l| l != sig);
                last = Some(sig);
                if changed && this.update(cx, |this, cx| this.refresh_shots(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn visible_shots(&self) -> Vec<usize> {
        let now = Local::now();
        view_of(&self.shots.shots, self.shots.path, now.year(), now.month0()).visible
    }

    fn open_shot_folder(&mut self, cx: &mut Context<Self>) {
        let _ = std::process::Command::new("explorer.exe").arg(&self.shots.dir).spawn();
        self.status = "Opened screenshots folder".into();
        cx.notify();
    }

    fn reveal_shot(&mut self, path: &str, name: &str, cx: &mut Context<Self>) {
        let _ = std::process::Command::new("explorer.exe").arg(format!("/select,{path}")).spawn();
        self.status = format!("Showing {name}").into();
        cx.notify();
    }

    fn open_shot(&mut self, path: &str, name: &str, cx: &mut Context<Self>) {
        let _ = std::process::Command::new("explorer.exe").arg(path).spawn();
        self.status = format!("Opened {name}").into();
        cx.notify();
    }

    pub(crate) fn step_shot(&mut self, delta: isize, cx: &mut Context<Self>) {
        let n = self.visible_shots().len();
        if let Some(i) = self.shots.viewing {
            self.shots.viewing = Some((i as isize + delta).clamp(0, n as isize - 1).max(0) as usize);
            cx.notify();
        }
    }

    fn shot_key(&mut self, ev: &KeyDownEvent, cx: &mut Context<Self>) {
        match ev.keystroke.key.as_str() {
            "escape" => {
                self.shots.viewing = None;
                cx.notify();
            }
            "left" => self.step_shot(-1, cx),
            "right" => self.step_shot(1, cx),
            _ => {}
        }
    }
}

/// The small copy once it's made; a blank tile until then.
fn thumb(st: &ShotsState, name: &str, w: f32, h: f32, r: f32) -> gpui::AnyElement {
    match st.thumbs.get(name) {
        Some(p) => img(p.clone()).flex_none().w(px(w)).h(px(h)).object_fit(ObjectFit::Cover).rounded(px(r)).into_any_element(),
        None => div().flex_none().w(px(w)).h(px(h)).rounded(px(r)).bg(bg_void()).into_any_element(),
    }
}

/// .shots-section-label.
fn section_label(text: &'static str) -> impl IntoElement {
    div().text_size(crate::ui::rem(0.7)).font_weight(FontWeight::BOLD).text_color(text_mute()).child(text.to_uppercase())
}

/// `repeat(auto-fill, minmax(min, 1fr))` across the content: (columns, cell width).
fn cols(shell: &Shell, min: f32, gap: f32) -> (usize, f32) {
    let inner = shell.viewport.0 / ui_scale() - SIDEBAR_W - 45.0;
    let n = (((inner + gap) / (min + gap)).floor() as usize).max(1);
    (n, ((inner - gap * (n as f32 - 1.0)) / n as f32).floor())
}

fn rows(n: usize, gap: f32, cells: Vec<gpui::AnyElement>) -> gpui::Div {
    let mut out = div().flex().flex_col().gap(px(gap));
    let mut it = cells.into_iter().peekable();
    while it.peek().is_some() {
        let mut row = div().flex().gap(px(gap));
        for c in it.by_ref().take(n) {
            row = row.child(c);
        }
        out = out.child(row);
    }
    out
}

pub fn render(shell: &mut Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    if !shell.shots.loaded {
        shell.refresh_shots(cx);
    }
    if !shell.shots.watching {
        shell.watch_shots(cx);
    }
    let now = Local::now();
    let st = &shell.shots;
    let view = view_of(&st.shots, st.path, now.year(), now.month0());
    let at_top = st.path.year.is_none();

    let actions = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .child(crate::shaders::count_note(plural(st.shots.len())))
        .child(btn("refresh-shots".into(), "Refresh", false, false).on_click(cx.listener(|this, _, _, cx| this.refresh_shots(cx))))
        .child(btn("open-shots-folder".into(), "Open folder", true, false).on_click(cx.listener(|this, _, _, cx| this.open_shot_folder(cx))));
    let mut page = div().flex().flex_col().gap(px(20.)).pr(px(4.)).child(crate::shaders::page_head("Press F2 in-game to take one. They save to your X Client screenshots folder and show up here right away.", &st.dir, actions));
    if !st.error.is_empty() {
        page = page.child(div().text_size(px(12.)).text_color(danger()).child(st.error.clone()));
    }
    if st.error.is_empty() && st.shots.is_empty() {
        return page.child(
            div()
                .p(px(24.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child("No screenshots yet"))
                .child(note("Launch Minecraft and press F2. New shots appear here automatically.")),
        );
    }

    // Breadcrumbs.
    if !at_top {
        let mut crumbs = div().flex().items_center().gap(px(6.)).text_size(px(12.));
        let mut trail: Vec<(String, FolderPath)> = vec![("Screenshots".into(), FolderPath::default())];
        if let Some(y) = st.path.year
            && (y != now.year() || st.path.month.is_none())
        {
            trail.push((y.to_string(), FolderPath { year: Some(y), month: None }));
        }
        if let (Some(_), Some(m)) = (st.path.year, st.path.month) {
            trail.push((month_name(m), st.path));
        }
        let last = trail.len() - 1;
        for (i, (label, path)) in trail.into_iter().enumerate() {
            crumbs = if i == last {
                crumbs.child(div().font_weight(FontWeight::BOLD).child(label))
            } else {
                crumbs
                    .child(div().id(SharedString::from(format!("crumb-{i}"))).cursor_pointer().text_color(accent_bright()).child(label).on_click(cx.listener(move |this, _, _, cx| {
                        this.shots.viewing = None;
                        this.shots.path = path;
                        cx.notify();
                    })))
                    .child(div().text_color(text_mute()).child("/"))
            };
        }
        page = page.child(crumbs);
    }
    if at_top && !view.visible.is_empty() && !view.folders.is_empty() {
        page = page.child(section_label("This month"));
    }

    for (label, positions) in day_groups(&st.shots, &view.visible, now) {
        let (n_cols, cw) = cols(shell, 220., 12.);
        let mut cells: Vec<gpui::AnyElement> = vec![];
        let count = positions.len();
        for pos in positions {
            let shot = &st.shots[view.visible[pos]];
            cells.push(
                div()
                    .id(SharedString::from(format!("shot-{pos}")))
                    .debug_selector(move || format!("shot-{pos}"))
                    .w(px(cw))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .rounded(px(R_MD))
                    .border_1()
                    .border_color(line())
                    .bg(bg_panel())
                    .cursor_pointer()
                    .hover(|s| s.border_color(line_accent()))
                    .child(thumb(st, &shot.name, cw - 2., ((cw - 2.) * 9. / 16.).floor(), 0.))
                    .child(div().flex().justify_between().px(px(10.)).py(px(8.)).text_size(crate::ui::rem(0.8)).text_color(text_dim()).child(local(shot.taken_at).format("%-I:%M %p").to_string()).child(div().text_color(text_mute()).child(format_size(shot.size))))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.shots.viewing = Some(pos);
                        window.focus(&this.shots.focus);
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        let grid = rows(n_cols, 12., cells);
        page = page.child(div().flex().flex_col().gap(px(10.)).child(crate::shaders::heading(label, Some(count))).child(grid));
    }

    if !view.folders.is_empty() {
        if at_top && !view.visible.is_empty() {
            page = page.child(section_label("Earlier"));
        }
        let (n_cols, fw) = cols(shell, 190., 14.);
        let (cov_w, cov_h) = (fw - 18., ((fw - 18.) * 10. / 16.).floor());
        let mut cells: Vec<gpui::AnyElement> = vec![];
        for (n, f) in view.folders.iter().enumerate() {
            let target = f.path;
            // .shots-folder-covers: 1 fills, 2 side by side, 3 = one tall + two, 4 = 2x2 (3px gaps)
            let (hw, hh) = (((cov_w - 3.) / 2.).floor(), ((cov_h - 3.) / 2.).floor());
            let names: Vec<&str> = f.covers.iter().take(4).map(|&c| st.shots[c].name.as_str()).collect();
            let covers = match names.as_slice() {
                [a] => div().child(thumb(st, a, cov_w, cov_h, 0.)),
                [a, b] => div().flex().gap(px(3.)).child(thumb(st, a, hw, cov_h, 0.)).child(thumb(st, b, hw, cov_h, 0.)),
                [a, b, c] => div().flex().gap(px(3.)).child(thumb(st, a, hw, cov_h, 0.)).child(div().flex().flex_col().gap(px(3.)).child(thumb(st, b, hw, hh, 0.)).child(thumb(st, c, hw, hh, 0.))),
                [a, b, c, d, ..] => div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(div().flex().gap(px(3.)).child(thumb(st, a, hw, hh, 0.)).child(thumb(st, b, hw, hh, 0.)))
                    .child(div().flex().gap(px(3.)).child(thumb(st, c, hw, hh, 0.)).child(thumb(st, d, hw, hh, 0.))),
                [] => div(),
            };
            cells.push(
                div()
                    .id(SharedString::from(format!("folder-{n}")))
                    .debug_selector(move || format!("folder-{n}"))
                    .w(px(fw))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .p(px(8.))
                    .rounded(px(R_MD))
                    .bg(bg_panel())
                    .border_1()
                    .border_color(line())
                    .cursor_pointer()
                    .hover(|s| s.border_color(line_accent()))
                    .child(div().w(px(cov_w)).h(px(cov_h)).rounded(px(R_SM)).overflow_hidden().bg(bg_void()).child(covers))
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .justify_between()
                            .gap(px(8.))
                            .px(px(4.))
                            .pb(px(2.))
                            .child(div().font_family(crate::ui::DISPLAY).font_weight(FontWeight::BOLD).text_size(crate::ui::rem(0.96)).text_color(text()).child(f.label.clone()))
                            .child(div().whitespace_nowrap().text_size(crate::ui::rem(0.72)).text_color(text_mute()).child(f.sub.clone())),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.shots.viewing = None;
                        this.shots.path = target;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        let row = rows(n_cols, 14., cells);
        page = page.child(row);
    }
    page
}

/// The full-size viewer over the window.
pub fn lightbox(shell: &Shell, cx: &mut Context<Shell>) -> Option<impl IntoElement> {
    let i = shell.shots.viewing?;
    let visible = shell.visible_shots();
    let n = visible.len();
    let shot = shell.shots.shots.get(*visible.get(i)?)?.clone();
    let (p1, n1, p2, n2) = (shot.path.clone(), shot.name.clone(), shot.path.clone(), shot.name.clone());
    Some(
        div()
            .id("lightbox")
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .p(px(24.))
            .bg(gpui::rgba(0x000000e6))
            .track_focus(&shell.shots.focus)
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, _: &mut Window, cx| this.shot_key(ev, cx)))
            .child(div().flex_1().min_h_0().w_full().flex().items_center().justify_center().child(img(std::path::PathBuf::from(&shot.path)).max_w_full().max_h_full().object_fit(ObjectFit::Contain)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .w_full()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(local(shot.taken_at).format("%b %-d, %Y, %-I:%M %p").to_string()))
                            .child(note(format!("{} \u{b7} {}", shot.name, format_size(shot.size)))),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .child(btn("shot-newer".into(), "\u{2039}", false, false).when(i == 0, |d| d.opacity(0.4)).on_click(cx.listener(|this, _, _, cx| this.step_shot(-1, cx))))
                            .child(btn("shot-older".into(), "\u{203a}", false, false).when(i + 1 >= n, |d| d.opacity(0.4)).on_click(cx.listener(|this, _, _, cx| this.step_shot(1, cx))))
                            .child(btn("shot-reveal".into(), "Show in folder", false, false).on_click(cx.listener(move |this, _, _, cx| this.reveal_shot(&p1, &n1, cx))))
                            .child(btn("shot-open".into(), "Open", false, false).on_click(cx.listener(move |this, _, _, cx| this.open_shot(&p2, &n2, cx))))
                            .child(btn("shot-close".into(), "Close", true, false).on_click(cx.listener(|this, _, _, cx| {
                                this.shots.viewing = None;
                                cx.notify();
                            }))),
                    ),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, mo: u32, d: u32, h: u32) -> f64 {
        Local.with_ymd_and_hms(y, mo, d, h, 0, 0).unwrap().timestamp_millis() as f64
    }

    fn shots() -> Vec<Shot> {
        // Newest first, as list_screenshots returns them.
        [(2026, 11, 30, 20), (2026, 11, 30, 9), (2026, 11, 29, 22), (2026, 10, 3, 12), (2026, 10, 2, 12), (2026, 3, 1, 8), (2025, 12, 31, 23), (2025, 6, 6, 6)]
            .iter()
            .enumerate()
            .map(|(i, (y, m, d, h))| Shot { name: format!("s{i}.png"), path: format!("C:\\s\\s{i}.png"), size: 1000.0, taken_at: at(*y, *m, *d, *h) })
            .collect()
    }

    #[test]
    fn months_and_years_become_folders() {
        let s = shots();
        let v = view_of(&s, FolderPath::default(), 2026, 10);
        assert_eq!(v.visible, vec![0, 1, 2], "this month stays loose");
        let labels: Vec<_> = v.folders.iter().map(|f| (f.label.as_str(), f.sub.as_str())).collect();
        assert_eq!(labels, vec![("October", "2 screenshots"), ("March", "1 screenshot"), ("2025", "2 months \u{b7} 2 screenshots")]);
        let year = view_of(&s, FolderPath { year: Some(2025), month: None }, 2026, 10);
        assert!(year.visible.is_empty());
        assert_eq!(year.folders.iter().map(|f| f.label.as_str()).collect::<Vec<_>>(), vec!["December", "June"]);
        let month = view_of(&s, FolderPath { year: Some(2026), month: Some(9) }, 2026, 10);
        assert_eq!(month.visible, vec![3, 4]);
        assert!(month.folders.is_empty());
    }

    #[test]
    fn thumbnails_are_small_and_cached() {
        let dir = std::env::temp_dir().join(format!("xclient-thumbs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("big.png");
        image::RgbImage::from_pixel(1600, 900, image::Rgb([200, 30, 90])).save(&src).unwrap();
        let t = ensure_thumb(&src, &dir.join("cache"), "big.png-1-2").unwrap();
        let (w, h) = image::image_dimensions(&t).unwrap();
        assert!(w <= 440 && h <= 248 && w >= 400, "{w}x{h}");
        assert!(std::fs::metadata(&t).unwrap().len() < 20_000);
        assert_eq!(ensure_thumb(&src, &dir.join("cache"), "big.png-1-2").unwrap(), t, "reused");
        std::fs::write(dir.join("bad.png"), b"nope").unwrap();
        assert!(ensure_thumb(&dir.join("bad.png"), &dir.join("cache"), "bad").is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn folder_signature_notices_changes() {
        let dir = std::env::temp_dir().join(format!("xclient-sig-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let empty = folder_signature(&dir);
        assert_eq!(empty.0, 0);
        std::fs::write(dir.join("a.png"), b"x").unwrap();
        let one = folder_signature(&dir);
        assert_eq!(one.0, 1);
        assert_ne!(one, empty);
        assert_eq!(folder_signature(&dir.join("missing")), (0, 0));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn days() {
        let s = shots();
        let now = Local.with_ymd_and_hms(2026, 11, 30, 21, 0, 0).unwrap();
        let g = day_groups(&s, &[0, 1, 2, 3], now);
        assert_eq!(g[0], ("Today".to_string(), vec![0, 1]));
        assert_eq!(g[1], ("Yesterday".to_string(), vec![2]));
        assert_eq!(g[2].0, "Saturday, October 3, 2026");
        assert_eq!(format_size(512.0), "1 KB");
        assert_eq!(format_size(5.0 * 1024.0 * 1024.0), "5.0 MB");
    }
}
