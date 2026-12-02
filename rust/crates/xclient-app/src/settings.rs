//! The Settings page (src/components/SettingsView.tsx). First pass: Profiles, Java memory,
//! Custom launch arguments, Game folder and Active profile details. The launch fields are text
//! boxes that save to the active profile shortly after you stop typing.

use crate::data;
use crate::input::{InputEvent, TextInput};
use crate::library;
use crate::mods::{btn, note};
use crate::shell::Shell;
use crate::theme::*;
use gpui::{Context, Entity, FontWeight, IntoElement, SharedString, div, prelude::*, px};
use serde_json::{Value, json};
use xclient_core::js;
use std::time::Duration;

pub const MEMORY_OPTIONS: [u32; 6] = [2, 4, 6, 8, 12, 16];

/// (profile key, label, placeholder, help line) for each launch field, in `TEXT_FIELDS` order.
const LAUNCH_FIELDS: [(&str, &str, &str, &str); 5] = [
    ("javaArgs", "Java arguments", "Enter Java arguments\u{2026}", "Arguments passed to Java when launching Minecraft."),
    ("envVars", "Environment variables", "Enter environment variables\u{2026}", "One KEY=VALUE per line (semicolons work too). Lines starting with # are ignored."),
    ("preLaunchHook", "Pre-launch hook", "Enter pre-launch command\u{2026}", "Runs before the instance starts."),
    ("wrapperCommand", "Wrapper command", "Enter wrapper command\u{2026}", "Command used to wrap the Minecraft launch process."),
    ("postExitHook", "Post-exit hook", "Enter post-exit command\u{2026}", "Runs after Minecraft closes."),
];

pub struct SettingsState {
    pub rename: Entity<TextInput>,
    pub fields: Vec<Entity<TextInput>>,
    /// The profile the boxes currently show.
    pub synced: String,
    generation: u64,
    /// Paste box for "Import a code".
    pub import: Entity<TextInput>,
    /// Custom accent colour box (#rrggbb).
    pub hex: Entity<TextInput>,
    pub rainbow_on: bool,
    /// The exported code, while shown.
    pub share_code: Option<String>,
    pub share_busy: bool,
    /// What Java the profile's Minecraft version needs (get_java_requirement), and for which version.
    pub java: Option<Value>,
    java_for: String,
    /// Start-with-Windows and shortcut states; None until the first check finishes.
    pub(crate) sys: Option<crate::winshell::SysState>,
    sys_busy: bool,
    pub java_busy: bool,
    pub java_progress: (f64, String),
    /// A download waiting for "Download" / "Cancel": (major, label).
    pub java_confirm: Option<(u32, String)>,
    /// Play was blocked on a missing Java: start it again once the download finishes.
    pub play_after_java: bool,
}

impl SettingsState {
    pub fn new(cx: &mut Context<Shell>) -> Self {
        let rename = cx.new(|cx| TextInput::new("Profile name", cx));
        cx.subscribe(&rename, |this: &mut Shell, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Submit) {
                this.rename_active(cx);
            }
        })
        .detach();
        let mut fields = vec![];
        for (i, (_, _, placeholder, _)) in LAUNCH_FIELDS.iter().enumerate() {
            let input = cx.new(|cx| if i == 1 { TextInput::multiline(*placeholder, cx) } else { TextInput::new(*placeholder, cx) });
            cx.subscribe(&input, move |this: &mut Shell, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Changed) {
                    this.save_launch_field(i, cx);
                }
            })
            .detach();
            fields.push(input);
        }
        let import = cx.new(|cx| TextInput::new("Paste a short code (e.g. XSH3USDLZ02)", cx));
        let hex = cx.new(|cx| TextInput::new("#a855f7", cx));
        cx.subscribe(&hex, |this: &mut Shell, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Submit) {
                this.apply_hex(cx);
            }
        })
        .detach();
        Self { rename, fields, synced: String::new(), generation: 0, import, hex, rainbow_on: false, share_code: None, share_busy: false, java: None, java_for: String::new(), sys: None, sys_busy: false, java_busy: false, java_progress: (0.0, String::new()), java_confirm: None, play_after_java: false }
    }
}

/// The game folder: `.xclient` inside the app data (xClientDir).
pub fn game_dir() -> String {
    data::app_data().join(".xclient").to_string_lossy().into_owned()
}

fn now_ms() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as f64).unwrap_or(0.0)
}

impl Shell {
    /// Make the text boxes show the active profile (when it has changed since they were filled).
    pub(crate) fn sync_settings_inputs(&mut self, cx: &mut Context<Self>) {
        let id = self.data.profile().id.clone();
        if self.settings.synced == id {
            return;
        }
        self.settings.synced = id.clone();
        self.settings.generation += 1; // a save for the previous profile is no longer wanted
        let state = crate::mods::load_state();
        let profile = state.get("profiles").and_then(Value::as_array).and_then(|l| l.iter().find(|p| xclient_core::js::or_empty(p.get("id")) == id)).cloned().unwrap_or(Value::Null);
        let name = self.data.profile().name.clone();
        self.settings.rename.update(cx, |i, cx| i.set_text(&name, cx));
        for (i, (key, ..)) in LAUNCH_FIELDS.iter().enumerate() {
            let text = xclient_core::js::or_empty(profile.get(*key));
            self.settings.fields[i].update(cx, |input, cx| input.set_text(&text, cx));
        }
    }

