//! The window around every page, as in src/App.tsx: custom title bar, sidebar (Launch /
//! Catalog / Client, account), top bar (profile, Minecraft version, loader), the page, the
//! status bar.

use crate::data::{self, Snapshot, format_playtime};
use crate::play::{self, ServerList};
use crate::theme::*;
use gpui::{
    AnyElement, Context, FontWeight, IntoElement, SharedString, Window, WindowControlArea, deferred, div, prelude::*, px,
};
use serde_json::Value;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Play,
    Logs,
    Browse,
    Library,
    Packs,
    Resources,
    Shaders,
    Skins,
    Totems,
    Screenshots,
    Settings,
    About,
}

impl Page {
    pub fn label(self) -> &'static str {
        match self {
            Page::Play => "Play",
            Page::Logs => "Logs",
            Page::Browse => "Browse Mods",
            Page::Library => "My Mods",
            Page::Packs => "Mod Packs",
            Page::Resources => "Resource Packs",
            Page::Shaders => "Shaders",
            Page::Skins => "Skins",
            Page::Totems => "Totem/discs",
            Page::Screenshots => "Screenshots",
            Page::Settings => "Settings",
            Page::About => "About",
        }
    }
}

const GROUPS: [(&str, &[Page]); 3] = [
    ("Launch", &[Page::Play, Page::Logs]),
    ("Catalog", &[Page::Browse, Page::Library, Page::Packs, Page::Resources, Page::Shaders, Page::Skins, Page::Totems, Page::Screenshots]),
    ("Client", &[Page::Settings, Page::About]),
];

pub struct Shell {
    pub page: Page,
    pub data: Snapshot,
    pub servers: ServerList,
    pub status: SharedString,
    pub(crate) profile_menu: bool,
    smoke: bool,
    /// Launch / game state, fed by the core through `inbox`.
    pub inbox: crate::game::Inbox,
    pub launching: bool,
    /// The Incompatible mods window's payload while it is open.
    pub incompatible: Option<serde_json::Value>,
    pub detail: Option<crate::moddetail::Detail>,
    pub paint: Option<crate::paint::Paint>,
    pub rec: crate::record::Rec,
    pub progress: (f64, SharedString),
    pub game_running: bool,
    pub signing_in: bool,
    pub logs: crate::logs::LogsState,
    pub mods: crate::mods::ModsState,
    pub shaders: crate::shaders::ShadersState,
    pub browse: crate::browse::BrowseState,
    pub shots: crate::screenshots::ShotsState,
    pub settings: crate::settings::SettingsState,
    pub skins: crate::skins::SkinsState,
    pub totems: crate::totems::TotemsState,
    /// The top bar's search box (Browse Mods, My Mods, Resource Packs).
    pub search: gpui::Entity<crate::input::TextInput>,
}

impl Shell {
    pub fn new(smoke: bool, window: &Window, cx: &mut Context<Self>) -> Self {
        let dir = data::app_data();
        let data = Snapshot::load(&dir);
        let inbox: crate::game::Inbox = Default::default();
        if !smoke && !cfg!(test) {
            crate::game::install(&dir.to_string_lossy(), inbox.clone());
        }
        let search = cx.new(|cx| crate::input::TextInput::new("Search mods\u{2026}", cx));
        cx.subscribe(&search, |_, _, ev: &crate::input::InputEvent, cx| {
            if matches!(ev, crate::input::InputEvent::Changed) {
                cx.notify();
            }
        })
        .detach();
        let mut me = Self {
            page: Page::Play,
            data,
            servers: ServerList::Loading,
            status: "Ready".into(),
            profile_menu: false,
            smoke,
            inbox,
            launching: false,
            incompatible: None,
            detail: None,
            paint: None,
            rec: crate::record::Rec::load_prefs(),
            progress: (0.0, "".into()),
            game_running: false,
            signing_in: false,
            logs: crate::logs::LogsState::load(),
            mods: Default::default(),
            shaders: crate::shaders::ShadersState::new(cx),
            browse: Default::default(),
            shots: crate::screenshots::ShotsState::new(cx),
            settings: crate::settings::SettingsState::new(cx),
            skins: Default::default(),
            totems: crate::totems::TotemsState::new(cx),
            search,
        };
        me.load_servers(cx);
        me.watch_inbox(window, cx);
        if !smoke {
            me.watch_recording_commands(cx);
            me.scan_game_library();
        }
        if !smoke && xclient_core::appearance::load_appearance(&dir)["accentMode"] == "rainbow" {
            me.start_rainbow(cx);
        }
        me
    }

