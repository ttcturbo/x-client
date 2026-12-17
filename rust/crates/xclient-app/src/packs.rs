//! Mod Packs and Resource Packs (src/components/ImportZone.tsx as App.tsx uses it): add your own
//! archives, and a list of what the profile has with Enable / Disable and Remove. Resource packs
//! are copied into the game's resourcepacks folder; mod packs are installed (their mods
//! downloaded, overrides unpacked) and switch the profile to the pack's Minecraft version and
//! loader. Resource packs also get the update bar, as in the React app.

use crate::library::Item;
use crate::mods::{count_line, empty, item_as_catalog, joined, lib_list, lib_row, library_head, row_controls};
use crate::shell::Shell;
use gpui::{Context, IntoElement, div, prelude::*};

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
    if kind == Kind::ResourcePack {
        shell.ensure_update_check(&all, cx);
    }
    let of_kind: Vec<Item> = all.into_iter().filter(|i| i.kind == kind.key()).collect();
    // Only Resource Packs has the search box (the React page passes no query for mod packs).
    let query = if kind == Kind::ResourcePack { shell.search.read(cx).text().to_string() } else { String::new() };
    let page = div().flex().flex_col().child(match kind {
        Kind::ModPack => library_head(shell, "import-packs", "modpack", count_line(&of_kind, "mod pack"), "Works with .mrpack, CurseForge, Prism and MultiMC packs.".into(), false, cx).into_any_element(),
        Kind::ResourcePack => library_head(shell, "import-resources", "resourcepack", count_line(&of_kind, "resource pack"), "Drop .zip packs anywhere on this window to add them.".into(), true, cx).into_any_element(),
    });
    let items: Vec<Item> = of_kind.iter().filter(|i| crate::library::matches(i, &query, false)).cloned().collect();
    if !of_kind.is_empty() && items.is_empty() {
        return page.child(empty(format!("Nothing matches \u{201c}{}\u{201d}.", query.trim())));
    }
    if items.is_empty() {
        return page.child(empty(format!("Nothing on this profile yet. Drop your own {} here. They only show on the profile you add them to.", kind.plural())));
    }

    let mut list = lib_list();
    for (n, item) in items.into_iter().enumerate() {
        let file = if item.file_name.is_empty() { item.source.clone() } else { item.file_name.clone() };
        let file = if item.file_path.is_empty() { format!("{file} · missing path, re-add it with Add files") } else { file };
        let info = joined(&[&file, &item.version, &format!("added {}", date(item.added_at))]);
        let detail = item_as_catalog(&item);
        list = list.child(
            lib_row(format!("pack-row-{n}"), item.enabled, None, &item.title, info)
                .on_click(cx.listener(move |this, _, _, cx| this.open_detail(detail.clone(), cx)))
                .child(row_controls(n, &item, cx)),
        );
    }
    page.child(list)
}
