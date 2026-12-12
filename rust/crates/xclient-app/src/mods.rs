//! My Mods (src/components/LibraryView.tsx with App.tsx's handlers): the active profile's mods,
//! Enable / Disable, Remove, importing .jar files, and Modrinth updates for this profile's
//! Minecraft version (checked when the page opens or the mods / version change; Update and
//! Update all download them, as migrateMods does).

use crate::data::{self, Snapshot};
use crate::library::{self, Item, Removal};
use crate::shell::{Page, Shell};
use crate::theme::*;
use gpui::{Context, FontWeight, IntoElement, ObjectFit, PathPromptOptions, SharedString, div, img, prelude::*};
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
        data::ensure_profile(&mut state);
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
        // Hydration first: useLibrary folds duplicate rows (same file) and saves that.
        let mut st = load_state();
        if st.is_object() && library::apply_dedupe(&mut st) {
            let saved = launcher_store::save_launcher_state(&data::app_data(), &st);
            crate::applog::info(&format!("folded duplicate library rows (saved: {})", saved.is_ok()));
            self.mods.cache = None;
            self.data = Snapshot::load(&data::app_data());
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

    /// Files dragged onto the window from Explorer (or anywhere else). Each file goes where its
    /// type belongs: .jar to mods, .mrpack to mod packs, and .zip to whichever of Resource Packs,
    /// Shaders or Mod Packs is open, since a .zip could be any of those.
    pub(crate) fn drop_files(&mut self, paths: Vec<std::path::PathBuf>, cx: &mut Context<Self>) {
        let ext = |p: &std::path::Path| p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let files: Vec<_> = paths.into_iter().filter(|p| p.is_file()).collect();
        let pick = |want: &str| files.iter().filter(|p| ext(p) == want).cloned().collect::<Vec<_>>();
        let (jars, mrpacks, zips) = (pick("jar"), pick("mrpack"), pick("zip"));
        crate::applog::info(&format!("drop: {} jar, {} mrpack, {} zip, {} other", jars.len(), mrpacks.len(), zips.len(), files.len() - jars.len() - mrpacks.len() - zips.len()));
        if jars.is_empty() && mrpacks.is_empty() && zips.is_empty() {
            self.status = "Drop .jar mods, .mrpack mod packs, or .zip resource packs and shaders".into();
            cx.notify();
            return;
        }
        let zip_kind = match self.page {
            Page::Resources => Some("resourcepack"),
            Page::Shaders => Some("shader"),
            Page::Packs => Some("modpack"),
            _ => None,
        };
        let mut landed = None;
        if !jars.is_empty() {
            self.add_files("mod", jars, cx);
            landed = Some(Page::Library);
        }
        let mut packs = mrpacks;
        match zip_kind {
            Some("modpack") => packs.extend(zips.iter().cloned()),
            Some("resourcepack") => self.add_files("resourcepack", zips.clone(), cx),
            Some(_) => self.add_shader_files(zips.clone(), cx),
            None => {}
        }
        if !packs.is_empty() {
            self.add_files("modpack", packs, cx);
            landed = landed.or(Some(Page::Packs));
        }
        if zip_kind.is_none() && !zips.is_empty() {
            self.status = "Open Resource Packs, Shaders or Mod Packs and drop .zip files there, so they go to the right place".into();
            crate::applog::info(&self.status);
        }
        // Dropped somewhere unrelated (say Play): show where the files went.
        if let Some(to) = landed {
            if zip_kind.is_none() && !matches!(self.page, Page::Library | Page::Browse | Page::Packs) {
                let status = self.status.clone();
                self.navigate(to, cx);
                self.status = status;
            }
        }
        cx.notify();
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

/// `.btn` with `.btn-primary`, `.btn-danger` or `.btn-ghost` (index.css + handmade.css).
pub(crate) fn btn(id: SharedString, label: impl Into<SharedString>, primary: bool, danger_style: bool) -> gpui::Stateful<gpui::Div> {
    use crate::ui::{Btn, button};
    let sel = id.to_string();
    let kind = if primary { Btn::Primary } else if danger_style { Btn::Danger } else { Btn::Ghost };
    button(id, label, kind, false).debug_selector(move || sel.clone())
}

pub(crate) fn note(text: impl Into<SharedString>) -> impl IntoElement {
    div().flex_none().text_size(crate::ui::rem(0.78)).line_height(gpui::relative(1.4)).text_color(text_mute()).child(text.into())
}

/// ImportZone's `.drop-zone`: a dashed box with the title in the pixel font, a line about it and Add files.
pub(crate) fn drop_zone(id: &'static str, kind: &'static str, title: &'static str, subtitle: SharedString, cx: &mut Context<Shell>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .px(px(24.))
        .py(px(32.))
        .mb(px(18.))
        .rounded(px(R_MD))
        .border(px(1.5))
        .border_dashed()
        .border_color(line_strong())
        .bg(gpui::Rgba { r: 0.078 + accent().r * 0.05, g: 0.078 + accent().g * 0.05, b: 0.082 + accent().b * 0.05, a: 1.0 })
        .drag_over::<gpui::ExternalPaths>(|s, _, _, _| s.border_color(accent()).bg(accent_soft()))
        .child(div().mb(px(6.)).font_family(crate::ui::DISPLAY).text_size(crate::ui::rem(0.96)).font_weight(FontWeight::BOLD).text_color(text()).child(title))
        .child(div().mb(px(16.)).text_size(crate::ui::rem(0.85)).text_color(text_dim()).text_center().child(subtitle))
        .child(btn(id.into(), "Add files", true, false).on_click(cx.listener(move |this, _, _, cx| this.import_files(kind, cx))))
}

/// `.empty`: a dashed panel with a centred note.
pub(crate) fn empty(text: impl Into<SharedString>) -> impl IntoElement {
    div()
        .px(px(20.))
        .py(px(44.))
        .rounded(px(R_MD))
        .border_1()
        .border_dashed()
        .border_color(line())
        .bg(bg_panel())
        .text_center()
        .text_size(crate::ui::rem(0.88))
        .text_color(text_mute())
        .child(text.into())
}

/// `.lib-row`: icon (or the initial), title and a line under it; the caller adds the tag and buttons.
pub(crate) fn lib_row(id: String, enabled: bool, icon: Option<std::path::PathBuf>, title: &str, info: String) -> gpui::Stateful<gpui::Div> {
    let initial = title.chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
    let sel = id.clone();
    let icon = match icon {
        Some(p) => div().size(px(40.)).flex_none().rounded(px(R_SM)).overflow_hidden().border_1().border_color(line()).bg(bg_elevated()).child(img(p).size_full().object_fit(ObjectFit::Cover)),
        None => div()
            .size(px(40.))
            .flex_none()
            .rounded(px(R_SM))
            .border_1()
            .border_color(line_accent())
            .bg(accent_a(0.10))
            .flex()
            .items_center()
            .justify_center()
            .font_family(crate::ui::DISPLAY)
            .font_weight(FontWeight::BOLD)
            .text_size(crate::ui::rem(1.05))
            .text_color(accent_bright())
            .child(initial),
    };
    div()
        .id(SharedString::from(id))
        .debug_selector(move || sel.clone())
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(14.))
        .py(px(11.))
        .rounded(px(R_MD))
        .bg(bg_panel())
        .border_1()
        .border_color(line())
        .cursor_pointer()
        .hover(|s| s.border_color(line_strong()).bg(bg_elevated()))
        .when(!enabled, |d| d.opacity(0.55))
        .child(icon)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().text_size(crate::ui::rem(0.9)).font_weight(FontWeight::SEMIBOLD).text_color(text()).truncate().child(title.to_string()))
                .child(div().text_size(crate::ui::rem(0.75)).text_color(text_mute()).truncate().child(info)),
        )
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
        .mb(px(12.))
        .px(px(14.))
        .py(px(10.))
        .rounded(px(R_MD))
        .border_1()
        .border_color(line())
        .bg(bg_panel())
        .child(div().min_w_0().text_size(crate::ui::rem(0.75)).text_color(text_mute()).child(bar_note))
        .child(
            btn("update-all".into(), if busy { "Updating…" } else { "Update all" }, true, false)
                .when(pending == 0 || busy, |d| d.opacity(0.42).cursor_default())
                .on_click(cx.listener(move |this, _, _, cx| {
                    if pending > 0 && this.mods.updating.is_empty() {
                        this.update_mods(None, cx)
                    }
                })),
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
    let mut page = div().flex().flex_col();
    page = page.child(update_bar(shell, cx));
    page = page.child(drop_zone("import-mods", "mod", "Import client mods", "Drop in .jar files from anywhere: Fabric, Forge, or NeoForge client mods.".into(), cx));

    shell.ensure_icons(&all, cx);
    let query = shell.search.read(cx).text().to_string();
    let all_mods: Vec<Item> = all.into_iter().filter(|i| i.kind == "mod").collect();
    let mods: Vec<Item> = all_mods.iter().filter(|i| library::matches(i, &query, true)).cloned().collect();
    if !all_mods.is_empty() && mods.is_empty() {
        return page.child(empty(format!("No mods match \u{201c}{}\u{201d}.", query.trim())));
    }
    if mods.is_empty() {
        return page.child(empty("No mods on this profile yet. Browse or import a .jar. Mods only appear on the profile you add them to."));
    }

    let mut list = div().flex().flex_col().gap(px(8.));
    for (n, item) in mods.into_iter().enumerate() {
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
            btn(format!("updating-{n}").into(), "Updating\u{2026}", true, false).opacity(0.42).cursor_default().into_any_element()
        } else if row_update.as_ref().is_some_and(outdated) {
            let id = item.id.clone();
            btn(format!("update-{n}").into(), "Update", true, false)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.update_mods(Some(id.clone()), cx)
                }))
                .into_any_element()
        } else if let Some(row) = row_update {
            let st = js::or_empty(row.get("status"));
            update_note(if st == "current" || st == "update" { "Up to date" } else { "No update found" }).into_any_element()
        } else {
            match shell.mods.check {
                Check::Checking => update_note("Checking\u{2026}").into_any_element(),
                Check::Failed => update_note("Can't check updates").into_any_element(),
                Check::Idle => div().into_any_element(),
            }
        };
        let toggle_item = item.clone();
        let remove_id = item.id.clone();
        let detail = item_as_catalog(&item);
        let icon = shell.mods.icons.get(&item.icon_url).cloned().flatten();
        list = list.child(
            lib_row(format!("mod-row-{n}"), item.enabled, icon, &item.title, info)
                .on_click(cx.listener(move |this, _, _, cx| this.open_detail(detail.clone(), cx)))
                .child(crate::browse::tag(&item.source, if item.source == "modrinth" || item.source == "curseforge" || item.source == "fabric" { &item.source } else { "local" }))
                .child(update)
                .child(
                    btn(format!("toggle-{n}").into(), if item.enabled { "Disable" } else { "Enable" }, !item.enabled, false).on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_mod(&toggle_item, cx)
                    })),
                )
                .child(btn(format!("remove-{n}").into(), "Remove", false, true).on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.remove_mod(&remove_id, cx)
                }))),
        );
    }
    page.child(list)
}

