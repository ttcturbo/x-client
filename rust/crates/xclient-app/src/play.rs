//! The Play page (src/components/PlayHub.tsx + index.css / handmade.css): the hero with the big
//! flat X, the walking player, Play / Browse mods and playtime; the server list with Add IP; the
//! session summary.

use crate::data::format_playtime;
use crate::input::{InputEvent, TextInput};
use crate::shell::{Page, Shell};
use crate::home_theme::*;
use crate::ui::{BODY, DISPLAY, rem};
use base64::Engine;
use gpui::{AnyElement, Context, Entity, FontWeight, ImageFormat, IntoElement, SharedString, canvas, div, img, prelude::*, relative, rgba};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use xclient_core::js;

#[derive(Clone)]
pub struct Server {
    pub name: String,
    pub ip: String,
    /// The server's favicon (servers.dat stores it as a base64 PNG).
    pub icon: Option<Arc<gpui::Image>>,
}

pub enum ServerList {
    Loading,
    Ready(Vec<Server>),
    Failed(SharedString),
}

/// The Add IP form and the line under the Servers head.
pub struct PlayState {
    pub add_open: bool,
    pub adding: bool,
    pub msg: Option<SharedString>,
    pub ip: Entity<TextInput>,
    pub name: Entity<TextInput>,
    /// HomeCharacter: the latest frame of the player (walk in, turn, wave, idle).
    pub frame: Option<Arc<gpui::RenderImage>>,
    anim_on: bool,
    /// Seconds since the entrance started; reset to replay it, or to WALK_S + TURN_S to re-wave.
    clock: f32,
    last_tick: Option<std::time::Instant>,
    ready: bool,
    /// Drag-to-spin: the extra turn, the pointer while dragging, whether it moved, when let go.
    spin: f32,
    drag: Option<f32>,
    moved: bool,
    released: Option<std::time::Instant>,
    /// When `clock` was last advanced: layout moves the player every screen refresh from here.
    clock_at: Option<std::time::Instant>,
    /// Where the drag wants the turn to be; `spin` eases after it, and keeps the fling going.
    spin_target: f32,
    spin_vel: f32,
    last_move: Option<std::time::Instant>,
    /// The pose picked from the right-click menu, and the pose it is blending from.
    pub pose: HomePose,
    pose_from: Option<(crate::skin3d::Rig, f32, f32)>,
    /// A click says hi: the clock when the wave started.
    wave_at: Option<f32>,
    last_rig: (crate::skin3d::Rig, f32),
    /// The pose menu, open at this window point.
    pub pose_menu: Option<gpui::Point<gpui::Pixels>>,
    /// The character box (CSS px) and the scale factor, from the last layout.
    stage: std::rc::Rc<std::cell::Cell<(f32, f32, f32)>>,
}

impl Shell {
    /// Let go of a spin; a click without a drag says hi again.
    fn hero_release(&mut self) {
        if self.play.drag.take().is_none() {
            return;
        }
        self.play.released = Some(std::time::Instant::now());
        let pl = &mut self.play;
        // held still before letting go: no fling
        if pl.last_move.is_some_and(|t| t.elapsed().as_millis() > 80) {
            pl.spin_vel = 0.0;
        }
        if !pl.moved && pl.clock >= WALK_S + TURN_S && pl.wave_at.is_none_or(|w| pl.clock - w > WAVE_S * 0.8) {
            pl.wave_at = Some(pl.clock);
        }
    }
}

impl PlayState {
    pub fn new(cx: &mut Context<Shell>) -> Self {
        let ip = cx.new(|cx| TextInput::new("play.example.com", cx));
        let name = cx.new(|cx| TextInput::new("Optional", cx));
        for e in [&ip, &name] {
            cx.subscribe(e, |this, _, ev: &InputEvent, cx| match ev {
                InputEvent::Submit => this.add_server(cx),
                _ => cx.notify(),
            })
            .detach();
        }
        Self {
            add_open: false,
            adding: false,
            msg: None,
            ip,
            name,
            frame: None,
            anim_on: false,
            clock: 0.0,
            last_tick: None,
            ready: false,
            spin: 0.0,
            drag: None,
            moved: false,
            released: None,
            clock_at: None,
            spin_target: 0.0,
            spin_vel: 0.0,
            last_move: None,
            pose: HomePose::load(),
            pose_from: None,
            wave_at: None,
            last_rig: Default::default(),
            pose_menu: None,
            stage: Default::default(),
        }
    }
}

fn icon_of(v: Option<&Value>) -> Option<Arc<gpui::Image>> {
    let s = v?.as_str()?;
    let b64 = s.split_once("base64,").map_or(s, |(_, b)| b);
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok()?;
    Some(Arc::new(gpui::Image::from_bytes(ImageFormat::Png, bytes)))
}

pub fn servers_of(v: &Value) -> Vec<Server> {
    v.get("servers")
        .and_then(Value::as_array)
        .map(|l| l.iter().map(|s| Server { name: js::or_empty(s.get("name")), ip: js::or_empty(s.get("ip")), icon: icon_of(s.get("icon")) }).collect())
        .unwrap_or_default()
}

