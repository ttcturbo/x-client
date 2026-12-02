//! The Play page (src/components/PlayHub.tsx): the hero with Play / Sign in and playtime,
//! the server list, the session summary.

use crate::data::format_playtime;
use crate::shell::{Page, Shell};
use crate::theme::*;
use gpui::{Context, FontWeight, IntoElement, SharedString, div, prelude::*, px};
use serde_json::Value;
use xclient_core::js;

#[derive(Clone, Debug)]
pub struct Server {
    pub name: String,
    pub ip: String,
}

pub enum ServerList {
    Loading,
    Ready(Vec<Server>),
    Failed(SharedString),
}

pub fn servers_of(v: &Value) -> Vec<Server> {
    v.get("servers")
        .and_then(Value::as_array)
        .map(|l| l.iter().map(|s| Server { name: js::or_empty(s.get("name")), ip: js::or_empty(s.get("ip")) }).collect())
        .unwrap_or_default()
}

fn panel() -> gpui::Div {
    div().flex().flex_col().rounded(px(10.)).bg(bg_panel()).border_1().border_color(line_subtle())
}

fn button(id: &'static str, label: &'static str, primary: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(px(38.))
        .px(px(18.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .text_size(px(14.))
        .font_weight(FontWeight::SEMIBOLD)
        .cursor_pointer()
        .when(primary, |d| d.bg(accent()).text_color(on_accent()).hover(|s| s.bg(accent_bright())))
        .when(!primary, |d| d.bg(bg_elevated()).border_1().border_color(line()).text_color(text()).hover(|s| s.bg(bg_hover())))
        .child(label)
}

pub fn render(shell: &mut Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    // the 3D character stands in the hero: the worn skin, drawn by the Skins page's renderer
    shell.ensure_skins(cx);
    let character = shell.skins.v3.img.clone();
    let d = &shell.data;
    let p = d.profile().clone();
    let signed_in = d.account.is_some();
    let sub = if signed_in { format!("{} {} \u{b7} {}", p.mc_version, p.loader, p.name) } else { "Sign in with your Microsoft account to play.".into() };

    let mut copy = div().flex().flex_col().gap(px(10.));
    if let Some(a) = &d.account {
        copy = copy.child(div().text_size(px(13.)).text_color(accent_bright()).child(format!("hey {}", a.name)));
    }
    copy = copy
        .child(
            div()
                .flex()
                .gap(px(10.))
                .text_size(px(34.))
                .font_weight(FontWeight::BOLD)
                .child(div().text_color(accent()).child("X"))
                .child("Client"),
        )
        .child(div().text_size(px(14.)).text_color(text_dim()).max_w(px(320.)).child(sub))
        .child(crate::settings::java_dialog(shell, cx))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(if shell.game_running {
                    button("close-game", "Close game", true).on_click(cx.listener(|this, _, _, cx| this.close_game(cx)))
                } else if signed_in {
                    button("play", if shell.launching { "Launching…" } else { "Play" }, true).on_click(cx.listener(|this, _, _, cx| this.play(cx)))
                } else {
                    button("login", if shell.signing_in { "Signing in…" } else { "Sign in with Microsoft" }, true)
                        .on_click(cx.listener(|this, _, _, cx| this.sign_in(cx)))
                })
                .child(button("browse", "Browse mods", false).on_click(cx.listener(|this, _, _, cx| this.navigate(Page::Browse, cx))))
                .child(
                    div()
                        .flex()
                        .gap(px(14.))
                        .h(px(38.))
                        .px(px(12.))
                        .items_center()
                        .rounded(px(6.))
                        .border_1()
                        .border_color(line())
                        .child(stat("Playtime", format_playtime(d.total_ms)))
                        .child(stat("Session", format_playtime(d.session_ms))),
                ),
        );
    let hero = panel()
        .flex_1()
        .min_h(px(420.))
        .justify_end()
        .p(px(24.))
        .relative()
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(320.))
                .font_weight(FontWeight::BLACK)
                .text_color(gpui::rgba(0xffffff06))
                .child("X"),
        )
        .children(character.map(|p| div().id("hero-character").absolute().right(px(40.)).bottom(px(10.)).w(px(280.)).h(px(340.)).child(gpui::img(p).w(px(280.)).h(px(340.)).object_fit(gpui::ObjectFit::Contain))))
        .child(copy);

    let servers = match &shell.servers {
        ServerList::Loading => div().p(px(14.)).text_size(px(12.)).text_color(text_mute()).child("Loading servers\u{2026}").into_any_element(),
        ServerList::Failed(e) => div().p(px(14.)).text_size(px(12.)).text_color(danger()).child(e.clone()).into_any_element(),
        ServerList::Ready(list) if list.is_empty() => {
            div().p(px(14.)).text_size(px(12.)).text_color(text_mute()).child("No servers yet. Add an IP to jump straight in.").into_any_element()
        }
        ServerList::Ready(list) => {
            let mut col = div().id("server-list").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().p(px(6.));
            for (i, s) in list.iter().enumerate() {
                col = col.child(
                    div()
                        .id(SharedString::from(format!("server-{i}")))
                        .flex()
                        .flex_col()
                        .px(px(10.))
                        .py(px(7.))
                        .rounded(px(6.))
                        .hover(|st| st.bg(bg_hover()))
                        .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(s.name.clone()))
                        .child(div().text_size(px(11.)).text_color(text_mute()).child(s.ip.clone())),
                );
            }
            col.into_any_element()
        }
    };
    let servers_panel = panel()
        .flex_1()
        .min_h(px(180.))
        .overflow_hidden()
        .child(
            div()
                .flex()
                .justify_between()
                .items_start()
                .p(px(14.))
                .border_b_1()
                .border_color(line_subtle())
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(div().text_size(px(15.)).font_weight(FontWeight::BOLD).child("Servers"))
                        .child(div().text_size(px(11.)).text_color(text_mute()).child("Join from your Minecraft list")),
                ),
        )
        .child(servers);

    let who = d.account.as_ref().map_or("Not signed in".to_string(), |a| a.name.clone());
    let rows = [
        ("Account", who),
        ("Minecraft", p.mc_version.clone()),
        ("Loader", p.loader.clone()),
        ("Memory", format!("{} GB", js::number_to_string(p.memory_gb))),
        ("Mods", d.enabled_count("mod").to_string()),
        ("Mod packs", d.enabled_count("modpack").to_string()),
        ("Resource packs", d.enabled_count("resourcepack").to_string()),
    ];
    let mut session = panel().flex_none().child(
        div()
            .flex()
            .justify_between()
            .p(px(14.))
            .border_b_1()
            .border_color(line_subtle())
            .child(div().text_size(px(15.)).font_weight(FontWeight::BOLD).child("Session"))
            .child(div().text_size(px(11.)).text_color(text_mute()).child(p.name.clone())),
    );
    for (k, v) in rows {
        session = session.child(
            div()
                .flex()
                .justify_between()
                .px(px(14.))
                .py(px(7.))
                .border_b_1()
                .border_color(line_subtle())
                .text_size(px(12.))
                .child(div().text_color(text_mute()).child(k))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(v)),
        );
    }

    div()
        .flex()
        .gap(px(16.))
        .size_full()
        .child(hero)
        .child(div().w(px(300.)).flex_none().flex().flex_col().gap(px(16.)).child(servers_panel).child(session))
}

fn stat(label: &'static str, value: String) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .child(div().text_size(px(10.)).text_color(text_mute()).child(label))
        .child(div().text_size(px(13.)).font_weight(FontWeight::BOLD).child(value))
}
