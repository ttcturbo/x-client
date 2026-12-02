//! My Mods (src/components/LibraryView.tsx with App.tsx's handlers): the active profile's mods,
//! Enable / Disable, Remove, importing .jar files, and Modrinth updates for this profile's
//! Minecraft version (checked when the page opens or the mods / version change; Update and
//! Update all download them, as migrateMods does).

use crate::data::{self, Snapshot};
use crate::library::{self, Item, Removal};
use crate::shell::Shell;
use crate::theme::*;
use gpui::{Context, FontWeight, IntoElement, ObjectFit, PathPromptOptions, SharedString, div, img, prelude::*, px};
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use xclient_core::{game_log, http, js, launcher_store, library_sync, mod_migrate};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Check {
    #[default]
    Idle,
    Checking,
    Failed,
}

#[derive(Default)]
pub struct ModsState {
    /// Newest Modrinth build of each mod / resource pack for this version, by item id.
    pub updates: HashMap<String, Value>,
    pub check: Check,
    /// What the last check was for: re-check only when files or the version change.
    check_key: String,
    pub updating: HashSet<String>,
    /// Downloaded icons by URL: None while fetching or when it could not be used.
    pub icons: HashMap<String, Option<std::path::PathBuf>>,
    /// The profile's items, read again only when launcher-state.json changes.
    cache: Option<(Option<std::time::SystemTime>, String, Vec<Item>)>,
}

impl ModsState {
    pub(crate) fn items(&mut self, active_profile: &str) -> Vec<Item> {
        let mtime = std::fs::metadata(launcher_store::state_path(&data::app_data())).and_then(|m| m.modified()).ok();
        match &self.cache {
            Some((t, p, items)) if *t == mtime && mtime.is_some() && p == active_profile => items.clone(),
            _ => {
                let items = library::active_items(&load_state());
                self.cache = Some((mtime, active_profile.to_string(), items.clone()));
                items
            }
        }
    }
}

/// A row that has a newer build (the same version number re-uploaded isn't one).
fn outdated(row: &Value) -> bool {
    let (from, to) = (js::or_empty(row.get("fromVersion")), js::or_empty(row.get("toVersion")));
    js::or_empty(row.get("status")) == "update" && !(!from.is_empty() && from == to)
}

pub(crate) fn load_state() -> Value {
    launcher_store::load_launcher_state(&data::app_data()).unwrap_or(Value::Null)
}

impl Shell {
    /// Change launcher-state.json and reload what the window shows. Err is the message to show.
    pub(crate) fn edit_state<T>(&mut self, f: impl FnOnce(&mut Value) -> T) -> Result<T, String> {
        let dir = data::app_data();
        let mut state = load_state();
        if !state.is_object() {
            return Err("No launcher state yet: open the profile once in X Client".into());
        }
        let out = f(&mut state);
        self.mods.cache = None;
        launcher_store::save_launcher_state(&dir, &state).map_err(|e| format!("Could not save: {e}"))?;
        self.data = Snapshot::load(&dir);
        Ok(out)
    }

    /// useLibrary's startup rescan of .xclient: files on disk the library does not know join it.
    pub(crate) fn scan_game_library(&mut self) {
        if cfg!(test) {
            return;
        }
        let app = data::app_data().to_string_lossy().into_owned();
        let Ok(r) = xclient_core::library_sync::scan_game_library_files(&app) else { return };
        let items = r.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
        if items.is_empty() {
            return;
        }
        let now = xclient_core::clock::now_ms();
        if let Ok(true) = self.edit_state(|st| library::claim_disk_items(st, &items, now)) {
            crate::applog::info("claimed files found in .xclient");
        }
    }

    pub(crate) fn toggle_mod(&mut self, item: &Item, cx: &mut Context<Self>) {
        let on = !item.enabled;
        let profile = self.data.profile().name.clone();
        self.status = match self.edit_state(|st| library::set_enabled(st, &item.id, on)) {
            Ok(()) => format!("{} {} on {profile}", if on { "Enabled" } else { "Disabled" }, item.title).into(),
            Err(e) => e.into(),
        };
        crate::applog::info(&self.status);
        cx.notify();
    }