impl Shell {
    /// handleAddServer.
    pub fn add_server(&mut self, cx: &mut Context<Self>) {
        let ip = self.play.ip.read(cx).text().trim().to_string();
        if ip.is_empty() || self.play.adding {
            return;
        }
        let name = self.play.name.read(cx).text().trim().to_string();
        let name = if name.is_empty() { ip.clone() } else { name };
        self.play.adding = true;
        self.play.msg = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let dir = crate::data::app_data().to_string_lossy().into_owned();
            let payload = json!({ "ip": ip, "name": name });
            let task = xclient_core::http::runtime().spawn(async move { xclient_core::servers::add_server(&dir, &payload).await });
            let r = match task.await {
                Ok(Ok(v)) => v,
                Ok(Err(e)) => json!({ "ok": false, "message": e }),
                Err(e) => json!({ "ok": false, "message": e.to_string() }),
            };
            let _ = this.update(cx, |this, cx| {
                this.play.adding = false;
                let ok = js::truthy(r.get("ok"));
                let m = js::or_empty(r.get("message"));
                this.play.msg = Some(if !m.is_empty() { m } else if ok { "Server added".into() } else { "Could not add server".into() }.into());
                if r.get("servers").is_some() {
                    this.servers = ServerList::Ready(servers_of(&r));
                }
                if ok {
                    this.play.ip.update(cx, |i, cx| i.set_text("", cx));
                    this.play.name.update(cx, |i, cx| i.set_text("", cx));
                    this.play.add_open = false;
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// `.btn-play` / `.btn-close-game` / the hero's ghost button (handmade.css): the pixel face at
/// 1.05rem, 10px 24px 12px, a pressed-in bottom edge.
fn hero_button(id: &'static str, label: &str, kind: u8, disabled: bool) -> gpui::Stateful<gpui::Div> {
    let d = div()
        .id(id)
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .pt(px(10.))
        .pb(px(if kind == 2 { 12. } else { 10. }))
        .px(px(24.))
        .rounded(px(R_SM))
        .font_family(DISPLAY)
        .text_size(rem(1.05))
        .line_height(rem(1.05 * 1.33))
        .whitespace_nowrap()
        .child(label.to_string());
    // the pressed-in bottom edge (inset 0 -2px rgba(0,0,0,.3)): a translucent bottom border
    let edge = |d: gpui::Stateful<gpui::Div>| d.border_b(px(2.)).border_color(rgba(0x0000004d));
    let d = match kind {
        // play
        0 => edge(d.bg(accent()).text_color(on_accent()).when(!disabled, |d| d.hover(|s| s.bg(accent_bright())))),
        // close game
        1 => edge(d.bg(gpui::rgb(0xf43f5e)).text_color(gpui::rgb(0xffffff)).hover(|s| s.bg(gpui::rgb(0xff5470)))),
        // ghost
        _ => d
            .border_1()
            .border_color(line())
            .bg(rgba(0xffffff08))
            .text_color(text_dim())
            .hover(|s| s.border_color(line_strong()).bg(bg_hover()).text_color(text())),
    };
    if disabled { d.opacity(0.42) } else { d.cursor_pointer() }
}

fn sheet() -> gpui::Div {
    div().flex().flex_col().min_h_0().border_1().border_color(line()).rounded(px(R_XL)).bg(bg_panel())
}

fn h3(t: &'static str) -> gpui::Div {
    div().font_family(DISPLAY).text_size(rem(1.0)).line_height(rem(1.25)).text_color(text()).child(t)
}

fn server_icon(s: &Server) -> AnyElement {
    let base = div().size(px(38.)).flex_none().rounded(px(R_SM)).border_1().overflow_hidden();
    match &s.icon {
        Some(i) => base.border_color(line()).bg(bg_elevated()).child(img(i.clone()).size_full().object_fit(gpui::ObjectFit::Cover)).into_any_element(),
        None => {
            let src = if s.name.trim().is_empty() { &s.ip } else { &s.name };
            let letter = src.trim().chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "?".into());
            base.border_color(line_accent())
                .bg(bg_elevated())
                .flex()
                .items_center()
                .justify_center()
                .font_family(DISPLAY)
                .text_size(rem(1.0))
                .text_color(accent_bright())
                .child(letter)
                .into_any_element()
        }
    }
}

fn field(label: &'static str, input: &Entity<TextInput>) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(div().text_size(rem(0.74)).font_weight(FontWeight::SEMIBOLD).text_color(text_mute()).child(label))
        .child(div().px(px(10.)).py(px(7.)).border_1().border_color(line()).rounded(px(R_SM)).bg(bg_void()).text_size(rem(0.88)).child(input.clone()))
}

pub fn render(shell: &mut Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    // the account's Mojang profile (the Skins page loads it) gives the hero's skin
    shell.ensure_skins(cx);
    if shell.data.account.is_some() {
        shell.hero_animate(cx);
    }
    let signed_in = shell.data.account.is_some();
    let frame = if signed_in && shell.play.ready { shell.play.frame.clone() } else { None };
    let (stage, frame_ready) = (shell.play.stage.clone(), shell.play.ready);
    let (sw, sh, _) = stage.get();
    let (walk_x, (bw, bh)) = (shell.play.walk_x(), hero_box(sw, sh));
    // the name tag rides up and down with the player (a jump, sitting down)
    let tag_lift = shell.play.last_rig.0.pos.1 * hero_scale(sw, sh);
    let pose_menu = shell.play.pose_menu.map(|at| (at, shell.play.pose));
    let (vw, vh) = shell.viewport;
    let d = &shell.data;
    let p = d.profile().clone();
    let account = d.account.clone();
    let running = shell.game_running;
    let launching = shell.launching;

    // ---- hero ----
    let mut copy = div().relative().flex().flex_col().max_w(rem(62.0 * 0.5));
    if let Some(a) = &account {
        copy = copy.child(div().mb(px(10.)).text_size(rem(0.85)).font_weight(FontWeight::SEMIBOLD).text_color(text_dim()).child(format!("hey {}", a.name)));
    }
    // clamp(2.15rem, 4vw, 3.1rem): vw is the window, the rem sizes follow the UI scale
    let title = (vw * 0.04).clamp(2.15 * 16.0 * ui_scale(), 3.1 * 16.0 * ui_scale());
    copy = copy
        .child(
            div()
                .mb(px(10.))
                .flex()
                .font_family(DISPLAY)
                .text_size(gpui::px(title))
                .line_height(gpui::px(title))
                .text_color(text())
                .child(div().text_color(accent_bright()).child("X"))
                .child("\u{a0}Client"),
        )
        .child(
            div()
                .mb(px(20.))
                .max_w(rem(0.98 * 17.0))
                .text_size(rem(0.98))
                .line_height(relative(1.5))
                .text_color(text_dim())
                .child(if account.is_some() { format!("{} {} \u{b7} {}", p.mc_version, p.loader, p.name) } else { "Sign in with your Microsoft account to play.".into() }),
        )
        .child(crate::settings::java_dialog(shell, cx))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(10.))
                .child(if running {
                    hero_button("close-game", "Close game", 1, false).on_click(cx.listener(|this, _, _, cx| this.close_game(cx)))
                } else if account.is_some() {
                    hero_button("play", if launching { "Launching\u{2026}" } else { "Play" }, 0, launching).on_click(cx.listener(|this, _, _, cx| this.play(cx)))
                } else {
                    hero_button("login", if shell.signing_in { "Signing in\u{2026}" } else { "Sign in with Microsoft" }, 0, false)
                        .on_click(cx.listener(|this, _, _, cx| this.sign_in(cx)))
                })
                .child(hero_button("browse", "Browse mods", 2, false).on_click(cx.listener(|this, _, _, cx| this.navigate(Page::Browse, cx))))
                .child(
                    div()
                        .flex()
                        .gap(px(14.))
                        .ml(px(2.))
                        .px(px(14.))
                        .py(px(7.))
                        .rounded(px(R_SM))
                        .border_1()
                        .border_color(line())
                        .bg(rgba(0x0000004d))
                        .child(stat("Playtime", format_playtime(d.total_ms), false))
                        .child(stat("Session", format_playtime(d.session_ms), running)),
                ),
        );
    let pad = (vh * 0.035).clamp(20.0, 34.0);
    let hero = div()
        .relative()
        .overflow_hidden()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .justify_end()
        .p(gpui::px(pad))
        .rounded(px(R_XL))
        .border_1()
        .border_color(line())
        .bg(bg_panel())
        // the big flat X: centred on (38%, 42%), min(76%, 720px) wide, at most 96% tall
        .child(
            div()
                .absolute()
                .left(relative(-0.12))
                .top(relative(-0.08))
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(relative(0.76))
                        .max_w(px(720.))
                        .h(relative(0.96))
                        .flex()
                        .items_center()
                        .justify_center()
                        .opacity(0.85)
                        .child(crate::svgimg::hero_x_img().size_full().object_fit(gpui::ObjectFit::Contain)),
                ),
        )
        // .home-character: top 4%, right 0, bottom 0, 54% wide; the player stands in the
        // middle of it with the pixel name tag over the head
        .when(signed_in, |d| {
            let tag = account.as_ref().map(|a| a.name.clone()).unwrap_or_default();
            d.child(
                div()
                    .id("hero-character")
                    .debug_selector(|| "hero-character".into())
                    .absolute()
                    .top(relative(0.04))
                    .right_0()
                    .bottom_0()
                    .w(relative(0.54))
                    .cursor_grab()
                    .when(pose_menu.is_none(), |d| d.tooltip(|_, cx| cx.new(|_| crate::ui::Tip("Drag to spin \u{b7} click to say hi \u{b7} right-click for poses".into())).into()))
                    // the player stands in the middle with the pixel name tag over the head
                    .child(
                        div()
                            .absolute()
                            .left(gpui::px(walk_x))
                            .w_full()
                            .top(relative(0.15))
                            .bottom(relative(0.2))
                            .child(canvas(move |b, window, _| stage.set((f32::from(b.size.width), f32::from(b.size.height), window.scale_factor())), |_, _, _, _| {}).absolute().inset_0())
                            .children(frame.map(|f| img(f).absolute().left(gpui::px((sw - bw) / 2.0)).top(gpui::px((sh - bh) / 2.0)).w(gpui::px(bw)).h(gpui::px(bh)).object_fit(gpui::ObjectFit::Fill))),
                    )
                    .when(frame_ready, |d| {
                        d.child(
                            div().absolute().left(gpui::px(walk_x)).w_full().top(relative(0.15)).h(gpui::px(sh)).child(div().absolute().left_0().w_full().bottom(gpui::px(sh / 2.0 + 17.0 * hero_scale(sw, sh) + tag_lift)).flex().justify_center().child(
                                div()
                                    .px(px(4.))
                                    .pt(px(2.))
                                    .bg(rgba(0x00000040))
                                    .font_family(DISPLAY)
                                    .text_size(rem(1.75))
                                    .line_height(rem(1.95))
                                    .text_color(gpui::rgb(0xffffff))
                                    .child(tag),
                            )),
                        )
                    })
                    .on_mouse_down(gpui::MouseButton::Left, cx.listener(|this, ev: &gpui::MouseDownEvent, _, _| {
                        // Only once they've arrived; spinning mid-walk would swing them round.
                        if this.play.clock < WALK_S {
                            return;
                        }
                        this.play.drag = Some(f32::from(ev.position.x));
                        this.play.moved = false;
                        this.play.spin_vel = 0.0;
                        this.play.last_move = Some(std::time::Instant::now());
                        this.play.pose_menu = None;
                    }))
                    .on_mouse_down(gpui::MouseButton::Right, cx.listener(|this, ev: &gpui::MouseDownEvent, _, cx| {
                        this.play.pose_menu = Some(ev.position);
                        cx.stop_propagation();
                        cx.notify();
                    }))
                    .on_mouse_move(cx.listener(|this, ev: &gpui::MouseMoveEvent, _, _| {
                        let Some(lx) = this.play.drag else { return };
                        if ev.pressed_button != Some(gpui::MouseButton::Left) {
                            this.play.drag = None;
                            this.play.released = Some(std::time::Instant::now());
                            return;
                        }
                        let x = f32::from(ev.position.x);
                        if (x - lx).abs() > 1.0 {
                            this.play.moved = true;
                        }
                        let d = (x - lx) * 0.012;
                        this.play.spin_target += d;
                        let now = std::time::Instant::now();
                        let dt = this.play.last_move.map_or(0.016, |t| (now - t).as_secs_f32()).max(0.004);
                        // fling speed: smoothed over the last few moves
                        this.play.spin_vel = this.play.spin_vel * 0.6 + (d / dt) * 0.4;
                        this.play.last_move = Some(now);
                        this.play.drag = Some(x);
                    }))
                    .on_mouse_up(gpui::MouseButton::Left, cx.listener(|this, _, _, _| this.hero_release()))
                    .on_mouse_up_out(gpui::MouseButton::Left, cx.listener(|this, _, _, _| this.hero_release())),
            )
        })
        .child(copy)
        .children(pose_menu.map(|(at, cur)| pose_menu_view(at, cur, (vw, vh), cx)));
    // the grid's 1.45fr column: the padding lives inside, so wrap the panel in a bare box
    let mut hero_col = div().flex().min_w_0().h_full().child(hero.flex_1());
    hero_col.style().flex_grow = Some(1.45);
    hero_col.style().flex_shrink = Some(1.);
    hero_col.style().flex_basis = Some(gpui::Length::Definite(gpui::px(0.).into()));

    // ---- servers ----
    let can_join = account.is_some() && !launching && !running;
    let list: AnyElement = match &shell.servers {
        ServerList::Loading => empty("Loading servers\u{2026}"),
        ServerList::Failed(e) => empty(e.to_string()),
        ServerList::Ready(l) if l.is_empty() => empty("No servers yet. Add an IP to jump straight in."),
        ServerList::Ready(l) => {
            let mut col = div().id("server-list").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(5.)).pr(px(2.));
            for (i, s) in l.iter().enumerate() {
                let join = (s.ip.clone(), s.name.clone());
                col = col.child(
                    div()
                        .id(SharedString::from(format!("server-{i}")))
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(10.))
                        .px(px(10.))
                        .py(px(8.))
                        .rounded(px(R_SM))
                        .border_1()
                        .border_color(gpui::transparent_black())
                        .bg(rgba(0xffffff05))
                        .when(can_join, |d| d.cursor_pointer().hover(|st| st.border_color(line()).bg(bg_elevated())))
                        .when(!can_join, |d| d.opacity(0.55))
                        .child(server_icon(s))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.))
                                .child(div().truncate().text_size(rem(0.88)).font_weight(FontWeight::SEMIBOLD).text_color(text()).child(s.name.clone()))
                                .child(div().truncate().text_size(rem(0.74)).text_color(text_mute()).child(s.ip.clone())),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_size(rem(0.74))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(accent_bright())
                                .opacity(0.85)
                                .child(if launching { "\u{2026}" } else { "Join" }),
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.data.account.is_some() && !this.launching && !this.game_running {
                                this.play_join(Some(join.clone()), cx);
                            }
                        })),
                );
            }
            col.into_any_element()
        }
    };
    let add_open = shell.play.add_open;
    let ip_ok = !shell.play.ip.read(cx).text().trim().is_empty();
    let servers = sheet()
        .flex_grow()
        .pt(px(16.))
        .px(px(14.))
        .pb(px(12.))
        .child(
            div()
                .flex()
                .items_start()
                .justify_between()
                .gap(px(10.))
                .mb(px(10.))
                .pb(px(12.))
                .border_b_1()
                .border_color(line_subtle())
                .child(div().flex().flex_col().child(h3("Servers")).child(div().mt(px(3.)).text_size(rem(0.76)).text_color(text_mute()).child("Join from your Minecraft list")))
                .child(
                    div()
                        .id("server-add")
                        .flex_none()
                        .px(px(11.))
                        .py(px(5.))
                        .rounded(px(R_SM))
                        .border_1()
                        .border_color(line())
                        .bg(rgba(0xffffff08))
                        .text_size(rem(0.78))
                        .line_height(rem(1.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(text_dim())
                        .cursor_pointer()
                        .hover(|s| s.border_color(line_strong()).bg(bg_hover()).text_color(text()))
                        .child(if add_open { "Cancel" } else { "Add IP" })
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.play.add_open = !this.play.add_open;
                            this.play.msg = None;
                            if this.play.add_open {
                                let h = gpui::Focusable::focus_handle(this.play.ip.read(cx), cx);
                                window.focus(&h);
                            }
                            cx.notify();
                        })),
                ),
        )
        .when(add_open, |d| {
            let adding = shell.play.adding;
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .mb(px(12.))
                    .p(px(10.))
                    .border_1()
                    .border_color(line())
                    .rounded(px(R_SM))
                    .bg(bg_deep())
                    .child(field("Address", &shell.play.ip))
                    .child(field("Name", &shell.play.name))
                    .child(
                        hero_button("server-save", if adding { "Adding\u{2026}" } else { "Save server" }, 0, adding || !ip_ok)
                            .mt(px(2.))
                            .w_full()
                            .on_click(cx.listener(|this, _, _, cx| this.add_server(cx))),
                    ),
            )
        })
        .children(shell.play.msg.clone().map(|m| div().mb(px(8.)).text_size(rem(0.78)).text_color(text_dim()).child(m)))
        .child(list);
    let mut servers = servers;
    servers.style().flex_grow = Some(1.35);
    servers.style().flex_basis = Some(gpui::Length::Definite(gpui::px(0.).into()));

    // ---- session ----
    let (mods_on, mods) = (d.enabled_count("mod"), d.owned_count("mod"));
    let (packs_on, packs) = (d.enabled_count("modpack"), d.owned_count("modpack"));
    let (res_on, res) = (d.enabled_count("resourcepack"), d.owned_count("resourcepack"));
    let mem = if p.memory_gb.is_finite() && p.memory_gb > 0.0 { js::number_to_string(p.memory_gb) } else { "4".into() };
    let rows = [
        ("Account", account.as_ref().map_or("Not signed in".to_string(), |a| a.name.clone())),
        ("Minecraft", p.mc_version.clone()),
        ("Loader", p.loader.clone()),
        ("Memory", format!("{mem} GB")),
        ("Mods", if mods != mods_on { format!("{mods_on} / {mods}") } else { mods_on.to_string() }),
        ("Mod packs", if packs > 0 { format!("{packs_on} / {packs}") } else { packs_on.to_string() }),
        ("Resource packs", if res > 0 { format!("{res_on} / {res}") } else { res_on.to_string() }),
    ];
    let n = rows.len();
    let mut dl = div().flex().flex_col();
    for (i, (k, v)) in rows.into_iter().enumerate() {
        dl = dl.child(
            div()
                .flex()
                .justify_between()
                .gap(px(16.))
                .py(px(8.))
                .when(i + 1 < n, |d| d.border_b_1().border_color(line_subtle()))
                .child(div().text_size(rem(0.83)).text_color(text_mute()).child(k))
                .child(div().text_size(rem(0.86)).font_weight(FontWeight::SEMIBOLD).text_color(text()).child(v)),
        );
    }
    let session = sheet()
        .flex_none()
        .px(px(15.))
        .py(px(14.))
        .child(
            div()
                .flex()
                .items_baseline()
                .justify_between()
                .gap(px(12.))
                .mb(px(6.))
                .pb(px(10.))
                .border_b_1()
                .border_color(line_subtle())
                .child(h3("Session"))
                .child(div().text_size(rem(0.78)).text_color(text_mute()).child(p.name.clone())),
        )
        .child(dl);

    let sponsor = shell.sponsor.clone().map(|s| crate::sponsor::banner(&s, cx));
    let mut side = div().id("side-panel").min_w(px(280.)).h_full().flex().flex_col().gap(px(12.)).overflow_y_scroll().child(servers).children(sponsor).child(session);
    side.style().flex_grow = Some(0.85);
    side.style().flex_shrink = Some(1.);
    side.style().flex_basis = Some(gpui::Length::Definite(gpui::px(0.).into()));

    div().flex().gap(px(14.)).size_full().min_h_0().font_family(BODY).child(hero_col).child(side)
}