    /// Save a launch field about 400 ms after the last keystroke (at once under test).
    fn save_launch_field(&mut self, i: usize, cx: &mut Context<Self>) {
        self.settings.generation += 1;
        let generation = self.settings.generation;
        let profile = self.settings.synced.clone();
        if cfg!(test) {
            self.write_launch_field(i, &profile, cx);
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(400)).await;
            let _ = this.update(cx, |this, cx| {
                if this.settings.generation == generation {
                    this.write_launch_field(i, &profile, cx);
                }
            });
        })
        .detach();
    }

    fn write_launch_field(&mut self, i: usize, profile: &str, cx: &mut Context<Self>) {
        if self.data.profile().id != profile {
            return;
        }
        let key = LAUNCH_FIELDS[i].0;
        let text = self.settings.fields[i].read(cx).text().to_string();
        let current = {
            let state = crate::mods::load_state();
            state.get("profiles").and_then(Value::as_array).and_then(|l| l.iter().find(|p| xclient_core::js::or_empty(p.get("id")) == profile)).map(|p| xclient_core::js::or_empty(p.get(key))).unwrap_or_default()
        };
        if current == text {
            return;
        }
        if let Err(e) = self.edit_state(|st| library::set_profile_field(st, key, json!(text))) {
            self.status = e.into();
        }
        cx.notify();
    }

    pub(crate) fn rename_active(&mut self, cx: &mut Context<Self>) {
        let name = self.settings.rename.read(cx).text().trim().to_string();
        let id = self.data.profile().id.clone();
        self.status = match self.edit_state(|st| library::rename_profile(st, &id, &name)) {
            Ok(true) => format!("Renamed profile to {name}").into(),
            Ok(false) => "Type a name first".into(),
            Err(e) => e.into(),
        };
        cx.notify();
    }

    fn create_profile(&mut self, cx: &mut Context<Self>) {
        self.status = match self.edit_state(|st| library::create_profile(st, None, false, now_ms())) {
            Ok(Some(_)) => "Created a blank profile. Turn on the mods you want for it".into(),
            Ok(None) => "There is no profile to copy yet".into(),
            Err(e) => e.into(),
        };
        cx.notify();
    }

    fn duplicate_profile(&mut self, cx: &mut Context<Self>) {
        let name = self.data.profile().name.clone();
        self.status = match self.edit_state(|st| library::duplicate_profile(st, now_ms())) {
            Ok(Some(_)) => format!("Duplicated {name} (kept enabled mods)").into(),
            Ok(None) => "There is no profile to copy yet".into(),
            Err(e) => e.into(),
        };
        cx.notify();
    }

    fn delete_profile(&mut self, cx: &mut Context<Self>) {
        let (id, name) = (self.data.profile().id.clone(), self.data.profile().name.clone());
        self.status = match self.edit_state(|st| library::delete_profile(st, &id)) {
            Ok(true) => format!("Deleted profile {name}").into(),
            Ok(false) => "Keep at least one profile".into(),
            Err(e) => e.into(),
        };
        cx.notify();
    }

    /// Local only: save it; turning it on also rewrites the Cape Provider config (the lock-down's
    /// part that matters without Discord, which isn't in the native app yet).
    fn set_local_only(&mut self, on: bool, cx: &mut Context<Self>) {
        let app = data::app_data();
        self.status = match xclient_core::privacy::save_privacy(Some(&app), Some(&json!({ "localOnly": on }))) {
            Err(e) => e.into(),
            Ok(next) => {
                let locked = next["localOnly"] != Value::Bool(false);
                if locked {
                    crate::discord::set_enabled(false);
                    let _ = xclient_core::cape_provider::write_cape_provider_config(&game_dir());
                    "Local only is on, so Discord stays off. Share codes and your cape still work for other X Client players.".into()
                } else {
                    "Local only is off, so Discord can share your activity. Share codes and capes were already available.".into()
                }
            }
        };
        crate::applog::info(&self.status);
        cx.notify();
    }

    /// Apply the custom hex box (#rgb or #rrggbb).
    fn apply_hex(&mut self, cx: &mut Context<Self>) {
        let text = self.settings.hex.read(cx).text().trim().to_string();
        let text = if text.starts_with('#') { text } else { format!("#{text}") };
        let norm = xclient_core::appearance::normalize_hex(Some(&json!(text)));
        // normalize_hex answers the default for junk, so only accept what was really a colour
        let ok = text.len() == 7 || text.len() == 4;
        if !ok || !text[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
            self.status = "Type a colour like #22c55e".into();
            cx.notify();
            return;
        }
        self.set_accent(&norm, cx);
    }

    /// Rainbow accent: the colour cycles while it is on (saved as accentMode "rainbow").
    pub(crate) fn set_rainbow(&mut self, on: bool, cx: &mut Context<Self>) {
        xclient_core::appearance::save_appearance(&data::app_data(), Some(&json!({ "accentMode": if on { "rainbow" } else { "solid" } })));
        if on {
            self.start_rainbow(cx);
            self.status = "Rainbow accent on".into();
        } else {
            self.settings.rainbow_on = false;
            let hex = xclient_core::appearance::load_appearance(&data::app_data())["accentColor"].as_str().unwrap_or("#a855f7").to_string();
            crate::theme::set_accent_hex(&hex);
            self.status = "Rainbow accent off".into();
        }
        cx.notify();
    }

    pub(crate) fn start_rainbow(&mut self, cx: &mut Context<Self>) {
        if self.settings.rainbow_on || cfg!(test) {
            self.settings.rainbow_on = !cfg!(test);
            return;
        }
        self.settings.rainbow_on = true;
        cx.spawn(async move |this, cx| {
            let t0 = std::time::Instant::now();
            loop {
                cx.background_executor().timer(std::time::Duration::from_millis(90)).await;
                let hue = (t0.elapsed().as_secs_f32() * 40.0) % 360.0;
                let alive = this
                    .update(cx, |s, cx| {
                        if !s.settings.rainbow_on {
                            return false;
                        }
                        crate::theme::set_accent_hex(&crate::theme::hsl_hex(hue, 0.85, 0.6));
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !alive {
                    break;
                }
            }
        })
        .detach();
    }

    fn set_ui_scale(&mut self, v: u32, cx: &mut Context<Self>) {
        xclient_core::appearance::save_appearance(&data::app_data(), Some(&json!({ "uiScale": v })));
        self.status = format!("UI scale saved ({v}%)").into();
        cx.notify();
    }

    fn set_accent(&mut self, hex: &str, cx: &mut Context<Self>) {
        self.settings.rainbow_on = false;
        xclient_core::appearance::save_appearance(&data::app_data(), Some(&json!({ "accentColor": hex, "accentMode": "solid" })));
        crate::theme::set_accent_hex(hex);
        self.status = "Accent colour saved".into();
        cx.notify();
    }

    /// Show "Playing X Client" on Discord (not while Local only is on).
    fn set_discord(&mut self, on: bool, cx: &mut Context<Self>) {
        let st = crate::discord::set_enabled(on);
        self.status = match (st["enabled"] == Value::Bool(true), st["connected"] == Value::Bool(true)) {
            (true, true) => "Discord activity connected. Your Discord profile shows Playing X Client".into(),
            (true, false) => "Discord activity enabled. Waiting for the Discord app…".into(),
            (false, _) if st["localOnly"] == Value::Bool(true) => "Discord stays off while Local only is on".into(),
            (false, _) => "Discord activity turned off".into(),
        };
        crate::applog::info(&self.status);
        cx.notify();
    }

    fn set_military_time(&mut self, on: bool, cx: &mut Context<Self>) {
        xclient_core::appearance::save_appearance(&data::app_data(), Some(&json!({ "militaryTime": on })));
        self.logs.military = on;
        self.status = if on { "24-hour clock on".into() } else { "24-hour clock off".into() };
        cx.notify();
    }

    /// Turn the custom crosshair on/off, or merge a change into its settings (same file the game reads).
    fn set_crosshair(&mut self, enabled: Option<bool>, patch: Value, cx: &mut Context<Self>) {
        let (_, prefs) = crosshair_load();
        let mut merged = prefs.as_object().cloned().unwrap_or_default();
        if let Some(p) = patch.as_object() {
            for (k, v) in p {
                merged.insert(k.clone(), v.clone());
            }
        }
        // Style / size tweaks turn the crosshair on, like the React page.
        let on = enabled.or(if patch.as_object().is_some_and(|p| !p.is_empty()) { Some(true) } else { None });
        crosshair_save(on, &xclient_core::mod_menu::normalize_crosshair_prefs(&Value::Object(merged)));
        self.status = match enabled {
            Some(true) => "Custom crosshair enabled".into(),
            Some(false) => "Custom crosshair disabled".into(),
            None => "Crosshair settings saved".into(),
        };
        cx.notify();
    }

    /// Copy share code / Show code: publish the active profile, then copy and/or show the code.
    fn export_code(&mut self, copy: bool, cx: &mut Context<Self>) {
        if self.settings.share_busy {
            return;
        }
        let Some(pack) = crate::share::build_pack(&crate::mods::load_state(), now_ms()) else { return };
        self.settings.share_busy = true;
        cx.notify();
        let name = self.data.profile().name.clone();
        if cfg!(test) {
            return; // tests call finish_export themselves
        }
        let body = pack.to_string();
        cx.spawn(async move |this, cx| {
            let task = xclient_core::http::runtime().spawn(crate::game::off_thread(
                move || async move { xclient_core::profile_share::publish_share(Some(&json!({ "body": body }))).await },
                Err,
            ));
            let r = task.await.unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |this, cx| {
                let code = match r {
                    Ok(v) if js::truthy(v.get("ok")) => crate::share::paste_id_to_code(&js::or_empty(v.get("pasteId"))),
                    Ok(v) => Err(js::or_empty(v.get("message"))),
                    Err(e) => Err(e),
                };
                this.finish_export(code, copy, &name, cx);
            });
        })
        .detach();
    }

    pub(crate) fn finish_export(&mut self, code: Result<String, String>, copy: bool, name: &str, cx: &mut Context<Self>) {
        self.settings.share_busy = false;
        match code {
            Ok(code) => {
                if copy {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(code.clone()));
                    self.status = format!("Copied {code} for {name}").into();
                } else {
                    self.status = format!("Code {code} for {name}").into();
                }
                self.settings.share_code = Some(code);
            }
            Err(e) => {
                crate::applog::warn(&format!("share export failed: {e}"));
                self.settings.share_code = None;
                self.status = "Could not create a short share code. Check your internet and try again.".into();
            }
        }
        cx.notify();
    }

    fn import_code(&mut self, cx: &mut Context<Self>) {
        let raw = self.settings.import.read(cx).text().to_string();
        if raw.trim().is_empty() || self.settings.share_busy {
            return;
        }
        match crate::share::resolve(&raw) {
            Err(e) => self.status = e.into(),
            Ok(crate::share::Resolved::Pack(pack)) => self.finish_import(Ok(pack), cx),
            Ok(crate::share::Resolved::PasteId(id)) => {
                self.settings.share_busy = true;
                cx.notify();
                if cfg!(test) {
                    return;
                }
                cx.spawn(async move |this, cx| {
                    let task = xclient_core::http::runtime().spawn(crate::game::off_thread(
                        move || async move { xclient_core::profile_share::fetch_share(Some(&json!({ "pasteId": id }))).await },
                        Err,
                    ));
                    let r = task.await.unwrap_or_else(|e| Err(e.to_string()));
                    let _ = this.update(cx, |this, cx| {
                        let pack = match r {
                            Ok(v) if js::truthy(v.get("ok")) => serde_json::from_str::<Value>(&js::or_empty(v.get("text"))).map_err(|_| "Share code payload is invalid.".to_string()).and_then(|p| crate::share::assert_pack(&p)),
                            Ok(v) => Err(js::or_empty(v.get("message"))),
                            Err(e) => Err(e),
                        };
                        this.finish_import(pack, cx);
                    });
                })
                .detach();
            }
        }
        cx.notify();
    }

    pub(crate) fn finish_import(&mut self, pack: Result<Value, String>, cx: &mut Context<Self>) {
        self.settings.share_busy = false;
        self.status = match pack {
            Err(e) => e.into(),
            Ok(pack) => match self.edit_state(|st| crate::share::import_pack(st, &pack, now_ms())) {
                Ok(Some(got)) => {
                    self.settings.import.update(cx, |i, cx| i.set_text("", cx));
                    self.settings.share_code = None;
                    format!("Imported \u{201c}{}\u{201d} \u{b7} {} item(s){}", got.name, got.items, if got.local_only > 0 { format!(" \u{b7} {} local file(s) may need re-adding", got.local_only) } else { String::new() }).into()
                }
                Ok(None) => "Could not import that code".into(),
                Err(e) => e.into(),
            },
        };
        crate::applog::info(&self.status);
        cx.notify();
    }

    /// Switch or remove a saved Microsoft account (the core's rules and messages).
    fn account_action(&mut self, remove: bool, uuid: String, cx: &mut Context<Self>) {
        let app = data::app_data().to_string_lossy().into_owned();
        let id = json!(uuid);
        let r = if remove { xclient_core::auth::remove_account(&app, Some(&id)) } else { xclient_core::auth::switch_account(&app, Some(&id)) };
        self.status = match r {
            Ok(v) => js::or_empty(v.get("message")).into(),
            Err(e) => e.into(),
        };
        crate::applog::info(&format!("account {}: {}", if remove { "remove" } else { "switch" }, self.status));
        self.data = crate::data::Snapshot::load(&data::app_data());
        cx.notify();
    }

    /// One FPS Boost switch; the core saves it and parks / applies what it must right away.
    fn set_fps_boost(&mut self, key: &'static str, value: bool, cx: &mut Context<Self>) {
        let app = data::app_data().to_string_lossy().into_owned();
        let info = xclient_core::performance::save_settings(&app, &json!({ key: value }));
        let on = |k: &str| info.get(k) != Some(&Value::Bool(false));
        let parked = info["applied"]["parkedMods"].as_array().map_or(0, Vec::len);
        self.status = match key {
            "enabled" if info["enabled"] == true => "FPS Boost on. Settings apply the next time you Play".into(),
            "enabled" if parked > 0 => format!("FPS Boost off. Removed {parked} performance mod(s) from the mods folder").into(),
            "enabled" => "FPS Boost off. Using vanilla launch settings".into(),
            "installPerfMods" if on("installPerfMods") && on("enabled") => "Performance mods on. The Sodium pack installs the next time you Play".into(),
            "installPerfMods" if parked > 0 => format!("Performance mods off. Removed {parked} mod(s)").into(),
            "installPerfMods" => "Performance mods off".into(),
            _ => "FPS Boost settings saved".into(),
        };
        crate::applog::info(&self.status);
        cx.notify();
    }

    /// Look up the Java this profile needs (off the UI thread: the system search runs java).
    /// Check Start with Windows and the shortcuts off the UI thread.
    fn refresh_sys(&mut self, cx: &mut Context<Self>) {
        if self.settings.sys_busy {
            return;
        }
        if cfg!(test) {
            self.settings.sys = Some(crate::winshell::load());
            return;
        }
        self.settings.sys_busy = true;
        cx.spawn(async move |this, cx| {
            let st = cx.background_executor().spawn(async { crate::winshell::load() }).await;
            let _ = this.update(cx, |this, cx| {
                this.settings.sys = Some(st);
                this.settings.sys_busy = false;
                cx.notify();
            });
        })
        .detach();
    }

    /// Turn Start with Windows (which = "startup") or a shortcut ("desktop" / "startMenu") on or off.
    fn set_sys(&mut self, which: &'static str, on: bool, cx: &mut Context<Self>) {
        let r = if which == "startup" { crate::winshell::set_startup(on) } else { crate::winshell::set_shortcut(which, on) };
        let what = match which {
            "startup" => "Start with Windows",
            "desktop" => "Desktop shortcut",
            _ => "Start menu shortcut",
        };
        self.status = match r {
            Ok(()) => format!("{what} {}", if on { "on" } else { "off" }).into(),
            Err(e) => format!("{what}: {e}").into(),
        };
        crate::applog::info(&self.status);
        self.settings.sys = None;
        self.refresh_sys(cx);
        cx.notify();
    }

    pub(crate) fn refresh_java(&mut self, cx: &mut Context<Self>) {
        let mc = self.data.profile().mc_version.clone();
        self.settings.java_for = mc.clone();
        let app = data::app_data().to_string_lossy().into_owned();
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
        if cfg!(test) {
            self.settings.java = xclient_core::java_runtime::get_java_requirement(&app, Some(&json!(mc)), &pf, None).ok();
            return;
        }
        cx.spawn(async move |this, cx| {
            let mc2 = mc.clone();
            let found = cx
                .background_executor()
                .spawn(async move {
                    let find = |major: i64| json!(xclient_core::launch_env::find_java(major as u32));
                    xclient_core::java_runtime::get_java_requirement(&app, Some(&json!(mc2)), &pf, Some(&find)).ok()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.settings.java_for == mc {
                    this.settings.java = found;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Download one Java runtime (the user has said yes), showing its progress.
    fn download_java(&mut self, major: u32, label: String, cx: &mut Context<Self>) {
        self.settings.java_confirm = None;
        if self.settings.java_busy {
            return;
        }
        self.settings.java_busy = true;
        self.settings.java_progress = (0.0, format!("Looking up {label}\u{2026}"));
        self.status = format!("Downloading {label}\u{2026}").into();
        crate::applog::info(&self.status);
        cx.notify();
        if cfg!(test) {
            return;
        }
        let shared = std::sync::Arc::new(std::sync::Mutex::new((0.0f64, String::new())));
        let finished = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (shared2, finished2) = (shared.clone(), finished.clone());
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(250)).await;
                if finished2.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                let (pct, msg) = shared2.lock().map(|g| g.clone()).unwrap_or_default();
                if this.update(cx, |this, cx| {
                    this.settings.java_progress = (pct, msg);
                    cx.notify();
                }).is_err() {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let app = data::app_data().to_string_lossy().into_owned();
            let task = xclient_core::http::runtime().spawn(crate::game::off_thread(
                move || async move {
                    let log = |l: String| xclient_core::game_log::log(&l, "info");
                    let progress = |p: Value| {
                        if let Ok(mut g) = shared.lock() {
                            *g = (js::to_number(p.get("percent")), js::or_empty(p.get("message")));
                        }
                    };
                    xclient_core::java_runtime::install_java_runtime(&app, Some(major as f64), &log, &progress).await
                },
                Err,
            ));
            let r = task.await.unwrap_or_else(|e| Err(e.to_string()));
            finished.store(true, std::sync::atomic::Ordering::Relaxed);
            let _ = this.update(cx, |this, cx| {
                this.settings.java_busy = false;
                let ok = r.is_ok();
                this.status = match r {
                    Ok(v) => js::or_empty(v.get("message")).into(),
                    Err(e) => e.into(),
                };
                if ok && std::mem::take(&mut this.settings.play_after_java) {
                    crate::applog::info("java ready, starting Play again");
                    this.play(cx);
                }
                this.settings.play_after_java &= ok;
                crate::applog::info(&this.status);
                this.refresh_java(cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn set_memory(&mut self, gb: u32, cx: &mut Context<Self>) {
        self.status = match self.edit_state(|st| library::set_profile_field(st, "memoryMaxGb", json!(gb))) {
            Ok(_) => format!("Memory set to {gb} GB").into(),
            Err(e) => e.into(),
        };
        cx.notify();
    }
}

fn crosshair_file() -> std::path::PathBuf {
    data::app_data().join(".xclient").join("mod-menu.json")
}

/// (enabled, normalized prefs) from mod-menu.json.
fn crosshair_load() -> (bool, Value) {
    let raw: Value = std::fs::read_to_string(crosshair_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
    let src = if raw["crosshairPrefs"].is_object() { &raw["crosshairPrefs"] } else { &raw["crosshair"] };
    let prefs = xclient_core::mod_menu::normalize_crosshair_prefs(if src.is_object() { src } else { &Value::Null });
    (raw["crosshair"] == Value::Bool(true), prefs)
}

/// Whether an in-game feature switch (mod-menu.json) is on.
pub fn live_feature_on(id: &str) -> bool {
    let raw: Value = std::fs::read_to_string(crosshair_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
    raw[id] == Value::Bool(true)
}

/// Turn an in-game feature on or off in mod-menu.json (the game reads it live), leaving the other keys alone.
pub fn set_live_feature(id: &str, on: bool) {
    let file = crosshair_file();
    let mut raw: Value = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
    if !raw.is_object() {
        raw = json!({});
    }
    raw[id] = json!(on);
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&file, js::stringify(&raw, 2));
}

/// Write only the crosshair keys, leaving the rest of mod-menu.json alone.
fn crosshair_save(enabled: Option<bool>, prefs: &Value) {
    let file = crosshair_file();
    let mut raw: Value = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
    if !raw.is_object() {
        raw = json!({});
    }
    if let Some(on) = enabled {
        raw["crosshair"] = json!(on);
    }
    raw["crosshairPrefs"] = prefs.clone();
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&file, js::stringify(&raw, 2));
}

const ACCENTS: [(&str, &str); 7] = [("#a855f7", "Purple"), ("#3b82f6", "Blue"), ("#22d3ee", "Cyan"), ("#34d399", "Green"), ("#f59e0b", "Amber"), ("#f43f5e", "Rose"), ("#e5e7eb", "White")];
const XH_STYLES: [(&str, &str); 8] = [("cross", "Cross"), ("dot", "Dot"), ("circle", "Circle"), ("crossdot", "Cross + dot"), ("box", "Box"), ("arrow", "Arrow"), ("tshape", "T-shape"), ("xcross", "X")];
const XH_COLORS: [(&str, &str); 7] = [("accent", "Accent"), ("#ffffff", "White"), ("#ff3b30", "Red"), ("#34c759", "Green"), ("#0a84ff", "Blue"), ("#ffd60a", "Yellow"), ("#000000", "Black")];

pub(crate) fn section(title: &'static str, about: &'static str) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .gap(px(10.))
        .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(title))
        .child(div().text_size(px(12.)).line_height(px(18.)).text_color(text_dim()).child(about))
}

pub(crate) fn card() -> gpui::Div {
    div().flex().flex_col().gap(px(14.)).p(px(16.)).rounded(px(8.)).bg(bg_panel()).border_1().border_color(line_subtle())
}

pub(crate) fn row_copy(title: impl Into<SharedString>, sub: impl Into<SharedString>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .min_w_0()
        .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(title.into()))
        .child(div().text_size(px(12.)).text_color(text_dim()).child(sub.into()))
}

pub(crate) fn chip(id: SharedString, label: impl Into<SharedString>, on: bool) -> gpui::Stateful<gpui::Div> {
    let sel = id.to_string();
    div()
        .id(id)
        .debug_selector(move || sel.clone())
        .flex_none()
        .px(px(12.))
        .py(px(6.))
        .rounded(px(6.))
        .text_size(px(12.))
        .cursor_pointer()
        .border_1()
        .when(on, |d| d.bg(accent_soft()).border_color(accent()).text_color(text()))
        .when(!on, |d| d.border_color(line()).text_color(text_dim()).hover(|s| s.bg(bg_hover())))
        .child(label.into())
}

/// The On / Off button of a toggle row.
pub(crate) fn toggle(id: &'static str, on: bool) -> gpui::Stateful<gpui::Div> {
    btn(id.into(), if on { "On" } else { "Off" }, on, false)
}

fn stat_owned(label: String, value: String) -> impl IntoElement {
    div().flex().justify_between().text_size(px(13.)).child(div().text_color(text_dim()).child(label)).child(div().child(value))
}

fn stat(label: &'static str, value: String) -> impl IntoElement {
    div()
        .flex()
        .justify_between()
        .text_size(px(13.))
        .child(div().text_color(text_dim()).child(label))
        .child(div().child(value))
}

/// The "Download Java?" question and the download's progress bar (empty when neither applies).
/// Shown in Settings and, when Play needs a runtime, on the Play page.
pub fn java_dialog(shell: &Shell, cx: &mut Context<Shell>) -> gpui::Div {
    let mut out = div().flex().flex_col().gap(px(8.));
    if let Some((major, label)) = shell.settings.java_confirm.clone() {
        let l2 = label.clone();
        out = out.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .p(px(12.))
                .rounded(px(6.))
                .bg(bg_elevated())
                .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(format!("Download {label} into X Client?")))
                .child(note("It installs under %AppData%\\.xclient\\runtime and is only used by this launcher."))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(btn("java-confirm-yes".into(), "Download", true, false).on_click(cx.listener(move |this, _, _, cx| this.download_java(major, l2.clone(), cx))))
                        .child(btn("java-confirm-no".into(), "Cancel", false, false).on_click(cx.listener(|this, _, _, cx| {
                            this.settings.java_confirm = None;
                            this.settings.play_after_java = false;
                            cx.notify();
                        }))),
                ),
        );
    }
    if shell.settings.java_busy {
        let (pct, msg) = shell.settings.java_progress.clone();
        let pct = pct.clamp(0.0, 100.0);
        out = out.child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(div().h(px(6.)).w_full().rounded(px(3.)).bg(bg_elevated()).child(div().h_full().rounded(px(3.)).bg(accent()).w(gpui::relative((pct / 100.0) as f32))))
                .child(div().flex().justify_between().text_size(px(12.)).text_color(text_dim()).child(if msg.is_empty() { "Downloading…".to_string() } else { msg }).child(format!("{}%", pct.round()))),
        );
    }
    out
}

pub fn render(shell: &mut Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    shell.sync_settings_inputs(cx);
    if shell.settings.java_for != shell.data.profile().mc_version {
        shell.refresh_java(cx);
    }
    let profile = shell.data.profile().clone();
    let state = crate::mods::load_state();
    let active = state.get("profiles").and_then(Value::as_array).and_then(|l| l.iter().find(|p| xclient_core::js::or_empty(p.get("id")) == profile.id)).cloned().unwrap_or(Value::Null);
    let owned = active.get("ownedIds").and_then(Value::as_array).map(Vec::len);
    let enabled = profile.enabled.len();
    let owned_count = owned.unwrap_or(enabled);

    // Privacy
    let local_only = xclient_core::privacy::is_local_only(Some(&data::app_data()));
    let privacy = section("Privacy", "Keep X Client on this PC. Microsoft sign-in still works so you can play. Custom capes still show to other people using X Client.").child(
        card().child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(div().min_w_0().child(row_copy(
                    "Local only",
                    if local_only {
                        "Discord stays off. Copy share code still sends that profile to a friend. Your cape still uploads so other X Client players can see it in-game."
                    } else {
                        "Discord activity can send extra data off this PC. Share codes and capes are shared when you use them."
                    },
                )))
                .child(toggle("settings-local-only", local_only).on_click(cx.listener(move |this, _, _, cx| this.set_local_only(!local_only, cx)))),
        ),
    );

    // Appearance (the 24-hour clock; scale and accent colour aren't in the native app yet)
    let military = xclient_core::appearance::load_appearance(&data::app_data())["militaryTime"] == Value::Bool(true);
    let cur_accent = xclient_core::appearance::load_appearance(&data::app_data())["accentColor"].as_str().unwrap_or("#a855f7").to_string();
    let mut accents = div().flex().flex_wrap().gap(px(8.));
    for (hex, label) in ACCENTS {
        accents = accents.child(chip(format!("accent-{}", hex.trim_start_matches('#')).into(), label, cur_accent == hex).on_click(cx.listener(move |this, _, _, cx| this.set_accent(hex, cx))));
    }
    let ap = xclient_core::appearance::load_appearance(&data::app_data());
    let rainbow = ap["accentMode"] == "rainbow";
    let ui_scale = ap["uiScale"].as_u64().unwrap_or(100) as u32;
    let mut scales = div().flex().flex_wrap().gap(px(8.));
    for v in [75u32, 90, 100, 110, 125] {
        scales = scales.child(chip(format!("scale-{v}").into(), format!("{v}%"), ui_scale == v).on_click(cx.listener(move |this, _, _, cx| this.set_ui_scale(v, cx))));
    }
    let appearance = section("Appearance", "Launcher chrome, accent, and how big the in-game HUD is.").child(
        card().child(row_copy("Accent colour", "Buttons, highlights and the active page.")).child(accents).child(
            div().flex().items_center().gap(px(8.)).child(div().w(px(160.)).child(shell.settings.hex.clone())).child(btn("accent-hex-apply".into(), "Use colour", false, false).on_click(cx.listener(|this, _, _, cx| this.apply_hex(cx)))),
        ).child(
            div().flex().items_center().justify_between().gap(px(12.)).child(div().min_w_0().child(row_copy("Rainbow accent", "The accent colour slowly cycles through the spectrum.")))
                .child(toggle("settings-rainbow", rainbow).on_click(cx.listener(move |this, _, _, cx| this.set_rainbow(!rainbow, cx)))),
        ).child(row_copy("UI scale", "Saved with your appearance (the launcher window does not resize yet).")).child(scales).child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(div().min_w_0().child(row_copy("24-hour clock", "HUD and launcher clock use 14:05 instead of 2:05 PM.")))
                .child(toggle("settings-military", military).on_click(cx.listener(move |this, _, _, cx| this.set_military_time(!military, cx)))),
        ),
    );

    // Profiles
    let mut chips = div().flex().flex_wrap().gap(px(8.));
    for (i, p) in shell.data.profiles.iter().enumerate() {
        chips = chips.child(chip(format!("settings-profile-{i}").into(), p.name.clone(), i == shell.data.active).on_click(cx.listener(move |this, _, _, cx| {
            this.select_profile(i, cx);
            let name = this.data.profile().name.clone();
            this.status = format!("Switched to {name}").into();
        })));
    }
    let many = shell.data.profiles.len() > 1;
    let profiles = section("Profiles", "Each profile has its own enabled mods and resource packs. New profiles start blank; your other profiles keep what you already enabled.").child(
        card()
            .child(row_copy("Active profile", format!("{owned_count} mod/pack{} on this profile \u{b7} {enabled} enabled", if owned_count == 1 { "" } else { "s" })))
            .child(chips)
            .child(div().h(px(1.)).bg(line_subtle()))
            .child(row_copy("Rename", "Display name for the active profile."))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(div().w(px(260.)).child(shell.settings.rename.clone()))
                    .child(btn("settings-rename".into(), "Save", false, false).on_click(cx.listener(|this, _, _, cx| this.rename_active(cx)))),
            )
            .child(div().h(px(1.)).bg(line_subtle()))
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .child(btn("settings-new-profile".into(), "New profile", true, false).on_click(cx.listener(|this, _, _, cx| this.create_profile(cx))))
                    .child(btn("settings-duplicate".into(), "Duplicate", false, false).on_click(cx.listener(|this, _, _, cx| this.duplicate_profile(cx))))
                    .child(div().when(!many, |d| d.opacity(0.4)).child(btn("settings-delete".into(), "Delete", false, true).on_click(cx.listener(move |this, _, _, cx| {
                        if many {
                            this.delete_profile(cx);
                        }
                    })))),
            ),
    );

    // Microsoft accounts
    let info = xclient_core::auth::get_account_info(&data::app_data().to_string_lossy());
    let accounts: Vec<Value> = info.get("accounts").and_then(Value::as_array).cloned().unwrap_or_default();
    for a in &accounts {
        shell.ensure_avatar(&js::or_empty(a.get("uuid")), &js::or_empty(a.get("name")), cx);
    }
    let mut acct = card();
    if accounts.is_empty() {
        acct = acct.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(div().min_w_0().child(row_copy("No accounts signed in", "Add a Microsoft account that owns Minecraft: Java Edition.")))
                .child(btn("settings-sign-in".into(), if shell.signing_in { "Opening\u{2026}" } else { "Sign in" }, true, false).on_click(cx.listener(|this, _, _, cx| this.sign_in(cx)))),
        );
    } else {
        for (i, a) in accounts.iter().enumerate() {
            let (name, uuid, active) = (js::or_empty(a.get("name")), js::or_empty(a.get("uuid")), a.get("active") == Some(&Value::Bool(true)));
            let (u1, u2) = (uuid.clone(), uuid.clone());
            let mut actions = div().flex().gap(px(8.));
            if !active {
                actions = actions.child(btn(format!("account-switch-{i}").into(), "Switch", true, false).on_click(cx.listener(move |this, _, _, cx| this.account_action(false, u1.clone(), cx))));
            }
            actions = actions.child(btn(format!("account-remove-{i}").into(), "Remove", false, true).on_click(cx.listener(move |this, _, _, cx| this.account_action(true, u2.clone(), cx))));
            acct = acct.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(match shell.mods.icons.get(&format!("avatar:{uuid}")).cloned().flatten() {
                        Some(p) => gpui::img(p).flex_none().size(px(40.)).rounded(px(6.)).into_any_element(),
                        None => div().flex_none().size(px(40.)).rounded(px(6.)).bg(if active { accent_soft() } else { bg_elevated() }).flex().items_center().justify_center().font_weight(FontWeight::BOLD).child(name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()).into_any_element(),
                    })
                    .child(div().flex_1().min_w_0().child(row_copy(format!("{name}{}", if active { " \u{b7} Active" } else { "" }), "Microsoft \u{b7} Java Edition")))
                    .child(actions),
            );
        }
        acct = acct.child(div().flex().child(btn("settings-add-account".into(), if shell.signing_in { "Opening Microsoft\u{2026}" } else { "Add account" }, false, false).on_click(cx.listener(|this, _, _, cx| this.sign_in(cx)))));
    }
    let accounts_section = section("Microsoft accounts", "Save multiple Minecraft accounts and switch who you play as.").child(acct);

    // Share profile code
    let busy = shell.settings.share_busy;
    let shown = shell.settings.share_code.clone();
    let mut share_card = card()
        .child(row_copy(
            format!("Export \u{201c}{}\u{201d}", profile.name),
            format!("Includes {owned_count} item{} from this profile. Local files need to be re-added on their PC.", if owned_count == 1 { "" } else { "s" }),
        ))
        .child(
            div()
                .flex()
                .gap(px(8.))
                .child(btn("settings-copy-code".into(), if busy { "Working\u{2026}" } else { "Copy share code" }, true, false).on_click(cx.listener(|this, _, _, cx| this.export_code(true, cx))))
                .child(btn("settings-show-code".into(), if shown.is_some() { "Hide code" } else { "Show code" }, false, false).on_click(cx.listener(|this, _, _, cx| {
                    if this.settings.share_code.take().is_some() {
                        this.status = "Share code hidden".into();
                        cx.notify();
                    } else {
                        this.export_code(false, cx);
                    }
                }))),
        );
    if let Some(code) = shown {
        share_card = share_card.child(div().id("settings-code").debug_selector(|| "settings-code".into()).px(px(10.)).py(px(8.)).rounded(px(6.)).bg(bg_void()).border_1().border_color(line()).text_size(px(13.)).child(code));
    }
    let share_card = share_card
        .child(div().h(px(1.)).bg(line_subtle()))
        .child(row_copy("Import a code", "Creates a new profile and enables the shared mods on it."))
        .child(shell.settings.import.clone())
        .child(div().flex().child(btn("settings-import".into(), if busy { "Importing\u{2026}" } else { "Import profile" }, true, false).on_click(cx.listener(|this, _, _, cx| this.import_code(cx)))));
    let share = section("Share profile code", "Export the active profile as a short code (about 10 to 15 characters) you can send to friends. They paste it here to import your version, loader, RAM, and mods list.").child(share_card);

    // Java runtimes
    let java = shell.settings.java.clone();
    let busy_java = shell.settings.java_busy;
    let mc = profile.mc_version.clone();
    let (needed_text, needs_download, need_major, need_label) = match &java {
        None => (format!("Checking Java for Minecraft {mc}\u{2026}"), false, 0, String::new()),
        Some(j) => {
            let label = js::or_empty(j.get("label"));
            let ready = j.get("ready") == Some(&Value::Bool(true));
            let tail = if ready { if js::truthy(j.get("localJava")) { " \u{b7} installed locally" } else { " \u{b7} found on this PC" } } else { " \u{b7} not installed yet" };
            (format!("{label} for Minecraft {mc}{tail}"), !ready, js::to_number(j.get("major")) as u32, label)
        }
    };
    let installed: Vec<Value> = java.as_ref().and_then(|j| j.get("installed")).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut jcard = card().child(row_copy("Needed for this profile", needed_text));
    if needs_download && !busy_java {
        let l = need_label.clone();
        jcard = jcard.child(div().flex().child(btn("java-need-download".into(), format!("Download {need_label}"), true, false).on_click(cx.listener(move |this, _, _, cx| {
            this.settings.java_confirm = Some((need_major, l.clone()));
            cx.notify();
        }))));
    }
    jcard = jcard.child(java_dialog(shell, cx));
    jcard = jcard.child(div().h(px(1.)).bg(line_subtle())).child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("Installed locally"));
    if installed.is_empty() {
        jcard = jcard.child(note("None yet. Play will ask to download one when needed."));
    } else {
        for rt in &installed {
            jcard = jcard.child(stat_owned(js::or_empty(rt.get("label")), "Ready".into()));
        }
    }
    jcard = jcard.child(div().h(px(1.)).bg(line_subtle())).child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("Download other versions"));
    let mut other = div().flex().flex_wrap().gap(px(8.));
    for (major, label) in [(8u32, "Java 8"), (17, "Java 17"), (21, "Java 21"), (25, "Java 25")] {
        let have = installed.iter().any(|r| js::to_number(r.get("major")) as u32 == major || js::or_empty(r.get("label")) == label);
        let usable = !busy_java && !have;
        other = other.child(div().when(!usable, |d| d.opacity(0.4)).child(btn(format!("java-get-{major}").into(), if have { format!("{label} installed") } else { format!("Get {label}") }, false, false).on_click(cx.listener(move |this, _, _, cx| {
            if usable {
                this.settings.java_confirm = Some((major, label.to_string()));
                cx.notify();
            }
        }))));
    }
    let java_section = section("Java runtimes", "X Client downloads Java into %AppData%\\.xclient\\runtime when a version is missing. You'll always be asked before a download starts.").child(jcard.child(other));

    // FPS Boost
    let fps = xclient_core::performance::load_settings(&data::app_data().to_string_lossy());
    let fps_on = |k: &str| fps.get(k) == Some(&Value::Bool(true));
    let boost = fps_on("enabled");
    let mut fps_card = card();
    for (id, key, title, sub) in [
        ("fps-enabled", "enabled", "FPS Boost", if boost { "On for every launch. Turn it off if you want vanilla video and Java settings" } else { "Off. Play uses only your profile Java args and in-game video settings" }),
        ("fps-perf-mods", "installPerfMods", "Performance mods", "Auto-install Sodium, Lithium, FerriteCore, Entity Culling, ImmediatelyFast, BadOptimizations, and Dynamic FPS. Turning this off removes them right away."),
        ("fps-video", "applyVideoSettings", "Competitive video settings", "VSync off, Fabulous graphics off, fast clouds, fewer particles, lower simulation distance. Your FPS cap and render distance are kept."),
        ("fps-priority", "highPriority", "High priority instead of Above Normal", "FPS Boost already runs Minecraft at Above Normal and lowers the launcher. High gives it even more, but can cause stutter on some GPUs."),
        ("fps-minimize", "minimizeLauncher", "Minimize launcher while playing", "Frees GPU/CPU from the X Client window until Minecraft closes."),
    ] {
        let value = fps_on(key);
        let usable = key == "enabled" || boost;
        let shown = value && (key == "enabled" || boost);
        fps_card = fps_card.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(div().flex_1().min_w_0().child(row_copy(title, sub)))
                .child(div().when(!usable, |d| d.opacity(0.4)).child(toggle(id, shown).on_click(cx.listener(move |this, _, _, cx| {
                    if usable {
                        this.set_fps_boost(key, !value, cx);
                    }
                })))),
        );
    }
    let fps_section = section("FPS Boost", "Optional launch tweaks: Sodium performance pack, low-pause Java tuning, smoother camera settings, tuned Java GC, and process priority. Turning Performance mods off removes those jars from the mods folder immediately.")
        .child(fps_card.child(note("Shader packs (Iris) will still cost FPS. FPS Boost limits Java to 40% of your PC's RAM (at least 4 GB) because using too much makes Windows stutter. Turn FPS Boost off to use more.")));

    // Java memory
    let current = profile.memory_gb.round() as u32;
    let mut options: Vec<u32> = MEMORY_OPTIONS.to_vec();
    if !options.contains(&current) {
        options.push(current);
        options.sort();
    }
    let mut mem = div().flex().flex_wrap().gap(px(8.));
    for gb in options {
        mem = mem.child(chip(format!("settings-memory-{gb}").into(), format!("{gb} GB"), gb == current).on_click(cx.listener(move |this, _, _, cx| this.set_memory(gb, cx))));
    }
    let memory = section("Java memory", "How much RAM Minecraft can use when you hit Play (saved per profile).").child(
        card()
            .child(row_copy("Maximum allocation", "Recommended 4 to 8 GB for most mod packs. Don't set more than your PC has free."))
            .child(mem)
            .child(note(format!("Current: {} GB max \u{b7} min auto-set on launch", xclient_core::js::number_to_string(profile.memory_gb)))),
    );

    // Custom launch arguments
    let mut launch = card();
    for (i, (_, label, _, help)) in LAUNCH_FIELDS.iter().enumerate() {
        launch = launch.child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(*label))
                .child(shell.settings.fields[i].clone())
                .child(note(*help)),
        );
    }
    let launch = section("Custom launch arguments", "Advanced JVM and process options for this profile, like the launch settings in MultiMC. Saved per profile.").child(launch.child(note("Press Right Shift anytime to open the X Client mod menu (Live HUDs + quick-add mods). Also works with Ctrl+Shift+M or Shift+F8.")));

    // Game folder
    let dir = game_dir();
    let folder = section("Game folder", "X Client stores mods, resource packs, and saves here.").child(
        card().child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(div().min_w_0().child(row_copy("Instance directory", dir.clone())))
                .child(btn("settings-open-folder".into(), "Open", false, false).on_click(cx.listener(move |_, _, _, _| {
                    use std::os::windows::process::CommandExt;
                    let _ = std::process::Command::new("explorer.exe").arg(&dir).creation_flags(0x0800_0000).spawn();
                }))),
        ),
    );

    // Active profile details
    let details = section("Active profile details", "Version and loader can also be changed from the top bar.").child(
        card()
            .child(stat("Name", profile.name.clone()))
            .child(stat("Minecraft", profile.mc_version.clone()))
            .child(stat("Loader", profile.loader.clone()))
            .child(stat("Memory", format!("{} GB", xclient_core::js::number_to_string(profile.memory_gb))))
            .child(stat("Content on profile", owned_count.to_string())),
    );

    // Discord activity
    let dc = crate::discord::status();
    let dc_on = dc["enabled"] == Value::Bool(true);
    let dc_locked = dc["localOnly"] == Value::Bool(true);
    let dc_sub = if dc_locked {
        "Off while Local only is on, so your profile is not advertised."
    } else if dc["connected"] == Value::Bool(true) {
        "Connected. Your Discord profile shows Playing X Client."
    } else if dc_on {
        "Waiting for the Discord desktop app."
    } else {
        "Off."
    };
    let discord = section("Discord activity", "Show Playing X Client on Discord while the launcher or game is open.").child(
        card().child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(div().min_w_0().child(row_copy("Show on Discord", dc_sub)))
                .child(btn("settings-discord".into(), if dc_on { "On" } else { "Off" }, dc_on, false).on_click(cx.listener(move |this, _, _, cx| if !dc_locked { this.set_discord(!dc_on, cx) }))),
        ),
    );

    // Startup and shortcuts
    if shell.settings.sys.is_none() {
        shell.refresh_sys(cx);
    }
    let sys = shell.settings.sys;
    let sys_row = |id: &'static str, which: &'static str, title: &'static str, sub: &'static str, on: Option<bool>, cx: &mut Context<Shell>| {
        let known = on.is_some();
        let on = on.unwrap_or(false);
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .child(div().min_w_0().child(row_copy(title, if known { sub } else { "Checking…" })))
            .child(btn(id.into(), if on { "On" } else { "Off" }, on, false).on_click(cx.listener(move |this, _, _, cx| {
                if known {
                    this.set_sys(which, !on, cx)
                }
            })))
    };
    let startup = section("Startup", "Open X Client when you sign in to Windows.").child(card().child(sys_row("settings-startup", "startup", "Start with Windows", "X Client opens automatically after you sign in.", sys.map(|s| s.startup), cx)));
    let shortcuts = section("Shortcuts", "Shortcuts open this exe, so they keep working after an update replaces it.").child(
        card()
            .child(sys_row("settings-desktop-shortcut", "desktop", "Desktop shortcut", "Put X Client on your desktop.", sys.map(|s| s.desktop), cx))
            .child(sys_row("settings-startmenu-shortcut", "startMenu", "Start menu shortcut", "Find X Client when you search Start.", sys.map(|s| s.start_menu), cx)),
    );

    // Crosshair
    let (xh_on, xh) = crosshair_load();
    let xh_style = xh["style"].as_str().unwrap_or("cross").to_string();
    let xh_color = xh["color"].as_str().unwrap_or("accent").to_string();
    let mut styles = div().flex().flex_wrap().gap(px(8.));
    for (v, label) in XH_STYLES {
        styles = styles.child(chip(format!("xh-style-{v}").into(), label, xh_style == v).on_click(cx.listener(move |this, _, _, cx| this.set_crosshair(None, json!({ "style": v }), cx))));
    }
    let mut colors = div().flex().flex_wrap().gap(px(8.));
    for (v, label) in XH_COLORS {
        colors = colors.child(chip(format!("xh-color-{}", v.trim_start_matches('#')).into(), label, xh_color == v).on_click(cx.listener(move |this, _, _, cx| this.set_crosshair(None, json!({ "color": v }), cx))));
    }
    let mut xh_card = card()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(div().min_w_0().child(row_copy("Custom crosshair", if xh_on { "On: the game uses the crosshair below." } else { "Off: the game uses the vanilla crosshair." })))
                .child(toggle("xh-enable", xh_on).on_click(cx.listener(move |this, _, _, cx| this.set_crosshair(Some(!xh_on), json!({}), cx)))),
        )
        .child(crosshair_preview(&xh))
        .child(row_copy("Style", "Shape of the crosshair."))
        .child(styles)
        .child(row_copy("Colour", "Accent follows your theme colour."))
        .child(colors);
    for (key, label, lo, hi) in [("size", "Size", 0.0, 48.0), ("gap", "Gap", 0.0, 24.0), ("thickness", "Thickness", 0.0, 8.0)] {
        let cur = xh[key].as_f64().unwrap_or(0.0);
        xh_card = xh_card.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(row_copy(label, format!("{cur}")))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(btn(format!("xh-{key}-dec").into(), "\u{2212}", false, false).on_click(cx.listener(move |this, _, _, cx| this.set_crosshair(None, json!({ key: (cur - 1.0).clamp(lo, hi) }), cx))))
                        .child(btn(format!("xh-{key}-inc").into(), "+", false, false).on_click(cx.listener(move |this, _, _, cx| this.set_crosshair(None, json!({ key: (cur + 1.0).clamp(lo, hi) }), cx)))),
                ),
        );
    }
    for (key, label, sub) in [("outline", "Outline", "A dark edge so it stays visible."), ("dot", "Centre dot", "Adds a dot in the middle."), ("dynamic", "Dynamic", "Spreads while you move."), ("showInF5", "Show in third person", "Keep it visible in F5.")] {
        let on = xh[key] == Value::Bool(true);
        xh_card = xh_card.child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .child(div().min_w_0().child(row_copy(label, sub)))
                .child(btn(format!("xh-{key}").into(), if on { "On" } else { "Off" }, on, false).on_click(cx.listener(move |this, _, _, cx| this.set_crosshair(None, json!({ key: !on }), cx)))),
        );
    }
    let crosshair = section("Crosshair", "Replaces the vanilla crosshair in game. Changes apply the next time Minecraft starts, or live while it runs.").child(xh_card);

    div()
        .id("settings-page")
        .debug_selector(|| "settings-page".into())
        .flex()
        .flex_col()
        .gap(px(24.))
        .max_w(px(720.))
        .pb(px(24.))
        .child(privacy)
        .child(appearance)
        .child(crosshair)
        .child(discord)
        .child(crate::record::card_view(shell, cx))
        .child(crate::record::font_card(cx))
        .child(startup)
        .child(shortcuts)
        .child(accounts_section)
        .child(profiles)
        .child(share)
        .child(fps_section)
        .child(memory)
        .child(launch)
        .child(java_section)
        .child(folder)
        .child(details)
}

