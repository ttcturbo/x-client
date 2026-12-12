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
        "Appearance only changes the launcher: scale and accent, plus a 24-hour clock if you want it. Java, RAM, profiles, recording, and Discord sit on the same page. Changing a jar mod still needs a game restart. HUD toggles do not.",
    ),
];

/// .about-page: max 62ch, the head in the pixel font, small uppercase section labels.
pub fn render() -> impl IntoElement {
    let update = crate::updater::message();
    let mut page = div().flex().flex_col().gap(px(20.)).max_w(px(540.)).pb(px(20.)).child(
        div()
            .id("about-head")
            .debug_selector(|| "about-head".into())
            .flex()
            .flex_col()
            .child(div().mb(px(6.)).font_family(crate::ui::DISPLAY).text_size(crate::ui::rem(1.55)).font_weight(FontWeight::BOLD).text_color(text()).child("X Client"))
            .child(div().text_size(crate::ui::rem(0.94)).text_color(text_dim()).child("Launcher, HUD, skins and totems. Everything lives in %APPDATA%\\.xclient."))
            // Only when the self-updater has something to say (the React page has no version line).
            .when(!update.is_empty(), |d| d.child(div().mt(px(6.)).text_size(crate::ui::rem(0.8)).text_color(text_mute()).child(format!("Version {} · {update}", env!("XCLIENT_VERSION"))))),
    );
    for (title, body) in SECTIONS {
        page = page.child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(div().text_size(crate::ui::rem(0.72)).font_weight(FontWeight::SEMIBOLD).text_color(text_mute()).child(title.to_uppercase()))
                .child(div().text_size(crate::ui::rem(0.94)).line_height(gpui::relative(1.55)).text_color(text()).child(body)),
        );
    }
    page
}