fn empty(t: impl Into<SharedString>) -> AnyElement {
    div().mx(px(4.)).my(px(12.)).text_size(rem(0.84)).line_height(relative(1.45)).text_color(text_mute()).child(t.into()).into_any_element()
}

/// `.hero-playtime-item`: the label over the pixel-font value.
fn stat(label: &'static str, value: String, live: bool) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(div().text_size(rem(0.74)).font_weight(FontWeight::SEMIBOLD).text_color(text_mute()).child(label))
        .child(div().font_family(DISPLAY).text_size(rem(0.94)).line_height(rem(0.94 * 1.1)).text_color(if live { accent_bright() } else { text() }).child(value))
}

// ---- HomeCharacter -------------------------------------------------------------------------

/// Seconds for each beat of the intro: walk in, turn to face you, wave.
const WALK_S: f32 = 2.6;
const TURN_S: f32 = 0.85;
const WAVE_S: f32 = 2.2;
/// After letting go of a spin, wait this long before easing back to face the camera.
const SPIN_SETTLE: std::time::Duration = std::time::Duration::from_millis(2500);

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

fn ease_in_out(t: f32) -> f32 {
    let c = t.clamp(0.0, 1.0);
    if c < 0.5 { 4.0 * c * c * c } else { 1.0 - (-2.0 * c + 2.0).powi(3) / 2.0 }
}