/// A live preview of the crosshair prefs on a dark square (the shapes are approximations of the in-game ones).
fn crosshair_preview(xh: &Value) -> gpui::Div {
    let style = xh["style"].as_str().unwrap_or("cross");
    let size = xh["size"].as_f64().unwrap_or(8.0) as f32;
    let gap = xh["gap"].as_f64().unwrap_or(3.0) as f32;
    let th = (xh["thickness"].as_f64().unwrap_or(2.0) as f32).max(1.0);
    let col = match xh["color"].as_str().unwrap_or("accent") {
        "accent" => accent(),
        h if h.len() == 7 && h.starts_with('#') => gpui::rgb(u32::from_str_radix(&h[1..], 16).unwrap_or(0xffffff)),
        _ => gpui::rgb(0xffffff),
    };
    let outline = xh["outline"] == Value::Bool(true);
    let dot = xh["dot"] == Value::Bool(true) || style == "dot" || style == "crossdot";
    let bar = |w: f32, h: f32, dx: f32, dy: f32| {
        let mut b = div().absolute().left(px(40.0 + dx - w / 2.0)).top(px(40.0 + dy - h / 2.0)).w(px(w)).h(px(h)).bg(col);
        if outline {
            b = b.border_1().border_color(gpui::rgb(0x000000));
        }
        b
    };
    let mut p = div().relative().size(px(80.)).rounded(px(6.)).bg(gpui::rgb(0x1b1b20)).border_1().border_color(line());
    let arms = matches!(style, "cross" | "crossdot" | "arrow" | "xcross" | "tshape");
    if arms {
        let (a, g) = (size.max(2.0), gap);
        p = p.child(bar(th, a, 0.0, -(g + a / 2.0))).child(bar(a, th, -(g + a / 2.0), 0.0)).child(bar(a, th, g + a / 2.0, 0.0));
        if style != "tshape" {
            p = p.child(bar(th, a, 0.0, g + a / 2.0));
        }
    }
    if style == "circle" {
        let d = (size * 2.0).clamp(6.0, 60.0);
        p = p.child(div().absolute().left(px(40.0 - d / 2.0)).top(px(40.0 - d / 2.0)).size(px(d)).rounded_full().border_2().border_color(col));
    }
    if style == "box" {
        let d = (size * 2.0).clamp(6.0, 60.0);
        p = p.child(div().absolute().left(px(40.0 - d / 2.0)).top(px(40.0 - d / 2.0)).size(px(d)).border_2().border_color(col));
    }
    if dot {
        p = p.child(bar(th + 1.0, th + 1.0, 0.0, 0.0));
    }
    p
}

