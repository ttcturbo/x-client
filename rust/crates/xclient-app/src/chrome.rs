//! The window chrome as the React app draws it: TitleBar.tsx (record button, live clock / session
//! chips, window buttons), Sidebar.tsx (brand, icon nav with the overflow menus, account card),
//! TopBar.tsx (title, search, Profile / MC / Loader pickers from SelectMenu.tsx), StatusBar.tsx,
//! and VersionSwitchModal.tsx. Sizes and colours from index.css + handmade.css.

use gpui::AnimationExt;
use crate::assets::icon;
use crate::data::{self, format_playtime};
use crate::shell::{Page, Shell};
use crate::theme::*;
use crate::ui::{BODY, Btn, DISPLAY, button, rem};
use gpui::{
    AnyElement, Context, Entity, FontWeight, IntoElement, Render, SharedString, Window, WindowControlArea, deferred, div, prelude::*, rgb, rgba,
};
use serde_json::{Value, json};
use std::time::Duration;
use xclient_core::js;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Menu {
    Profile,
    Mc,
    Loader,
    /// The ⋯ menu on My Mods ("mods") or Resource Packs ("resourcepacks").
    Nav(&'static str),
    /// Settings' SelectMenus: the active profile, RAM, capture source, microphone.
    SettingsProfile,
    Memory,
    RecSource,
    RecMic,
}

/// VersionSwitchModal's state: changing Minecraft on a profile with mods.
pub struct VersionSwitch {
    pub from: String,
    pub to: String,
    pub loader: String,
    pub check: Option<Value>,
    pub busy: bool,
    pub note: Option<String>,
}

const NAV: [(&str, &[(Page, &str, Option<&str>)]); 3] = [
    ("Launch", &[(Page::Play, "play", None), (Page::Logs, "logs", None)]),
    (
        "Catalog",
        &[
            (Page::Browse, "browse", None),
            (Page::Library, "library", Some("mods")),
            (Page::Packs, "packs", None),
            (Page::Resources, "resources", Some("resourcepacks")),
            (Page::Shaders, "shaders", None),
            (Page::Skins, "skins", None),
            (Page::Totems, "totems", None),
            (Page::Screenshots, "screenshots", None),
        ],
    ),
    ("Client", &[(Page::Settings, "settings", None), (Page::About, "about", None)]),
];

/// App.tsx TITLES (Play shows none).
pub fn title_of(page: Page) -> &'static str {
    match page {
        Page::Play => "",
        Page::Logs => "Minecraft Logs",
        p => p.label(),
    }
}

// ---------------------------------------------------------------- live chips (LiveHudStrip.tsx)

/// The clock / session chips. Its own view so the 1 s tick redraws only these.
pub struct LiveStrip {
    clock: bool,
    session: bool,
    /// 24-hour clock (Settings), read with the flags each tick rather than on every redraw.
    military: bool,
    started: Option<std::time::Instant>,
}

impl LiveStrip {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(1000)).await;
                if this.update(cx, |this, cx| this.tick(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        let mut me = Self { clock: false, session: false, military: false, started: None };
        me.read_flags();
        me
    }

    /// The HUD toggles in mod-menu.json (what the mod menu's live state starts from).
    fn read_flags(&mut self) {
        let f = data::app_data().join(".xclient").join("mod-menu.json");
        let v: Value = std::fs::read_to_string(f).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
        self.clock = v.get("clock") == Some(&Value::Bool(true));
        self.session = v.get("session") == Some(&Value::Bool(true));
        self.military = self.clock && xclient_core::appearance::load_appearance(&data::app_data())["militaryTime"] == Value::Bool(true);
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        self.read_flags();
        let running = xclient_core::game_session::is_game_running();
        match (running, self.started) {
            (true, None) => self.started = Some(std::time::Instant::now()),
            (false, Some(_)) => self.started = None,
            _ => {}
        }
        if self.clock || (self.session && running) {
            cx.notify();
        }
    }
}

fn format_session(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, (secs % 3600) / 60, secs % 60);
    if h > 0 {
        format!("{h}h {m}m")
    } else if m > 0 {
        format!("{m}m {s}s")
    } else {
        format!("{s}s")
    }
}

fn chip(label: String) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .h(gpui::px(22.))
        .px(gpui::px(9.))
        .rounded(gpui::px(R_XS))
        .bg(rgba(0xffffff0d))
        .text_color(text_dim())
        .font_family(BODY)
        .text_size(gpui::px(0.71 * 16.))
        .font_weight(FontWeight::SEMIBOLD)
        .line_height(gpui::px(12.))
        .child(label)
}

impl Render for LiveStrip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut chips = vec![];
        if self.clock {
            chips.push(chrono::Local::now().format(if self.military { "%H:%M:%S" } else { "%I:%M:%S %p" }).to_string());
        }
        if let (true, Some(t)) = (self.session, self.started) {
            chips.push(format!("Session {}", format_session(t.elapsed().as_secs())));
        }
        div().flex().items_center().gap(gpui::px(6.)).pl(gpui::px(4.)).pr(gpui::px(8.)).flex_none().children(chips.into_iter().map(chip))
    }
}

// ---------------------------------------------------------------- the shell's chrome