/// HomeCharacter's FunctionAnimation at `t` seconds: the rig, the way the player faces, and how
/// far along the walk in from the right they are (1 = still off-screen right, 0 = arrived).
fn home_rig(t: f32) -> (crate::skin3d::Rig, f32, f32) {
    use std::f32::consts::PI;
    let mut r = crate::skin3d::Rig { cape_x: 10.8f32.to_radians(), ..Default::default() };
    // Idle breathing everywhere.
    let breathe = (t * 2.0).sin() * 0.03;
    r.l_arm.1 = PI * 0.02 + breathe;
    r.r_arm.1 = -PI * 0.02 - breathe;
    if t < WALK_S {
        // Walk in from the right, facing left; the stride slows as they arrive.
        let k = ease_out(t / WALK_S);
        let stride = 0.55 * (1.0 - (t / WALK_S).powi(3) * 0.85);
        let w = t * 9.0;
        r.l_leg = w.sin() * stride;
        r.r_leg = (w + PI).sin() * stride;
        r.l_arm.0 = (w + PI).sin() * stride;
        r.r_arm.0 = w.sin() * stride;
        r.pos.1 = w.sin().abs() * 0.35 * stride;
        r.head.1 = (t * 1.6).sin() * 0.12;
        r.cape_x += w.sin().abs() * 0.25 * stride;
        return (r, -PI / 2.0, 1.0 - k);
    }
    let turn_t = t - WALK_S;
    if turn_t < TURN_S {
        // Turn to face the camera (slightly angled toward the copy on the left).
        let e = ease_in_out(turn_t / TURN_S);
        r.head.1 = 0.25 * e;
        return (r, -PI / 2.0 + (PI / 2.0 - 0.35) * e, 0.0);
    }
    let wave_t = turn_t - TURN_S;
    if wave_t < WAVE_S {
        // Raise the right arm, wave, lower it.
        let up = ease_in_out((wave_t / 0.3).min(1.0)) * ease_in_out(((WAVE_S - wave_t) / 0.35).min(1.0));
        r.r_arm.1 = -PI * 0.02 + (-2.7 + (wave_t * 11.0).sin() * 0.38) * up;
        r.head = (-0.06 * up, 0.2);
        return (r, -0.35, 0.0);
    }
    // Idle: look around a little.
    r.head = ((t * 0.45).sin() * 0.05, 0.2 + (t * 0.6).sin() * 0.18);
    (r, -0.35, 0.0)
}