/// `.lib-update-note`.
fn update_note(text: &'static str) -> impl IntoElement {
    div().flex_none().whitespace_nowrap().text_size(crate::ui::rem(0.75)).text_color(text_mute()).child(text)
}

/// LibraryView / ImportZone's asCatalog: a library item as the detail window takes it.
pub(crate) fn item_as_catalog(item: &Item) -> crate::browse::CatalogMod {
    let slug = ["mrrp-", "mr-", "cf-", "fb-"].iter().find_map(|p| item.id.strip_prefix(p)).unwrap_or(&item.id).to_string();
    crate::browse::CatalogMod {
        id: item.id.clone(),
        slug,
        title: item.title.clone(),
        description: item.description.clone(),
        source: item.source.clone(),
        kind: if item.kind == "resourcepack" { "resourcepack" } else { "mod" }.into(),
        versions: if item.version.is_empty() { vec![] } else { vec![item.version.clone()] },
        loaders: if item.loader.is_empty() { vec![] } else { vec![item.loader.clone()] },
        client_side: "optional".into(),
        icon_url: item.icon_url.clone(),
        ..Default::default()
    }
}

#[cfg(test)]
mod drop_tests {
    use crate::shell::{Page, Shell};
    use gpui::{ExternalPaths, FileDropEvent, TestAppContext, point, px};

