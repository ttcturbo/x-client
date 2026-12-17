//! The About page (src/components/AboutView.tsx): the same text.

use crate::theme::*;
use gpui::{FontWeight, IntoElement, div, prelude::*};

const SECTIONS: [(&str, &str); 5] = [
    (
        "What this is",
        "X Client starts Minecraft for you. Play uses the profile you picked: version, Fabric/Forge/NeoForge, RAM, and whatever mods and packs you turned on. If launch dies, Logs is the first place to look.",
    ),
    (
        "Mods and packs",
        "Browse Mods searches Modrinth. Click a card to see what it actually looks like before you install. My Mods and Resource Packs are per profile, so a clean instance and a stacked one can sit next to each other. Drop a .jar or .zip on those pages if you already have the file.",
    ),
    (
        "In game",
        "Right Shift opens the HUD menu. FPS, armor, keystrokes, coords, clock, that stuff. Hit Adjust on a module and drag it. Scroll resizes. [ and ] fade the panel background. Esc saves. The HUD draws inside Minecraft, not as an overlay window on top.",
    ),
    (
        "Skins and totems",
        "Skins is capes and the skin you want on this account. Totems is a custom undying texture plus a 3.42 second pop sound (the full vanilla totem clip). Long songs get clipped; pick the part you want.",
    ),
    (
        "Settings",
        "Appearance only changes the launcher: scale and accent, plus a 24-hour clock if you want it. Java, RAM, profiles and recording each have their own tab. Changing a jar mod still needs a game restart. HUD toggles do not.",
    ),
];

/// What each part of the app is for, two cards to a row.
pub fn render() -> impl IntoElement {
    let update = crate::updater::message();
    let version = format!("Version {}{}", env!("XCLIENT_VERSION"), if update.is_empty() { String::new() } else { format!(" \u{b7} {update}") });
    let card = || div().flex().flex_col().gap(px(8.)).p(px(18.)).rounded(px(R_MD)).bg(bg_panel());
    let mut page = div().flex().flex_col().gap(px(12.)).max_w(px(900.)).pb(px(20.)).child(
        card()
            .id("about-head")
            .debug_selector(|| "about-head".into())
            .flex_row()
            .items_center()
            .gap(px(16.))
            .child(crate::svgimg::brand_x(52.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(div().font_family(crate::ui::DISPLAY).text_size(crate::ui::rem(1.4)).line_height(crate::ui::rem(1.6)).text_color(text()).child("X Client"))
                    .child(div().text_size(crate::ui::rem(0.82)).text_color(text_mute()).child(version)),
            ),
    );
    for pair in SECTIONS.chunks(2) {
        let mut row = div().flex().gap(px(12.));
        for (title, body) in pair {
            row = row.child(
                card()
                    .flex_1()
                    .flex_basis(px(0.))
                    .min_w_0()
                    .child(div().text_size(crate::ui::rem(0.92)).font_weight(FontWeight::SEMIBOLD).text_color(text()).child(*title))
                    .child(div().w_full().text_size(crate::ui::rem(0.84)).line_height(gpui::relative(1.5)).text_color(text_dim()).child(*body)),
            );
        }
        page = page.child(row);
    }
    page
}
