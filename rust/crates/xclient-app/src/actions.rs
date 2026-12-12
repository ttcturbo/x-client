//! What the Play page's buttons do (src/App.tsx handleLogin / handlePlay / handleClose /
//! handleCancelLaunch), on the core's runtime, and the core's events coming back.

use crate::applog;
use crate::data::{self, Snapshot};
use crate::game::{self, RealDeps, UiEvent};
use crate::shell::{Page, Shell};
use gpui::{Context, SharedString, Window};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use xclient_core::{auth, game_session as gs, http, js};

impl Shell {
    /// Drain the core's events every 100 ms.
    pub(crate) fn watch_inbox(&mut self, window: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(100)).await;
                if this.update_in(cx, |this, window, cx| this.drain(window, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn drain(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let events: Vec<UiEvent> = std::mem::take(&mut *self.inbox.lock().unwrap());
        if events.is_empty() {
            return;
        }
        for e in events {
            match e {
                UiEvent::Progress(p, m) => {
                    if !m.is_empty() && m != self.progress.1.as_ref() {
                        applog::info(&format!("progress {}%: {m}", p.round()));
                    }
                    self.progress = (p, m.into());
                }
                UiEvent::Log(entry) => {
                    let text = js::or_empty(entry.get("text"));
                    let level = js::or_empty(entry.get("level"));
                    // Until Minecraft is up its lines go here too (the game's own file opens
                    // partway through the launch); after that they're only in xclient-*.log.
                    if self.launching {
                        applog::line(if level.is_empty() { "game" } else { &level }, &format!("game: {text}"));
                    }
                    self.logs.push(&entry);
                }
                UiEvent::LogCleared => self.logs.clear(),
                UiEvent::GameState(s) => {
                    let running = js::truthy(s.get("running"));
                    if running != self.game_running {
                        applog::info(if running { "game state: running" } else { "game state: stopped" });
                    }
                    if running != self.game_running {
                        let p = self.data.profile();
                        crate::discord::in_game(running, &p.name, &p.mc_version, &p.loader);
                        if running {
                            let launch = serde_json::json!({ "mcVersion": p.mc_version, "loader": p.loader });
                            crate::overlay::host::on_game_started(gs::get_game_pid(), &launch);
                        } else {
                            crate::overlay::host::on_game_closed();
                        }
                    }
                    self.game_running = running;
                    if let Some(inc) = s.get("incompatible").filter(|v| v.is_object()) {
                        applog::warn("incompatible mods reported");
                        self.set_incompatible(Some(inc), cx);
                    }
                    if !running && js::truthy(s.get("crashed")) {
                        applog::warn(&format!("game crashed (exit {})", js::or_empty(s.get("exitCode"))));
                        self.logs.crashed = true;
                        self.logs.auto_scroll = true;
                    } else if running {
                        self.logs.crashed = false;
                    }
                    if !self.game_running {
                        self.data = Snapshot::load(&data::app_data());
                    }
                }
                UiEvent::Minimize => {
                    applog::info("minimizing the launcher");
                    window.minimize_window()
                }
                UiEvent::Restore => window.activate_window(),
            }
        }
        cx.notify();
    }

    /// Microsoft sign-in: Microsoft's page in its own window, then Xbox / Minecraft.
    pub fn sign_in(&mut self, cx: &mut Context<Self>) {
        if self.signing_in {
            return;
        }
        self.signing_in = true;
        applog::info("sign-in: opening the Microsoft window");
        self.status = "Opening Microsoft sign-in\u{2026}".into();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let dir = data::app_data().to_string_lossy().into_owned();
            let task = http::runtime().spawn(async move {
                auth::login_with_microsoft(&dir, async || tokio::task::spawn_blocking(crate::login::get_code).await.map_err(|e| e.to_string())?).await
            });
            let result = match task.await {
                Ok(Ok(v)) => v,
                Ok(Err(m)) => json!({ "ok": false, "message": m }),
                Err(e) => json!({ "ok": false, "message": e.to_string() }),
            };
            // Only the outcome and message, never the result itself (it is the account).
            let msg = js::or_empty(result.get("message"));
            if js::truthy(result.get("ok")) {
                applog::info(&format!("sign-in ok: {msg}"));
            } else {
                applog::warn(&format!("sign-in failed: {}", if msg.is_empty() { "cancelled" } else { &msg }));
            }
            let _ = this.update(cx, |this, cx| {
                this.signing_in = false;
                this.data = Snapshot::load(&data::app_data());
                applog::info(if this.data.account.is_some() { "account saved: yes" } else { "account saved: no" });
                this.status = if msg.is_empty() { "Sign-in cancelled".into() } else { msg.into() };
                cx.notify();
            });
        })
        .detach();
    }

    pub fn sign_out(&mut self, cx: &mut Context<Self>) {
        let dir = data::app_data().to_string_lossy().into_owned();
        self.status = match auth::logout_microsoft(&dir) {
            Ok(r) => js::or_empty(r.get("message")).into(),
            Err(e) => e.into(),
        };
        if self.status.is_empty() {
            self.status = "Signed out".into();
        }
        applog::info(&format!("sign-out: {}", self.status));
        self.data = Snapshot::load(&data::app_data());
        cx.notify();
    }