    pub(crate) fn remove_mod(&mut self, id: &str, cx: &mut Context<Self>) {
        self.status = match self.edit_state(|st| library::uninstall(st, id)) {
            Err(e) => e.into(),
            Ok(Removal::NotFound) => "Mod not found".into(),
            Ok(Removal::KeptForOtherProfile) => "Removed from this profile (kept for another profile)".into(),
            Ok(Removal::Files(payload)) => {
                let app = data::app_data().to_string_lossy().into_owned();
                match library_sync::remove_game_library_files(&app, &payload) {
                    Ok(r) => {
                        let m = js::or_empty(r.get("message"));
                        if m.is_empty() { "Removed from the game folder".into() } else { m.into() }
                    }
                    Err(e) => e.into(),
                }
            }
        };
        crate::applog::info(&format!("remove {id}: {}", self.status));
        cx.notify();
    }

    /// "Add files": pick files of this kind, add them to the library and the profile, then
    /// what each kind does next (resource packs are copied into the game, mod packs installed).
    pub(crate) fn import_files(&mut self, kind: &'static str, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some("Import".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let _ = this.update(cx, |this, cx| this.add_files(kind, paths, cx));
        })
        .detach();
    }

    pub(crate) fn add_files(&mut self, kind: &'static str, paths: Vec<std::path::PathBuf>, cx: &mut Context<Self>) {
        let (label, exts): (&str, &[&str]) = match kind {
            "resourcepack" => ("Resource pack", &["zip"]),
            "modpack" => ("Mod pack", &["mrpack", "zip"]),
            _ => ("Mod", &["jar"]),
        };
        let files: Vec<_> = paths.into_iter().filter(|p| p.extension().is_some_and(|e| exts.iter().any(|x| e.eq_ignore_ascii_case(x)))).collect();
        if files.is_empty() {
            self.status = format!("Pick {} files to import", exts.iter().map(|e| format!(".{e}")).collect::<Vec<_>>().join(" or ")).into();
            cx.notify();
            return;
        }
        let now = xclient_core::clock::now_ms();
        let name_of = |p: &std::path::Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let mut added: Vec<(String, String, String)> = vec![]; // id, path, name
        let result = self.edit_state(|st| {
            for p in &files {
                let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                let path = p.to_string_lossy().into_owned();
                let id = library::add_local_file(st, &path, size, kind, now);
                added.push((id, path, name_of(p)));
            }
        });
        if let Err(e) = result {
            self.status = e.into();
            cx.notify();
            return;
        }
        let app = data::app_data().to_string_lossy().into_owned();
        let root = library_sync::x_client_dir(&app);
        self.status = match (kind, added.as_slice()) {
            ("modpack", [(_, _, n), ..]) => format!("Installing mod pack \u{b7} {n}"),
            ("resourcepack", [(_, _, n)]) => format!("Resource pack added \u{b7} {n} \u{2192} resourcepacks folder"),
            (_, [(_, _, n)]) if kind == "mod" => format!("Imported {n}"),
            (_, list) => format!("{label}s added \u{b7} {}", list.len()),
        }
        .into();
        if kind == "resourcepack" {
            for (_, path, name) in &added {
                if let Err(e) = library_sync::install_resource_pack_to_game(&root, Some(path), Some(name), true) {
                    self.status = format!("Could not copy {name}: {}", e.message()).into();
                }
            }
        }
        if kind == "modpack" {
            for (id, path, name) in added.clone() {
                self.install_modpack(id, path, name, cx);
            }
        }
        crate::applog::info(&self.status);
        cx.notify();
    }

    /// Save the archive, install it into the game folder, and take the pack's version / loader.
    fn install_modpack(&mut self, id: String, path: String, name: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let app = data::app_data().to_string_lossy().into_owned();
            let (a2, n2) = (app.clone(), name.clone());
            let task = http::runtime().spawn(crate::game::off_thread(
                move || async move {
                    let persisted = xclient_core::modpacks::persist_modpack_archive(&a2, &path, &n2)?;
                    if !js::truthy(persisted.get("ok")) {
                        return Err(js::or_empty(persisted.get("message")));
                    }
                    let game_dir = library_sync::ensure_game_dirs(&library_sync::x_client_dir(&a2))?;
                    let saved = js::or_empty(persisted.get("filePath"));
                    let mut log = |l: String| game_log::log(&l, "info");
                    let r = xclient_core::modpacks::install_modpack(&saved, &game_dir, &mut log).await?;
                    Ok((persisted, r))
                },
                Err,
            ));
            let r = task.await.unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |this, cx| {
                match r {
                    Err(e) => this.status = format!("Could not install {name}: {e}").into(),
                    Ok((persisted, r)) => {
                        let g = |k: &str| js::or_empty(r.get(k));
                        let minecraft = [g("minecraft"), g("mcVersion")].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
                        let failed = js::to_number(r.get("failed")) as u64;
                        let message = {
                            let w = g("warning");
                            if !w.is_empty() {
                                w
                            } else {
                                let n = g("name");
                                format!("Installed {}{}", if n.is_empty() { "mod pack".into() } else { n }, if failed > 0 { format!(" ({failed} file(s) couldn't download)") } else { String::new() })
                            }
                        };
                        let (fp, fname) = (js::or_empty(persisted.get("filePath")), js::or_empty(persisted.get("fileName")));
                        let loader = g("loader");
                        this.status = match this.edit_state(|st| library::apply_modpack_result(st, &id, &name, &fp, &fname, &minecraft, &loader, &message)) {
                            Ok(()) => message.into(),
                            Err(e) => e.into(),
                        };
                    }
                }
                crate::applog::info(&this.status);
                cx.notify();
            });
        })
        .detach();
    }

    /// Check Modrinth when the mods' files or the version changed since the last check.
    pub(crate) fn ensure_update_check(&mut self, items: &[Item], cx: &mut Context<Self>) {
        let p = self.data.profile().clone();
        let checked: Vec<&Item> = items.iter().filter(|i| i.kind == "mod" || i.kind == "resourcepack").collect();
        let key = format!(
            "{}|{}|{}",
            p.mc_version,
            p.loader,
            checked.iter().map(|i| format!("{}={}", i.id, if i.file_path.is_empty() { &i.file_name } else { &i.file_path })).collect::<Vec<_>>().join(",")
        );
        if key == self.mods.check_key {
            return;
        }
        self.mods.check_key = key.clone();
        // Tests never reach Modrinth.
        if checked.is_empty() || cfg!(test) {
            self.mods.updates.clear();
            self.mods.check = Check::Idle;
            return;
        }
        self.mods.check = Check::Checking;
        let payload = json!({
            "items": checked.iter().map(|i| json!({ "id": i.id, "title": i.title, "kind": i.kind, "filePath": i.file_path, "fileName": i.file_name })).collect::<Vec<_>>(),
            "mcVersion": p.mc_version,
            "loader": p.loader,
        });
        cx.spawn(async move |this, cx| {
            let task = http::runtime().spawn(crate::game::off_thread(move || async move { mod_migrate::check_mods_for_version(&payload).await }, |e| json!({ "ok": false, "message": e })));
            let r = task.await.unwrap_or_else(|e| json!({ "ok": false, "message": e.to_string() }));
            let _ = this.update(cx, |this, cx| {
                if this.mods.check_key != key {
                    return; // something newer is being checked
                }
                if js::truthy(r.get("ok")) {
                    let rows = r.get("mods").and_then(Value::as_array).cloned().unwrap_or_default();
                    this.mods.updates = rows.into_iter().map(|m| (js::or_empty(m.get("id")), m)).collect();
                    this.mods.check = Check::Idle;
                } else {
                    crate::applog::warn(&format!("update check failed: {}", js::or_empty(r.get("message"))));
                    this.mods.check = Check::Failed;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Update one item (Some) or every outdated one (None), as App.tsx updateMod / updateAll.
    fn update_mods(&mut self, only: Option<String>, cx: &mut Context<Self>) {
        let rows: Vec<Value> = match &only {
            Some(id) => self.mods.updates.get(id).filter(|r| js::or_empty(r.get("status")) == "update").cloned().into_iter().collect(),
            None => self.mods.updates.values().filter(|r| outdated(r)).cloned().collect(),
        };
        if rows.is_empty() || (only.is_none() && !self.mods.updating.is_empty()) {
            return;
        }
        let ids: Vec<String> = rows.iter().map(|r| js::or_empty(r.get("id"))).collect();
        if ids.iter().any(|id| self.mods.updating.contains(id)) {
            return;
        }
        let to = self.data.profile().mc_version.clone();
        let state = load_state();
        let lib: HashMap<String, String> = library::active_items(&state).into_iter().map(|i| (i.id, i.file_path)).collect();
        let payload = json!({
            "keepPaths": library::keep_paths(&state, &ids, &to),
            "mods": rows.iter().map(|r| {
                let mut r = r.clone();
                if let Some(o) = r.as_object_mut() {
                    let path = lib.get(&js::or_empty(o.get("id"))).cloned().unwrap_or_default();
                    o.insert("fromPath".into(), if path.is_empty() { Value::Null } else { json!(path) });
                }
                r
            }).collect::<Vec<_>>(),
        });
        self.mods.updating.extend(ids.iter().cloned());
        let title = js::or_empty(rows[0].get("title"));
        self.status = if only.is_some() { format!("Updating {title}\u{2026}") } else { format!("Updating {} item{} for {to}\u{2026}", ids.len(), if ids.len() == 1 { "" } else { "s" }) }.into();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let app = data::app_data().to_string_lossy().into_owned();
            let task = http::runtime().spawn(crate::game::off_thread(
                move || async move {
                    let mut log = |line: String| game_log::log(&line, "info");
                    mod_migrate::migrate_mods_to_version(&app, &payload, &mut log).await
                },
                Err,
            ));
            let r = task.await.unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |this, cx| {
                for id in &ids {
                    this.mods.updating.remove(id);
                }
                this.status = match r {
                    Err(e) => format!("Could not update: {e}").into(),
                    Ok(r) => {
                        let list = |k: &str| r.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
                        let (updated, failed) = (list("updated"), list("failed"));
                        let patches: Vec<(String, String, String)> = updated.iter().map(|u| (js::or_empty(u.get("id")), js::or_empty(u.get("filePath")), js::or_empty(u.get("fileName")))).collect();
                        let saved = this.edit_state(|st| library::update_item_files(st, &patches, &to));
                        match (saved, only.is_some()) {
                            (Err(e), _) => e.into(),
                            (Ok(()), true) if !updated.is_empty() => {
                                let row = &rows[0];
                                let v = js::or_empty(row.get("toVersion"));
                                format!("Updated {title} to {}", if v.is_empty() { js::or_empty(row.get("toFile")) } else { v }).into()
                            }
                            (Ok(()), true) => {
                                let m = failed.first().map(|f| js::or_empty(f.get("message"))).unwrap_or_default();
                                format!("Could not update {title}: {}", if m.is_empty() { "download failed".into() } else { m }).into()
                            }
                            (Ok(()), false) => format!(
                                "Updated {} of {}{}",
                                updated.len(),
                                ids.len(),
                                if failed.is_empty() { String::new() } else { format!(" \u{b7} {} failed", failed.len()) }
                            )
                            .into(),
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

pub(crate) fn btn(id: SharedString, label: impl Into<SharedString>, primary: bool, danger_style: bool) -> gpui::Stateful<gpui::Div> {
    let sel = id.to_string();
    div()
        .id(id)
        .debug_selector(move || sel.clone())
        .flex_none()
        .px(px(12.))
        .py(px(6.))
        .rounded(px(6.))
        .text_size(px(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .when(primary, |d| d.bg(accent()).text_color(on_accent()).hover(|s| s.bg(accent_bright())))
        .when(danger_style, |d| d.border_1().border_color(danger()).text_color(danger()).hover(|s| s.bg(gpui::rgba(0xef44441f))))
        .when(!primary && !danger_style, |d| d.border_1().border_color(line()).hover(|s| s.bg(bg_hover())))
        .child(label.into())
}

pub(crate) fn note(text: impl Into<SharedString>) -> impl IntoElement {
    div().flex_none().text_size(px(12.)).text_color(text_mute()).child(text.into())
}

fn source_color(source: &str) -> gpui::Rgba {
    match source {
        "modrinth" => gpui::rgb(0x1bd96a),
        "curseforge" => gpui::rgb(0xf16436),
        "fabric" => gpui::rgb(0xdbd0b4),
        _ => text_dim(),
    }
}

/// ImportZone: a title, a line about it and the Add files button.
pub(crate) fn drop_zone(id: &'static str, kind: &'static str, title: &'static str, subtitle: SharedString, cx: &mut Context<Shell>) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .p(px(16.))
        .rounded(px(10.))
        .border_1()
        .border_color(line())
        .bg(bg_panel())
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(div().text_size(px(14.)).font_weight(FontWeight::BOLD).child(title))
                .child(div().text_size(px(12.)).text_color(text_mute()).child(subtitle)),
        )
        .child(btn(id.into(), "Add files", true, false).on_click(cx.listener(move |this, _, _, cx| this.import_files(kind, cx))))
}

/// The line above My Mods and Resource Packs: what the update check found, and Update all.
pub(crate) fn update_bar(shell: &Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    let p = shell.data.profile();
    let pending = shell.mods.updates.values().filter(|r| outdated(r)).count();
    let busy = !shell.mods.updating.is_empty();
    let bar_note = match shell.mods.check {
        Check::Checking => format!("Checking for updates for {}…", p.mc_version),
        Check::Failed => "Can't reach Modrinth to check updates".into(),
        Check::Idle if pending > 0 => format!("{pending} mod/resource pack update{} for {}", if pending == 1 { "" } else { "s" }, p.mc_version),
        Check::Idle => format!("Mods and resource packs are up to date for {}", p.mc_version),
    };
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .child(note(bar_note))
        .child(
            btn("update-all".into(), if busy { "Updating…" } else { "Update all" }, pending > 0 && !busy, false)
                .when(pending == 0 || busy, |d| d.opacity(0.5).cursor_default())
                .on_click(cx.listener(|this, _, _, cx| this.update_mods(None, cx))),
        )
}

impl Shell {
    /// Fetch the icons of listed mods once (small PNG/JPEG copies in the icon cache).
    fn ensure_icons(&mut self, items: &[Item], cx: &mut Context<Self>) {
        let urls: Vec<String> = items.iter().map(|i| i.icon_url.clone()).collect();
        self.ensure_images(urls, 80, cx);
    }

    /// Fetch pictures once into the cache (at most `max` px a side); `mods.icons` holds the files.
    pub(crate) fn ensure_images(&mut self, urls: Vec<String>, max: u32, cx: &mut Context<Self>) {
        if cfg!(test) {
            return;
        }
        for url in urls.into_iter().filter(|u| u.starts_with("http")) {
            if self.mods.icons.contains_key(&url) {
                continue;
            }
            self.mods.icons.insert(url.clone(), None);
            cx.spawn(async move |this, cx| {
                let u2 = url.clone();
                let task = http::runtime().spawn(async move {
                    let dir = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("xclient-rs").join(if max == 80 { "mod-icons".to_string() } else { format!("images-{max}") });
                    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                    let key: u64 = u2.bytes().fold(1469598103934665603, |h, b| (h ^ b as u64).wrapping_mul(1099511628211));
                    let dest = dir.join(format!("{key:016x}.png"));
                    if dest.exists() {
                        return Ok::<_, String>(dest);
                    }
                    let (code, bytes) = http::get_bytes_following(&u2, &[("User-Agent".into(), "X-Client (native launcher)".into())]).await?;
                    if code != 200 {
                        return Err(format!("icon {code}"));
                    }
                    let small = image::load_from_memory(&bytes).map_err(|e| e.to_string())?.resize(max, max, image::imageops::FilterType::Triangle);
                    small.save_with_format(&dest, image::ImageFormat::Png).map_err(|e| e.to_string())?;
                    Ok(dest)
                });
                if let Ok(Ok(p)) = task.await {
                    let _ = this.update(cx, |this, cx| {
                        this.mods.icons.insert(url, Some(p));
                        cx.notify();
                    });
                }
            })
            .detach();
        }
    }
}

pub fn render(shell: &mut Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    let all = shell.mods.items(&shell.data.profile().id.clone());
    shell.ensure_update_check(&all, cx);
    let mut page = div().flex().flex_col().gap(px(12.));
    page = page.child(drop_zone("import-mods", "mod", "Import client mods", "Add .jar files from anywhere: Fabric, Forge, or NeoForge client mods.".into(), cx));
    page = page.child(update_bar(shell, cx));

    shell.ensure_icons(&all, cx);
    let query = shell.search.read(cx).text().to_string();
    let all_mods: Vec<Item> = all.into_iter().filter(|i| i.kind == "mod").collect();
    let mods: Vec<Item> = all_mods.iter().filter(|i| library::matches(i, &query, true)).cloned().collect();
    if !all_mods.is_empty() && mods.is_empty() {
        return page.child(div().p(px(24.)).text_size(px(13.)).text_color(text_mute()).child(format!("No mods match \u{201c}{}\u{201d}.", query.trim())));
    }
    if mods.is_empty() {
        return page.child(
            div()
                .p(px(24.))
                .text_size(px(13.))
                .text_color(text_mute())
                .child("No mods on this profile yet. Browse or import a .jar. Mods only appear on the profile you add them to."),
        );
    }

    let mut list = div().flex().flex_col().gap(px(6.));
    for (n, item) in mods.into_iter().enumerate() {
        let initial = item.title.chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
        let mut info = format!(
            "{} \u{b7} {} \u{b7} {} \u{b7} {}",
            if item.enabled { "Enabled" } else { "Disabled" },
            item.source,
            item.loader,
            item.version
        );
        if !item.description.is_empty() {
            info.push_str(" \u{b7} ");
            info.extend(item.description.chars().take(80));
        }
        let row_update = shell.mods.updates.get(&item.id).cloned();
        let update: gpui::AnyElement = if shell.mods.updating.contains(&item.id) {
            btn(format!("updating-{n}").into(), "Updating\u{2026}", true, false).opacity(0.6).cursor_default().into_any_element()
        } else if let Some(row) = row_update.as_ref().filter(|r| outdated(r)) {
            let id = item.id.clone();
            let from = [js::or_empty(row.get("fromVersion")), js::or_empty(row.get("fromFile"))].into_iter().find(|s| !s.is_empty()).unwrap_or("Installed".into());
            let to = [js::or_empty(row.get("toVersion")), js::or_empty(row.get("toFile"))].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .child(note(format!("{from} \u{2192} {to}")))
                .child(btn(format!("update-{n}").into(), "Update", true, false).on_click(cx.listener(move |this, _, _, cx| this.update_mods(Some(id.clone()), cx))))
                .into_any_element()
        } else if let Some(row) = row_update {
            let st = js::or_empty(row.get("status"));
            note(if st == "current" || st == "update" { "Up to date" } else { "No update found" }).into_any_element()
        } else {
            match shell.mods.check {
                Check::Checking => note("Checking\u{2026}").into_any_element(),
                Check::Failed => note("Can't check updates").into_any_element(),
                Check::Idle => div().into_any_element(),
            }
        };
        let toggle_item = item.clone();
        let remove_id = item.id.clone();
        list = list.child(
            div()
                .id(SharedString::from(format!("mod-row-{n}")))
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(12.))
                .py(px(10.))
                .rounded(px(8.))
                .bg(bg_panel())
                .border_1()
                .border_color(line_subtle())
                .when(!item.enabled, |d| d.opacity(0.6))
                .child(
                    div()
                        .size(px(40.))
                        .flex_none()
                        .rounded(px(8.))
                        .bg(bg_elevated())
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(16.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(text_dim())
                        .overflow_hidden()
                        .child(match shell.mods.icons.get(&item.icon_url).cloned().flatten() {
                            Some(p) => img(p).size(px(40.)).object_fit(ObjectFit::Cover).into_any_element(),
                            None => div().child(initial).into_any_element(),
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).truncate().child(item.title.clone()))
                        .child(div().text_size(px(11.)).text_color(text_mute()).truncate().child(info)),
                )
                .child(
                    div()
                        .flex_none()
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(source_color(&item.source))
                        .text_size(px(10.))
                        .text_color(source_color(&item.source))
                        .child(item.source.clone()),
                )
                .child(update)
                .child(
                    btn(format!("toggle-{n}").into(), if item.enabled { "Disable" } else { "Enable" }, !item.enabled, false)
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_mod(&toggle_item, cx))),
                )
                .child(btn(format!("remove-{n}").into(), "Remove", false, true).on_click(cx.listener(move |this, _, _, cx| this.remove_mod(&remove_id, cx)))),
        );
    }
    page.child(list)
}