    fn load_servers(&mut self, cx: &mut Context<Self>) {
        self.servers = ServerList::Loading;
        let smoke = self.smoke;
        cx.spawn(async move |this, cx| {
            let dir = data::app_data().to_string_lossy().into_owned();
            let task = xclient_core::http::runtime().spawn(async move { xclient_core::servers::list_servers(&dir).await });
            let list = match task.await {
                Ok(Ok(v)) => ServerList::Ready(play::servers_of(&v)),
                Ok(Err(e)) => ServerList::Failed(e.into()),
                Err(e) => ServerList::Failed(e.to_string().into()),
            };
            let _ = this.update(cx, |this, cx| {
                if smoke {
                    let n = match &list {
                        ServerList::Ready(l) => l.len().to_string(),
                        ServerList::Failed(e) => format!("failed: {e}"),
                        ServerList::Loading => "loading".into(),
                    };
                    let p = this.data.profile();
                    println!(
                        "SMOKE window=ok profile={} mc={} loader={} profiles={} account={} servers={n} mods={} resourcepacks={}",
                        p.name,
                        p.mc_version,
                        p.loader,
                        this.data.profiles.len(),
                        this.data.account.as_ref().map_or("none", |a| a.name.as_str()),
                        this.data.enabled_count("mod"),
                        this.data.enabled_count("resourcepack"),
                    );
                    cx.quit();
                }
                this.servers = list;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn navigate(&mut self, page: Page, cx: &mut Context<Self>) {
        if page == Page::Screenshots && self.page != Page::Screenshots {
            // A fresh visit, like the React page remounting: reload, back to the top folder.
            self.shots.loaded = false;
            self.shots.viewing = None;
            self.shots.path = Default::default();
        }
        self.page = page;
        self.profile_menu = false;
        cx.notify();
    }

    /// Make another profile the active one and save it, as the React app does.
    pub(crate) fn select_profile(&mut self, i: usize, cx: &mut Context<Self>) {
        self.profile_menu = false;
        if i >= self.data.profiles.len() || i == self.data.active {
            cx.notify();
            return;
        }
        let dir = data::app_data();
        let mut state = xclient_core::launcher_store::load_launcher_state(&dir).unwrap_or(Value::Null);
        let id = self.data.profiles[i].id.clone();
        if let Value::Object(m) = &mut state {
            m.insert("activeProfileId".into(), Value::String(id));
            if let Err(e) = xclient_core::launcher_store::save_launcher_state(&dir, &state) {
                self.status = format!("Could not save the profile choice: {e}").into();
                cx.notify();
                return;
            }
        }
        self.data = Snapshot::load(&dir);
        self.status = format!("Switched to profile \u{b7} {}", self.data.profile().name).into();
        cx.notify();
    }

    fn title_bar(&self, window: &Window) -> impl IntoElement {
        let maximized = window.is_maximized();
        let btn = |id: &'static str, area: WindowControlArea, glyph: &'static str, close: bool| {
            div()
                .id(id)
                .w(px(46.))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(12.))
                .text_color(text_dim())
                .window_control_area(area)
                .hover(move |s| if close { s.bg(close_hover()).text_color(text()) } else { s.bg(bg_hover()).text_color(text()) })
                .child(glyph)
        };
        div()
            .h(px(TITLEBAR_H))
            .w_full()
            .flex()
            .flex_none()
            .bg(bg_void())
            .border_b_1()
            .border_color(line_subtle())
            .child(div().flex_1().h_full().window_control_area(WindowControlArea::Drag))
            .child(btn("min", WindowControlArea::Min, "\u{2014}", false))
            .child(btn("max", WindowControlArea::Max, if maximized { "\u{2750}" } else { "\u{25a1}" }, false))
            .child(btn("close", WindowControlArea::Close, "\u{2715}", true))
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let mut nav = div().flex().flex_col().gap(px(14.)).px(px(10.)).pt(px(8.));
        for (label, pages) in GROUPS {
            let mut group = div().flex().flex_col().gap(px(2.)).child(nav_label(label));
            for &page in pages {
                let active = self.page == page;
                group = group.child(
                    div()
                        .id(SharedString::from(format!("nav-{page:?}")))
                        .debug_selector(move || format!("nav-{page:?}"))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .h(px(32.))
                        .px(px(10.))
                        .rounded(px(6.))
                        .text_size(px(13.))
                        .cursor_pointer()
                        .when(active, |d| d.bg(accent_soft()).text_color(text()).border_l_2().border_color(accent()))
                        .when(!active, |d| d.text_color(text_dim()).hover(|s| s.bg(bg_hover()).text_color(text())))
                        .child(page.label())
                        .on_click(cx.listener(move |this, _, _, cx| this.navigate(page, cx))),
                );
            }
            nav = nav.child(group);
        }
        let account = match &self.data.account {
            Some(a) => div()
                .flex()
                .items_center()
                .gap(px(10.))
                .p(px(10.))
                .rounded(px(8.))
                .bg(bg_elevated())
                .border_1()
                .border_color(line())
                .child(
                    div()
                        .size(px(32.))
                        .rounded(px(6.))
                        .bg(accent_soft())
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(accent_bright())
                        .font_weight(FontWeight::BOLD)
                        .child(a.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(a.name.clone()))
                        .child(div().text_size(px(11.)).text_color(text_mute()).child("Active \u{b7} Microsoft")),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .id("sign-out")
                        .px(px(8.))
                        .py(px(4.))
                        .rounded(px(5.))
                        .text_size(px(11.))
                        .text_color(text_dim())
                        .cursor_pointer()
                        .hover(|s| s.bg(bg_hover()).text_color(text()))
                        .child("Sign out")
                        .on_click(cx.listener(|this, _, _, cx| this.sign_out(cx))),
                )
                .into_any_element(),
            None => div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(
                    div()
                        .id("sign-in")
                        .h(px(32.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(6.))
                        .bg(accent())
                        .text_color(on_accent())
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .cursor_pointer()
                        .child(if self.signing_in { "Signing in…" } else { "Sign in with Microsoft" })
                        .on_click(cx.listener(|this, _, _, cx| this.sign_in(cx))),
                )
                .child(div().text_size(px(11.)).text_color(text_mute()).child("Sign in with Microsoft to play online. Switch accounts anytime from here."))
                .into_any_element(),
        };
        div()
            .w(px(SIDEBAR_W))
            .h_full()
            .flex()
            .flex_col()
            .flex_none()
            .bg(bg_deep())
            .border_r_1()
            .border_color(line_subtle())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(16.))
                    .h(px(52.))
                    .child(
                        div()
                            .size(px(28.))
                            .rounded(px(7.))
                            .bg(accent())
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(on_accent())
                            .font_weight(FontWeight::BLACK)
                            .child("X"),
                    )
                    .child(div().text_size(px(16.)).font_weight(FontWeight::BOLD).child("X Client")),
            )
            .child(div().flex_1().child(nav))
            .child(div().flex().flex_col().gap(px(6.)).p(px(10.)).child(nav_label("Account")).child(account))
    }

    fn top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.data.profile();
        let pill = |id: &'static str, label: &'static str, value: String| {
            div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(6.))
                .h(px(28.))
                .px(px(10.))
                .rounded(px(6.))
                .bg(bg_elevated())
                .border_1()
                .border_color(line())
                .text_size(px(12.))
                .child(div().text_color(text_mute()).child(label))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(value))
                .child(div().text_color(text_mute()).text_size(px(10.)).child("\u{25be}"))
        };
        let title = if self.page == Page::Play { "" } else { self.page.label() };
        let searchable = matches!(self.page, Page::Browse | Page::Library | Page::Resources);
        if searchable {
            let hint = match self.page {
                Page::Resources => "Search resource packs\u{2026}",
                Page::Library => "Search my mods\u{2026}",
                _ => "Search mods\u{2026}",
            };
            self.search.update(cx, |i, _| i.set_placeholder(hint));
        }
        let mut bar = div()
            .relative()
            .h(px(52.))
            .flex()
            .flex_none()
            .items_center()
            .px(px(20.))
            .border_b_1()
            .border_color(line_subtle())
            .child(div().flex_1().text_size(px(18.)).font_weight(FontWeight::BOLD).child(title))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .children(searchable.then(|| div().w(px(240.)).child(self.search.clone())))
                    .child(pill("pill-profile", "Profile", p.name.clone()).debug_selector(|| "pill-profile".into()).cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
                        this.profile_menu = !this.profile_menu;
                        cx.notify();
                    })))
                    .child(pill("pill-mc", "MC", p.mc_version.clone()))
                    .child(pill("pill-loader", "Loader", capitalize(&p.loader))),
            );
        if self.profile_menu {
            let mut menu = div()
                .absolute()
                .top(px(46.))
                .right(px(20.))
                .w(px(240.))
                .p(px(4.))
                .flex()
                .flex_col()
                .rounded(px(8.))
                .bg(bg_elevated())
                .border_1()
                .border_color(line_strong())
                .shadow_lg();
            for (i, prof) in self.data.profiles.iter().enumerate() {
                let active = i == self.data.active;
                menu = menu.child(
                    div()
                        .id(SharedString::from(format!("profile-{i}")))
                        .debug_selector(move || format!("profile-{i}"))
                        .flex()
                        .justify_between()
                        .px(px(10.))
                        .py(px(7.))
                        .rounded(px(5.))
                        .text_size(px(13.))
                        .cursor_pointer()
                        .when(active, |d| d.bg(accent_soft()))
                        .hover(|s| s.bg(bg_hover()))
                        .child(prof.name.clone())
                        .child(div().text_color(text_mute()).text_size(px(11.)).child(format!("{} \u{b7} {}", prof.mc_version, prof.loader)))
                        .on_click(cx.listener(move |this, _, _, cx| this.select_profile(i, cx))),
                );
            }
            bar = bar.child(deferred(menu).with_priority(1));
        }
        bar
    }

    fn status_bar(&self) -> impl IntoElement {
        let p = self.data.profile();
        let who = self.data.account.as_ref().map_or("Not signed in".to_string(), |a| a.name.clone());
        div()
            .h(px(28.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .px(px(16.))
            .border_t_1()
            .border_color(line_subtle())
            .text_size(px(11.))
            .text_color(text_mute())
            .child(div().size(px(6.)).rounded_full().bg(accent()))
            .child(div().flex_1().text_color(text_dim()).child(self.status.clone()))
            .child(format!(
                "{who} \u{b7} {} \u{b7} {} \u{b7} MC {} \u{b7} {} \u{b7} {} GB",
                p.name,
                format_playtime(self.data.total_ms),
                p.mc_version,
                p.loader,
                xclient_core::js::number_to_string(p.memory_gb)
            ))
    }

    fn page_view(&mut self, cx: &mut Context<Self>) -> AnyElement {
        match self.page {
            Page::Play => play::render(self, cx).into_any_element(),
            Page::Logs => crate::logs::render(self, cx).into_any_element(),
            Page::Library => crate::mods::render(self, cx).into_any_element(),
            Page::Shaders => crate::shaders::render(self, cx).into_any_element(),
            Page::Browse => crate::browse::render(self, cx).into_any_element(),
            Page::Screenshots => crate::screenshots::render(self, cx).into_any_element(),
            Page::About => crate::about::render().into_any_element(),
            Page::Settings => crate::settings::render(self, cx).into_any_element(),
            Page::Skins => crate::skins::render(self, cx).into_any_element(),
            Page::Totems => crate::totems::render(self, cx).into_any_element(),
            Page::Packs => crate::packs::render(self, crate::packs::Kind::ModPack, cx).into_any_element(),
            Page::Resources => crate::packs::render(self, crate::packs::Kind::ResourcePack, cx).into_any_element(),
        }
    }
}

pub fn nav_label(label: &'static str) -> impl IntoElement {
    div().px(px(10.)).pb(px(4.)).text_size(px(11.)).text_color(text_mute()).child(label)
}

pub fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = self.page_view(cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(bg_base())
            .text_color(text())
            .font_family("Segoe UI")
            .child(self.title_bar(window))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .min_h_0()
                    .child(self.sidebar(cx))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(self.top_bar(cx))
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_h_0()
                                    .child(div().id("content").size_full().p(px(16.)).overflow_y_scroll().child(page))
                                    .when(self.launching, |d| d.child(crate::logs::launch_overlay(self, cx)))
                                    .children(if self.page == Page::Screenshots { crate::screenshots::lightbox(self, cx) } else { None })
                                    .children(crate::moddetail::modal(self, cx))
                                    .children(crate::paint::modal(self, cx))
                                    .children(crate::incompat::modal(self, cx)),
                            )
                            .child(self.status_bar()),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext};

    /// Click the Profile pill, pick another profile (saved like the React app), open My Mods.
    #[gpui::test]
    fn profile_switch_and_navigation(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("xclient-app-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".xclient")).unwrap();
        let state = serde_json::json!({
            "library": [{ "id": "m1", "kind": "mod", "title": "Zoomify", "source": "local" }, { "id": "r1", "kind": "resourcepack" }],
            "profiles": [
                { "id": "a", "name": "Alpha", "mcVersion": "1.21.4", "loader": "fabric", "memoryMaxGb": 6, "ownedIds": ["m1", "r1"], "enabledIds": ["m1", "r1"] },
                { "id": "b", "name": "Beta", "mcVersion": "26.3", "loader": "quilt", "memoryMaxGb": 4, "enabledIds": [] }
            ],
            "activeProfileId": "b",
        });
        std::fs::write(dir.join(".xclient").join("launcher-state.json"), state.to_string()).unwrap();
        // SAFETY: the only test that reads the variable, set before the window exists.
        unsafe { std::env::set_var("XCLIENT_APPDATA", &dir) };

        let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(false, window, cx));
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!(s.data.profile().name, "Beta"));

        let pill = cx.debug_bounds("pill-profile").expect("profile pill drawn");
        cx.simulate_click(pill.center(), Modifiers::none());
        cx.run_until_parked();
        let first = cx.debug_bounds("profile-0").expect("profile menu open");
        cx.simulate_click(first.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert_eq!(s.data.profile().name, "Alpha");
            assert_eq!(s.data.enabled_count("mod"), 1);
            assert_eq!(s.status.as_ref(), "Switched to profile · Alpha");
        });
        shell.read_with(cx, |s, _| assert!(!s.profile_menu, "menu closed after picking"));
        let saved = xclient_core::launcher_store::load_launcher_state(&dir).unwrap();
        assert_eq!(saved["activeProfileId"], "a");
        assert_eq!(saved["library"].as_array().unwrap().len(), 2);
        shell.read_with(cx, |s, _| assert_eq!(s.data.enabled_count("resourcepack"), 1));

        let nav = cx.debug_bounds("nav-Library").expect("nav drawn");
        cx.simulate_click(nav.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!(s.page, Page::Library));

        // My Mods: Alpha owns Zoomify. Disable it, then remove it (no other profile owns it).
        let b = cx.debug_bounds("toggle-0").expect("mod row drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!(s.status.as_ref(), "Disabled Zoomify on Alpha"));
        let saved = xclient_core::launcher_store::load_launcher_state(&dir).unwrap();
        assert_eq!(saved["profiles"][0]["enabledIds"], serde_json::json!(["r1"]));
        let b = cx.debug_bounds("remove-0").expect("remove drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        let saved = xclient_core::launcher_store::load_launcher_state(&dir).unwrap();
        assert_eq!(saved["library"].as_array().unwrap().len(), 1, "gone from the library");
        assert_eq!(saved["profiles"][0]["ownedIds"], serde_json::json!(["r1"]));
        shell.update(cx, |s, _| {
            let id = s.data.profile().id.clone();
            assert!(s.mods.items(&id).iter().all(|i| i.kind != "mod"), "no mods left");
        });

        // Resource Packs: an imported .zip joins the library and is copied into the game folder.
        let zip = dir.join("Faithful.zip");
        std::fs::write(&zip, b"PK").unwrap();
        shell.update(cx, |s, cx| {
            s.navigate(Page::Resources, cx);
            s.add_files("resourcepack", vec![zip.clone(), dir.join("notes.txt")], cx);
        });
        cx.run_until_parked();
        let saved = xclient_core::launcher_store::load_launcher_state(&dir).unwrap();
        let lib = saved["library"].as_array().unwrap();
        assert!(lib.iter().any(|i| i["fileName"] == "Faithful.zip" && i["kind"] == "resourcepack" && i["source"] == "local"));
        assert!(saved["profiles"][0]["enabledIds"].as_array().unwrap().iter().any(|v| v.as_str().unwrap().starts_with("local-resourcepack-Faithful.zip")));
        assert!(dir.join(".xclient").join("resourcepacks").join("Faithful.zip").exists(), "copied into the game");
        shell.read_with(cx, |s, _| assert!(s.status.contains("Faithful.zip"), "{}", s.status));
        shell.update(cx, |s, cx| {
            s.add_files("modpack", vec![dir.join("notes.txt")], cx);
        });
        shell.read_with(cx, |s, _| assert_eq!(s.status.as_ref(), "Pick .mrpack or .zip files to import"));
        shell.update(cx, |s, cx| s.navigate(Page::Packs, cx));
        cx.run_until_parked();

        // Shaders: add a pack, make it active, turn shaders off.
        let pack = dir.join("Complementary_v5.zip");
        std::fs::write(&pack, b"PK").unwrap();
        shell.update(cx, |s, cx| {
            s.navigate(Page::Shaders, cx);
            s.add_shader_files(vec![pack.clone()], cx);
        });
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert_eq!(s.status.as_ref(), "Added 1 shader pack");
            assert_eq!(s.shaders.packs.len(), 1);
            assert_eq!(s.shaders.packs[0].name, "Complementary_v5.zip");
            assert!(s.shaders.active.is_none());
        });
        shell.update(cx, |s, cx| s.select_shader(Some("Complementary_v5.zip".into()), cx));
        shell.read_with(cx, |s, _| {
            assert_eq!(s.shaders.active.as_deref(), Some("Complementary_v5.zip"));
            assert_eq!(s.status.as_ref(), "Complementary_v5.zip will load next time you launch");
        });
        shell.update(cx, |s, cx| s.select_shader(None, cx));
        shell.read_with(cx, |s, _| {
            assert!(s.shaders.active.is_none());
            assert_eq!(s.status.as_ref(), "Shaders off");
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("shader-off").is_some(), "Shaders page drawn");

        // Browse Mods: a curated (non-Modrinth) entry joins the profile without a download.
        shell.update(cx, |s, cx| {
            s.navigate(Page::Browse, cx);
            s.install_catalog_mod(
                crate::browse::CatalogMod { id: "cf-jei".into(), slug: "jei".into(), title: "Just Enough Items (JEI)".into(), source: "curseforge".into(), kind: "mod".into(), ..Default::default() },
                cx,
            );
        });
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!(s.status.as_ref(), "Added Just Enough Items (JEI)"));
        let saved = xclient_core::launcher_store::load_launcher_state(&dir).unwrap();
        assert!(saved["library"].as_array().unwrap().iter().any(|i| i["id"] == "cf-jei" && i["loader"] == "fabric"));
        assert!(saved["profiles"][0]["ownedIds"].as_array().unwrap().iter().any(|v| v == "cf-jei"));
        assert!(cx.debug_bounds("source-modrinth").is_some(), "Browse drawn");
        // The top bar search box shows on this page and filters My Mods.
        shell.update(cx, |s, cx| {
            s.search.update(cx, |i, cx| i.set_text("jei", cx));
            s.navigate(Page::Library, cx);
        });
        cx.run_until_parked();
        shell.update(cx, |s, cx| {
            s.search.update(cx, |i, cx| i.set_text("", cx));
        });

        // Screenshots: shots from the folder show this month; the lightbox opens and steps.
        let shots_dir = dir.join(".xclient").join("screenshots");
        std::fs::create_dir_all(&shots_dir).unwrap();
        std::fs::write(shots_dir.join("a.png"), b"x").unwrap();
        std::fs::write(shots_dir.join("b.png"), b"xy").unwrap();
        shell.update(cx, |s, cx| s.navigate(Page::Screenshots, cx));
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!(s.shots.shots.len(), 2));
        assert!(cx.debug_bounds("shot-0").is_some(), "thumbnails drawn");
        shell.update(cx, |s, cx| {
            s.shots.viewing = Some(0);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("shot-newer").is_some(), "lightbox drawn");
        shell.update(cx, |s, cx| s.step_shot(1, cx));
        shell.read_with(cx, |s, _| assert_eq!(s.shots.viewing, Some(1)));
        shell.update(cx, |s, cx| s.step_shot(5, cx));
        shell.read_with(cx, |s, _| assert_eq!(s.shots.viewing, Some(1), "stops at the last shot"));
        shell.update(cx, |s, cx| {
            s.shots.viewing = None;
            cx.notify();
        });

        shell.update(cx, |s, cx| s.navigate(Page::About, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("about-head").is_some(), "About drawn");

        // Settings: memory, launch arguments, rename, and the profile buttons. The page is tall,
        // so give the window room for hit testing.
        cx.simulate_resize(gpui::size(px(1280.), px(6000.)));
        shell.update(cx, |s, cx| s.navigate(Page::Settings, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("settings-page").is_some(), "Settings drawn");
        shell.read_with(cx, |s, cx| {
            assert_eq!(s.settings.synced, "a");
            assert_eq!(s.settings.rename.read(cx).text(), "Alpha");
        });
        let b = cx.debug_bounds("settings-memory-8").expect("memory chip drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert_eq!(s.status.as_ref(), "Memory set to 8 GB");
            assert_eq!(s.data.profile().memory_gb, 8.0);
        });
        // Microsoft accounts: no one signed in shows Sign in; two saved accounts switch and remove.
        assert!(cx.debug_bounds("settings-sign-in").is_some(), "Sign in shown with no account");
        let store = serde_json::json!({ "version": 2, "activeId": "aaaa", "accounts": {
            "aaaa": { "profile": { "uuid": "aaaa", "name": "Steve" } },
            "bbbb": { "profile": { "uuid": "bbbb", "name": "Alex" } } } });
        let file = xclient_core::auth::account_path(&dir.to_string_lossy());
        std::fs::create_dir_all(std::path::Path::new(&file).parent().unwrap()).unwrap();
        std::fs::write(&file, store.to_string()).unwrap();
        shell.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        assert!(cx.debug_bounds("account-switch-0").is_none() && cx.debug_bounds("account-switch-1").is_some(), "only the other account can be switched to");
        let b = cx.debug_bounds("account-switch-1").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert_eq!(s.status.as_ref(), "Switched to Alex");
            assert_eq!(s.data.account.as_ref().unwrap().name, "Alex");
        });
        let b = cx.debug_bounds("account-remove-0").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!(s.status.as_ref(), "Removed Steve · now using Alex"));
        let b = cx.debug_bounds("account-remove-0").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert!(s.data.account.is_none()));
        std::fs::remove_file(&file).ok();

        // FPS Boost: the master switch, performance mods and a plain switch.
        shell.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let perf = |k: &str| xclient_core::performance::load_settings(&dir.to_string_lossy())[k] == true;
        assert!(perf("enabled") && perf("minimizeLauncher"));
        for (id, status) in [
            ("fps-enabled", "FPS Boost off. Using vanilla launch settings"),
            ("fps-enabled", "FPS Boost on. Settings apply the next time you Play"),
            ("fps-perf-mods", "Performance mods off"),
            ("fps-perf-mods", "Performance mods on. The Sodium pack installs the next time you Play"),
            ("fps-minimize", "FPS Boost settings saved"),
        ] {
            let b = cx.debug_bounds(id).expect(id);
            cx.simulate_click(b.center(), Modifiers::none());
            cx.run_until_parked();
            shell.read_with(cx, |s, _| assert_eq!(s.status.as_ref(), status));
        }
        assert!(!perf("minimizeLauncher") && perf("enabled") && perf("installPerfMods"));
        let b = cx.debug_bounds("fps-minimize").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();

        // Java runtimes: the profile's version needs a runtime; Download asks first, Cancel backs out.
        shell.read_with(cx, |s, _| assert!(s.settings.java.is_some(), "requirement looked up"));
        let b = cx.debug_bounds("java-get-17").expect("other versions listed");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!(s.settings.java_confirm, Some((17, "Java 17".to_string()))));
        let b = cx.debug_bounds("java-confirm-no").expect("confirm drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert!(s.settings.java_confirm.is_none() && !s.settings.java_busy, "cancel starts nothing");
        });

        // Privacy starts on (the default); Off then On again. The clock is the shared appearance file.
        let privacy = |dir: &std::path::Path| xclient_core::privacy::is_local_only(Some(dir));
        assert!(privacy(&dir));
        let b = cx.debug_bounds("settings-local-only").expect("privacy toggle drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(!privacy(&dir), "local only turned off");
        shell.read_with(cx, |s, _| assert!(s.status.starts_with("Local only is off")));
        let b = cx.debug_bounds("settings-local-only").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(privacy(&dir), "local only back on");
        assert!(dir.join(".xclient").join("config").join("cape-provider").join("config.json").exists(), "cape provider rewritten");
        let b = cx.debug_bounds("settings-military").expect("clock toggle drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert_eq!(xclient_core::appearance::load_appearance(&dir)["militaryTime"], true);
        shell.read_with(cx, |s, _| assert!(s.logs.military));
        let b = cx.debug_bounds("settings-military").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert_eq!(xclient_core::appearance::load_appearance(&dir)["militaryTime"], false);
        // Discord activity: saved in discord.json (no Discord under test); Local only blocks it.
        let b = cx.debug_bounds("settings-discord").expect("discord toggle drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        let dc = |dir: &std::path::Path| std::fs::read_to_string(dir.join(".xclient").join("discord.json")).unwrap_or_default();
        assert!(!dc(&dir).contains("true"), "Local only blocks Discord: {}", dc(&dir));
        let b = cx.debug_bounds("settings-local-only").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        let b = cx.debug_bounds("settings-discord").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(dc(&dir).contains("true"), "discord on: {}", dc(&dir));
        let b = cx.debug_bounds("settings-discord").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(dc(&dir).contains("false"), "discord off");
        // Crosshair: style, size stepper and the enable switch write mod-menu.json.
        let xh = |dir: &std::path::Path| -> serde_json::Value { serde_json::from_str(&std::fs::read_to_string(dir.join(".xclient").join("mod-menu.json")).unwrap()).unwrap() };
        let b = cx.debug_bounds("xh-style-circle").expect("crosshair style chip drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert_eq!(xh(&dir)["crosshairPrefs"]["style"], "circle");
        assert_eq!(xh(&dir)["crosshair"], true, "a tweak turns it on");
        let b = cx.debug_bounds("xh-size-inc").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert_eq!(xh(&dir)["crosshairPrefs"]["size"].as_f64(), Some(17.0));
        let b = cx.debug_bounds("accent-3b82f6").expect("accent chip drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert_eq!(xclient_core::appearance::load_appearance(&dir)["accentColor"], "#3b82f6");
        assert_eq!(crate::theme::accent(), gpui::rgb(0x3b82f6));
        crate::theme::set_accent_hex("#a855f7");
        // Start with Windows and shortcuts (fake store under test).
        for (id, check) in [("settings-startup", 0), ("settings-desktop-shortcut", 1), ("settings-startmenu-shortcut", 2)] {
            let get = |s: &Shell| { let st = s.settings.sys.expect("checked"); [st.startup, st.desktop, st.start_menu][check] };
            assert!(!shell.read_with(cx, |s, _| get(s)), "{id} starts off");
            let b = cx.debug_bounds(id).unwrap_or_else(|| panic!("{id} drawn"));
            cx.simulate_click(b.center(), Modifiers::none());
            cx.run_until_parked();
            assert!(shell.read_with(cx, |s, _| get(s)), "{id} on");
            let b = cx.debug_bounds(id).unwrap();
            cx.simulate_click(b.center(), Modifiers::none());
            cx.run_until_parked();
            assert!(!shell.read_with(cx, |s, _| get(s)), "{id} off again");
        }
        let b = cx.debug_bounds("xh-enable").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert_eq!(xh(&dir)["crosshair"], false);
        shell.update(cx, |s, cx| s.settings.fields[0].update(cx, |i, cx| i.set_text("-XX:+UseZGC", cx)));
        cx.run_until_parked();
        let saved = xclient_core::launcher_store::load_launcher_state(&dir).unwrap();
        assert_eq!(saved["profiles"][0]["javaArgs"], "-XX:+UseZGC");
        assert_eq!(saved["profiles"][0]["memoryMaxGb"].as_f64(), Some(8.0));
        shell.update(cx, |s, cx| s.settings.rename.update(cx, |i, cx| i.set_text("  Gamma ", cx)));
        let b = cx.debug_bounds("settings-rename").expect("rename drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert_eq!(s.status.as_ref(), "Renamed profile to Gamma");
            assert_eq!(s.data.profile().name, "Gamma");
        });
        let b = cx.debug_bounds("settings-new-profile").expect("new profile drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, cx| {
            assert_eq!(s.data.profiles.len(), 3);
            assert_eq!(s.data.profile().name, "Profile 3");
            assert_eq!(s.settings.fields[0].read(cx).text(), "", "launch boxes follow the new profile");
            assert_eq!(s.settings.rename.read(cx).text(), "Profile 3");
        });
        let b = cx.debug_bounds("settings-duplicate").expect("duplicate drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!(s.data.profile().name, "Profile 3 Copy"));
        let b = cx.debug_bounds("settings-delete").expect("delete drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert_eq!(s.data.profiles.len(), 3);
            assert_eq!(s.data.profile().name, "Gamma", "the first profile is active again");
        });
        let saved = xclient_core::launcher_store::load_launcher_state(&dir).unwrap();
        assert_eq!(saved["activeProfileId"], "a");
        shell.read_with(cx, |s, cx| assert_eq!(s.settings.fields[0].read(cx).text(), "-XX:+UseZGC"));

        // Share code: the code shows and copies (publishing itself needs the network); importing
        // an old XCP1 code makes a new profile with a unique name.
        shell.update(cx, |s, cx| s.finish_export(Ok("XSH2P".into()), true, "Gamma", cx));
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!(s.status.as_ref(), "Copied XSH2P for Gamma"));
        assert_eq!(cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default(), "XSH2P");
        assert!(cx.debug_bounds("settings-code").is_some(), "code shown");
        let b = cx.debug_bounds("settings-show-code").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert!(s.settings.share_code.is_none()));
        let pack = crate::share::build_pack(&crate::mods::load_state(), 1.0).unwrap();
        let long = format!("XCP1:{}", base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, pack.to_string()));
        shell.update(cx, |s, cx| s.settings.import.update(cx, |i, cx| i.set_text(&long, cx)));
        let b = cx.debug_bounds("settings-import").expect("import drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, cx| {
            assert_eq!(s.data.profiles.len(), 4);
            assert_eq!(s.data.profile().name, "Gamma (2)");
            assert!(s.status.starts_with("Imported \u{201c}Gamma (2)\u{201d}"), "{}", s.status);
            assert_eq!(s.settings.import.read(cx).text(), "");
        });

        // Skins: add a skin PNG, see it with a preview, star it, remove it (asks twice).
        let skin_png = dir.join("steve.png");
        image::RgbaImage::from_pixel(64, 64, image::Rgba([200, 150, 100, 255])).save(&skin_png).unwrap();
        shell.update(cx, |s, cx| s.navigate(Page::Skins, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("skins-page").is_some(), "Skins drawn");
        shell.update(cx, |s, cx| s.add_cosmetic_files("skin", vec![skin_png.clone()], cx));
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert_eq!(s.skins.skins.len(), 1);
            assert_eq!(s.skins.previews.len(), s.skins.skins.len() + s.skins.capes.len(), "every card has a preview");
        });
        assert!(cx.debug_bounds("skin-card-0").is_some());
        // 3D view: the viewer shows the skin, turning makes a new image, Reset goes back.
        let first = shell.read_with(cx, |s, _| s.skins.v3.img.clone()).expect("viewer started with the first skin");
        assert!(first.exists());
        let b = cx.debug_bounds("skin-view-0").expect("3D view button");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        let b = cx.debug_bounds("v3-right").expect("turn button");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        let turned = shell.read_with(cx, |s, _| (s.skins.v3.img.clone().unwrap(), s.skins.v3.yaw));
        assert_eq!(turned.1, 10, "340 + 30 wraps to 10");
        assert_ne!(turned.0, first, "a new view is a new image");
        assert!(turned.0.exists());
        let b = cx.debug_bounds("v3-reset").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!((s.skins.v3.yaw, s.skins.v3.img.clone().unwrap()), (340, first.clone())));
        let b = cx.debug_bounds("skin-star-0").expect("star drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert!(s.skins.skins[0].favorite));
        let b = cx.debug_bounds("skin-remove-0").expect("remove drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!(s.skins.skins.len(), 1, "first click only asks"));
        let b = cx.debug_bounds("skin-remove-0").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert!(s.skins.skins.is_empty(), "second click removes"));

        // Play with no Java: the Play page asks, Cancel drops it, Download would start Play again after.
        shell.update(cx, |s, cx| {
            s.launching = true;
            s.launch_done(&serde_json::json!({ "needsJavaDownload": true, "javaMajor": 25, "javaLabel": "Java 25", "message": "Java 25 is needed" }), cx);
        });
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert_eq!(s.page, Page::Play);
            assert!(s.settings.play_after_java);
            assert_eq!(s.settings.java_confirm.as_ref().map(|c| c.0), Some(25));
        });
        assert!(cx.debug_bounds("java-confirm-yes").is_some(), "Play page asks before downloading");
        let b = cx.debug_bounds("java-confirm-no").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert!(s.settings.java_confirm.is_none() && !s.settings.play_after_java));
        // Incompatible mods window: opens from a launch result, Copy fills the clipboard, Close hides it.
        shell.update(cx, |s, cx| s.set_incompatible(Some(&serde_json::json!({ "title": "Incompatible mods", "mods": [{ "title": "Nothing Matching", "slug": "nothing-matching" }], "issues": [{ "title": "Foo", "version": "1.0", "reason": "needs Bar" }] })), cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("incompat-close").is_some(), "window drawn");
        let b = cx.debug_bounds("incompat-copy").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default().contains("Foo 1.0: needs Bar"));
        let b = cx.debug_bounds("incompat-disable").expect("disable offered when mods are named");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert!(s.incompatible.is_none(), "window closed");
            assert_eq!(s.status.as_ref(), "No matching mods in your library");
        });
        // Missing dependencies: the same window offers to install them.
        shell.update(cx, |s, cx| s.set_incompatible(Some(&serde_json::json!({ "title": "Missing dependencies", "mods": [], "fixes": [{ "kind": "install", "modId": "fabric-api", "label": "Fabric API" }] })), cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("incompat-install").is_some(), "Install missing mods offered");
        shell.update(cx, |s, cx| s.set_incompatible(None, cx));
        // Mod detail window opens and closes.
        let cm = crate::browse::CatalogMod { id: "curated-x".into(), slug: "x".into(), title: "Some Mod".into(), description: "Does things".into(), source: "curated".into(), kind: "mod".into(), categories: vec![], downloads: 1500.0, versions: vec!["1.21".into()], loaders: vec!["fabric".into()], client_side: "required".into() };
        shell.update(cx, |s, cx| s.open_detail(cm, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("detail-install").is_some(), "detail window drawn");
        let b = cx.debug_bounds("detail-close").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert!(s.detail.is_none()));
        shell.update(cx, |s, cx| s.navigate(Page::Skins, cx));
        cx.run_until_parked();
        // Browse SkinDex: a search shows results (paged, no duplicates) with Save buttons.
        let b = cx.debug_bounds("dex-search").expect("search drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert!(s.skins.dex_busy, "search started"));
        let item = |n: u32| serde_json::json!({ "id": format!("skindex-{n}"), "title": format!("Skin {n}"), "iconUrl": "https://example.invalid/p.png", "textureUrl": "https://example.invalid/t.png", "kind": "skin" });
        shell.update(cx, |s, cx| s.finish_dex(Ok(serde_json::json!({ "items": [item(1), item(2)], "hasMore": true })), 1, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("dex-save-1").is_some(), "second result drawn");
        assert!(cx.debug_bounds("dex-more").is_some(), "more offered");
        shell.update(cx, |s, cx| s.finish_dex(Ok(serde_json::json!({ "items": [item(2), item(3)], "hasMore": false })), 2, cx));
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert_eq!(s.skins.dex_items.len(), 3, "page 2 adds only new ones");
            assert!(!s.skins.dex_more);
        });
        shell.update(cx, |s, cx| s.finish_dex(Err("blocked".into()), 1, cx));
        shell.read_with(cx, |s, _| assert_eq!(s.skins.dex_note, "blocked"));

        // Totem/discs: the X Client totem turns the pack on, reset undoes it; discs list and reset.
        shell.update(cx, |s, cx| s.navigate(Page::Totems, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("totems-page").is_some(), "Totems drawn");
        let b = cx.debug_bounds("totem-x").expect("X totem button");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert!(s.status.starts_with("X Client totem on"), "{}", s.status);
            assert_eq!(s.totems.totem.as_ref().unwrap()["xTotem"], true);
        });
        let b = cx.debug_bounds("totem-reset").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert!(s.status.starts_with("Totem skin reset to vanilla"), "{}", s.status);
            assert_eq!(s.totems.totem.as_ref().unwrap()["xTotem"], false);
        });
        shell.read_with(cx, |s, _| assert_eq!(s.totems.discs.as_ref().unwrap()["discs"].as_array().unwrap().len(), 22));
        assert!(cx.debug_bounds("disc-row-3").is_some(), "disc rows drawn");
        let b = cx.debug_bounds("disc-row-3").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        let b = cx.debug_bounds("disc-vol-inc-3").expect("volume buttons on the selected disc");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!(s.totems.discs.as_ref().unwrap()["discs"][3]["volume"].as_f64(), Some(110.0)));
        let b = cx.debug_bounds("discs-reset-all").expect("reset all");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert!(s.status.starts_with("All discs restored to vanilla"), "{}", s.status));

        // Logs: lines arrive, the filters narrow them and are remembered, Copy fills the clipboard.
        let nav = cx.debug_bounds("nav-Logs").expect("nav drawn");
        cx.simulate_click(nav.center(), Modifiers::none());
        shell.update(cx, |s, cx| {
            for (text, level) in [
                ("[X Client] Launching", "info"),
                ("java.lang.IllegalStateException: boom", "info"),
                ("\tat net.minecraft.Foo.bar(Foo.java:1)", "info"),
                ("[CHAT] Steve was slain by Zombie", "info"),
                ("Loading 25 mods", "info"),
            ] {
                // The core keeps the log (Copy reads it, as Electron's main process does); the
                // view gets the same entries through the broadcast, fed by hand here.
                xclient_core::game_log::log(text, level);
                s.logs.push(&serde_json::json!({ "time": "2026-11-30T03:48:07.245Z", "level": level, "text": text }));
            }
            s.logs.crashed = true;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("dismiss-crash").is_some(), "crash banner shown");
        let b = cx.debug_bounds("filter-errors").expect("errors filter drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert_eq!(s.logs.filter, crate::logs::Filter::Errors);
            assert_eq!(s.logs.filtered().len(), 2);
        });
        let b = cx.debug_bounds("filter-kills").expect("kills filter drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert_eq!(s.logs.filter, crate::logs::Filter::Kills, "kill logs turns errors only off");
            assert_eq!(s.logs.filtered(), vec![3]);
        });
        assert!(crate::ui_prefs::get_bool(crate::ui_prefs::KILL_LOGS));
        assert!(!crate::ui_prefs::get_bool(crate::ui_prefs::ERRORS_ONLY));
        let b = cx.debug_bounds("copy-logs").expect("copy drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        let clip = cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default();
        assert_eq!(clip, "[CHAT] Steve was slain by Zombie");
        let b = cx.debug_bounds("dismiss-crash").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        let b = cx.debug_bounds("clear-logs").expect("clear drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert_eq!(s.logs.len(), 0);
            assert!(!s.logs.crashed);
        });
        let _ = std::fs::remove_dir_all(&dir);
    }
}