impl Shell {
    /// The account's face (skin head and hat, enlarged without smoothing) from its Mojang skin, once.
    pub(crate) fn ensure_avatar(&mut self, uuid: &str, name: &str, cx: &mut Context<Self>) {
        let key = format!("avatar:{uuid}");
        if cfg!(test) || uuid.is_empty() || self.mods.icons.contains_key(&key) {
            return;
        }
        let dest = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("xclient-rs").join("avatars").join(format!("{uuid}.png"));
        if dest.is_file() {
            self.mods.icons.insert(key, Some(dest));
            return;
        }
        self.mods.icons.insert(key.clone(), None);
        let name = name.to_string();
        cx.spawn(async move |this, cx| {
            let task = xclient_core::http::runtime().spawn(async move {
                let app = data::app_data().to_string_lossy().into_owned();
                let v = xclient_core::skins::fetch_skin_by_username(&app, &crate::skins::paths(), &json!({ "name": name, "apply": false })).await?;
                let url = js::or_empty(v.get("skinUrl"));
                let (code, bytes) = xclient_core::http::get_bytes_following(&url, &[("User-Agent".into(), "X-Client (native launcher)".into())]).await?;
                if code != 200 {
                    return Err(format!("skin {code}"));
                }
                let skin = image::load_from_memory(&bytes).map_err(|e| e.to_string())?.to_rgba8();
                if skin.width() < 64 || skin.height() < 16 {
                    return Err("odd skin".to_string());
                }
                let mut face = image::imageops::crop_imm(&skin, 8, 8, 8, 8).to_image();
                let hat = image::imageops::crop_imm(&skin, 40, 8, 8, 8).to_image();
                image::imageops::overlay(&mut face, &hat, 0, 0);
                let big = image::imageops::resize(&face, 64, 64, image::imageops::FilterType::Nearest);
                std::fs::create_dir_all(dest.parent().unwrap()).map_err(|e| e.to_string())?;
                big.save_with_format(&dest, image::ImageFormat::Png).map_err(|e| e.to_string())?;
                Ok::<_, String>(dest)
            });
            if let Ok(Ok(p)) = task.await {
                let _ = this.update(cx, |this, cx| {
                    this.mods.icons.insert(key, Some(p));
                    cx.notify();
                });
            }
        })
        .detach();
    }
}
