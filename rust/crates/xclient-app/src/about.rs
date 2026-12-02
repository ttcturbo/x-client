//! The About page (src/components/AboutView.tsx): the same text.

use crate::theme::*;
use gpui::{FontWeight, IntoElement, div, prelude::*, px};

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
        "Appearance only changes the launcher: scale and accent, plus a 24-hour clock if you want it. Java, RAM, profiles, recording, and Discord sit on the same page. Changing a jar mod still needs a game restart. HUD toggles do not.",
    ),
];

pub fn render() -> impl IntoElement {
    let mut page = div().flex().flex_col().gap(px(18.)).max_w(px(720.)).child(
        div()
            .id("about-head")
            .debug_selector(|| "about-head".into())
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(div().text_size(px(22.)).font_weight(FontWeight::BOLD).child("X Client"))
            .child(div().text_size(px(13.)).text_color(text_dim()).child("Launcher, HUD, skins and totems. Everything lives in %APPDATA%\\.xclient."))
            .child(div().text_size(px(12.)).text_color(text_mute()).child(format!("Version {} {}", env!("XCLIENT_VERSION"), crate::updater::message()))),
    );
    for (title, body) in SECTIONS {
        page = page.child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(div().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).child(title))
                .child(div().text_size(px(13.)).line_height(px(20.)).text_color(text_dim()).child(body)),
        );
    }
    page.child(div().text_size(px(11.)).text_color(text_mute()).child(format!("Native launcher {}", env!("CARGO_PKG_VERSION"))))
}
