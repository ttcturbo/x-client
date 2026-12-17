//! The "Incompatible mods" window (src/components/IncompatibleModsModal.tsx): what failed, the
//! suggested fixes, Copy report, Open logs and Disable these mods. Installing the missing mods
//! from here (Install missing mods) is in.

use crate::library;
use crate::mods::btn;
use crate::shell::{Page, Shell};
use crate::theme::*;
use gpui::{ClipboardItem, Context, FontWeight, IntoElement, div, prelude::*};
use serde_json::Value;
use xclient_core::js;

/// Lowercase letters and digits only ("Cloth Config", "cloth-config" and "cloth_config" match).
fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_lowercase()).collect()
}

/// "Sodium-Extra-0.6.1+mc1.21.jar" -> "sodium-extra" (launchGame.cjs fileStem).
fn file_stem(name: &str) -> String {
    static EXT: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)\.(jar|zip|mrpack)$").unwrap());
    static VER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)[-_+]?v?(\d+\.)+\d+.*$").unwrap());
    static LOADER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| regex::Regex::new(r"(?i)[-_+](fabric|forge|neoforge|quilt)\b.*$").unwrap());
    let s = EXT.replace(name, "");
    let s = VER.replace(&s, "");
    LOADER.replace(&s, "").trim().to_lowercase()
}

/// Whether a library item is the mod a crash report named (exact comparisons only).
pub fn is_same_mod(item: &library::Item, title: &str, slug: &str) -> bool {
    let (title, slug) = (norm(title), norm(slug));
    if title.is_empty() && slug.is_empty() {
        return false;
    }
    let id = item.id.strip_prefix("mrrp-").or_else(|| item.id.strip_prefix("mr-")).unwrap_or(&item.id);
    [norm(&item.title), norm(&file_stem(&item.file_name)), norm(id)].iter().filter(|k| !k.is_empty()).any(|k| *k == slug || *k == title)
}

