//! My Mods (src/components/LibraryView.tsx with App.tsx's handlers): the active profile's mods,
//! Enable / Disable, Remove, importing .jar files, and Modrinth updates for this profile's
//! Minecraft version (checked when the page opens or the mods / version change; Update and
//! Update all download them, as migrateMods does).

use crate::data::{self, Snapshot};
use crate::library::{self, Item, Removal};
use crate::shell::Shell;
use crate::theme::*;
use gpui::{Context, FontWeight, IntoElement, PathPromptOptions, SharedString, div, prelude::*, px};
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

fn load_state() -> Value {
    launcher_store::load_launcher_state(&data::app_data()).unwrap_or(Value::Null)
}

impl Shell {
    /// Change launcher-state.json and reload what the window shows. Err is the message to show.
    fn edit_state<T>(&mut self, f: impl FnOnce(&mut Value) -> T) -> Result<T, String> {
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

    fn toggle_mod(&mut self, item: &Item, cx: &mut Context<Self>) {
        let on = !item.enabled;
        let profile = self.data.profile().name.clone();
        self.status = match self.edit_state(|st| library::set_enabled(st, &item.id, on)) {
            Ok(()) => format!("{} {} on {profile}", if on { "Enabled" } else { "Disabled" }, item.title).into(),
            Err(e) => e.into(),
        };
        crate::applog::info(&self.status);
        cx.notify();
    }

    fn remove_mod(&mut self, id: &str, cx: &mut Context<Self>) {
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

    fn import_mods(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some("Import".into()) });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = picked.await else { return };
            let _ = this.update(cx, |this, cx| {
                let jars: Vec<_> = paths.into_iter().filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("jar"))).collect();
                if jars.is_empty() {
                    this.status = "Pick .jar files to import".into();
                    cx.notify();
                    return;
                }
                let now = xclient_core::clock::now_ms();
                let names: Vec<String> = jars.iter().map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned()).collect();
                let result = this.edit_state(|st| {
                    for p in &jars {
                        let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                        library::add_local_file(st, &p.to_string_lossy(), size, "mod", now);
                    }
                });
                this.status = match result {
                    Ok(()) if names.len() == 1 => format!("Imported {}", names[0]).into(),
                    Ok(()) => format!("Imported {} mods", names.len()).into(),
                    Err(e) => e.into(),
                };
                crate::applog::info(&this.status);
                cx.notify();
            });
        })
        .detach();
    }

    /// Check Modrinth when the mods' files or the version changed since the last check.
    fn ensure_update_check(&mut self, items: &[Item], cx: &mut Context<Self>) {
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

fn btn(id: SharedString, label: impl Into<SharedString>, primary: bool, danger_style: bool) -> gpui::Stateful<gpui::Div> {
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

fn note(text: impl Into<SharedString>) -> impl IntoElement {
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

pub fn render(shell: &mut Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    let all = shell.mods.items(&shell.data.profile().id.clone());
    shell.ensure_update_check(&all, cx);
    let p = shell.data.profile().clone();
    let pending = shell.mods.updates.values().filter(|r| outdated(r)).count();
    let busy = !shell.mods.updating.is_empty();
    let bar_note = match shell.mods.check {
        Check::Checking => format!("Checking for updates for {}\u{2026}", p.mc_version),
        Check::Failed => "Can't reach Modrinth to check updates".into(),
        Check::Idle if pending > 0 => format!("{pending} mod/resource pack update{} for {}", if pending == 1 { "" } else { "s" }, p.mc_version),
        Check::Idle => format!("Mods and resource packs are up to date for {}", p.mc_version),
    };
    let mut page = div().flex().flex_col().gap(px(12.));

    // Import zone (ImportZone kind="mod", list hidden) and the update-all bar.
    page = page.child(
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
                    .child(div().text_size(px(14.)).font_weight(FontWeight::BOLD).child("Import client mods"))
                    .child(div().text_size(px(12.)).text_color(text_mute()).child("Add .jar files from anywhere: Fabric, Forge, or NeoForge client mods.")),
            )
            .child(btn("import-mods".into(), "Add files", true, false).on_click(cx.listener(|this, _, _, cx| this.import_mods(cx)))),
    );
    page = page.child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(note(bar_note))
            .child(
                btn("update-all".into(), if busy { "Updating\u{2026}" } else { "Update all" }, pending > 0 && !busy, false)
                    .when(pending == 0 || busy, |d| d.opacity(0.5).cursor_default())
                    .on_click(cx.listener(|this, _, _, cx| this.update_mods(None, cx))),
            ),
    );

    let mods: Vec<Item> = all.into_iter().filter(|i| i.kind == "mod").collect();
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
                        .child(initial),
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
