//! The mod detail window (src/components/ModDetail.tsx): what Modrinth says about a project
//! (description, body text, loaders, versions, licence, downloads) with Install / Installed.
//! The first three screenshots are shown (downloaded to the image cache).

use crate::browse::{CatalogMod, format_downloads};
use crate::mods::btn;
use crate::shell::Shell;
use crate::theme::*;
use gpui::{Context, FontWeight, IntoElement, div, prelude::*, px};
use serde_json::Value;
use xclient_core::{http, js};

pub struct Detail {
    pub m: CatalogMod,
    pub project: Option<Value>,
    pub loading: bool,
}

/// Markdown reduced to plain text (plainBody).
pub fn plain_body(md: &str) -> String {
    use regex::Regex;
    use std::sync::LazyLock;
    static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)```.*?```").unwrap());
    static IMG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"!\[[^\]]*\]\([^)]+\)").unwrap());
    static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]]+)\]\([^)]+\)").unwrap());
    static HEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^#{1,6}\s+").unwrap());
    static MARK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[*_~`>]").unwrap());
    static GAPS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\n{3,}").unwrap());
    let s = CODE.replace_all(md, "");
    let s = IMG.replace_all(&s, "");
    let s = LINK.replace_all(&s, "$1");
    let s = HEAD.replace_all(&s, "");
    let s = MARK.replace_all(&s, "");
    GAPS.replace_all(&s, "\n\n").trim().to_string()
}

impl Shell {
    pub(crate) fn open_detail(&mut self, m: CatalogMod, cx: &mut Context<Self>) {
        let key = if m.slug.is_empty() { m.id.trim_start_matches("mrrp-").trim_start_matches("mr-").to_string() } else { m.slug.clone() };
        let modrinth = m.source == "modrinth" || m.id.starts_with("mr-") || m.id.starts_with("mrrp-");
        self.detail = Some(Detail { m, project: None, loading: modrinth && !cfg!(test) });
        cx.notify();
        if !modrinth || cfg!(test) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let url = format!("https://api.modrinth.com/v2/project/{key}");
            let task = http::runtime().spawn(async move { http::get_json_following(&url, &[("User-Agent".into(), "X-Client (native launcher)".into()), ("Accept".into(), "application/json".into())]).await });
            let v = task.await.ok().and_then(|r| r.ok());
            let _ = this.update(cx, |this, cx| {
                if let Some(d) = this.detail.as_mut().filter(|d| {
                    let k = if d.m.slug.is_empty() { d.m.id.trim_start_matches("mrrp-").trim_start_matches("mr-").to_string() } else { d.m.slug.clone() };
                    k == key
                }) {
                    d.project = v.filter(|v| v.is_object());
                    d.loading = false;
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn tag(s: &str) -> gpui::Div {
    div().px(px(8.)).py(px(2.)).rounded_full().bg(bg_elevated()).text_size(px(11.)).text_color(text_dim()).child(s.to_string())
}

pub fn modal(shell: &mut Shell, cx: &mut Context<Shell>) -> Option<impl IntoElement> {
    let (m, project, loading) = {
        let d = shell.detail.as_ref()?;
        (d.m.clone(), d.project.clone(), d.loading)
    };
    let shot_urls: Vec<String> = project.as_ref().and_then(|p| p.get("gallery")).and_then(Value::as_array).map(|g| g.iter().take(3).map(|s| js::or_empty(s.get("url"))).collect()).unwrap_or_default();
    shell.ensure_images(shot_urls.clone(), 480, cx);
    let shot_files: Vec<std::path::PathBuf> = shot_urls.iter().filter_map(|u| shell.mods.icons.get(u).cloned().flatten()).collect();
    let installed = {
        let id = shell.data.profile().id.clone();
        shell.mods.items(&id).into_iter().any(|i| i.id == m.id)
    };
    let proj = project.unwrap_or(Value::Null);
    let title = { let t = js::or_empty(proj.get("title")); if t.is_empty() { m.title.clone() } else { t } };
    let downloads = if proj.get("downloads").is_some() { js::to_number(proj.get("downloads")) } else { m.downloads };
    let desc = { let t = js::or_empty(proj.get("description")); if t.is_empty() { m.description.clone() } else { t } };
    let body = plain_body(&js::or_empty(proj.get("body")));
    let body = if body == desc { String::new() } else if body.chars().count() > 1400 { format!("{}\u{2026}", body.chars().take(1400).collect::<String>()) } else { body };
    let strs = |v: Option<&Value>| -> Vec<String> { v.and_then(Value::as_array).map(|a| a.iter().map(|x| js::or_empty(Some(x))).collect()).unwrap_or_default() };
    let mut loaders = strs(proj.get("loaders"));
    if loaders.is_empty() {
        loaders = m.loaders.clone();
    }
    let mut versions: Vec<String> = strs(proj.get("game_versions")).into_iter().rev().take(8).collect();
    if versions.is_empty() {
        versions = m.versions.iter().take(8).cloned().collect();
    }
    let shots = proj.get("gallery").and_then(Value::as_array).map_or(0, Vec::len);
    let license = proj.get("license").and_then(|l| l.get("id")).map(|v| js::or_empty(Some(v))).unwrap_or_default();
    let mut tags = div().flex().flex_wrap().gap(px(6.));
    for l in loaders.iter().take(4) {
        tags = tags.child(tag(l));
    }
    for v in versions.iter().take(6) {
        tags = tags.child(tag(v));
    }
    if !license.is_empty() {
        tags = tags.child(tag(&license));
    }
    let (inst, uninst_id) = (m.clone(), m.id.clone());
    Some(
        div()
            .id("detail-scrim")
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
                    .gap(px(12.))
                    .w(px(600.))
                    .max_h(px(620.))
                    .overflow_hidden()
                    .p(px(20.))
                    .rounded(px(10.))
                    .bg(bg_panel())
                    .border_1()
                    .border_color(line())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(div().size(px(56.)).flex_none().rounded(px(10.)).bg(bg_elevated()).flex().items_center().justify_center().text_size(px(22.)).font_weight(FontWeight::BOLD).text_color(text_dim()).child(m.title.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(div().text_size(px(20.)).font_weight(FontWeight::BOLD).child(title))
                                    .child(div().text_size(px(12.)).text_color(text_mute()).child(format!("{} \u{b7} {} downloads{}", m.source, format_downloads(downloads), if m.kind == "resourcepack" { " \u{b7} resource pack" } else { "" }))),
                            )
                            .child(btn("detail-close".into(), "Close", false, false).on_click(cx.listener(|this, _, _, cx| {
                                this.detail = None;
                                cx.notify();
                            }))),
                    )
                    .when(loading, |x| x.child(div().text_size(px(12.)).text_color(text_mute()).child("Loading details\u{2026}")))
                    .when(shots > 0, |x| x.child(div().text_size(px(12.)).text_color(text_mute()).child(format!("{shots} screenshot{} on Modrinth", if shots == 1 { "" } else { "s" }))))
                    .when(!shot_files.is_empty(), |x| x.child(div().flex().gap(px(8.)).children(shot_files.iter().map(|f| gpui::img(f.clone()).w(px(176.)).h(px(100.)).rounded(px(6.)).object_fit(gpui::ObjectFit::Cover)))))
                    .child(div().text_size(px(13.)).text_color(text_dim()).child(desc))
                    .when(!body.is_empty(), |x| x.child(div().text_size(px(12.)).text_color(text_mute()).max_h(px(260.)).overflow_hidden().child(body.clone())))
                    .child(tags)
                    .child(div().flex().justify_end().child(if installed {
                        btn("detail-uninstall".into(), "Installed \u{2713}", true, false).on_click(cx.listener(move |this, _, _, cx| this.remove_mod(&uninst_id, cx)))
                    } else {
                        btn("detail-install".into(), "Install", true, false).on_click(cx.listener(move |this, _, _, cx| this.install_catalog_mod(inst.clone(), cx)))
                    })),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_becomes_plain_text() {
        let t = plain_body("# Title\n\n![img](a.png) See [docs](http://x) for **bold** `code`.\n```\nblock\n```\n\n\n\nEnd");
        assert!(t.starts_with("Title"), "{t}");
        assert!(t.contains("See docs for bold code."), "{t}");
        assert!(!t.contains("block") && !t.contains("img"), "{t}");
        assert!(!t.contains("\n\n\n"), "{t}");
    }
}