fn textures(skin: &PathBuf, cape: &Option<PathBuf>) -> Option<(Arc<image::RgbaImage>, Option<Arc<image::RgbaImage>>)> {
    Some((crate::skin3d::texture(skin)?, cape.as_ref().and_then(|p| crate::skin3d::texture(p))))
}

/// Character size in CSS px per skin pixel: a quarter bigger than the still picture's 9 px in a
/// 280 x 340 box, fitted, so the player stands closer.
fn hero_scale(sw: f32, sh: f32) -> f32 {
    11.25 * (sw / 280.0).min(sh / 340.0)
}

/// The part of the stage a frame covers (CSS px): 48 skin pixels square round the player, enough
/// for raised arms or a spin, centred on the stage (it may hang past the stage's edges).
fn hero_box(sw: f32, sh: f32) -> (f32, f32) {
    let s = (48.0 * hero_scale(sw, sh)).floor();
    (s, s)
}

impl PlayState {
    /// The player at clock `t`: the walk in and turn, then the picked pose (eased in), a wave
    /// on top when clicked, and a blend from the old pose right after switching.
    fn rig_at(&self, t: f32) -> (crate::skin3d::Rig, f32, f32) {
        let settle = WALK_S + TURN_S;
        if t < settle || self.pose == HomePose::Wave {
            let r = home_rig(t);
            if t < settle {
                return r;
            }
        }
        let (mut rig, mut yaw) = if self.pose == HomePose::Wave {
            let (r, y, _) = home_rig(t);
            (r, y)
        } else {
            let (r, y) = pose_rig(self.pose, t);
            // ease in from the turned-to-face-you stance at the end of the intro
            let k = ease_in_out((t - settle) / 0.5);
            let (r0, y0, _) = home_rig(settle);
            (lerp_rig(&r0, &r, k), y0 + (y - y0) * k)
        };
        if let Some(w) = self.wave_at {
            let wt = t - w;
            if (0.0..WAVE_S).contains(&wt) {
                let (wr, _, _) = home_rig(settle + wt);
                let k = ease_in_out((wt / 0.3).min(1.0)) * ease_in_out(((WAVE_S - wt) / 0.35).min(1.0));
                let mut waved = rig;
                waved.r_arm = wr.r_arm;
                waved.head = wr.head;
                rig = lerp_rig(&rig, &waved, k);
            }
        }
        if let Some((from, fy, at)) = self.pose_from {
            let k = ease_in_out((t - at) / 0.45);
            if k < 1.0 {
                rig = lerp_rig(&from, &rig, k);
                yaw = fy + (yaw - fy) * k;
            }
        }
        (rig, yaw, 0.0)
    }

    /// The intro clock now, between frames too.
    fn now(&self) -> f32 {
        self.clock + if self.ready { self.clock_at.map_or(0.0, |t| t.elapsed().as_secs_f32().min(0.2)) } else { 0.0 }
    }

    /// CSS px right of the middle the player is on the walk in.
    fn walk_x(&self) -> f32 {
        let (sw, sh, _) = self.stage.get();
        let away = self.rig_at(self.now()).2;
        away * (sw / 2.0 + 14.0 * hero_scale(sw, sh))
    }

    /// Still walking or turning, or being spun: the layout wants every screen refresh.
    pub fn moving(&self) -> bool {
        self.ready && (self.now() < WALK_S + TURN_S || self.drag.is_some() || self.spin != 0.0 || self.spin_target != 0.0)
    }
}

struct HeroJob {
    skin: PathBuf,
    cape: Option<PathBuf>,
    slim: bool,
    rig: crate::skin3d::Rig,
    view: crate::skin3d::View,
    w: u32,
    h: u32,
}

impl HeroJob {
    fn run(self) -> Option<gpui::RenderImage> {
        let (skin, cape) = textures(&self.skin, &self.cape)?;
        let cape = cape.map(|c| crate::skin3d::cape_frame(&c));
        let fg = crate::skin3d::render_posed(&skin, cape.as_ref(), self.slim, false, &self.rig, self.view, self.w, self.h);
        // BGRA with straight alpha, the way GPUI uploads it.
        let mut out = image::RgbaImage::new(self.w, self.h);
        for (o, p) in out.pixels_mut().zip(fg.pixels()) {
            *o = image::Rgba([p[2], p[1], p[0], p[3]]);
        }
        Some(gpui::RenderImage::new(vec![image::Frame::new(out)]))
    }
}

impl Shell {
    /// The skin on the home page: the account's own (Mojang) skin, and the X Client cape you
    /// wear, which wins over the Mojang cape like on the Skins page.
    fn hero_textures(&mut self, cx: &mut Context<Self>) -> Option<(PathBuf, Option<PathBuf>, bool)> {
        let url = self.account_skin_url()?;
        let prof = self.skins.profile.as_ref()?;
        let slim = js::or_empty(prof["activeSkin"].get("variant")).eq_ignore_ascii_case("slim");
        if let Some(c) = self.account_capes().into_iter().find(|c| c.3) {
            self.fetch_remote(&c.2, true, cx);
        }
        self.fetch_remote(&url, false, cx);
        let skin = self.skins.remote.get(&url).cloned()?;
        Some((skin, self.worn_cape(), slim))
    }