    /// Files dragged in from Explorer: a drop anywhere on the window reaches the shell, and a
    /// .jar dropped on another tab is added to My Mods.
    #[gpui::test]
    fn dropping_files_on_the_window(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("xclient-drop-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("files")).unwrap();
        let _one_at_a_time = crate::data::TEST_APPDATA.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: tests that set the variable hold TEST_APPDATA.
        unsafe { std::env::set_var("XCLIENT_APPDATA", dir.join("appdata")) };
        let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(true, window, cx));
        cx.run_until_parked();

        // The platform's drop, over the middle of the Play page.
        let at = point(px(600.), px(400.));
        cx.simulate_event(FileDropEvent::Entered { position: at, paths: ExternalPaths::default() });
        cx.simulate_event(FileDropEvent::Pending { position: at });
        cx.simulate_event(FileDropEvent::Submit { position: at });
        let status = shell.read_with(cx, |s, _| s.status.to_string());
        assert!(status.starts_with("Drop .jar mods"), "drop did not reach the shell: {status}");

        let jar = dir.join("files").join("drop-test-1.0.0.jar");
        std::fs::write(&jar, b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0").unwrap();
        let readme = dir.join("files").join("readme.txt");
        std::fs::write(&readme, b"hi").unwrap();
        shell.update(cx, |s, cx| s.drop_files(vec![jar.clone(), readme], cx));
        cx.run_until_parked();
        let (page, status, found) = shell.read_with(cx, |s, _| {
            let state = std::fs::read_to_string(dir.join("appdata").join(".xclient").join("launcher-state.json")).unwrap_or_default();
            (s.page, s.status.to_string(), state.contains("drop-test-1.0.0.jar"))
        });
        assert_eq!(page, Page::Library, "should show My Mods after the drop");
        assert!(status.contains("drop-test-1.0.0.jar"), "{status}");
        assert!(found, "the mod was not saved to the library");
        let _ = std::fs::remove_dir_all(&dir);
        // Leave the shared game log as it was for the other window tests.
        xclient_core::game_log::clear_logs();
    }
}