fn issues_of(info: &Value) -> Vec<Value> {
    let issues = info.get("issues").and_then(Value::as_array).cloned().unwrap_or_default();
    if !issues.is_empty() {
        return issues;
    }
    info.get("mods").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// The text Copy puts on the clipboard.
pub fn report(info: &Value, account: Option<&str>) -> String {
    if let Some(d) = info.get("detail").and_then(Value::as_str).filter(|d| !d.is_empty()) {
        return d.to_string();
    }
    let title = js::or_empty(info.get("title"));
    let mut lines = vec![if title.is_empty() { "Incompatible mods".to_string() } else { title }, js::or_empty(info.get("subtitle")), String::new()];
    for i in issues_of(info) {
        let name = format!("{}{}", js::or_empty(i.get("title")), if js::or_empty(i.get("version")).is_empty() { String::new() } else { format!(" {}", js::or_empty(i.get("version"))) });
        let reason = js::or_empty(i.get("reason"));
        lines.push(if reason.is_empty() { name } else { format!("{name}: {reason}") });
    }
    let fixes = info.get("fixes").and_then(Value::as_array).cloned().unwrap_or_default();
    if !fixes.is_empty() {
        lines.push(String::new());
        lines.push("Suggested fix".into());
        for f in fixes {
            lines.push(format!("{} {}", if js::or_empty(f.get("kind")) == "update" { "Update" } else { "Install" }, js::or_empty(f.get("label"))));
        }
    }
    if let Some(a) = account {
        lines.push(format!("\nAccount: {a}"));
    }
    lines.join("\n").trim().to_string()
}

impl Shell {
    /// Show the window for a launch/game-state `incompatible` payload (null clears it).
    pub(crate) fn set_incompatible(&mut self, info: Option<&Value>, cx: &mut Context<Self>) {
        self.incompatible = info.filter(|v| v.is_object()).cloned();
        cx.notify();
    }

    /// Install the mods a window's fixes name (installMissingModsByIds), then add them to the profile.
    fn install_fixes(&mut self, cx: &mut Context<Self>) {
        let Some(info) = self.incompatible.clone() else { return };
        let fixes: Vec<Value> = info.get("fixes").and_then(Value::as_array).cloned().unwrap_or_default().into_iter().filter(|f| !js::or_empty(f.get("modId")).is_empty()).collect();
        if fixes.is_empty() {
            self.status = "No missing mods to install".into();
            cx.notify();
            return;
        }
        let p = self.data.profile().clone();
        self.status = format!("Installing {} missing mod{}…", fixes.len(), if fixes.len() == 1 { "" } else { "s" }).into();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let app = crate::data::app_data().to_string_lossy().into_owned();
            let (a2, mc, loader) = (app.clone(), p.mc_version.clone(), p.loader.clone());
            let task = xclient_core::http::runtime().spawn(crate::game::off_thread(
                move || async move {
                    let t = xclient_core::mod_download::Target { mc_version: Some(serde_json::json!(mc)), loader: Some(serde_json::json!(if loader.is_empty() { "fabric" } else { &loader })), kind: Some(serde_json::json!("mod")) };
                    let mods = js::path_join(&xclient_core::library_sync::x_client_dir(&a2), "mods");
                    let mut log = |l: String| xclient_core::game_log::log(&l, "info");
                    xclient_core::mod_download::install_missing_mods_by_ids(&a2, &fixes, &t, Some(&mods), &mut log).await.map_err(|e| e.message())
                },
                Err,
            ));
            let r = task.await.unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |this, cx| match r {
                Err(e) => {
                    this.status = e.into();
                    cx.notify();
                }
                Ok(res) => {
                    let installed = res.get("installed").and_then(Value::as_array).cloned().unwrap_or_default();
                    for inst in &installed {
                        let pid = js::or_empty(inst.get("projectId"));
                        if pid.is_empty() {
                            continue;
                        }
                        let title = [js::or_empty(inst.get("title")), js::or_empty(inst.get("slug")), js::or_empty(inst.get("modId"))].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
                        let m = crate::browse::CatalogMod { id: format!("mr-{pid}"), slug: { let s = js::or_empty(inst.get("slug")); if s.is_empty() { pid.clone() } else { s } }, title, description: "Required dependency".into(), source: "modrinth".into(), kind: "mod".into(), categories: vec![], downloads: 0.0, versions: vec![p.mc_version.clone()], loaders: vec![p.loader.clone()], client_side: "required".into(), icon_url: String::new() };
                        this.install_catalog_mod(m, cx);
                    }
                    if res["ok"] == Value::Bool(true) || !installed.is_empty() {
                        this.incompatible = None;
                    }
                    let msg = js::or_empty(res.get("message"));
                    if !installed.is_empty() || !msg.is_empty() {
                        // install_catalog_mod set its own status for each mod; keep the summary visible after them
                        this.status = if msg.is_empty() { "Missing mods installed".into() } else { msg.into() };
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn disable_incompatible(&mut self, cx: &mut Context<Self>) {
        let Some(info) = self.incompatible.take() else { return };
        let refs = info.get("mods").and_then(Value::as_array).cloned().unwrap_or_default();
        let items = library::active_items(&crate::mods::load_state());
        let mut ids: Vec<String> = Vec::new();
        for r in &refs {
            let (title, slug) = (js::or_empty(r.get("title")), js::or_empty(r.get("slug")));
            for it in items.iter().filter(|i| i.kind == "mod" && is_same_mod(i, &title, &slug)) {
                if !ids.contains(&it.id) {
                    ids.push(it.id.clone());
                }
            }
        }
        let n = ids.len();
        let r = self.edit_state(|st| {
            for id in &ids {
                library::set_enabled(st, id, false);
            }
        });
        self.status = match r {
            Err(e) => e.into(),
            Ok(()) if n > 0 => format!("Disabled {n} incompatible mod{}", if n == 1 { "" } else { "s" }).into(),
            Ok(()) => "No matching mods in your library".into(),
        };
        crate::applog::info(&self.status);
        self.navigate(Page::Library, cx);
    }
}

/// The window, over everything, when an incompatibility was reported.
pub fn modal(shell: &Shell, cx: &mut Context<Shell>) -> Option<impl IntoElement> {
    let info = shell.incompatible.clone()?;
    let title = js::or_empty(info.get("title"));
    let sub = js::or_empty(info.get("subtitle"));
    let fixes = info.get("fixes").and_then(Value::as_array).cloned().unwrap_or_default();
    let issues = issues_of(&info);
    let has_mods = info.get("mods").and_then(Value::as_array).is_some_and(|m| !m.is_empty());
    let text = report(&info, shell.data.account.as_ref().map(|a| a.name.as_str()));

    let mut body = div().flex().flex_col().gap(px(12.)).max_h(px(360.)).overflow_hidden();
    if !fixes.is_empty() {
        body = body.child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("Suggested fix"));
        for f in &fixes {
            let verb = if js::or_empty(f.get("kind")) == "update" { "Update" } else { "Install" };
            let ver = js::or_empty(f.get("version"));
            body = body.child(div().text_size(px(12.)).text_color(text_dim()).child(format!("{verb} {}{}", js::or_empty(f.get("label")), if ver.is_empty() { String::new() } else { format!(" ({ver} or later)") })));
        }
        body = body.child(div().text_size(px(11.)).text_color(text_mute()).child("Install them here, or from Browse mods, then Play again."));
    }
    if !issues.is_empty() {
        body = body.child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("What failed"));
        for i in &issues {
            let (name, ver, reason) = (js::or_empty(i.get("title")), js::or_empty(i.get("version")), js::or_empty(i.get("reason")));
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(div().text_size(px(13.)).child(if ver.is_empty() { name } else { format!("{name} {ver}") }))
                    .child(div().text_size(px(12.)).text_color(text_mute()).child(reason)),
            );
        }
    }
    let mut actions = div().flex().gap(px(8.)).justify_end();
    let t2 = text.clone();
    actions = actions.child(btn("incompat-copy".into(), "Copy report", false, false).on_click(cx.listener(move |this, _, _, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(t2.clone()));
        this.status = "Copied the incompatible mods report".into();
        cx.notify();
    })));
    actions = actions.child(btn("incompat-logs".into(), "Open logs", false, false).on_click(cx.listener(|this, _, _, cx| {
        this.incompatible = None;
        this.navigate(Page::Logs, cx);
    })));
    let installable = fixes.iter().any(|f| !js::or_empty(f.get("modId")).is_empty());
    if installable {
        actions = actions.child(btn("incompat-install".into(), "Install missing mods", true, false).on_click(cx.listener(|this, _, _, cx| this.install_fixes(cx))));
    }
    if has_mods {
        actions = actions.child(btn("incompat-disable".into(), "Disable these mods", true, false).on_click(cx.listener(|this, _, _, cx| this.disable_incompatible(cx))));
    }
    actions = actions.child(btn("incompat-close".into(), "Close", false, false).on_click(cx.listener(|this, _, _, cx| this.set_incompatible(None, cx))));

    Some(
        div()
            .id("incompat-scrim")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(gpui::rgba(0x000000b8))
            .occlude()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.))
                    .w(px(520.))
                    .p(px(20.))
                    .rounded(px(R_XL))
                    .bg(bg_panel())
                    .border_1()
                    .border_color(line())
                    .child(div().text_size(px(11.)).text_color(accent_bright()).child("X Client"))
                    .child(div().text_size(px(20.)).font_weight(FontWeight::BOLD).child(if title.is_empty() { "Incompatible mods".to_string() } else { title }))
                    .child(div().text_size(px(13.)).text_color(text_dim()).child(if sub.is_empty() { "Minecraft closed before the world loaded. These mods cannot run together.".to_string() } else { sub }))
                    .child(body)
                    .child(actions),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(id: &str, title: &str, file: &str) -> library::Item {
        library::Item { id: id.into(), title: title.into(), file_name: file.into(), kind: "mod".into(), ..Default::default() }
    }

    #[test]
    fn matches_exactly_not_by_substring() {
        let sodium = item("mr-AANobbMI", "Sodium", "sodium-fabric-0.6.1+mc1.21.jar");
        assert!(is_same_mod(&sodium, "Sodium", ""));
        assert!(is_same_mod(&item("x", "Other Title", "sodium-fabric-0.6.1+mc1.21.jar"), "", "sodium"), "file stem matches");
        assert!(!is_same_mod(&sodium, "Sodium Extra", "sodium-extra"));
        assert!(!is_same_mod(&sodium, "", ""), "empty never matches");
        assert!(is_same_mod(&item("mr-cloth", "Cloth Config API", "x.jar"), "cloth config api", ""));
        assert_eq!(file_stem("Sodium-Extra-0.6.1+mc1.21.jar"), "sodium-extra");
    }

    #[test]
    fn report_lists_issues_and_fixes() {
        let info = json!({ "title": "Incompatible mods", "subtitle": "They clash", "issues": [{ "title": "Foo", "version": "1.0", "reason": "needs Bar" }], "fixes": [{ "kind": "install", "label": "Bar" }] });
        let r = report(&info, Some("Steve"));
        assert!(r.contains("Foo 1.0: needs Bar"), "{r}");
        assert!(r.contains("Install Bar") && r.contains("Account: Steve"), "{r}");
        assert_eq!(report(&json!({ "detail": "raw text" }), None), "raw text");
    }
}