    /// Keep the home character moving while the Play page shows: 60 frames a second, 30 while
    /// Minecraft runs so the game keeps the computer.
    fn hero_animate(&mut self, cx: &mut Context<Self>) {
        if self.play.anim_on || cfg!(test) {
            return;
        }
        self.play.anim_on = true;
        cx.spawn(async move |this, cx| {
            let mut due = std::time::Instant::now();
            loop {
                let budget = match this.update(cx, |this, _| this.game_running) {
                    Ok(false) => 16_667,
                    Ok(true) => 33_333,
                    Err(_) => break,
                };
                // A fixed beat, so the time spent drawing doesn't add up.
                due = crate::skin3d::next_frame(due, std::time::Duration::from_micros(budget));
                let slept = std::time::Instant::now();
                let wait = due.saturating_duration_since(slept);
                crate::skin3d::sleep(cx.background_executor(), wait).await;
                let overslept = slept.elapsed().saturating_sub(wait);
                let asked = std::time::Instant::now();
                let mut waited = std::time::Duration::ZERO;
                let job = match this.update(cx, |this, cx| {
                    waited += asked.elapsed();
                    this.hero_job(cx)
                }) {
                    Ok(Some(j)) => j,
                    Ok(None) => continue,
                    Err(_) => break,
                };
                let Some(job) = job else { break };
                let drawn = std::time::Instant::now();
                let (frame, work) = cx.background_executor().spawn(async move {
                    let s = std::time::Instant::now();
                    let f = job.run();
                    (f, s.elapsed())
                }).await;
                let draw = drawn.elapsed();
                waited += overslept + draw.saturating_sub(work);
                let draw = work;
                let back = std::time::Instant::now();
                let _ = this.update(cx, |this, cx| {
                    waited += back.elapsed();
                    crate::skin3d::fps_tick("home", draw, waited);
                    if let Some(f) = frame {
                        if let Some(old) = this.play.frame.replace(Arc::new(f)) {
                            this.skins.old_frames.push(old);
                        }
                        if !this.play.ready {
                            // Start the entrance once the real texture is on, not a blank model.
                            this.play.ready = true;
                            this.play.clock = 0.0;
                        }
                        cx.notify();
                    }
                });
            }
        })
        .detach();
    }

    /// The next frame, `Some(None)` to stop (the page closed), `None` when there is nothing yet.
    fn hero_job(&mut self, cx: &mut Context<Self>) -> Option<Option<HeroJob>> {
        if self.page != Page::Play || self.data.account.is_none() {
            self.play.anim_on = false;
            self.play.last_tick = None;
            return Some(None);
        }
        let now = std::time::Instant::now();
        let dt = self.play.last_tick.map(|t| (now - t).as_secs_f32()).unwrap_or(0.0).min(0.2);
        self.play.last_tick = Some(now);
        let (skin, cape, slim) = self.hero_textures(cx)?;
        let (sw, sh, sf) = self.play.stage.get();
        if sw < 40.0 || sh < 40.0 {
            return None;
        }
        if self.play.ready {
            self.play.clock += dt;
            self.play.clock_at = Some(now);
        }
        let pl = &mut self.play;
        // Let go mid-drag: the fling carries on and slows down.
        if pl.drag.is_none() && pl.spin_vel != 0.0 {
            pl.spin_target += pl.spin_vel * dt;
            pl.spin_vel *= (-dt * 3.5).exp();
            if pl.spin_vel.abs() < 0.05 {
                pl.spin_vel = 0.0;
            }
        }
        // Ease back to the front once left alone for a bit, the short way round.
        if pl.drag.is_none() && pl.spin_vel == 0.0 && pl.spin_target != 0.0 && pl.released.is_none_or(|r| r.elapsed() > SPIN_SETTLE) {
            use std::f32::consts::PI;
            let wrap = |a: f32| (a + PI).rem_euclid(PI * 2.0) - PI;
            let a = wrap(pl.spin_target);
            pl.spin += a - pl.spin_target;
            pl.spin_target = a;
            pl.spin_target -= a * (dt * 2.2).min(1.0);
            if pl.spin_target.abs() < 0.004 {
                pl.spin_target = 0.0;
            }
        }
        // The shown turn follows the target smoothly instead of jumping with each mouse event.
        pl.spin += (pl.spin_target - pl.spin) * (dt * 14.0).min(1.0);
        if (pl.spin - pl.spin_target).abs() < 0.002 {
            pl.spin = pl.spin_target;
        }
        if pl.wave_at.is_some_and(|w| pl.clock - w > WAVE_S) {
            pl.wave_at = None;
        }
        let (rig, yaw, away) = pl.rig_at(pl.clock);
        pl.last_rig = (rig, yaw);
        // Minecraft running: draw at 1x to leave the GPU to the game.
        let sf = if self.game_running { 1.0 } else { sf };
        let _ = away;
        let (bw, bh) = hero_box(sw, sh);
        let (w, h) = ((bw * sf).round() as u32, (bh * sf).round() as u32);
        let scale = hero_scale(sw, sh) * sf;
        // Supersampling doubles the work; skip it while the player moves (the eye can't tell).
        // Animated poses run at 60 frames a second, so only the idle stand gets the slower, smoother 2x.
        let still = pl.clock >= WALK_S + TURN_S + 0.5 && pl.drag.is_none() && pl.spin == 0.0 && pl.spin_target == 0.0 && pl.pose == HomePose::Wave && pl.pose_from.is_none() && pl.wave_at.is_none();
        let ss = if cfg!(debug_assertions) || self.game_running || !still { 1 } else { 2 };
        Some(Some(HeroJob { skin, cape, slim, rig, view: crate::skin3d::View { yaw: yaw + pl.spin, pitch: 6f32.to_radians(), scale, ss }, w, h }))
    }
}

// ---- Home poses (right-click the player) ----------------------------------------------------

/// What the home character does once it has walked in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum HomePose {
    #[default]
    Wave,
    Walk,
    Run,
    Sneak,
    Zombie,
    Cheer,
    Dance,
    Point,
    TPose,
    Sit,
}

impl HomePose {
    pub const ALL: [HomePose; 10] =
        [HomePose::Wave, HomePose::Walk, HomePose::Run, HomePose::Sneak, HomePose::Zombie, HomePose::Cheer, HomePose::Dance, HomePose::Point, HomePose::TPose, HomePose::Sit];

