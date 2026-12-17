//! The window around every page, as in src/App.tsx: custom title bar, sidebar (Launch /
//! Catalog / Client, account), top bar (profile, Minecraft version, loader), the page, the
//! status bar.

use crate::data::{self, Snapshot};
use crate::play::{self, ServerList};
use crate::theme::*;
use crate::ui::fade_in;
use gpui::AnimationExt;
use gpui::{
    AnyElement, Context, IntoElement, SharedString, Window, div, prelude::*,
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

pub struct Shell {
    pub page: Page,
    /// Counts tab changes, so each visit gets its own entrance transition.
    pub nav_seq: usize,
    pub data: Snapshot,
    pub servers: ServerList,
    /// The sponsor banner on Home (see sponsor.rs).
    pub sponsor: Option<crate::sponsor::Sponsor>,
    pub status: SharedString,
    /// The open picker or overflow menu (SelectMenu / NavOverflowMenu).
    pub(crate) open_menu: Option<crate::chrome::Menu>,
    pub(crate) mc_search: gpui::Entity<crate::input::TextInput>,
    /// The open tab of the Minecraft menu: releases, snapshots, old versions.
    pub(crate) mc_tab: usize,
    pub(crate) versions_loading: bool,
    pub(crate) version_switch: Option<crate::chrome::VersionSwitch>,
    pub(crate) live: gpui::Entity<crate::chrome::LiveStrip>,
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
    pub play: crate::play::PlayState,
    /// The window's size in device-independent px (for the CSS vw/vh sizes).
    pub viewport: (f32, f32),
    /// The page area's scroll position.
    pub content_scroll: gpui::ScrollHandle,
}

impl Shell {
    pub fn new(smoke: bool, window: &Window, cx: &mut Context<Self>) -> Self {
        let dir = data::app_data();
        let data = Snapshot::load(&dir);
        let inbox: crate::game::Inbox = Default::default();
        if !smoke && !cfg!(test) {
            crate::game::install(&dir.to_string_lossy(), inbox.clone());
            // main.cjs: a Minecraft that X Client started is still running (the launcher was
            // closed and reopened, or another copy started it): watch it again.
            if crate::shots::dir().is_none() {
                let app = dir.to_string_lossy().into_owned();
                xclient_core::http::runtime().spawn(async move { xclient_core::game_session::adopt_running_games(&app).await });
            }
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
            nav_seq: 0,
            data,
            servers: ServerList::Loading,
            status: "Ready".into(),
            open_menu: None,
            mc_search: cx.new(|cx| crate::input::TextInput::new("Search versions…", cx)),
            mc_tab: 0,
            versions_loading: false,
            version_switch: None,
            live: crate::chrome::live_strip(cx),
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
            play: crate::play::PlayState::new(cx),
            sponsor: crate::sponsor::load_cached(),
            viewport: (1280., 800.),
            content_scroll: gpui::ScrollHandle::new(),
        };
        cx.subscribe(&me.mc_search, |_, _, ev: &crate::input::InputEvent, cx| {
            if matches!(ev, crate::input::InputEvent::Changed) {
                cx.notify();
            }
        })
        .detach();
        me.load_servers(cx);
        if !smoke {
            // PlayHub refreshes again after ~3 s, once the missing server icons were pinged
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_millis(3200)).await;
                let _ = this.update(cx, |this, cx| this.refresh_servers(cx));
            })
            .detach();
        }
        me.watch_inbox(window, cx);
        if !smoke {
            me.watch_recording_commands(cx);
            me.scan_game_library();
            me.start_sponsor(cx);
        }
        if !smoke && xclient_core::appearance::load_appearance(&dir)["accentMode"] == "rainbow" {
            me.start_rainbow(cx);
        }
        me
    }

    /// Re-read the list without the loading state (keeps what is shown until the new list is in).
    fn refresh_servers(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let dir = data::app_data().to_string_lossy().into_owned();
            let task = xclient_core::http::runtime().spawn(async move { xclient_core::servers::list_servers(&dir).await });
            if let Ok(Ok(v)) = task.await {
                let _ = this.update(cx, |this, cx| {
                    this.servers = ServerList::Ready(play::servers_of(&v));
                    cx.notify();
                });
            }
        })
        .detach();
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
        if self.page != page {
            self.nav_seq += 1;
            // A new tab starts at its top, not wherever the last one was scrolled to.
            self.content_scroll.set_offset(gpui::Point::default());
        }
        self.page = page;
        self.open_menu = None;
        cx.notify();
    }

    /// Make another profile the active one and save it, as the React app does.
    pub(crate) fn select_profile(&mut self, i: usize, cx: &mut Context<Self>) {
        self.open_menu = None;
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

pub fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vp = window.viewport_size();
        self.viewport = (vp.width / gpui::px(1.0), vp.height / gpui::px(1.0));
        // Free the Skins stage's replaced frames from the GPU atlas.
        for f in std::mem::take(&mut self.skins.old_frames) {
            cx.drop_image(f, Some(window));
        }
        // The home character walking in or being spun: move it every screen refresh, not only
        // when a new pose frame lands.
        if self.page == Page::Play && self.play.moving() {
            window.request_animation_frame();
        }
        let page = self.page_view(cx);
        let title_bar = self.title_bar(window, cx).into_any_element();
        let sidebar = self.sidebar(cx).into_any_element();
        let top_bar = self.top_bar(cx).into_any_element();
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(bg_void())
            .text_color(text())
            .font_family(crate::ui::BODY)
            .text_size(crate::ui::rem(1.0))
            .line_height(gpui::relative(1.33))
            // Files dragged in from Explorer, dropped anywhere on the window.
            .on_drop(cx.listener(|this, paths: &gpui::ExternalPaths, _, cx| this.drop_files(paths.paths().to_vec(), cx)))
            .child(title_bar)
            .child(
                div()
                    .flex_1()
                    .flex()
                    .min_h_0()
                    .bg(bg_base())
                    .child(sidebar)
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(top_bar)
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_h_0()
                                    .child(div().id("content").track_scroll(&self.content_scroll).size_full().pt(px(18.)).px(px(20.)).pb(px(20.)).overflow_y_scroll().flex().flex_col().child(page))
                                    // Each tab settles in softly: a veil of the background colour fades off
                                    // the new page. (A veil, not a wrapper, so no page changes its layout.)
                                    .child(
                                        div().absolute().inset_0().bg(bg_base()).with_animation(
                                            ("page-enter", self.nav_seq),
                                            gpui::Animation::new(crate::ui::SETTLE).with_easing(crate::ui::calm),
                                            |d, t| if t >= 1.0 { d.invisible() } else { d.opacity(1.0 - t) },
                                        ),
                                    )
                                    .when(self.launching, |d| d.child(fade_in("launch-fade", crate::logs::launch_overlay(self, cx))))
                                    .children(if self.page == Page::Screenshots { crate::screenshots::lightbox(self, cx).map(|o| fade_in("lightbox-fade", o)) } else { None })
                                    .children(crate::moddetail::modal(self, cx).map(|o| fade_in("detail-fade", o)))
                                    .children(crate::paint::modal(self, cx).map(|o| fade_in("paint-fade", o)))
                                    .children(crate::incompat::modal(self, cx).map(|o| fade_in("incompat-fade", o))),
                            )
                            .child(self.status_bar()),
                    ),
            )
            .children(self.version_switch_modal(cx).map(|o| fade_in("version-fade", o)))
            .children(self.menu_backdrop(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext};

    /// Scroll the page so the element `id` sits inside the test window before it is clicked.
    fn reveal(shell: &gpui::Entity<Shell>, cx: &mut gpui::VisualTestContext, id: &'static str) {
        for _ in 0..6 {
            let Some(b) = cx.debug_bounds(id) else { return };
            let h = cx.update(|window, _| window.viewport_size().height);
            let top = b.top();
            if top > gpui::px(120.) && b.bottom() < h - gpui::px(40.) {
                return;
            }
            shell.update(cx, |s, cx| {
                let o = s.content_scroll.offset();
                s.content_scroll.set_offset(gpui::point(o.x, (o.y - (top - gpui::px(200.))).min(gpui::px(0.))));
                cx.notify();
            });
            cx.run_until_parked();
        }
    }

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
        let _one_at_a_time = crate::data::TEST_APPDATA.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: tests that set the variable hold TEST_APPDATA; it is set before the window exists.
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
        shell.read_with(cx, |s, _| assert!(s.open_menu.is_none(), "menu closed after picking"));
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
        cx.simulate_resize(gpui::size(px(1280.), px(24000.)));
        shell.update(cx, |s, cx| s.navigate(Page::Settings, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("settings-page").is_some(), "Settings drawn");
        shell.read_with(cx, |s, cx| {
            assert_eq!(s.settings.synced, "a");
            assert_eq!(s.settings.rename.read(cx).text(), "Alpha");
        });
        assert!(cx.debug_bounds("settings-memory").is_some(), "RAM select drawn");
        // the select sits below the fold of the test window: open it as its click does
        shell.update(cx, |s, cx| {
            s.open_menu = Some(crate::chrome::Menu::Memory);
            cx.notify();
        });
        cx.run_until_parked();
        reveal(&shell, cx, "settings-memory-8");
        let b = cx.debug_bounds("settings-memory-8").expect("memory option drawn");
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
        reveal(&shell, cx, "account-switch-1");
        let b = cx.debug_bounds("account-switch-1").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert_eq!(s.status.as_ref(), "Switched to Alex");
            assert_eq!(s.data.account.as_ref().unwrap().name, "Alex");
        });
        reveal(&shell, cx, "account-remove-0");
        let b = cx.debug_bounds("account-remove-0").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!(s.status.as_ref(), "Removed Steve · now using Alex"));
        reveal(&shell, cx, "account-remove-0");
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
        reveal(&shell, cx, "fps-minimize");
        let b = cx.debug_bounds("fps-minimize").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();

        // Java runtimes: the profile's version needs a runtime; Download asks first, Cancel backs out.
        shell.read_with(cx, |s, _| assert!(s.settings.java.is_some(), "requirement looked up"));
        reveal(&shell, cx, "java-get-17");
        let b = cx.debug_bounds("java-get-17").expect("other versions listed");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!(s.settings.java_confirm, Some((17, "Java 17".to_string()))));
        reveal(&shell, cx, "java-confirm-no");
        let b = cx.debug_bounds("java-confirm-no").expect("confirm drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert!(s.settings.java_confirm.is_none() && !s.settings.java_busy, "cancel starts nothing");
        });

        // Privacy starts on (the default); Off then On again. The clock is the shared appearance file.
        let privacy = |dir: &std::path::Path| xclient_core::privacy::is_local_only(Some(dir));
        assert!(privacy(&dir));
        reveal(&shell, cx, "settings-local-only");
        let b = cx.debug_bounds("settings-local-only").expect("privacy toggle drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(!privacy(&dir), "local only turned off");
        shell.read_with(cx, |s, _| assert!(s.status.starts_with("Local only is off")));
        reveal(&shell, cx, "settings-local-only");
        let b = cx.debug_bounds("settings-local-only").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(privacy(&dir), "local only back on");
        assert!(dir.join(".xclient").join("config").join("cape-provider").join("config.json").exists(), "cape provider rewritten");
        reveal(&shell, cx, "settings-military");
        let b = cx.debug_bounds("settings-military").expect("clock toggle drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert_eq!(xclient_core::appearance::load_appearance(&dir)["militaryTime"], true);
        shell.read_with(cx, |s, _| assert!(s.logs.military));
        reveal(&shell, cx, "settings-military");
        let b = cx.debug_bounds("settings-military").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert_eq!(xclient_core::appearance::load_appearance(&dir)["militaryTime"], false);
        // Discord activity: saved in discord.json (no Discord under test); Local only blocks it.
        reveal(&shell, cx, "settings-discord");
        let b = cx.debug_bounds("settings-discord").expect("discord toggle drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        let dc = |dir: &std::path::Path| std::fs::read_to_string(dir.join(".xclient").join("discord.json")).unwrap_or_default();
        assert!(!dc(&dir).contains("true"), "Local only blocks Discord: {}", dc(&dir));
        reveal(&shell, cx, "settings-local-only");
        let b = cx.debug_bounds("settings-local-only").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        reveal(&shell, cx, "settings-discord");
        let b = cx.debug_bounds("settings-discord").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(dc(&dir).contains("true"), "discord on: {}", dc(&dir));
        reveal(&shell, cx, "settings-discord");
        let b = cx.debug_bounds("settings-discord").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(dc(&dir).contains("false"), "discord off");
        // Crosshair: style, size stepper and the enable switch write mod-menu.json.
        let xh = |dir: &std::path::Path| -> serde_json::Value { serde_json::from_str(&std::fs::read_to_string(dir.join(".xclient").join("mod-menu.json")).unwrap()).unwrap() };
        reveal(&shell, cx, "xh-style-circle");
        let b = cx.debug_bounds("xh-style-circle").expect("crosshair style chip drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert_eq!(xh(&dir)["crosshairPrefs"]["style"], "circle");
        assert_eq!(xh(&dir)["crosshair"], true, "a tweak turns it on");
        reveal(&shell, cx, "xh-size-inc");
        let b = cx.debug_bounds("xh-size-inc").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        assert_eq!(xh(&dir)["crosshairPrefs"]["size"].as_f64(), Some(17.0));
        reveal(&shell, cx, "accent-3b82f6");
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
        reveal(&shell, cx, "xh-enable");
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
        reveal(&shell, cx, "settings-rename");
        let b = cx.debug_bounds("settings-rename").expect("rename drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert_eq!(s.status.as_ref(), "Renamed profile to Gamma");
            assert_eq!(s.data.profile().name, "Gamma");
        });
        reveal(&shell, cx, "settings-new-profile");
        let b = cx.debug_bounds("settings-new-profile").expect("new profile drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, cx| {
            assert_eq!(s.data.profiles.len(), 3);
            assert_eq!(s.data.profile().name, "Profile 3");
            assert_eq!(s.settings.fields[0].read(cx).text(), "", "launch boxes follow the new profile");
            assert_eq!(s.settings.rename.read(cx).text(), "Profile 3");
        });
        reveal(&shell, cx, "settings-duplicate");
        let b = cx.debug_bounds("settings-duplicate").expect("duplicate drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!(s.data.profile().name, "Profile 3 Copy"));
        reveal(&shell, cx, "settings-delete");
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
        reveal(&shell, cx, "settings-show-code");
        let b = cx.debug_bounds("settings-show-code").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert!(s.settings.share_code.is_none()));
        let pack = crate::share::build_pack(&crate::mods::load_state(), 1.0).unwrap();
        let long = format!("XCP1:{}", base64::Engine::encode(&base64::engine::general_purpose::URL_SAFE_NO_PAD, pack.to_string()));
        shell.update(cx, |s, cx| s.settings.import.update(cx, |i, cx| i.set_text(&long, cx)));
        reveal(&shell, cx, "settings-import");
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
        let signed_in = shell.read_with(cx, |s, _| s.data.account.is_some());
        assert_eq!(cx.debug_bounds("skins-sign-in").is_some(), !signed_in, "signed out, Skins asks you to sign in");
        shell.update(cx, |s, cx| {
            s.data.account = Some(crate::data::Account { name: "Steve".into(), uuid: "aaaa".into() });
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("skin-stage").is_some(), "Skins drawn");
        shell.update(cx, |s, cx| s.add_cosmetic_files("skin", vec![skin_png.clone()], cx));
        cx.run_until_parked();
        shell.read_with(cx, |s, _| {
            assert_eq!(s.skins.skins.len(), 1);
            assert_eq!(s.skins.previews.len(), s.skins.skins.len() + s.skins.capes.len(), "every card has a preview");
        });
        assert!(cx.debug_bounds("skin-card-0").is_some());
        // Clicking a card's picture previews it on the stage; Back to my look drops the preview.
        let b = cx.debug_bounds("skin-card-0-art").expect("card art");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert!(s.skins.preview.as_ref().is_some_and(|p| p.title.ends_with("steve")), "previewing the card"));
        assert!(cx.debug_bounds("sk-wear-preview").is_some(), "Wear this skin offered");
        let b = cx.debug_bounds("sk-back").expect("back button");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert!(s.skins.preview.is_none()));
        // Poses and tabs remember the choice.
        let b = cx.debug_bounds("pose-run").expect("pose chips");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!(s.skins.pose, crate::skin3d::Pose::Run));
        let b = cx.debug_bounds("sk-tab-favorites").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!(s.skins.skin_tab, crate::skins::Tab::Favorites));
        let b = cx.debug_bounds("sk-tab-saved").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        reveal(&shell, cx, "skin-star-0");
        let b = cx.debug_bounds("skin-star-0").expect("star drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert!(s.skins.skins[0].favorite));
        reveal(&shell, cx, "skin-remove-0");
        let b = cx.debug_bounds("skin-remove-0").expect("remove drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!(s.skins.skins.len(), 1, "first click only asks"));
        reveal(&shell, cx, "skin-remove-0");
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
        let cm = crate::browse::CatalogMod { id: "curated-x".into(), slug: "x".into(), title: "Some Mod".into(), description: "Does things".into(), source: "curated".into(), kind: "mod".into(), categories: vec![], downloads: 1500.0, versions: vec!["1.21".into()], loaders: vec!["fabric".into()], client_side: "required".into(), icon_url: String::new() };
        shell.update(cx, |s, cx| s.open_detail(cm, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("detail-install").is_some(), "detail window drawn");
        let b = cx.debug_bounds("detail-close").unwrap();
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert!(s.detail.is_none()));
        shell.update(cx, |s, cx| s.navigate(Page::Skins, cx));
        cx.run_until_parked();
        // Browse: the tab starts a search; results are paged with no duplicates, each with a star to save.
        let b = cx.debug_bounds("sk-tab-browse").expect("browse tab");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.update(cx, |s, _| s.skins.dex_busy = false);
        let b = cx.debug_bounds("dex-search").expect("search drawn");
        cx.simulate_click(b.center(), Modifiers::none());
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert!(s.skins.dex_busy, "search started"));
        let item = |n: u32| serde_json::json!({ "id": format!("skindex-{n}"), "title": format!("Skin {n}"), "iconUrl": "https://example.invalid/p.png", "textureUrl": "https://example.invalid/t.png", "kind": "skin" });
        shell.update(cx, |s, cx| s.finish_dex(Ok(serde_json::json!({ "items": [item(1), item(2)], "hasMore": true })), 1, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("dex-star-1").is_some(), "second result drawn with its star");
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
        assert!(cx.debug_bounds("disc-volume").is_some(), "volume slider on the selected disc");
        shell.update(cx, |s, cx| {
            let id = s.totems.selected_disc.clone();
            s.disc_volume(id, 110.0, cx);
        });
        cx.run_until_parked();
        shell.read_with(cx, |s, _| assert_eq!(s.totems.discs.as_ref().unwrap()["discs"][3]["volume"].as_f64(), Some(110.0)));
        assert!(cx.debug_bounds("discs-reset-all").is_some(), "Restore all drawn (off until a disc is replaced)");
        shell.update(cx, |s, cx| s.discs_reset_all(cx));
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