    /// Play (or sign in first), as runLaunch does.
    pub fn play(&mut self, cx: &mut Context<Self>) {
        self.play_join(None, cx)
    }

    /// Play, and with a server, join it straight away (PlayHub's onJoinServer).
    pub fn play_join(&mut self, server: Option<(String, String)>, cx: &mut Context<Self>) {
        if self.launching {
            return;
        }
        if self.data.account.is_none() {
            applog::info("play: not signed in, signing in first");
            self.status = "Sign in with Microsoft before playing".into();
            self.sign_in(cx);
            return;
        }
        let dir = data::app_data();
        let state = xclient_core::launcher_store::load_launcher_state(&dir).unwrap_or(Value::Null);
        let mut payload = game::play_payload(&state, None);
        if let Some((ip, name)) = server {
            payload["serverAddress"] = json!(ip);
            payload["serverName"] = json!(name);
        }
        let p = self.data.profile().clone();
        self.launching = true;
        self.logs.crashed = false;
        self.progress = (2.0, "Launching Minecraft\u{2026}".into());
        self.status = format!("Launching {} \u{b7} MC {} ({})\u{2026}", p.name, p.mc_version, js::or_empty(payload.get("loader"))).into();
        self.page = Page::Logs;
        let enabled = payload.get("library").and_then(Value::as_array).map_or(0, |l| l.iter().filter(|i| js::truthy(i.get("enabled"))).count());
        applog::info(&format!(
            "play: profile {:?}, MC {}, loader {}, memory {}..{}, {enabled} enabled item(s)",
            p.name,
            p.mc_version,
            js::or_empty(payload.get("loader")),
            js::or_empty(payload.get("memoryMin")),
            js::or_empty(payload.get("memoryMax")),
        ));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let app = dir.to_string_lossy().into_owned();
            let deps = Arc::new(RealDeps { app_data: app.clone(), electron: game::electron_dir() });
            let task = http::runtime().spawn(game::launch_minecraft(app, payload, deps));
            let result = task.await.unwrap_or_else(|e| {
                applog::error(&format!("launch task failed: {e}"));
                json!({ "ok": false, "message": e.to_string() })
            });
            let _ = this.update(cx, |this, cx| this.launch_done(&result, cx));
        })
        .detach();
    }

    pub(crate) fn launch_done(&mut self, r: &Value, cx: &mut Context<Self>) {
        self.launching = false;
        self.status = SharedString::from(js::or_empty(r.get("message")));
        let t = |k: &str| js::truthy(r.get(k));
        let flags: Vec<&str> = ["ok", "secondInstance", "cancelled", "needsLogin", "needsJavaDownload", "crashed", "incompatible"].into_iter().filter(|k| t(k)).collect();
        let line = format!("launch finished [{}]: {}", flags.join(", "), self.status);
        if t("ok") {
            applog::info(&line)
        } else {
            applog::warn(&line)
        }
        if t("needsJavaDownload") {
            // Ask first (the Play page shows the question), then Play runs again by itself.
            let major = js::to_number(r.get("javaMajor"));
            let major = if major.is_finite() && major > 0.0 { major as u32 } else { 21 };
            let label = js::or_empty(r.get("javaLabel"));
            let label = if label.is_empty() { format!("Java {major}") } else { label };
            self.settings.java_confirm = Some((major, label));
            self.settings.play_after_java = true;
        }
        if t("secondInstance") || t("cancelled") || t("needsLogin") || t("needsJavaDownload") {
            self.page = Page::Play;
            self.progress = (0.0, "".into());
        } else if t("ok") {
            self.progress = (100.0, "Minecraft started".into());
            self.game_running = true;
        } else if t("crashed") || t("incompatible") {
            if let Some(inc) = r.get("incompatible").filter(|v| v.is_object()) {
                self.set_incompatible(Some(inc), cx);
            }
            self.game_running = false;
            self.logs.crashed = t("crashed");
            self.logs.auto_scroll = true;
        } else {
            self.game_running = gs::is_game_running();
        }
        self.data = Snapshot::load(&data::app_data());
        cx.notify();
    }

    pub fn cancel_launch(&mut self, cx: &mut Context<Self>) {
        self.status = "Cancelling launch\u{2026}".into();
        applog::info("cancel launch pressed");
        let r = gs::cancel_launch();
        let msg = js::or_empty(r.get("message"));
        self.status = if msg.is_empty() { "Launch cancelled".into() } else { msg.into() };
        cx.notify();
    }

    pub fn close_game(&mut self, cx: &mut Context<Self>) {
        applog::info("close game pressed");
        let r = gs::close_game();
        let msg = js::or_empty(r.get("message"));
        if !msg.is_empty() {
            self.status = msg.into();
        }
        self.game_running = gs::is_game_running();
        cx.notify();
    }
}