    pub fn label(self) -> &'static str {
        match self {
            HomePose::Wave => "Wave",
            HomePose::Walk => "Walk",
            HomePose::Run => "Run",
            HomePose::Sneak => "Sneak",
            HomePose::Zombie => "Zombie",
            HomePose::Cheer => "Cheer",
            HomePose::Dance => "Dance",
            HomePose::Point => "Point",
            HomePose::TPose => "T-pose",
            HomePose::Sit => "Sit",
        }
    }

    fn key(self) -> &'static str {
        match self {
            HomePose::Wave => "wave",
            HomePose::Walk => "walk",
            HomePose::Run => "run",
            HomePose::Sneak => "sneak",
            HomePose::Zombie => "zombie",
            HomePose::Cheer => "cheer",
            HomePose::Dance => "dance",
            HomePose::Point => "point",
            HomePose::TPose => "tpose",
            HomePose::Sit => "sit",
        }
    }

    fn file() -> PathBuf {
        crate::data::app_data().join(".xclient").join("home-pose.txt")
    }

    /// The saved pick (Wave when there is none).
    pub fn load() -> Self {
        let k = std::fs::read_to_string(Self::file()).unwrap_or_default();
        Self::ALL.into_iter().find(|p| p.key() == k.trim()).unwrap_or_default()
    }

    fn save(self) {
        let f = Self::file();
        if let Some(d) = f.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        let _ = std::fs::write(f, self.key());
    }
}

fn lerp_rig(a: &crate::skin3d::Rig, b: &crate::skin3d::Rig, k: f32) -> crate::skin3d::Rig {
    if k >= 1.0 {
        return *b;
    }
    if k <= 0.0 {
        return *a;
    }
    let l =|x: f32, y: f32| x + (y - x) * k;
    let l2 = |x: (f32, f32), y: (f32, f32)| (l(x.0, y.0), l(x.1, y.1));
    crate::skin3d::Rig {
        head: l2(a.head, b.head),
        body_x: l(a.body_x, b.body_x),
        r_arm: l2(a.r_arm, b.r_arm),
        l_arm: l2(a.l_arm, b.l_arm),
        r_leg: l(a.r_leg, b.r_leg),
        l_leg: l(a.l_leg, b.l_leg),
        leg_out: l(a.leg_out, b.leg_out),
        cape_x: l(a.cape_x, b.cape_x),
        pos: l2(a.pos, b.pos),
    }
}

/// A looping pose at `t` seconds: the rig and the way the player faces.
fn pose_rig(pose: HomePose, t: f32) -> (crate::skin3d::Rig, f32) {
    use std::f32::consts::PI;
    let mut r = crate::skin3d::Rig { cape_x: 10.8f32.to_radians(), ..Default::default() };
    let breathe = (t * 2.0).sin() * 0.03;
    r.l_arm.1 = PI * 0.02 + breathe;
    r.r_arm.1 = -PI * 0.02 - breathe;
    let yaw = -0.35;
    match pose {
        HomePose::Wave => return (home_rig(t).0, yaw),
        HomePose::Walk | HomePose::Run => {
            // Minecraft's limb swing: right arm with the left leg, legs a bit wider than the
            // arms, body upright, head level. Smooth curves only (no abs() kinks).
            let run = pose == HomePose::Run;
            let (legs, arms, speed) = if run { (1.2, 0.95, 10.0) } else { (0.55, 0.45, 6.5) };
            let w = t * speed;
            r.l_leg = w.sin() * legs;
            r.r_leg = -w.sin() * legs;
            r.r_arm.0 = w.sin() * arms;
            r.l_arm.0 = -w.sin() * arms;
            // Bob twice a stride, at the bottom of each step.
            r.pos.1 = (1.0 - (w * 2.0).cos()) * 0.5 * if run { 0.5 } else { 0.2 };
            r.cape_x += if run { 0.55 } else { 0.15 } + (w * 2.0).sin() * if run { 0.06 } else { 0.03 };
            r.head = (0.04, 0.12 + (t * 0.7).sin() * 0.06);
        }
        HomePose::Sneak => {
            // Minecraft's crouch: body leant in, arms forward with it, head still looking ahead.
            r.body_x = 0.5;
            r.head = (0.05, 0.15 + (t * 0.8).sin() * 0.1);
            r.pos.1 = -2.0;
            let w = t * 3.0;
            r.l_leg = w.sin() * 0.18;
            r.r_leg = -w.sin() * 0.18;
            r.l_arm.0 = -0.1 - w.sin() * 0.12;
            r.r_arm.0 = -0.1 + w.sin() * 0.12;
            r.cape_x += 0.3;
        }
        HomePose::Zombie => {
            let w = t * 2.6;
            r.r_arm = (-PI / 2.0 + w.sin() * 0.08, -0.06);
            r.l_arm = (-PI / 2.0 - w.sin() * 0.08, 0.06);
            r.l_leg = w.sin() * 0.25;
            r.r_leg = -w.sin() * 0.25;
            r.head = (0.12 + (t * 1.3).sin() * 0.05, 0.25 + (t * 0.9).sin() * 0.1);
        }
        HomePose::Cheer => {
            // Hop with the arms up: one smooth curve (sin^2) drives everything, so nothing snaps.
            let w = t * 5.0;
            let hop = w.sin() * w.sin();
            let reach = 2.45 + hop * 0.3;
            r.r_arm = (-0.12, -reach);
            r.l_arm = (-0.12, reach);
            r.pos.1 = hop * 1.5;
            r.l_leg = hop * 0.1;
            r.r_leg = -hop * 0.1;
            r.head = (-0.12 + hop * 0.05, 0.15);
            r.cape_x += hop * 0.25;
        }
        HomePose::Dance => {
            let w = t * 6.5;
            let up = (w.sin() + 1.0) / 2.0;
            r.r_arm = (-0.25, -0.3 - up * 2.2);
            r.l_arm = (-0.25, 0.3 + (1.0 - up) * 2.2);
            r.pos = (w.sin() * 1.0, (w * 2.0).sin().abs() * 0.8);
            r.l_leg = w.sin() * 0.3;
            r.r_leg = -w.sin() * 0.3;
            r.head = ((w * 2.0).sin() * 0.12, w.sin() * 0.3);
        }
        HomePose::Point => {
            r.r_arm = (-PI / 2.0 + (t * 1.5).sin() * 0.03, 0.05);
            r.head = (-0.05, -0.05 + (t * 0.6).sin() * 0.06);
        }
        HomePose::TPose => {
            r.r_arm = (0.0, -PI / 2.0);
            r.l_arm = (0.0, PI / 2.0);
            r.head = ((t * 0.5).sin() * 0.03, 0.0);
        }
        HomePose::Sit => {
            // Sat on the floor where the feet were: legs out flat with the knees a little apart,
            // the whole body dropped so the backs of the legs rest on the ground, hands on knees.
            r.l_leg = -PI / 2.0 - 0.06;
            r.r_leg = -PI / 2.0 - 0.06;
            r.leg_out = 0.28;
            r.pos.1 = -10.0;
            r.l_arm = (-0.6 + breathe, 0.1);
            r.r_arm = (-0.6 - breathe, -0.1);
            r.cape_x = 0.05;
            r.head = (0.05 + (t * 0.45).sin() * 0.05, 0.2 + (t * 0.6).sin() * 0.18);
        }
    }
    (r, yaw)
}

