//! Mod Packs and Resource Packs (src/components/ImportZone.tsx as App.tsx uses it): add your own
//! archives, and a list of what the profile has with Enable / Disable and Remove. Resource packs
//! are copied into the game's resourcepacks folder; mod packs are installed (their mods
//! downloaded, overrides unpacked) and switch the profile to the pack's Minecraft version and
//! loader. Resource packs also get the update bar, as in the React app.

use crate::library::Item;
use crate::mods::{btn, drop_zone, update_bar};
use crate::shell::Shell;
use crate::theme::*;
use gpui::{Context, FontWeight, IntoElement, SharedString, div, prelude::*, px};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    ModPack,
    ResourcePack,
}

impl Kind {
    fn key(self) -> &'static str {
        match self {
            Kind::ModPack => "modpack",
            Kind::ResourcePack => "resourcepack",
        }
    }
    fn plural(self) -> &'static str {
        match self {
            Kind::ModPack => "mod packs",
            Kind::ResourcePack => "resource packs",
        }
    }
}

/// toLocaleDateString (en-US): 11/30/2026.
fn date(ms: f64) -> String {
    chrono::DateTime::from_timestamp_millis(ms as i64)
        .map(|t| t.with_timezone(&chrono::Local).format("%-m/%-d/%Y").to_string())
        .unwrap_or_default()
}

pub fn render(shell: &mut Shell, kind: Kind, cx: &mut Context<Shell>) -> impl IntoElement {
    let profile = shell.data.profile().clone();
    let all = shell.mods.items(&profile.id);
    let mut page = div().flex().flex_col().gap(px(12.));
    page = match kind {
        Kind::ModPack => page.child(drop_zone(
            "import-packs",
            "modpack",
            "Add your own mod packs",
            format!("Import Modrinth (.mrpack), CurseForge, Prism/MultiMC, or bundled .zip packs for \u{201c}{}\u{201d}. Enable/disable is per profile.", profile.name).into(),
            cx,
        )),
        Kind::ResourcePack => {
            shell.ensure_update_check(&all, cx);
            page.child(update_bar(shell, cx)).child(drop_zone(
                "import-resources",
                "resourcepack",
                "Custom resource packs",
                format!("Resource packs for profile \u{201c}{}\u{201d}. They get copied into the game's resourcepacks folder when enabled.", profile.name).into(),
                cx,
            ))
        }
    };

    let of_kind: Vec<Item> = all.into_iter().filter(|i| i.kind == kind.key()).collect();
    // Only Resource Packs has the search box (the React page passes no query for mod packs).
    let query = if kind == Kind::ResourcePack { shell.search.read(cx).text().to_string() } else { String::new() };
    let items: Vec<Item> = of_kind.iter().filter(|i| crate::library::matches(i, &query, false)).cloned().collect();
    if !of_kind.is_empty() && items.is_empty() {
        return page.child(div().p(px(24.)).text_size(px(13.)).text_color(text_mute()).child(format!("Nothing matches \u{201c}{}\u{201d}.", query.trim())));
    }
    if items.is_empty() {
        return page.child(
            div()
                .p(px(24.))
                .text_size(px(13.))
                .text_color(text_mute())
                .child(format!("Nothing on this profile yet. Drop your own {} here. They only show on the profile you add them to.", kind.plural())),
        );
    }

    let mut list = div().flex().flex_col().gap(px(6.));
    for (n, item) in items.into_iter().enumerate() {
        let initial = item.title.chars().next().map(|c| c.to_uppercase().collect::<String>()).unwrap_or_default();
        let file = if item.file_name.is_empty() { item.source.clone() } else { item.file_name.clone() };
        let file = if item.file_path.is_empty() { format!("{file} \u{b7} missing path, re-add it with Add files") } else { file };
        let info = format!("{} \u{b7} {file} \u{b7} {} \u{b7} {}", if item.enabled { "Enabled" } else { "Disabled" }, item.version, date(item.added_at));
        let toggle_item = item.clone();
        let remove_id = item.id.clone();
        list = list.child(
            div()
                .id(SharedString::from(format!("pack-row-{n}")))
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
                    btn(format!("toggle-{n}").into(), if item.enabled { "Disable" } else { "Enable" }, !item.enabled, false)
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_mod(&toggle_item, cx))),
                )
                .child(btn(format!("remove-{n}").into(), "Remove", false, true).on_click(cx.listener(move |this, _, _, cx| this.remove_mod(&remove_id, cx)))),
        );
    }
    page.child(list)
}