impl Shell {
    /// TitleBar.tsx. It sits outside the scaled area in the React app, so its sizes are not scaled.
    pub(crate) fn title_bar(&mut self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = gpui::px;
        let maximized = window.is_maximized();
        let win_btn = |id: &'static str, area: WindowControlArea, glyph: &'static str, close: bool| {
            div()
                .id(id)
                .group(id)
                .w(p(44.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .window_control_area(area)
                .hover(move |s| if close { s.bg(rgb(0xe11d48)) } else { s.bg(rgba(0xffffff12)) })
                .child(icon(glyph).size(p(10.)).text_color(text_mute()).group_hover(id, move |s| s.text_color(if close { rgb(0xffffff) } else { text() })))
        };
        let recording = self.rec.recording();
        let rec_label = if recording {
            let secs = self.rec.started.map_or(0, |t| t.elapsed().as_secs());
            format!("Stop {}:{:02}", secs / 60, secs % 60)
        } else {
            "Record".into()
        };
        let rec = div()
            .id("titlebar-rec")
            .flex()
            .items_center()
            .gap(p(6.))
            .h(p(22.))
            .px(p(10.))
            .rounded(p(R_XS))
            .font_family(BODY)
            .text_size(p(0.71 * 16.))
            .line_height(p(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .when(!recording, |d| d.bg(rgba(0xffffff0d)).text_color(text_dim()).hover(|s| s.bg(rgba(0xffffff1c)).text_color(text())))
            .when(recording, |d| d.bg(rgba(0xf43f5e2e)).text_color(text()))
            .child(div().size(p(7.)).rounded_full().bg(rgb(0xef4444)))
            .child(rec_label)
            .on_click(cx.listener(|this, _, _, cx| this.toggle_recording(cx)));
        div()
            .h(p(TITLEBAR_H))
            .w_full()
            .flex()
            .flex_none()
            .bg(bg_void())
            .border_b_1()
            .border_color(line_subtle())
            .child(div().flex_1().h_full().window_control_area(WindowControlArea::Drag))
            .child(div().flex().items_center().pl(p(4.)).pr(p(6.)).child(rec))
            .child(self.live.clone())
            .child(
                div()
                    .flex()
                    .h_full()
                    .child(win_btn("win-min", WindowControlArea::Min, "win-min", false))
                    .child(win_btn("win-max", WindowControlArea::Max, if maximized { "win-restore" } else { "win-max" }, false))
                    .child(win_btn("win-close", WindowControlArea::Close, "win-close", true)),
            )
    }

    fn nav_row(&self, page: Page, glyph: &'static str, overflow: Option<&'static str>, cx: &mut Context<Self>) -> AnyElement {
        let active = self.page == page;
        let group: SharedString = format!("nav-{page:?}").into();
        let g2 = group.clone();
        let mut row = div()
            .id(SharedString::from(format!("nav-row-{page:?}")))
            .group(group.clone())
            .relative()
            .flex()
            .gap(px(2.))
            .rounded(px(R_SM))
            .when(!active && overflow.is_some(), |d| d.hover(|s| s.bg(rgba(0xffffff0b))));
        if active {
            // The highlight fades in on the new tab.
            row = row.child(
                div().absolute().inset_0().rounded(px(R_SM)).bg(rgba(0xffffff14)).with_animation(
                    ("nav-glow", self.nav_seq),
                    gpui::Animation::new(crate::ui::SETTLE).with_easing(crate::ui::calm),
                    |d, t| d.opacity(t),
                ),
            );
        }
        let btn = div()
            .id(SharedString::from(format!("nav-{page:?}")))
            .debug_selector(move || format!("nav-{page:?}"))
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(10.))
            .py(px(8.))
            .px(px(10.))
            .when(overflow.is_some(), |d| d.pr(px(3.)))
            .rounded(px(R_SM))
            .text_size(rem(0.875))
            .cursor_pointer()
            .when(active, |d| d.text_color(text()).font_weight(FontWeight::SEMIBOLD))
            .when(!active, |d| {
                d.text_color(text_dim()).font_weight(FontWeight::MEDIUM).group_hover(g2.clone(), |s| s.text_color(text())).when(overflow.is_none(), |d| d.hover(|s| s.bg(rgba(0xffffff0b))))
            })
            .child(
                icon(glyph)
                    .size(px(17.))
                    .when(active, |s| s.text_color(accent_bright()))
                    .when(!active, |s| s.text_color(text_mute()).group_hover(g2.clone(), |s| s.text_color(text()))),
            )
            .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(page.label()))
            .on_click(cx.listener(move |this, _, _, cx| this.navigate(page, cx)));
        row = row.child(btn);
        if let Some(kind) = overflow {
            let open = self.open_menu == Some(Menu::Nav(kind));
            let g3 = group.clone();
            row = row.child(
                div()
                    .id(SharedString::from(format!("nav-more-{kind}")))
                    .relative()
                    .flex_none()
                    .w(px(26.))
                    .m(px(2.))
                    .ml(px(0.))
                    .rounded(px(R_XS))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(rem(1.0))
                    .cursor_pointer()
                    .text_color(alpha(text_mute(), 0.55))
                    .group_hover(g3, |s| s.text_color(text()))
                    .when(open, |d| d.bg(accent_soft()).text_color(accent_bright()))
                    .hover(|s| s.bg(accent_soft()).text_color(accent_bright()))
                    .child("\u{22ef}")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_menu = if this.open_menu == Some(Menu::Nav(kind)) { None } else { Some(Menu::Nav(kind)) };
                        cx.notify();
                    }))
                    .when(open, |d| d.child(deferred(self.nav_menu(kind, cx)).with_priority(2))),
            );
        }
        row.into_any_element()
    }

    fn nav_menu(&self, kind: &'static str, cx: &mut Context<Self>) -> impl IntoElement {
        let item = |id: &'static str, label: &'static str, mode: &'static str, cx: &mut Context<Self>| {
            div()
                .id(id)
                .px(px(10.))
                .py(px(8.))
                .rounded(px(R_SM))
                .text_size(rem(0.84))
                .font_weight(FontWeight::MEDIUM)
                .text_color(text_dim())
                .cursor_pointer()
                .hover(|s| s.bg(rgba(0xffffff1c)).text_color(text()))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_menu = None;
                    this.library_action(kind, mode, cx);
                }))
        };
        div()
            .absolute()
            .top(px(30.))
            .right(px(0.))
            .w(px(168.))
            .p(px(6.))
            .rounded(px(R_MD))
            .border_1()
            .border_color(line_strong())
            .bg(rgb(0x1a1a1d))
            .shadow_lg()
            .occlude()
            .child(item("nav-export", "Export", "export", cx))
            .child(item("nav-share", "Share", "share", cx))
            .with_animation("nav-menu-in", crate::ui::menu_in(), |d, t| d.opacity(t).top(px(30. - 4. * (1. - t))))
    }

    /// Sidebar.tsx.
    pub(crate) fn sidebar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut scroll = div().id("sidebar-scroll").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(2.)).pr(px(2.));
        for (label, items) in NAV {
            let mut group = div().flex().flex_col().gap(px(2.)).mt(px(2.)).child(nav_label(label));
            for &(page, glyph, overflow) in items {
                group = group.child(self.nav_row(page, glyph, overflow, cx));
            }
            scroll = scroll.child(group);
        }
        let account = self.account_panel(cx);
        div()
            .w(px(SIDEBAR_W))
            .h_full()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(6.))
            .pt(px(14.))
            .px(px(10.))
            .pb(px(12.))
            .bg(bg_void())
            .border_r_1()
            .border_color(line_subtle())
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(10.))
                    .pt(px(4.))
                    .px(px(8.))
                    .pb(px(12.))
                    .child(
                        div()
                            .size(px(40.))
                            .flex_none()
                            .rounded(px(8.))
                            .border_1()
                            .border_color(line_accent())
                            .bg(bg_elevated())
                            .flex()
                            .items_center()
                            .justify_center()
                            .overflow_hidden()
                            .child(div().size_full().bg(accent_a(0.08)).flex().items_center().justify_center().child(crate::svgimg::brand_x(29.))),
                    )
                    .child(div().font_family(DISPLAY).text_size(rem(1.12)).line_height(rem(1.4)).text_color(text()).child("X Client")),
            )
            .child(scroll)
            .child(account)
            .children(self.data.account.is_none().then(|| {
                div()
                    .flex_none()
                    .mt(px(4.))
                    .pt(px(8.))
                    .px(px(10.))
                    .pb(px(2.))
                    .text_size(rem(0.67))
                    .line_height(rem(0.67 * 1.35))
                    .text_color(text_mute())
                    .child("Sign in with Microsoft to play online. Switch accounts anytime from here.")
            }))
    }

    fn avatar(&mut self, uuid: &str, name: &str, size: f32, radius: f32, cx: &mut Context<Self>) -> AnyElement {
        self.ensure_avatar(uuid, name, cx);
        match self.mods.icons.get(&format!("avatar:{uuid}")).cloned().flatten() {
            Some(p) => gpui::img(p).size(px(size)).flex_none().rounded(px(radius)).border_1().border_color(line_strong()).into_any_element(),
            None => div()
                .size(px(size))
                .flex_none()
                .rounded(px(radius))
                .border_1()
                .border_color(line_accent())
                .bg(accent_soft())
                .flex()
                .items_center()
                .justify_center()
                .font_weight(FontWeight::BOLD)
                .text_color(accent_bright())
                .when(size < 30., |d| d.text_size(rem(0.68)))
                .child(name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default())
                .into_any_element(),
        }
    }

    fn account_panel(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut panel = div().flex_none().mt(px(6.)).pt(px(2.)).flex().flex_col().child(nav_label("Account"));
        let Some(a) = self.data.account.clone() else {
            return panel.child(
                button("sign-in", if self.signing_in { "Opening Microsoft\u{2026}" } else { "Sign in with Microsoft" }, Btn::Primary, self.signing_in)
                    .w_full()
                    .mt(px(4.))
                    .on_click(cx.listener(|this, _, _, cx| this.sign_in(cx))),
            );
        };
        let face = self.avatar(&a.uuid, &a.name, 32., R_SM, cx);
        let mut card = div().flex().flex_col().gap(px(2.)).p(px(6.)).rounded(px(R_MD)).bg(bg_panel()).child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .p(px(4.))
                .child(face)
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .child(div().text_size(rem(0.68)).line_height(rem(0.92)).text_color(text_mute()).child("Playing as"))
                        .child(div().w_full().text_size(rem(0.84)).line_height(rem(1.1)).font_weight(FontWeight::SEMIBOLD).truncate().child(a.name.clone())),
                )
                .child(crate::ui::icon_button("sign-out", "signout", "Sign out", false).on_click(cx.listener(|this, _, _, cx| this.sign_out(cx)))),
        );
        let norm = |u: &str| u.replace('-', "").to_lowercase();
        let others: Vec<_> = self.data.accounts.iter().filter(|o| norm(&o.uuid) != norm(&a.uuid)).cloned().collect();
        if !others.is_empty() {
            let mut list = div().id("account-switch").flex().flex_col().gap(px(2.)).max_h(px(124.)).overflow_y_scroll();
            for (i, o) in others.iter().enumerate() {
                let face = self.avatar(&o.uuid, &o.name, 22., R_XS, cx);
                let (u1, u2) = (o.uuid.clone(), o.uuid.clone());
                let group: SharedString = format!("acct-{i}").into();
                list = list.child(
                    div()
                        .id(group.clone())
                        .group(group.clone())
                        .flex()
                        .items_center()
                        .gap(px(9.))
                        .h(px(34.))
                        .pl(px(9.))
                        .pr(px(4.))
                        .rounded(px(R_SM))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgba(0xffffff0f)))
                        .child(face)
                        .child(div().flex_1().min_w_0().text_size(rem(0.8)).text_color(text_dim()).truncate().child(o.name.clone()))
                        .child(div().flex_none().opacity(0.).group_hover(group, |s| s.opacity(1.)).child(
                            crate::ui::icon_button(format!("acct-x-{i}"), "close", "Remove this account", true).size(px(26.)).on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.account_action(true, u2.clone(), cx)
                            })),
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| this.account_action(false, u1.clone(), cx))),
                );
            }
            card = card.child(list);
        }
        card = card.child(
            div()
                .id("account-add")
                .flex()
                .items_center()
                .gap(px(9.))
                .h(px(32.))
                .px(px(9.))
                .rounded(px(R_SM))
                .text_size(rem(0.8))
                .text_color(text_mute())
                .cursor_pointer()
                .hover(|s| s.bg(rgba(0xffffff0f)).text_color(text()))
                .child(div().w(px(22.)).flex().justify_center().child(icon("plus").size(px(14.)).text_color(text_mute())))
                .child(if self.signing_in { "Opening Microsoft\u{2026}" } else { "Add account" })
                .on_click(cx.listener(|this, _, _, cx| this.sign_in(cx))),
        );
        panel = panel.child(card);
        panel
    }

    /// One part of the top bar's Profile / Minecraft / Loader control: a glyph, a small label and the value.
    fn segment(&self, id: &'static str, lead: AnyElement, label: SharedString, value: String, menu: Menu, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.open_menu == Some(menu);
        div()
            .id(id)
            .group(id)
            .debug_selector(move || id.to_string())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(9.))
            .h(px(40.))
            .pl(px(7.))
            .pr(px(10.))
            .rounded(px(R_SM))
            .cursor_pointer()
            .when(open, |d| d.bg(rgba(0xffffff14)))
            .hover(|s| s.bg(rgba(0xffffff14)))
            .child(div().size(px(28.)).flex_none().rounded(px(7.)).bg(accent_a(0.13)).flex().items_center().justify_center().child(lead))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .child(div().text_size(rem(0.65)).line_height(rem(0.85)).text_color(text_mute()).child(label))
                    .child(div().max_w(px(120.)).text_size(rem(0.82)).line_height(rem(1.1)).font_weight(FontWeight::SEMIBOLD).text_color(text()).truncate().child(value)),
            )
            .child(icon("chevron").size(px(12.)).ml(px(2.)).text_color(if open { text() } else { text_mute() }).group_hover(id, |s| s.text_color(text())))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_menu(menu, cx)))
            .when(open, |d| d.child(deferred(self.dropdown(menu, 48., cx)).with_priority(2)))
    }

    fn toggle_menu(&mut self, menu: Menu, cx: &mut Context<Self>) {
        self.open_menu = if self.open_menu == Some(menu) { None } else { Some(menu) };
        if self.open_menu == Some(Menu::Mc) {
            // Start on the tab the profile's version is in.
            let mc = &self.data.profile().mc_version;
            self.mc_tab = match crate::versions::list().0.iter().find(|v| v.id == *mc).map(|v| v.kind.clone()).as_deref() {
                Some("snapshot") => 1,
                Some("old_beta" | "old_alpha") => 2,
                _ => 0,
            };
            self.mc_search.update(cx, |i, cx| i.set_text("", cx));
            self.refresh_versions(cx);
        }
        cx.notify();
    }

    /// A select box: what is picked, and a menu under it (Settings).
    pub(crate) fn picker(&self, id: &'static str, label: &'static str, value: String, menu: Menu, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.open_menu == Some(menu);
        div()
            .id(id)
            .debug_selector(move || id.to_string())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .h(px(32.))
            .px(px(12.))
            .rounded(px(R_SM))
            .bg(rgba(0xffffff12))
            .cursor_pointer()
            .hover(|s| s.bg(rgba(0xffffff21)))
            .children((!label.is_empty()).then(|| div().text_size(rem(0.78)).text_color(text_mute()).child(label)))
            .child(div().text_size(rem(0.82)).font_weight(FontWeight::SEMIBOLD).text_color(text()).child(value))
            .child(icon("chevron").size(px(12.)).text_color(text_mute()))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_menu(menu, cx)))
            .when(open, |d| d.child(deferred(self.dropdown(menu, 38., cx)).with_priority(2)))
    }

    fn option(&self, id: SharedString, label: String, selected: bool, on: impl Fn(&mut Shell, &mut Context<Shell>) + 'static, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        self.rich_option(id, None, label, "".into(), None, selected, on, cx)
    }

    /// A menu row: an optional glyph, the name with an optional line under it, an optional tag, and a tick on the picked one.
    #[allow(clippy::too_many_arguments)]
    fn rich_option(
        &self,
        id: SharedString,
        lead: Option<AnyElement>,
        label: String,
        sub: SharedString,
        tag: Option<&'static str>,
        selected: bool,
        on: impl Fn(&mut Shell, &mut Context<Shell>) + 'static,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        div()
            .id(id)
            .w_full()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .px(px(if lead.is_some() { 8. } else { 10. }))
            .py(px(if lead.is_some() { 6. } else { 7. }))
            .rounded(px(R_SM))
            .text_size(rem(0.84))
            .line_height(rem(1.12))
            .cursor_pointer()
            .when(selected, |d| d.bg(rgba(0xffffff12)))
            .hover(|s| s.bg(rgba(0xffffff1c)))
            .children(lead.map(|l| div().size(px(30.)).flex_none().rounded(px(R_SM)).bg(accent_a(0.13)).flex().items_center().justify_center().child(l)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(div().w_full().truncate().font_weight(if selected { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM }).text_color(text()).child(label))
                    .when(!sub.is_empty(), |d| d.child(div().w_full().truncate().text_size(rem(0.72)).line_height(rem(0.98)).text_color(text_mute()).child(sub))),
            )
            .children(tag.map(|t| div().flex_none().px(px(7.)).py(px(2.)).rounded(px(R_XS)).bg(accent_a(0.13)).text_size(rem(0.66)).line_height(rem(0.9)).font_weight(FontWeight::SEMIBOLD).text_color(accent_bright()).child(t)))
            .child(div().size(px(14.)).flex_none().when(selected, |d| d.child(icon("check").size(px(14.)).text_color(accent_bright()))))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.open_menu = None;
                on(this, cx);
                cx.notify();
            }))
    }

    fn dropdown(&self, menu: Menu, top: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.data.profile().clone();
        let mut list = div().id("select-options").flex().flex_col().gap(px(2.)).max_h(px(320.)).overflow_y_scroll();
        let mut search = None;
        let mut footer = None;
        match menu {
            Menu::Profile => {
                for (i, prof) in self.data.profiles.iter().enumerate() {
                    let sel = i == self.data.active;
                    let sub = format!("{} \u{b7} {}", prof.mc_version, loader_name(&prof.loader));
                    list = list.child(self.rich_option(format!("profile-{i}").into(), Some(initial(&prof.name)), prof.name.clone(), sub.into(), None, sel, move |s, cx| s.select_profile(i, cx), cx).debug_selector(move || format!("profile-{i}")));
                }
                footer = Some(
                    div()
                        .id("profile-manage")
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(10.))
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(px(R_SM))
                        .text_size(rem(0.8))
                        .text_color(text_dim())
                        .cursor_pointer()
                        .hover(|s| s.bg(rgba(0xffffff1c)).text_color(text()))
                        .child(icon("settings").size(px(15.)).text_color(text_mute()))
                        .child("New, rename or share a profile")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.settings.tab = crate::settings::Tab::Profiles;
                            this.navigate(Page::Settings, cx);
                        })),
                );
            }
            Menu::Loader => {
                let (all, _) = crate::versions::list();
                let loaders = all.iter().find(|v| v.id == p.mc_version).map(|v| v.loaders.clone()).unwrap_or_else(|| vec!["fabric", "forge", "neoforge", "quilt", "vanilla"]);
                for l in loaders {
                    let sel = l == p.loader;
                    list = list.child(self.rich_option(format!("loader-{l}").into(), Some(loader_icon(l, 17.)), loader_name(l), loader_about(l).into(), None, sel, move |s, cx| s.set_loader(l, cx), cx));
                }
            }
            Menu::Mc => {
                let q = self.mc_search.read(cx).text().trim().to_lowercase();
                let (mut all, _) = crate::versions::list();
                if !p.mc_version.is_empty() && !all.iter().any(|v| v.id == p.mc_version) {
                    all.insert(0, crate::versions::McVersion { id: p.mc_version.clone(), kind: "saved".into(), loaders: vec![] });
                }
                let groups = [("Releases", &["release", "saved"][..]), ("Snapshots", &["snapshot"][..]), ("Old", &["old_beta", "old_alpha"][..])];
                let mut tabs = crate::ui::tab_bar().w_full().bg(rgba(0x00000059));
                for (gi, (name, kinds)) in groups.iter().enumerate() {
                    if all.iter().any(|v| kinds.contains(&v.kind.as_str())) {
                        tabs = tabs.child(crate::ui::tab(format!("mc-tab-{gi}"), *name, q.is_empty() && self.mc_tab == gi).flex_1().px(px(6.)).on_click(cx.listener(move |this, _, _, cx| {
                            this.mc_tab = gi;
                            this.mc_search.update(cx, |i, cx| i.set_text("", cx));
                            cx.notify();
                        })));
                    }
                }
                search = Some(div().flex().flex_col().flex_none().gap(px(6.)).pb(px(6.)).child(self.mc_search.clone()).child(tabs));
                let latest = all.iter().find(|v| v.kind == "release").map(|v| v.id.clone());
                // Typing searches every tab; otherwise the open one is listed.
                let shown: Vec<_> = all.iter().filter(|v| if q.is_empty() { groups[self.mc_tab.min(2)].1.contains(&v.kind.as_str()) } else { v.id.to_lowercase().contains(&q) }).collect();
                if shown.is_empty() {
                    list = list.child(div().py(px(18.)).text_size(rem(0.8)).text_color(text_mute()).flex().justify_center().child("No versions match"));
                }
                for v in shown {
                    let id = v.id.clone();
                    let tag = if Some(&v.id) == latest.as_ref() {
                        Some("Latest")
                    } else if !q.is_empty() && v.kind == "snapshot" {
                        Some("Snapshot")
                    } else {
                        None
                    };
                    list = list.child(self.rich_option(format!("mc-{id}").into(), None, v.id.clone(), "".into(), tag, id == p.mc_version, move |s, cx| s.change_mc_version(id.clone(), cx), cx));
                }
            }
            Menu::Nav(_) => {}
            Menu::SettingsProfile => {
                for (i, prof) in self.data.profiles.iter().enumerate() {
                    let sel = i == self.data.active;
                    list = list.child(
                        self.option(format!("settings-profile-{i}").into(), prof.name.clone(), sel, move |s, cx| {
                            s.select_profile(i, cx);
                            s.status = format!("Switched to {}", s.data.profile().name).into();
                        }, cx)
                        .debug_selector(move || format!("settings-profile-{i}")),
                    );
                }
            }
            Menu::Memory => {
                let current = p.memory_gb.round() as u32;
                let mut options: Vec<u32> = crate::settings::MEMORY_OPTIONS.to_vec();
                if !options.contains(&current) {
                    options.push(current);
                }
                for gb in options {
                    list = list.child(self.option(format!("settings-memory-{gb}").into(), format!("{gb} GB"), gb == current, move |s, cx| s.set_memory(gb, cx), cx).debug_selector(move || format!("settings-memory-{gb}")));
                }
            }
            Menu::RecSource => {
                for (i, src) in self.rec.sources.iter().enumerate() {
                    let s2 = src.clone();
                    list = list.child(self.option(format!("rec-src-{i}").into(), src.clone(), *src == self.rec.source, move |s, _| {
                        s.rec.source = s2.clone();
                        crate::ui_prefs::set_str("recSource", &s2);
                    }, cx));
                }
            }
            Menu::RecMic => {
                for (i, m) in self.rec.mics.iter().enumerate() {
                    let m2 = m.clone();
                    list = list.child(self.option(format!("rec-mic-{i}").into(), m.clone(), *m == self.rec.mic, move |s, _| {
                        s.rec.mic = m2.clone();
                        crate::ui_prefs::set_str("recMic", &m2);
                    }, cx));
                }
            }
        }
        let width = match menu {
            Menu::Profile | Menu::Loader => 270.,
            Menu::Mc => 260.,
            _ => 200.,
        };
        div()
            .absolute()
            .top(px(top))
            .right(px(0.))
            .min_w(px(width))
            .when(matches!(menu, Menu::Profile | Menu::Loader | Menu::Mc), |d| d.w(px(width)))
            .max_h(px(420.))
            .flex()
            .flex_col()
            .p(px(6.))
            .rounded(px(R_MD))
            .border_1()
            .border_color(line_strong())
            .bg(rgb(0x1a1a1d))
            .shadow_lg()
            .occlude()
            .cursor_default()
            .children(search)
            .child(list)
            .children(footer.map(|f| div().mt(px(6.)).pt(px(6.)).border_t_1().border_color(line()).child(f)))
            .with_animation("dropdown-in", crate::ui::menu_in(), move |d, t| d.opacity(t).top(px(top - 4. * (1. - t))))
    }

    /// TopBar.tsx.
    pub(crate) fn top_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.data.profile().clone();
        let title = title_of(self.page);
        let searchable = matches!(self.page, Page::Browse | Page::Library | Page::Resources);
        if searchable {
            let hint = match self.page {
                Page::Resources => "Search resource packs\u{2026}",
                Page::Library => "Search my mods\u{2026}",
                _ => "Search mods\u{2026}",
            };
            self.search.update(cx, |i, _| {
                i.bare = true;
                i.set_placeholder(hint)
            });
        }
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.))
            .h(px(56.) + gpui::px(1.))
            .px(px(20.))
            .bg(bg_base())
            .border_b_1()
            .border_color(line_subtle())
            .child(div().flex_none().font_family(DISPLAY).text_size(rem(1.2)).line_height(rem(1.4)).text_color(text()).child(title))
            .child(
                div()
                    .ml_auto()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .children(searchable.then(|| {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .h(px(40.))
                            .w(px(230.))
                            .min_w(px(120.))
                            .flex_shrink()
                            .pl(px(12.))
                            .bg(bg_panel())
                            .rounded(px(R_SM + 2.))
                            .text_color(text_dim())
                            .child(icon("search").size(px(16.)).text_color(text_mute()))
                            .child(div().flex_1().min_w_0().child(self.search.clone()))
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap(px(2.))
                            .rounded(px(R_SM + 2.))
                            .bg(bg_panel())
                            .child(self.segment("pill-profile", initial(&p.name), "Profile".into(), p.name.clone(), Menu::Profile, cx))
                            .child(div().w(px(1.)).h(px(20.)).bg(line()))
                            .child(self.segment("pill-mc", icon("packs").size(px(16.)).text_color(accent_bright()).into_any_element(), "Minecraft".into(), p.mc_version.clone(), Menu::Mc, cx))
                            .child(div().w(px(1.)).h(px(20.)).bg(line()))
                            .child(self.segment("pill-loader", loader_icon(&p.loader, 16.), "Loader".into(), loader_name(&p.loader), Menu::Loader, cx)),
                    ),
            )
    }

    /// StatusBar.tsx.
    pub(crate) fn status_bar(&self) -> impl IntoElement {
        let p = self.data.profile();
        let dot = if self.game_running { success() } else if self.launching { rgb(0xf59e0b) } else { accent() };
        let session = if self.game_running { format!(" \u{b7} session {}", format_playtime(self.data.session_ms)) } else { String::new() };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(16.))
            .py(px(7.))
            .px(px(20.))
            .bg(bg_void())
            .border_t_1()
            .border_color(line_subtle())
            .text_size(rem(0.72))
            .text_color(text_mute())
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(px(8.))
                    .child(div().size(px(7.)).flex_none().rounded_full().bg(dot))
                    .child(div().flex_1().min_w_0().truncate().child(self.status.clone())),
            )
            .child(div().flex_none().child(format!("{} played{session} \u{b7} {} GB RAM", format_playtime(self.data.total_ms), xclient_core::js::number_to_string(p.memory_gb))))
    }

    /// Clicks outside an open menu close it (SelectMenu's outside mousedown).
    pub(crate) fn menu_backdrop(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        self.open_menu?;
        Some(
            deferred(
                div()
                    .id("menu-backdrop")
                    .absolute()
                    .inset_0()
                    .occlude()
                    .on_mouse_down(gpui::MouseButton::Left, cx.listener(|this, _, _, cx| {
                        this.open_menu = None;
                        cx.notify();
                    })),
            )
            .with_priority(1),
        )
    }

    // ------------------------------------------------------------ actions

    pub(crate) fn refresh_versions(&mut self, cx: &mut Context<Self>) {
        if self.versions_loading || crate::versions::list().1 || cfg!(test) {
            return;
        }
        self.versions_loading = true;
        cx.spawn(async move |this, cx| {
            let r = crate::versions::refresh().await;
            let _ = this.update(cx, |this, cx| {
                this.versions_loading = false;
                if let Err(e) = r {
                    crate::applog::warn(&format!("version list: {e}"));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// setProfile({ mcVersion, loader }) on the active profile.
    fn patch_profile(&mut self, mc: &str, loader: &str, cx: &mut Context<Self>) {
        let (mc, loader) = (mc.to_string(), loader.to_string());
        let r = self.edit_state(|st| {
            let id = st.get("activeProfileId").and_then(Value::as_str).unwrap_or("").to_string();
            if let Some(list) = st.get_mut("profiles").and_then(Value::as_array_mut) {
                let i = list.iter().position(|p| p.get("id").and_then(Value::as_str) == Some(&id)).unwrap_or(0);
                if let Some(Value::Object(p)) = list.get_mut(i) {
                    p.insert("mcVersion".into(), json!(mc));
                    p.insert("loader".into(), json!(loader));
                }
            }
        });
        if let Err(e) = r {
            self.status = e.into();
        }
        cx.notify();
    }

    fn set_loader(&mut self, loader: &'static str, cx: &mut Context<Self>) {
        let mc = self.data.profile().mc_version.clone();
        self.patch_profile(&mc, loader, cx);
    }

    /// TopBar's MC onChange + App.tsx handleProfileChange: with mods, ask first (VersionSwitchModal).
    fn change_mc_version(&mut self, to: String, cx: &mut Context<Self>) {
        let p = self.data.profile().clone();
        let (all, _) = crate::versions::list();
        let v = all.iter().find(|x| x.id == to);
        let loader = match v {
            Some(v) if v.loaders.contains(&p.loader.as_str()) => p.loader.clone(),
            Some(v) => v.loaders.first().map_or("fabric".to_string(), |l| l.to_string()),
            None => "fabric".into(),
        };
        let state = crate::mods::load_state();
        let mods: Vec<_> = crate::library::active_items(&state).into_iter().filter(|i| i.kind == "mod" && i.enabled).collect();
        if to == p.mc_version || mods.is_empty() || cfg!(test) {
            self.patch_profile(&to, &loader, cx);
            return;
        }
        self.version_switch = Some(VersionSwitch { from: p.mc_version.clone(), to: to.clone(), loader: loader.clone(), check: None, busy: false, note: None });
        let payload = json!({
            "items": mods.iter().map(|i| json!({ "id": i.id, "title": i.title, "kind": i.kind, "filePath": i.file_path, "fileName": i.file_name })).collect::<Vec<_>>(),
            "mcVersion": to,
            "loader": loader,
        });
        cx.spawn(async move |this, cx| {
            let task = xclient_core::http::runtime()
                .spawn(crate::game::off_thread(move || async move { xclient_core::mod_migrate::check_mods_for_version(&payload).await }, |e| json!({ "ok": false, "message": e })));
            let r = task.await.unwrap_or_else(|e| json!({ "ok": false, "message": e.to_string() }));
            let _ = this.update(cx, |this, cx| {
                if let Some(vs) = this.version_switch.as_mut().filter(|vs| vs.to == to) {
                    vs.check = Some(r);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_version_switch(&mut self, update: bool, cx: &mut Context<Self>) {
        let Some(vs) = self.version_switch.as_ref() else { return };
        let (to, loader) = (vs.to.clone(), vs.loader.clone());
        let check = vs.check.clone().unwrap_or(Value::Null);
        let rows: Vec<Value> = check.get("mods").and_then(Value::as_array).cloned().unwrap_or_default();
        if update && js::truthy(check.get("ok")) {
            let updates: Vec<Value> = rows.iter().filter(|m| js::or_empty(m.get("status")) == "update").cloned().collect();
            let missing: Vec<String> = rows.iter().filter(|m| js::or_empty(m.get("status")) == "missing").map(|m| js::or_empty(m.get("id"))).collect();
            let n = updates.len();
            if let Some(vs) = self.version_switch.as_mut() {
                vs.busy = true;
                vs.note = Some(format!("Downloading {n} mod{} for {to}\u{2026}", if n == 1 { "" } else { "s" }));
            }
            let state = crate::mods::load_state();
            let ids: Vec<String> = updates.iter().map(|r| js::or_empty(r.get("id"))).collect();
            let lib: std::collections::HashMap<String, String> = crate::library::active_items(&state).into_iter().map(|i| (i.id, i.file_path)).collect();
            let payload = json!({
                "keepPaths": crate::library::keep_paths(&state, &ids, &to),
                "mods": updates.iter().map(|r| {
                    let mut r = r.clone();
                    if let Some(o) = r.as_object_mut() {
                        let path = lib.get(&js::or_empty(o.get("id"))).cloned().unwrap_or_default();
                        o.insert("fromPath".into(), if path.is_empty() { Value::Null } else { json!(path) });
                    }
                    r
                }).collect::<Vec<_>>(),
            });
            cx.notify();
            cx.spawn(async move |this, cx| {
                let app = data::app_data().to_string_lossy().into_owned();
                let task = xclient_core::http::runtime().spawn(crate::game::off_thread(
                    move || async move {
                        let mut log = |line: String| xclient_core::game_log::log(&line, "info");
                        xclient_core::mod_migrate::migrate_mods_to_version(&app, &payload, &mut log).await
                    },
                    Err,
                ));
                let r = task.await.unwrap_or_else(|e| Err(e.to_string()));
                let _ = this.update(cx, |this, cx| {
                    match r {
                        Err(e) => {
                            if let Some(vs) = this.version_switch.as_mut() {
                                vs.busy = false;
                                vs.note = Some(e);
                            }
                        }
                        Ok(r) => {
                            let list = |k: &str| r.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
                            let (updated, failed) = (list("updated"), list("failed"));
                            let patches: Vec<(String, String, String)> = updated.iter().map(|u| (js::or_empty(u.get("id")), js::or_empty(u.get("filePath")), js::or_empty(u.get("fileName")))).collect();
                            let _ = this.edit_state(|st| {
                                crate::library::update_item_files(st, &patches, &to);
                                for id in &missing {
                                    crate::library::set_enabled(st, id, false);
                                }
                            });
                            this.patch_profile(&to, &loader, cx);
                            let plural = |n: usize| if n == 1 { "" } else { "s" };
                            let parts: Vec<String> = [
                                format!("Switched to Minecraft {to}"),
                                if updated.is_empty() { String::new() } else { format!("updated {} mod{}", updated.len(), plural(updated.len())) },
                                if missing.is_empty() { String::new() } else { format!("turned off {} without a {to} build", missing.len()) },
                                if failed.is_empty() { String::new() } else { format!("{} failed to download", failed.len()) },
                            ]
                            .into_iter()
                            .filter(|s| !s.is_empty())
                            .collect();
                            this.status = parts.join(" \u{b7} ").into();
                            this.version_switch = None;
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
            return;
        }
        self.patch_profile(&to, &loader, cx);
        self.status = format!("Switched to Minecraft {to}").into();
        self.version_switch = None;
        cx.notify();
    }

    /// VersionSwitchModal.tsx.
    pub(crate) fn version_switch_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let vs = self.version_switch.as_ref()?;
        let (from, to) = (vs.from.clone(), vs.to.clone());
        let mut body = div()
            .id("version-switch")
            .w(px(520.))
            .max_h(px(560.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .p(px(22.))
            .rounded(px(R_XL))
            .border_1()
            .border_color(line_strong())
            .bg(bg_panel())
            .shadow_lg()
            .occlude()
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(div().font_family(DISPLAY).text_size(rem(1.15)).child(format!("Bring your mods to {to}?")))
            .child(div().text_size(rem(0.88)).text_color(text_dim()).child(format!("You're switching this profile from Minecraft {from} to {to}. Your playtime stays with the profile.")));
        let note = |t: String| div().text_size(rem(0.84)).text_color(text_dim()).child(t);
        match &vs.check {
            None => body = body.child(note(format!("Checking Modrinth for {to} versions of your mods\u{2026}"))),
            Some(c) if !js::truthy(c.get("ok")) => {
                let m = js::or_empty(c.get("message"));
                body = body.child(div().text_size(rem(0.84)).text_color(danger()).child(format!(
                    "Couldn't reach Modrinth{}. You can still switch and update mods later.",
                    if m.is_empty() { String::new() } else { format!(" ({m})") }
                )));
            }
            Some(c) => {
                let mods: Vec<Value> = c.get("mods").and_then(Value::as_array).cloned().unwrap_or_default();
                let count = |s: &str| mods.iter().filter(|m| js::or_empty(m.get("status")) == s).count();
                let (updates, missing) = (count("update"), count("missing"));
                let mut text = if updates > 0 {
                    format!("{updates} mod{} a {to} version. Updating downloads them and deletes the old {from} files.", if updates == 1 { " has" } else { "s have" })
                } else {
                    format!("No mod updates needed for {to}.")
                };
                if missing > 0 {
                    text += &format!(" {missing} mod{} have a {to} build yet and will be turned off so the game still starts.", if missing == 1 { " doesn't" } else { "s don't" });
                }
                body = body.child(note(text));
                let order = ["update", "missing", "unknown", "current"];
                let mut sorted = mods.clone();
                sorted.sort_by_key(|m| order.iter().position(|o| *o == js::or_empty(m.get("status"))).unwrap_or(9));
                let mut list = div().id("version-switch-list").flex().flex_col().max_h(px(240.)).overflow_y_scroll().rounded(px(R_SM)).border_1().border_color(line_subtle());
                for (i, m) in sorted.iter().enumerate() {
                    let st = js::or_empty(m.get("status"));
                    let label = match st.as_str() {
                        "update" if !js::or_empty(m.get("toVersion")).is_empty() => format!("\u{2192} {}", js::or_empty(m.get("toVersion"))),
                        "update" => "Update available".into(),
                        "current" => "Already fits".into(),
                        "missing" => "No build yet".into(),
                        _ => "Not on Modrinth".into(),
                    };
                    let col = match st.as_str() {
                        "update" => accent_bright(),
                        "missing" => warning(),
                        _ => text_mute(),
                    };
                    list = list.child(
                        div()
                            .flex()
                            .justify_between()
                            .gap(px(12.))
                            .py(px(6.))
                            .px(px(10.))
                            .when(i > 0, |d| d.border_t_1().border_color(line_subtle()))
                            .text_size(rem(0.82))
                            .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_ellipsis().child(js::or_empty(m.get("title"))))
                            .child(div().flex_none().text_color(col).child(label)),
                    );
                }
                if !sorted.is_empty() {
                    body = body.child(list);
                }
            }
        }
        if let Some(n) = &vs.note {
            body = body.child(note(n.clone()));
        }
        let busy = vs.busy;
        let ok = vs.check.as_ref().is_some_and(|c| js::truthy(c.get("ok")));
        let nothing = vs.check.as_ref().is_some_and(|c| {
            let mods = c.get("mods").and_then(Value::as_array).cloned().unwrap_or_default();
            !mods.iter().any(|m| matches!(js::or_empty(m.get("status")).as_str(), "update" | "missing"))
        });
        body = body.child(
            div()
                .flex()
                .justify_end()
                .gap(px(8.))
                .mt(px(4.))
                .child(button("vs-cancel", "Cancel", Btn::Ghost, busy).when(!busy, |b| {
                    b.on_click(cx.listener(|this, _, _, cx| {
                        this.version_switch = None;
                        cx.notify();
                    }))
                }))
                .child(button("vs-switch", "Switch only", Btn::Ghost, busy).when(!busy, |b| b.on_click(cx.listener(|this, _, _, cx| this.finish_version_switch(false, cx)))))
                .child(
                    button("vs-update", if busy { "Updating\u{2026}" } else { "Update mods & switch" }, Btn::Primary, busy || !ok || nothing)
                        .when(!busy && ok && !nothing, |b| b.on_click(cx.listener(|this, _, _, cx| this.finish_version_switch(true, cx)))),
                ),
        );
        Some(
            div()
                .id("version-switch-backdrop")
                .absolute()
                .inset_0()
                .bg(rgba(0x060609c7))
                .flex()
                .items_center()
                .justify_center()
                .occlude()
                .when(!busy, |d| {
                    d.on_click(cx.listener(|this, _, _, cx| {
                        this.version_switch = None;
                        cx.notify();
                    }))
                })
                .child(body)
                .into_any_element(),
        )
    }

    /// The ⋯ menu's Export / Share (App.tsx handleLibraryAction through libraryExport).
    fn library_action(&mut self, kind: &'static str, mode: &'static str, cx: &mut Context<Self>) {
        let label = if kind == "mods" { "mods" } else { "resource packs" };
        self.status = if mode == "share" { format!("Preparing {label} to share\u{2026}") } else { format!("Exporting {label}\u{2026}") }.into();
        cx.notify();
        let paths = || xclient_core::library_export::Paths {
            app_data: data::app_data().to_string_lossy().into_owned(),
            documents: std::env::var_os("USERPROFILE").map(|u| std::path::PathBuf::from(u).join("Documents").to_string_lossy().into_owned()).unwrap_or_default(),
            temp_dir: std::env::temp_dir().to_string_lossy().into_owned(),
        };
        let opts = json!({ "kind": kind, "mode": mode });
        let effect = |e: xclient_core::library_export::Effect| match e {
            xclient_core::library_export::Effect::CopyPath(p) => crate::winshell::copy_text(p),
            xclient_core::library_export::Effect::ShowInFolder(p) => crate::winshell::show_in_folder(p),
        };
        let finish = move |this: &mut Shell, r: Result<Value, String>| {
            this.status = match r {
                Ok(v) if js::truthy(v.get("cancelled")) => "Export cancelled".into(),
                Ok(v) => {
                    let m = js::or_empty(v.get("message"));
                    if m.is_empty() { if js::truthy(v.get("ok")) { "Done".into() } else { format!("Could not {mode} {label}") } } else { m }
                }
                Err(e) => e,
            }
            .into();
        };
        if mode == "share" {
            let r = xclient_core::library_export::export_library_zip(&paths(), Some(&opts), |_, _| None, effect);
            finish(self, r);
            cx.notify();
            return;
        }
        // Ask where to save first (gpui's dialog is async), then zip there.
        let mut suggested = (String::new(), String::new());
        let first = xclient_core::library_export::export_library_zip(
            &paths(),
            Some(&opts),
            |_, default| {
                suggested = (default.to_string(), String::new());
                None
            },
            |_| {},
        );
        if suggested.0.is_empty() {
            finish(self, first);
            cx.notify();
            return;
        }
        let default = std::path::PathBuf::from(&suggested.0);
        let dir = default.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        let name = default.file_name().map(|n| n.to_string_lossy().into_owned());
        let picked = cx.prompt_for_new_path(&dir, name.as_deref());
        cx.spawn(async move |this, cx| {
            let chosen = picked.await.ok().and_then(|r| r.ok()).flatten();
            let _ = this.update(cx, |this, cx| {
                let r = match chosen {
                    None => Ok(json!({ "cancelled": true })),
                    Some(p) => xclient_core::library_export::export_library_zip(&paths(), Some(&opts), |_, _| Some(p.to_string_lossy().into_owned()), effect),
                };
                finish(this, r);
                cx.notify();
            });
        })
        .detach();
    }
}

/// The first letter of a profile's name, for its little tile.
fn initial(name: &str) -> AnyElement {
    let c = name.trim().chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
    div().font_family(DISPLAY).text_size(rem(0.95)).line_height(rem(1.1)).text_color(accent_bright()).child(c).into_any_element()
}

fn loader_name(l: &str) -> String {
    match l {
        "neoforge" => "NeoForge".into(),
        l => crate::shell::capitalize(l),
    }
}

fn loader_icon(l: &str, size: f32) -> AnyElement {
    let name = match l {
        "fabric" | "forge" | "neoforge" | "quilt" => format!("loader-{l}"),
        _ => "loader-vanilla".into(),
    };
    icon(&name).size(px(size)).text_color(accent_bright()).into_any_element()
}

fn loader_about(l: &str) -> &'static str {
    match l {
        "fabric" => "Light and fast, most mods",
        "forge" => "The classic loader for big mods",
        "neoforge" => "The newer take on Forge",
        "quilt" => "Runs most Fabric mods too",
        _ => "Plain Minecraft, no mods",
    }
}

fn nav_label(label: &'static str) -> impl IntoElement {
    div().pt(px(12.)).px(px(10.)).pb(px(5.)).text_size(rem(0.74)).font_weight(FontWeight::SEMIBOLD).text_color(text_mute()).child(label)
}

/// Loaded once: the chips' own view.
pub fn live_strip(cx: &mut Context<Shell>) -> Entity<LiveStrip> {
    cx.new(LiveStrip::new)
}