/// The right-click menu of poses, at the click point, over everything else.
fn pose_menu_view(at: gpui::Point<gpui::Pixels>, cur: HomePose, win: (f32, f32), cx: &mut Context<Shell>) -> impl IntoElement {
    let mut list = div()
        .id("pose-menu")
        .debug_selector(|| "pose-menu".into())
        .w(px(168.))
        .p(px(5.))
        .rounded(px(R_MD))
        .border_1()
        .border_color(line_strong())
        .bg(rgba(0x121217f0))
        .shadow_lg()
        .occlude()
        .child(div().px(px(10.)).pt(px(4.)).pb(px(6.)).text_size(rem(0.7)).font_weight(FontWeight::BOLD).text_color(text_mute()).child("POSE"));
    for p in HomePose::ALL {
        let on = p == cur;
        list = list.child(
            div()
                .id(SharedString::from(format!("pose-{}", p.key())))
                .debug_selector(move || format!("pose-{}", p.key()))
                .flex()
                .justify_between()
                .px(px(10.))
                .py(px(6.))
                .rounded(px(R_XS))
                .text_size(rem(0.84))
                .cursor_pointer()
                .when(on, |d| d.bg(accent_soft()).text_color(text()).font_weight(FontWeight::SEMIBOLD))
                .when(!on, |d| d.text_color(text_dim()).font_weight(FontWeight::MEDIUM))
                .hover(|s| s.bg(accent_a(0.22)).text_color(text()))
                .child(p.label())
                .children(on.then(|| div().text_color(accent_bright()).child("\u{2713}")))
                // picked on press: the menu is gone before a release could land on the page
                .on_mouse_down(gpui::MouseButton::Left, cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.set_home_pose(p);
                    cx.notify();
                })),
        );
    }
    // A full-window backdrop that eats clicks (closing the menu) so nothing under it reacts,
    // and the list on top of it.
    let close = |this: &mut Shell, _: &gpui::MouseDownEvent, _: &mut gpui::Window, cx: &mut Context<Shell>| {
        this.play.pose_menu = None;
        cx.stop_propagation();
        cx.notify();
    };
    div()
        .child(
            gpui::deferred(
                gpui::anchored().position(gpui::Point::default()).child(
                    div()
                        .id("pose-menu-backdrop")
                        .w(gpui::px(win.0))
                        .h(gpui::px(win.1))
                        .occlude()
                        .on_mouse_down(gpui::MouseButton::Left, cx.listener(close))
                        .on_mouse_down(gpui::MouseButton::Right, cx.listener(close)),
                ),
            )
            .with_priority(3),
        )
        .child(gpui::deferred(gpui::anchored().position(at).snap_to_window_with_margin(px(8.)).child(list)).with_priority(4))
}

impl Shell {
    /// Pick a pose: blend over from what the player is doing now, and remember it.
    fn set_home_pose(&mut self, p: HomePose) {
        let pl = &mut self.play;
        pl.pose_menu = None;
        if pl.pose == p {
            return;
        }
        pl.pose_from = Some((pl.last_rig.0, pl.last_rig.1, pl.clock));
        pl.pose = p;
        pl.wave_at = None;
        p.save();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    #[test]
    fn home_character_walks_in_turns_and_waves() {
        // Starts off to the right, side on, legs swinging.
        let (r, yaw, away) = home_rig(0.3);
        assert!(away > 0.5 && (yaw + PI / 2.0).abs() < 1e-4 && r.l_leg.abs() > 0.01);
        // Arrived and turning toward you.
        let (_, yaw, away) = home_rig(WALK_S + TURN_S / 2.0);
        assert!(away == 0.0 && yaw > -PI / 2.0 && yaw < -0.35);
        // Waving: the right arm is up.
        let (r, yaw, _) = home_rig(WALK_S + TURN_S + 1.0);
        assert!((yaw + 0.35).abs() < 1e-4 && r.r_arm.1 < -2.0);
        // Then idles with the arms down.
        let (r, _, away) = home_rig(30.0);
        assert!(away == 0.0 && r.r_arm.1 > -0.2);
    }

    #[test]
    #[ignore]
    fn pose_sheet() {
        // XCLIENT_POSE_SKIN=<png> XCLIENT_POSE_OUT=<png>: every pose at 4 moments, side by side.
        let skin = image::open(std::env::var("XCLIENT_POSE_SKIN").unwrap()).unwrap().to_rgba8();
        let (w, h) = (200u32, 260u32);
        let ts = [0.0f32, 0.13, 0.27, 0.4];
        let mut sheet = image::RgbaImage::from_pixel(w * ts.len() as u32, h * HomePose::ALL.len() as u32, image::Rgba([30, 30, 36, 255]));
        for (row, p) in HomePose::ALL.into_iter().enumerate() {
            for (col, t) in ts.iter().enumerate() {
                let (rig, yaw) = pose_rig(p, 1.0 + t);
                let yaw = std::env::var("XCLIENT_POSE_YAW").ok().and_then(|v| v.parse().ok()).unwrap_or(yaw);
                let view = crate::skin3d::View { yaw, pitch: 0.1, scale: 4.5, ss: 2 };
                let img = crate::skin3d::render_posed(&skin, None, false, false, &rig, view, w, h);
                image::imageops::overlay(&mut sheet, &img, (col as u32 * w) as i64, (row as u32 * h) as i64);
            }
        }
        sheet.save(std::env::var("XCLIENT_POSE_OUT").unwrap()).unwrap();
    }

    #[test]
    fn home_poses_are_distinct_and_blend() {
        // every pose has its own key, and the keys read back
        let keys: std::collections::HashSet<_> = HomePose::ALL.iter().map(|p| p.key()).collect();
        assert_eq!(keys.len(), HomePose::ALL.len());
        // the signature limb of a few poses
        assert!(pose_rig(HomePose::Zombie, 1.0).0.r_arm.0 < -1.3);
        assert!(pose_rig(HomePose::Cheer, 1.0).0.l_arm.1 > 2.3);
        assert!((pose_rig(HomePose::TPose, 1.0).0.r_arm.1 + PI / 2.0).abs() < 1e-4);
        assert!(pose_rig(HomePose::Sit, 1.0).0.pos.1 < -5.0);
        // half way between two rigs is half way
        let (a, b) = (pose_rig(HomePose::TPose, 0.0).0, pose_rig(HomePose::Zombie, 0.0).0);
        let m = lerp_rig(&a, &b, 0.5);
        assert!((m.r_arm.0 - (a.r_arm.0 + b.r_arm.0) / 2.0).abs() < 1e-5);
        assert_eq!(lerp_rig(&a, &b, 1.0), b);
    }
}
