//! The Settings page (src/components/SettingsView.tsx). First pass: Profiles, Java memory,
//! Custom launch arguments, Game folder and Active profile details. The launch fields are text
//! boxes that save to the active profile shortly after you stop typing.

use crate::data;
use crate::input::{InputEvent, TextInput};
use crate::library;
use crate::mods::{btn, note};
use crate::shell::Shell;
use crate::theme::*;
use crate::ui::rem;
use gpui::{Context, Entity, FontWeight, IntoElement, SharedString, div, prelude::*, relative};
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

/// The tabs across the top of Settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tab {
    #[default]
    General,
    Look,
    Crosshair,
    Profiles,
    Performance,
    Java,
    Recording,
}

impl Tab {
    pub const ALL: [(Tab, &'static str, &'static str); 7] = [
        (Tab::General, "general", "General"),
        (Tab::Look, "look", "Look"),
        (Tab::Crosshair, "crosshair", "Crosshair"),
        (Tab::Profiles, "profiles", "Accounts & profiles"),
        (Tab::Performance, "performance", "Performance"),
        (Tab::Java, "java", "Java"),
        (Tab::Recording, "recording", "Recording"),
    ];
}

pub struct SettingsState {
    pub tab: Tab,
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
    /// The crosshair preview background (XH_BACKDROPS index).
    pub xh_backdrop: usize,
    /// In-game HUD scale in percent (mod-menu.json hudScale).
    pub hud_pct: Option<u32>,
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
        Self { tab: Tab::default(), rename, fields, synced: String::new(), generation: 0, import, hex, rainbow_on: false, share_code: None, share_busy: false, java: None, java_for: String::new(), sys: None, sys_busy: false, java_busy: false, java_progress: (0.0, String::new()), java_confirm: None, play_after_java: false, xh_backdrop: 0, hud_pct: None }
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
        crate::theme::set_ui_scale(v as f64);
        self.status = format!("UI scale {v}%").into();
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
    pub(crate) fn account_action(&mut self, remove: bool, uuid: String, cx: &mut Context<Self>) {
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

    /// The in-game HUD scale (mod-menu.json hudScale, 0.5..2) in percent.
    pub(crate) fn hud_scale_pct(&mut self) -> u32 {
        if let Some(p) = self.settings.hud_pct {
            return p;
        }
        let raw: Value = std::fs::read_to_string(crosshair_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
        let pct = ((raw["hudScale"].as_f64().unwrap_or(1.0) * 100.0 / 5.0).round() * 5.0).clamp(50.0, 200.0) as u32;
        self.settings.hud_pct = Some(pct);
        pct
    }

    /// updateHudScaleLive: through the mod menu while it runs (the game picks it up live), else the file.
    pub(crate) fn set_hud_scale(&mut self, pct: u32, cx: &mut Context<Self>) {
        let pct = pct.clamp(50, 200);
        if self.settings.hud_pct == Some(pct) {
            return;
        }
        self.settings.hud_pct = Some(pct);
        let scale = pct as f64 / 100.0;
        if let Some(menu) = crate::overlay::host::menu() {
            xclient_core::http::runtime().spawn(async move {
                menu.ipc("mod-menu-set-global-hud-scale", &json!({ "scale": scale })).await;
            });
        } else {
            let file = crosshair_file();
            let mut raw: Value = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
            if !raw.is_object() {
                raw = json!({});
            }
            raw["hudScale"] = json!(scale);
            if let Some(dir) = file.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(&file, js::stringify(&raw, 2));
        }
        self.status = format!("HUD scale {pct}%").into();
        cx.notify();
    }

    pub(crate) fn set_memory(&mut self, gb: u32, cx: &mut Context<Self>) {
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
// ---- SettingsView.tsx markup with index.css / handmade.css sizes ----

const XH_STYLES: [(&str, &str); 8] = [("cross", "Classic"), ("crossdot", "Cross+"), ("dot", "Dot"), ("circle", "Circle"), ("box", "Box"), ("arrow", "Arrow"), ("tshape", "T"), ("xcross", "X")];
const XH_COLORS: [(&str, &str); 9] = [("accent", "Accent color"), ("#ffffff", "White"), ("#22d3ee", "Cyan"), ("#22c55e", "Green"), ("#facc15", "Yellow"), ("#f97316", "Orange"), ("#f43f5e", "Red"), ("#a855f7", "Purple"), ("#000000", "Black")];
/// Preview backgrounds: (name, two checker colours or a flat colour).
const XH_BACKDROPS: [(&str, u32, u32); 5] = [("Sky", 0x8cb2f3, 0x8cb2f3), ("Grass", 0x5e9c3a, 0x568f35), ("Stone", 0x7a7a7a, 0x6e6e6e), ("Night", 0x0d1122, 0x0d1122), ("Snow", 0xf4f7fa, 0xe8edf2)];
static XH_PRESETS: &str = include_str!("../../../../public/crosshair-presets.json");

/// CSS grid stand-in (gpui's grid leaves its height out of the layout): rows of equal cells.
#[derive(Default)]
struct Grid {
    items: Vec<gpui::AnyElement>,
}

impl Grid {
    fn child(mut self, e: impl IntoElement) -> Self {
        self.items.push(e.into_any_element());
        self
    }

    fn finish(self, cols: usize, gap: f32) -> gpui::Div {
        let mut out = div().w_full().flex().flex_col().gap(px(gap));
        let mut it = self.items.into_iter().peekable();
        while it.peek().is_some() {
            let mut r = div().w_full().flex().gap(px(gap));
            for _ in 0..cols {
                r = r.child(div().flex_1().min_w_0().flex().flex_col().children(it.next()));
            }
            out = out.child(r);
        }
        out
    }
}

fn bg_field() -> gpui::Rgba {
    gpui::rgba(0x08080bc2)
}

/// `.settings-section`: the pixel-font caps title and the dim line under it.
pub(crate) fn section(title: &'static str, about: impl Into<SharedString>) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .child(div().mb(px(4.)).font_family(crate::ui::DISPLAY).text_size(rem(1.0)).line_height(rem(1.25)).text_color(text()).child(title))
        .child(div().min_w_0().mb(px(12.)).max_w(rem(44.)).text_size(rem(0.83)).line_height(relative(1.45)).text_color(text_mute()).child(about.into()))
}

/// `.settings-card`: rows inside are split by `rows`.
pub(crate) fn card() -> gpui::Div {
    div().flex().flex_col().min_w_0().rounded(px(R_MD)).bg(bg_panel()).px(px(18.)).py(px(16.))
}

/// `.settings-card > .settings-row + .settings-row`: 12px apart with a hairline between.
fn rows(items: Vec<gpui::AnyElement>) -> gpui::Div {
    let mut c = card();
    for (i, it) in items.into_iter().enumerate() {
        c = c.child(div().flex().flex_col().min_w_0().when(i > 0, |d| d.mt(px(14.)).pt(px(14.)).border_t_1().border_color(line())).child(it));
    }
    c
}

/// `.settings-card-stack` of `.settings-block`s.
fn stack(blocks: Vec<gpui::AnyElement>) -> gpui::Div {
    let mut c = div().flex().flex_col().min_w_0().rounded(px(R_MD)).bg(bg_panel());
    for (i, b) in blocks.into_iter().enumerate() {
        c = c.child(div().flex().flex_col().min_w_0().px(px(18.)).py(px(16.)).when(i > 0, |d| d.border_t_1().border_color(line())).child(b));
    }
    c
}

pub(crate) fn row_copy(title: impl Into<SharedString>, sub: impl Into<SharedString>) -> gpui::Div {
    let sub: SharedString = sub.into();
    div()
        .flex()
        .flex_col()
        .gap(px(3.))
        .min_w_0()
        .child(div().w_full().min_w_0().text_size(rem(0.9)).line_height(relative(1.25)).font_weight(FontWeight::SEMIBOLD).text_color(text()).child(title.into()))
        .when(!sub.is_empty(), |d| d.child(div().w_full().min_w_0().text_size(rem(0.8)).line_height(relative(1.4)).text_color(text_mute()).child(sub)))
}

/// `.settings-row`: copy on the left, the control on the right.
fn row(copy: gpui::Div, control: impl IntoElement) -> gpui::AnyElement {
    div().flex().min_w_0().items_center().justify_between().gap(px(16.)).child(copy.flex_1()).child(div().flex_none().child(control)).into_any_element()
}

/// `.settings-row-stack`: copy above the control.
fn row_stack(copy: gpui::Div, control: impl IntoElement) -> gpui::AnyElement {
    div().flex().flex_col().min_w_0().items_start().gap(px(10.)).child(copy.w_full()).child(control).into_any_element()
}

pub(crate) fn chip(id: SharedString, label: impl Into<SharedString>, on: bool) -> gpui::Stateful<gpui::Div> {
    let sel = id.to_string();
    crate::ui::button(id, label, if on { crate::ui::Btn::Primary } else { crate::ui::Btn::Ghost }, false).debug_selector(move || sel.clone())
}

/// The switch of a toggle row.
pub(crate) fn toggle(id: &'static str, on: bool) -> gpui::Stateful<gpui::Div> {
    onoff(id, on, false)
}

fn onoff(id: &'static str, on: bool, disabled: bool) -> gpui::Stateful<gpui::Div> {
    crate::ui::switch(id, on, disabled).debug_selector(move || id.to_string())
}

/// `.settings-hint`.
fn hint(text: impl Into<SharedString>) -> gpui::Div {
    div().min_w_0().mt(px(12.)).pt(px(10.)).border_t_1().border_color(line_subtle()).text_size(rem(0.78)).line_height(relative(1.4)).text_color(text_dim()).child(text.into())
}

/// `.stat-row`.
fn stat_row(label: impl Into<SharedString>, value: impl Into<SharedString>, last: bool) -> gpui::Div {
    div()
        .flex()
        .justify_between()
        .py(px(8.))
        .when(!last, |d| d.border_b_1().border_color(line_subtle()))
        .text_size(rem(0.85))
        .child(div().text_color(text()).child(label.into()))
        .child(div().font_weight(FontWeight::SEMIBOLD).text_color(text()).child(value.into()))
}

/// `.settings-subhead` (handmade: sentence case, 0.74rem semibold, muted).
fn subhead(t: &'static str) -> gpui::Div {
    div().mb(px(8.)).text_size(rem(0.74)).font_weight(FontWeight::SEMIBOLD).text_color(text_mute()).child(t)
}

fn hex_rgb(h: &str) -> gpui::Rgba {
    let h = h.trim_start_matches('#');
    u32::from_str_radix(h, 16).map(gpui::rgb).unwrap_or(gpui::rgb(0xffffff))
}

/// The crosshair colour as painted (`accent` follows the theme).
fn xh_paint(c: &str) -> gpui::Rgba {
    if c == "accent" { accent() } else { hex_rgb(c) }
}

/// CrosshairMark: the shape drawn at `scale`, centred in a `w` x `h` box.
fn crosshair_mark(xh: &Value, w: f32, h: f32, scale: f32) -> gpui::Div {
    let style = xh["style"].as_str().unwrap_or("cross");
    let size = xh["size"].as_f64().unwrap_or(16.0) as f32 * scale;
    let gap = xh["gap"].as_f64().unwrap_or(4.0) as f32 * scale;
    let th = (xh["thickness"].as_f64().unwrap_or(2.0) as f32).max(1.0) * scale;
    let col = xh_paint(xh["color"].as_str().unwrap_or("accent"));
    let outline = xh["outline"] == Value::Bool(true);
    let dot = (xh["dot"] == Value::Bool(true) && matches!(style, "cross" | "box")) || style == "dot" || style == "crossdot";
    let (cx0, cy0) = (w / 2.0, h / 2.0);
    let bar = |bw: f32, bh: f32, dx: f32, dy: f32| {
        div()
            .absolute()
            .left(px(cx0 + dx - bw / 2.0))
            .top(px(cy0 + dy - bh / 2.0))
            .w(px(bw))
            .h(px(bh))
            .bg(col)
            .when(outline, |b| b.border_1().border_color(gpui::rgba(0x000000b3)))
    };
    let mut p = div().relative().w(px(w)).h(px(h));
    let arm = ((size / 2.0) - gap).max(scale * 2.0);
    if matches!(style, "cross" | "crossdot" | "arrow" | "tshape" | "xcross") {
        let off = gap + arm / 2.0;
        p = p.child(bar(arm, th, -off, 0.0)).child(bar(arm, th, off, 0.0)).child(bar(th, arm, 0.0, off));
        if style != "tshape" {
            p = p.child(bar(th, arm, 0.0, -off));
        }
    }
    if style == "circle" || style == "box" {
        let d = (gap * 2.0 + th * 2.0).max(size * 0.6).max(6.0);
        p = p.child(
            div()
                .absolute()
                .left(px(cx0 - d / 2.0))
                .top(px(cy0 - d / 2.0))
                .size(px(d))
                .border(px(th))
                .border_color(col)
                .when(style == "circle", |b| b.rounded_full()),
        );
    }
    if dot {
        let d = if style == "dot" { size.max(th) * 0.5 } else { th };
        p = p.child(bar(d, d, 0.0, 0.0));
    }
    p
}

/// A checkered stage (`repeating-conic-gradient` of two colours, 16px squares).
fn checker(w: f32, h: f32, a: u32, b: u32, cell: f32) -> gpui::Div {
    let mut d = div().absolute().inset_0().bg(gpui::rgb(a)).overflow_hidden();
    if a != b {
        let (cols, rws) = ((w / cell).ceil() as i32 + 1, (h / cell).ceil() as i32 + 1);
        for y in 0..rws {
            for x in 0..cols {
                if (x + y) % 2 == 1 {
                    d = d.child(div().absolute().left(px(x as f32 * cell)).top(px(y as f32 * cell)).size(px(cell)).bg(gpui::rgb(b)));
                }
            }
        }
    }
    d
}

/// The "Download Java?" question and the download's progress bar (empty when neither applies).
/// Shown in Settings and, when Play needs a runtime, on the Play page (JavaDownloadModal).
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
                .rounded(px(R_MD))
                .border_1()
                .border_color(line())
                .bg(bg_elevated())
                .child(div().text_size(rem(0.9)).font_weight(FontWeight::BOLD).child(format!("Download {label} into X Client?")))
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
                .child(div().h(px(6.)).w_full().rounded(px(3.)).bg(bg_elevated()).child(div().h_full().rounded(px(3.)).bg(accent()).w(relative((pct / 100.0) as f32))))
                .child(div().flex().justify_between().text_size(rem(0.78)).text_color(text_dim()).child(if msg.is_empty() { "Downloading\u{2026}".to_string() } else { msg }).child(format!("{}%", pct.round()))),
        );
    }
    out
}

pub fn render(shell: &mut Shell, cx: &mut Context<Shell>) -> impl IntoElement {
    use crate::chrome::Menu;
    use crate::ui::{Btn, button, slider};
    shell.sync_settings_inputs(cx);
    if shell.settings.java_for != shell.data.profile().mc_version {
        shell.refresh_java(cx);
    }
    if shell.settings.sys.is_none() {
        shell.refresh_sys(cx);
    }
    let me = cx.entity().downgrade();
    let profile = shell.data.profile().clone();
    let owned_count = profile.owned.len();
    let enabled = profile.enabled.len();
    let ap = xclient_core::appearance::load_appearance(&data::app_data());

    // Startup
    let sys = shell.settings.sys;
    let sys_toggle = |id: &'static str, which: &'static str, on: Option<bool>, cx: &mut Context<Shell>| {
        let known = on.is_some();
        let on = on.unwrap_or(false);
        onoff(id, on, !known).on_click(cx.listener(move |this, _, _, cx| {
            if known {
                this.set_sys(which, !on, cx)
            }
        }))
    };
    let st = sys.map(|s| s.startup);
    let startup = section("Startup", "Open X Client by itself when you turn on your PC.").child(rows(vec![row(
        row_copy("Start with Windows", match st {
            None => "Checking\u{2026}",
            Some(true) => "Opens when you sign in to Windows",
            Some(false) => "You open it yourself",
        }),
        sys_toggle("settings-startup", "startup", st, cx),
    )]));
    let (dt, sm) = (sys.map(|s| s.desktop), sys.map(|s| s.start_menu));
    let shortcuts = section(
        "Shortcuts",
        "Open X Client from your desktop or Start menu. Updates install over the same file, so the shortcut always opens the newest version, and if you move X-Client.exe the shortcut follows it next time you open X Client.",
    )
    .child(rows(vec![
        row(row_copy("Desktop shortcut", if dt == Some(true) { "On your desktop \u{b7} always opens the latest X Client" } else { "No shortcut" }), sys_toggle("settings-desktop-shortcut", "desktop", dt, cx)),
        row(row_copy("Start menu shortcut", if sm == Some(true) { "In Start \u{b7} search \u{201c}X Client\u{201d} or pin it to the taskbar" } else { "No shortcut" }), sys_toggle("settings-startmenu-shortcut", "startMenu", sm, cx)),
    ]));

    // Privacy
    let local_only = xclient_core::privacy::is_local_only(Some(&data::app_data()));
    let privacy = section("Privacy", "Keep X Client on this PC. Microsoft sign-in still works so you can play. Custom capes still show to other people using X Client.").child(rows(vec![row(
        row_copy(
            "Local only",
            if local_only {
                "Discord stays off. Copy share code still sends that profile to a friend. Your cape still uploads so other X Client players can see it in-game."
            } else {
                "Discord activity can send extra data off this PC. Share codes and capes are shared when you use them."
            },
        ),
        toggle("settings-local-only", local_only).on_click(cx.listener(move |this, _, _, cx| this.set_local_only(!local_only, cx))),
    )]));

    // Appearance
    let ui_pct = ap["uiScale"].as_f64().unwrap_or(100.0).round() as u32;
    let hud_pct = shell.hud_scale_pct();
    let military = ap["militaryTime"] == Value::Bool(true);
    let rainbow = ap["accentMode"] == "rainbow";
    let cur_accent = ap["accentColor"].as_str().unwrap_or("#a855f7").to_lowercase();
    let scale_block = |id: &'static str, title: &'static str, sub: String, v: u32, lo: u32, hi: u32, set: fn(&mut Shell, u32, &mut Context<Shell>), cx: &mut Context<Shell>| {
        let m = me.clone();
        let ids: [&'static str; 3] = match id {
            "ui" => ["ui-scale-dec", "ui-scale-inc", "ui-scale-reset"],
            _ => ["hud-scale-dec", "hud-scale-inc", "hud-scale-reset"],
        };
        row_stack(
            row_copy(title, sub),
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .w(px(380.))
                .max_w_full()
                .child(slider(if id == "ui" { "ui-scale" } else { "hud-scale" }, v as f32, lo as f32, hi as f32, 5.0, move |x, _, cx| {
                    let _ = m.update(cx, |this, cx| set(this, x.round() as u32, cx));
                }))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(button(ids[0], "\u{2212}", Btn::Ghost, false).on_click(cx.listener(move |this, _, _, cx| set(this, v.saturating_sub(5).max(lo), cx))))
                        .child(div().min_w(px(44.)).flex().justify_center().text_size(rem(0.85)).font_weight(FontWeight::BOLD).text_color(text_dim()).child(format!("{v}%")))
                        .child(button(ids[1], "+", Btn::Ghost, false).on_click(cx.listener(move |this, _, _, cx| set(this, (v + 5).min(hi), cx))))
                        .child(button(ids[2], "Reset", Btn::Ghost, false).on_click(cx.listener(move |this, _, _, cx| set(this, 100, cx)))),
                ),
        )
    };
    let ui_block = scale_block("ui", "UI scale", format!("Shrink or enlarge the launcher interface ({ui_pct}%). Default 100%."), ui_pct, 75, 125, |s, v, cx| s.set_ui_scale(v, cx), cx);
    let hud_block = scale_block("hud", "HUD scale", format!("Makes the whole in-game HUD bigger or smaller ({hud_pct}%). Default 100%."), hud_pct, 50, 200, |s, v, cx| s.set_hud_scale(v, cx), cx);
    let mut swatches = div().flex().flex_wrap().items_center().gap(px(7.));
    for (hex, label) in ACCENTS {
        let active = !rainbow && cur_accent == hex;
        swatches = swatches.child(
            div()
                .id(SharedString::from(format!("accent-{}", hex.trim_start_matches('#'))))
                .debug_selector(move || format!("accent-{}", hex.trim_start_matches('#')))
                .size(px(26.))
                .rounded_full()
                .border_2()
                .border_color(if active { gpui::rgb(0xffffff) } else { gpui::rgba(0xffffff24) })
                .bg(hex_rgb(hex))
                .cursor_pointer()
                .tooltip(move |_, cx| cx.new(|_| crate::ui::Tip(label.into())).into())
                .on_click(cx.listener(move |this, _, _, cx| this.set_accent(hex, cx))),
        );
    }
    swatches = swatches.child(
        div()
            .flex()
            .items_center()
            .gap(px(7.))
            .px(px(10.))
            .py(px(2.))
            .rounded(px(R_SM))
            .bg(gpui::rgba(0xffffff12))
            .text_size(rem(0.82))
            .text_color(text_dim())
            .child(div().size(px(20.)).rounded(px(R_XS)).bg(hex_rgb(&cur_accent)))
            .child(div().w(px(90.)).child(shell.settings.hex.clone()))
            .child(div().id("accent-hex-apply").cursor_pointer().hover(|s| s.text_color(text())).child("Custom").on_click(cx.listener(|this, _, _, cx| this.apply_hex(cx)))),
    );
    let accent_block = row_stack(
        row_copy("Accent color", "Pick one, type your own color, or let it cycle through the rainbow."),
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(10.))
            .child(swatches)
            .child(chip("settings-rainbow".into(), if rainbow { "Rainbow on" } else { "Rainbow mode" }, rainbow).on_click(cx.listener(move |this, _, _, cx| this.set_rainbow(!rainbow, cx)))),
    );
    let appearance = section("Appearance", "The launcher's size and color, and how big the in-game HUD is.").child(stack(vec![
        ui_block,
        hud_block,
        row(row_copy("24-hour clock", "HUD and launcher clock use 14:05 instead of 2:05 PM."), toggle("settings-military", military).on_click(cx.listener(move |this, _, _, cx| this.set_military_time(!military, cx)))),
        accent_block,
    ]));

    // Crosshair
    let (xh_on, xh) = crosshair_load();
    let xh_style = xh["style"].as_str().unwrap_or("cross").to_string();
    let xh_color = xh["color"].as_str().unwrap_or("accent").to_lowercase();
    let uses_gap = !matches!(xh_style.as_str(), "dot");
    let uses_dot = matches!(xh_style.as_str(), "cross" | "box");
    let mut styles = Grid::default();
    for (v, label) in XH_STYLES {
        let active = xh_style == v;
        let shape = json!({ "style": v, "color": xh["color"], "size": 13, "gap": if v == "circle" { 8 } else { 4 }, "thickness": 1, "outline": xh["outline"], "dot": false });
        styles = styles.child(
            div()
                .id(SharedString::from(format!("xh-style-{v}")))
                .debug_selector(move || format!("xh-style-{v}"))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .px(px(4.))
                .py(px(6.))
                .rounded(px(R_SM))
                .border_1()
                .cursor_pointer()
                .when(active, |d| d.border_color(line_accent()).bg(accent_soft()).text_color(text()))
                .when(!active, |d| d.border_color(line()).bg(bg_field()).text_color(text_dim()).hover(|s| s.border_color(line_strong()).text_color(text())))
                .child(div().relative().w_full().h(px(38.)).rounded(px(R_XS)).bg(bg_void()).flex().justify_center().child(crosshair_mark(&shape, 60.0, 38.0, 2.0)))
                .child(div().text_size(rem(0.66)).font_weight(FontWeight::BOLD).child(label))
                .on_click(cx.listener(move |this, _, _, cx| this.set_crosshair(None, json!({ "style": v }), cx))),
        );
    }
    let mut colors = div().flex().items_center().gap(px(8.));
    for (v, name) in XH_COLORS {
        let active = xh_color == v;
        colors = colors.child(
            div()
                .id(SharedString::from(format!("xh-color-{}", v.trim_start_matches('#'))))
                .size(px(28.))
                .flex_none()
                .rounded_full()
                .border_2()
                .border_color(if active { gpui::rgb(0xffffff) } else { gpui::rgba(0xffffff29) })
                .bg(xh_paint(v))
                .cursor_pointer()
                .tooltip(move |_, cx| cx.new(|_| crate::ui::Tip(name.into())).into())
                .on_click(cx.listener(move |this, _, _, cx| this.set_crosshair(None, json!({ "color": v }), cx))),
        );
    }
    let mut metrics = div().flex().flex_col().gap(px(8.));
    for (key, label, hint_text, lo, hi) in [
        ("size", "Size", "How big it is, end to end", 0.0f32, 48.0f32),
        ("gap", "Gap", if uses_gap { "Space in the middle" } else { "Not used by this shape" }, 0.0, 24.0),
        ("thickness", "Thickness", "Line, ring or dot width", 0.0, 8.0),
    ] {
        let cur = xh[key].as_f64().unwrap_or(0.0) as f32;
        let m = me.clone();
        let step_btn = |id: String, t: &'static str, to: f32, cx: &mut Context<Shell>| {
            let sel = id.clone();
            div()
                .id(SharedString::from(id))
                .debug_selector(move || sel.clone())
                .size(px(26.))
                .flex()
                .items_center()
                .justify_center()
                .font_weight(FontWeight::BOLD)
                .text_color(text())
                .cursor_pointer()
                .hover(|s| s.bg(accent_soft()))
                .child(t)
                .on_click(cx.listener(move |this, _, _, cx| this.set_crosshair(None, json!({ key: to.clamp(lo, hi) }), cx)))
        };
        metrics = metrics.child(
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .when(key == "gap" && !uses_gap, |d| d.opacity(0.5))
                .child(
                    div()
                        .w(px(150.))
                        .flex_none()
                        .flex()
                        .flex_col()
                        .child(div().flex().items_baseline().gap(px(6.)).text_size(rem(0.88)).font_weight(FontWeight::BOLD).child(label).child(div().text_size(rem(0.78)).text_color(accent_bright()).child(format!("{}", cur as i32))))
                        .child(div().text_size(rem(0.74)).line_height(relative(1.3)).text_color(text_dim()).child(hint_text)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(div().flex_1().min_w_0().child(slider(match key { "size" => "xh-size", "gap" => "xh-gap", _ => "xh-thickness" }, cur, lo, hi, 1.0, move |x, _, cx| {
                            let _ = m.update(cx, |this, cx| {
                                if (crosshair_load().1[key].as_f64().unwrap_or(-1.0) as f32 - x).abs() > 0.1 {
                                    this.set_crosshair(None, json!({ key: x }), cx)
                                }
                            });
                        })))
                        .child(
                            div()
                                .flex()
                                .flex_none()
                                .items_center()
                                .border_1()
                                .border_color(line())
                                .rounded(px(R_SM))
                                .overflow_hidden()
                                .bg(bg_field())
                                .child(step_btn(format!("xh-{key}-dec"), "\u{2212}", cur - 1.0, cx))
                                .child(div().w(px(40.)).h(px(26.)).border_l_1().border_r_1().border_color(line()).flex().items_center().justify_center().text_size(rem(0.76)).font_weight(FontWeight::BOLD).child(format!("{}", cur as i32)))
                                .child(step_btn(format!("xh-{key}-inc"), "+", cur + 1.0, cx)),
                        ),
                ),
        );
    }
    let mut toggles = div().flex().flex_col();
    for (i, (key, label, sub, on, usable)) in [
        ("outline", "Outline", "Dark edge so it shows on bright blocks", xh["outline"] == Value::Bool(true), true),
        ("dot", "Center dot", if uses_dot { "Small dot in the middle" } else { "Only for Classic and Box" }, xh["dot"] == Value::Bool(true), uses_dot),
        ("dynamic", "Red/green on targets", "Red on players and hostile mobs, green on others", xh["dynamic"] != Value::Bool(false), true),
        ("showInF5", "Show in third person", "Keep it on screen in F5", xh["showInF5"] != Value::Bool(false), true),
    ]
    .into_iter()
    .enumerate()
    {
        toggles = toggles.child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .when(i > 0, |d| d.mt(px(12.)).pt(px(12.)).border_t_1().border_color(line_subtle()))
                .when(!usable, |d| d.opacity(0.5))
                .child(row(
                    row_copy(label, sub),
                    crate::ui::switch(SharedString::from(format!("xh-{key}")), on, !usable).on_click(cx.listener(move |this, _, _, cx| {
                        if usable {
                            this.set_crosshair(None, json!({ key: !on }), cx)
                        }
                    })),
                )),
        );
    }
    let presets: Vec<Value> = serde_json::from_str::<Value>(XH_PRESETS).ok().and_then(|v| v["presets"].as_array().cloned()).unwrap_or_default();
    let mut grid = Grid::default();
    for (i, p) in presets.iter().enumerate() {
        let same = ["style", "color", "size", "gap", "thickness", "outline"].iter().all(|k| p[*k] == xh[*k] || (p[*k].as_f64().is_some() && p[*k].as_f64() == xh[*k].as_f64()));
        let patch = json!({ "style": p["style"], "color": p["color"], "size": p["size"], "gap": p["gap"], "thickness": p["thickness"], "outline": p["outline"] });
        grid = grid.child(
            div()
                .id(SharedString::from(format!("xh-preset-{i}")))
                .flex()
                .flex_col()
                .gap(px(4.))
                .p(px(6.))
                .rounded(px(R_SM))
                .border_1()
                .cursor_pointer()
                .when(same, |d| d.border_color(accent()).bg(accent_soft()))
                .when(!same, |d| d.border_color(line()).bg(bg_field()).hover(|s| s.border_color(line_strong())))
                .child(div().relative().h(px(48.)).rounded(px(R_XS)).overflow_hidden().child(checker(140.0, 48.0, 0x17171d, 0x111116, 12.0)).child(div().absolute().inset_0().flex().justify_center().child(crosshair_mark(p, 100.0, 48.0, 2.0))))
                .child(div().text_size(rem(0.72)).font_weight(FontWeight::BOLD).line_height(relative(1.2)).child(js::or_empty(p.get("name"))))
                .child(div().text_size(rem(0.62)).line_height(relative(1.25)).text_color(text_dim()).line_clamp(2).child(js::or_empty(p.get("description"))))
                .on_click(cx.listener(move |this, _, _, cx| this.set_crosshair(None, patch.clone(), cx))),
        );
    }
    let xh_card = stack(vec![
        row(row_copy("Custom crosshair", if xh_on { "On: the game uses the crosshair below." } else { "Off: the game uses the vanilla crosshair." }), crate::ui::switch("xh-enable", xh_on, false).debug_selector(|| "xh-enable".into()).on_click(cx.listener(move |this, _, _, cx| this.set_crosshair(Some(!xh_on), json!({}), cx)))),
        row_stack(row_copy("Shape", ""), styles.finish(6, 6.0)),
        row_stack(row_copy("Color", "Bright colors with the outline on stay easiest to see."), colors),
        metrics.into_any_element(),
        toggles.into_any_element(),
        div()
            .flex()
            .flex_col()
            .min_w_0()
            .child(div().flex().min_w_0().items_start().justify_between().gap(px(10.)).mb(px(8.)).child(row_copy("Presets", "Built-in pack \u{b7} click one to use it").flex_1()))
            .child(grid.finish(5, 6.0))
            .into_any_element(),
    ]);
    let bd = shell.settings.xh_backdrop.min(XH_BACKDROPS.len() - 1);
    let (bd_name, bd_a, bd_b) = XH_BACKDROPS[bd];
    let mut bds = Grid::default();
    for (i, (name, a, _)) in XH_BACKDROPS.iter().enumerate() {
        bds = bds.child(
            div()
                .id(SharedString::from(format!("xh-backdrop-{i}")))
                .h(px(22.))
                .rounded(px(R_XS))
                .border_2()
                .border_color(if i == bd { gpui::rgb(0xffffff) } else { gpui::rgba(0xffffff1f) })
                .bg(gpui::rgb(*a))
                .cursor_pointer()
                .tooltip(move |_, cx| cx.new(|_| crate::ui::Tip((*name).into())).into())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.xh_backdrop = i;
                    cx.notify();
                })),
        );
    }
    let preview = div()
        .w(px(220.))
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(8.))
        .p(px(12.))
        .min_h(px(200.))
        .rounded(px(R_MD))
        .bg(bg_panel())
        .child(div().text_size(rem(0.74)).font_weight(FontWeight::SEMIBOLD).text_color(text_mute()).child("Preview \u{b7} in-game size"))
        .child(div().relative().h(px(168.)).rounded(px(R_SM)).border_1().border_color(line_subtle()).overflow_hidden().child(checker(196.0, 168.0, bd_a, bd_b, 16.0)).child(div().absolute().inset_0().flex().items_center().justify_center().child(crosshair_mark(&xh, 160.0, 160.0, 4.0))))
        .child(bds.finish(5, 6.0))
        .child(div().flex().justify_center().text_size(rem(0.72)).text_color(text_dim()).child(bd_name))
        .child(button("xh-reset", "Reset to default", Btn::Ghost, false).on_click(cx.listener(|this, _, _, cx| {
            this.set_crosshair(None, json!({ "style": "cross", "color": "accent", "size": 16, "gap": 4, "thickness": 2, "outline": true, "dot": false, "dynamic": true, "showInF5": true }), cx)
        })));
    let crosshair = section("Crosshair", "Replaces the vanilla crosshair in game. Changes show up live, and the preview is drawn exactly the way the game draws it. You can also edit it in game from Right Shift.")
        .child(div().flex().items_start().gap(px(12.)).child(xh_card.flex_1()).child(preview));

    // Microsoft accounts
    let info = xclient_core::auth::get_account_info(&data::app_data().to_string_lossy());
    let accounts: Vec<Value> = info.get("accounts").and_then(Value::as_array).cloned().unwrap_or_default();
    for a in &accounts {
        shell.ensure_avatar(&js::or_empty(a.get("uuid")), &js::or_empty(a.get("name")), cx);
    }
    let acct = if accounts.is_empty() {
        rows(vec![row(
            row_copy("No accounts signed in", "Add a Microsoft account that owns Minecraft: Java Edition."),
            chip("settings-sign-in".into(), if shell.signing_in { "Opening\u{2026}" } else { "Sign in" }, true).on_click(cx.listener(|this, _, _, cx| this.sign_in(cx))),
        )])
    } else {
        let mut list = div().flex().flex_col().gap(px(12.));
        for (i, a) in accounts.iter().enumerate() {
            let (name, uuid, active) = (js::or_empty(a.get("name")), js::or_empty(a.get("uuid")), a.get("active") == Some(&Value::Bool(true)));
            let (u1, u2) = (uuid.clone(), uuid.clone());
            let mut actions = div().flex().gap(px(8.));
            if !active {
                actions = actions.child(chip(format!("account-switch-{i}").into(), "Switch", false).on_click(cx.listener(move |this, _, _, cx| this.account_action(false, u1.clone(), cx))));
            }
            actions = actions.child(crate::mods::btn(format!("account-remove-{i}").into(), "Remove", false, true).on_click(cx.listener(move |this, _, _, cx| this.account_action(true, u2.clone(), cx))));
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(match shell.mods.icons.get(&format!("avatar:{uuid}")).cloned().flatten() {
                        Some(p) => gpui::img(p).flex_none().size(px(40.)).rounded(px(R_SM)).into_any_element(),
                        None => div().flex_none().size(px(40.)).rounded(px(R_SM)).bg(bg_elevated()).flex().items_center().justify_center().font_weight(FontWeight::BOLD).child(name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()).into_any_element(),
                    })
                    .child(row_copy(format!("{name}{}", if active { " \u{b7} Active" } else { "" }), "Microsoft \u{b7} Java Edition").flex_1())
                    .child(actions),
            );
        }
        list = list.child(div().flex().child(chip("settings-add-account".into(), if shell.signing_in { "Opening Microsoft\u{2026}" } else { "Add account" }, false).on_click(cx.listener(|this, _, _, cx| this.sign_in(cx)))));
        rows(vec![list.into_any_element()])
    };
    let accounts_section = section("Microsoft accounts", "Save multiple Minecraft accounts and switch who you play as.").child(acct);

    // Profiles
    let many = shell.data.profiles.len() > 1;
    let profiles = section("Profiles", "Each profile has its own enabled mods and resource packs. New profiles start blank; your other profiles keep what you already enabled.").child(stack(vec![
        row(
            row_copy("Active profile", format!("{owned_count} mod/pack{} on this profile \u{b7} {enabled} enabled", if owned_count == 1 { "" } else { "s" })),
            shell.picker("settings-profile", "Profile", profile.name.clone(), Menu::SettingsProfile, cx),
        ),
        row(
            row_copy("Rename", "Display name for the active profile."),
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(div().w(px(180.)).text_size(rem(0.85)).child(shell.settings.rename.clone()))
                .child(chip("settings-rename".into(), "Save", false).on_click(cx.listener(|this, _, _, cx| this.rename_active(cx)))),
        ),
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(chip("settings-new-profile".into(), "New profile", true).on_click(cx.listener(|this, _, _, cx| this.create_profile(cx))))
            .child(chip("settings-duplicate".into(), "Duplicate", false).on_click(cx.listener(|this, _, _, cx| this.duplicate_profile(cx))))
            .child(button("settings-delete", "Delete", Btn::Danger, !many).debug_selector(|| "settings-delete".into()).on_click(cx.listener(move |this, _, _, cx| {
                if many {
                    this.delete_profile(cx);
                }
            })))
            .into_any_element(),
    ]));

    // Share profile code
    let busy = shell.settings.share_busy;
    let shown = shell.settings.share_code.clone();
    let code_box = |d: gpui::Div| d.mt(px(8.)).w_full().px(px(11.)).py(px(9.)).rounded(px(R_SM)).border_1().border_color(line()).bg(bg_void());
    let mut export = div().flex().flex_col().child(row_stack(
        row_copy(
            format!("Export \u{201c}{}\u{201d}", profile.name),
            format!("Includes {owned_count} item{} from this profile. Local files need to be re-added on their PC.", if owned_count == 1 { "" } else { "s" }),
        ),
        div()
            .flex()
            .flex_wrap()
            .gap(px(8.))
            .child(chip("settings-copy-code".into(), if busy { "Creating\u{2026}" } else { "Copy share code" }, true).on_click(cx.listener(|this, _, _, cx| this.export_code(true, cx))))
            .child(chip("settings-show-code".into(), if shown.is_some() { "Hide code" } else if busy { "Creating\u{2026}" } else { "Show code" }, false).on_click(cx.listener(|this, _, _, cx| {
                if this.settings.share_code.take().is_some() {
                    this.status = "Share code hidden".into();
                    cx.notify();
                } else {
                    this.export_code(false, cx);
                }
            }))),
    ));
    if let Some(code) = shown {
        export = export.child(code_box(div()).id("settings-code").debug_selector(|| "settings-code".into()).flex().justify_center().text_size(rem(1.05)).font_weight(FontWeight::SEMIBOLD).text_color(text()).child(code));
    }
    let import = row_stack(
        row_copy("Import a code", "Creates a new profile and enables the shared mods on it."),
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(div().w_full().text_size(rem(0.8)).child(shell.settings.import.clone()))
            .child(div().flex().child(chip("settings-import".into(), if busy { "Importing\u{2026}" } else { "Import profile" }, true).on_click(cx.listener(|this, _, _, cx| this.import_code(cx))))),
    );
    let share = section("Share profile code", "Export the active profile as a short code (about 10 to 15 characters) you can send to friends. They paste it here to import your version, loader, RAM, and mods list.")
        .child(stack(vec![export.into_any_element(), import]));

    // FPS Boost
    let fps = xclient_core::performance::load_settings(&data::app_data().to_string_lossy());
    let fps_on = |k: &str| fps.get(k) == Some(&Value::Bool(true));
    let boost = fps_on("enabled");
    let mut fps_rows = vec![];
    for (id, key, title, sub) in [
        ("fps-enabled", "enabled", "FPS Boost", if boost { "On for every launch. Turn it off if you want vanilla video and Java settings" } else { "Off. Play uses only your profile Java args and in-game video settings" }),
        ("fps-perf-mods", "installPerfMods", "Performance mods", "Auto-install Sodium, Lithium, FerriteCore, Entity Culling, ImmediatelyFast, BadOptimizations, and Dynamic FPS. Turning this off removes them right away."),
        ("fps-video", "applyVideoSettings", "Competitive video settings", "VSync off, Fabulous graphics off, fast clouds, fewer particles, lower simulation distance. Your FPS cap and render distance are kept."),
        ("fps-priority", "highPriority", "High priority instead of Above Normal", "FPS Boost already runs Minecraft at Above Normal and lowers the launcher. High gives it even more, but can cause stutter on some GPUs."),
        ("fps-minimize", "minimizeLauncher", "Minimize launcher while playing", "Frees GPU/CPU from the X Client window until Minecraft closes."),
    ] {
        let value = fps_on(key);
        let usable = key == "enabled" || boost;
        fps_rows.push(row(
            row_copy(title, sub),
            onoff(id, value, !usable).on_click(cx.listener(move |this, _, _, cx| {
                if usable {
                    this.set_fps_boost(key, !value, cx);
                }
            })),
        ));
    }
    let fps_section = section("FPS Boost", "Optional launch tweaks: Sodium performance pack, low-pause Java tuning, smoother camera settings, tuned Java GC, and process priority. Turning Performance mods off removes those jars from the mods folder immediately.")
        .child(rows(fps_rows).child(hint("Shader packs (Iris) will still cost FPS. FPS Boost limits Java to 40% of your PC's RAM (at least 4 GB) because using too much makes Windows stutter. Turn FPS Boost off to use more.")));

    // Java memory
    let mem = if profile.memory_gb.is_finite() && profile.memory_gb > 0.0 { js::number_to_string(profile.memory_gb) } else { "4".into() };
    let memory = section("Java memory", "How much RAM Minecraft can use when you hit Play (saved per profile).").child(
        rows(vec![row(
            row_copy("Maximum allocation", "Recommended 4 to 8 GB for most mod packs. Don't set more than your PC has free."),
            shell.picker("settings-memory", "RAM", format!("{mem} GB"), Menu::Memory, cx),
        )])
        .child(hint(format!("Current: {mem} GB max{}", if boost { " \u{b7} FPS Boost matches min heap on 8 GB or less for smoother GC" } else { " \u{b7} min auto-set on launch" }))),
    );

    // Custom launch arguments
    let mut launch = div().flex().flex_col().gap(px(12.)).min_w_0().rounded(px(R_MD)).bg(bg_panel()).px(px(18.)).py(px(16.));
    for (i, (_, label, _, help)) in LAUNCH_FIELDS.iter().enumerate() {
        launch = launch.child(
            div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(div().text_size(rem(0.88)).font_weight(FontWeight::BOLD).child(*label))
                .child(div().w_full().text_size(rem(0.8)).when(i == 1, |d| d.min_h(px(64.))).child(shell.settings.fields[i].clone()))
                .child(div().text_size(rem(0.74)).line_height(relative(1.3)).text_color(text_mute()).child(*help)),
        );
    }
    let launch = section("Custom launch arguments", "Advanced JVM and process options for this profile, like the launch settings in MultiMC. Saved per profile.")
        .child(launch.child(div().mt(px(2.)).pt(px(10.)).border_t_1().border_color(line_subtle()).text_size(rem(0.78)).line_height(relative(1.4)).text_color(text_dim()).child("Press Right Shift anytime to open the X Client mod menu (Live HUDs + quick-add mods). Also works with Ctrl+Shift+M or Shift+F8.")));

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
    let mut need = div().flex().flex_col().gap(px(10.)).child(row_copy("Needed for this profile", needed_text));
    if needs_download && !busy_java {
        let l = need_label.clone();
        need = need.child(div().flex().child(chip("java-need-download".into(), format!("Download {need_label}"), true).on_click(cx.listener(move |this, _, _, cx| {
            this.settings.java_confirm = Some((need_major, l.clone()));
            cx.notify();
        }))));
    }
    need = need.child(java_dialog(shell, cx));
    let mut inst = div().flex().flex_col().child(subhead("Installed locally"));
    if installed.is_empty() {
        inst = inst.child(div().text_size(rem(0.8)).line_height(relative(1.4)).text_color(text_dim()).child("None yet. Play will ask to download one when needed."));
    } else {
        let n = installed.len();
        for (i, rt) in installed.iter().enumerate() {
            inst = inst.child(stat_row(js::or_empty(rt.get("label")), "Ready", i + 1 == n).py(px(7.)).when(i == 0, |d| d.pt_0()));
        }
    }
    let mut other = div().flex().flex_wrap().gap(px(8.)).mt(px(8.));
    for (major, label) in [(8u32, "Java 8"), (17, "Java 17"), (21, "Java 21"), (25, "Java 25")] {
        let have = installed.iter().any(|r| js::to_number(r.get("major")) as u32 == major || js::or_empty(r.get("label")) == label);
        let usable = !busy_java && !have;
        let id: &'static str = match major {
            8 => "java-get-8",
            17 => "java-get-17",
            21 => "java-get-21",
            _ => "java-get-25",
        };
        other = other.child(crate::ui::button(id, if have { format!("{label} installed") } else { format!("Get {label}") }, Btn::Ghost, !usable).debug_selector(move || id.to_string()).on_click(cx.listener(move |this, _, _, cx| {
            if usable {
                this.settings.java_confirm = Some((major, label.to_string()));
                cx.notify();
            }
        })));
    }
    let java_section = section("Java runtimes", "X Client downloads Java into %AppData%\\.xclient\\runtime when a version is missing. You'll always be asked before a download starts.")
        .child(stack(vec![need.into_any_element(), inst.into_any_element(), div().child(subhead("Download other versions")).child(other).into_any_element()]));

    // Recording (devices only; Start/Stop lives in the title bar)
    let recording = crate::record::settings_card(shell, cx);

    // Discord activity
    let dc = crate::discord::status();
    let dc_on = dc["enabled"] == Value::Bool(true);
    let dc_sub = if dc["connected"] == Value::Bool(true) {
        "Connected. Shows as Playing X Client on your profile"
    } else if dc_on {
        "Waiting for Discord desktop app"
    } else {
        "Turn on to share activity"
    };
    let discord = section(
        "Discord activity",
        if local_only { "Discord activity is off while Local only is on, so your profile is not advertised." } else { "Show Playing X Client on Discord while the launcher or game is open." },
    )
    .child(rows(vec![row(
        row_copy("Show on Discord", dc_sub),
        onoff("settings-discord", dc_on, local_only)
            .on_click(cx.listener(move |this, _, _, cx| {
                if !local_only {
                    this.set_discord(!dc_on, cx)
                }
            })),
    )]));

    // Game folder
    let dir = game_dir();
    let folder = section("Game folder", "X Client stores mods, resource packs, and saves here.").child(rows(vec![div()
        .id("settings-open-folder")
        .cursor_pointer()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.))
                .child(div().text_size(rem(0.9)).font_weight(FontWeight::BOLD).child("Instance directory"))
                .child(div().font_family("Consolas").text_size(rem(0.76)).text_color(accent_bright()).child(dir.clone())),
        )
        .on_click(move |_, _, _| {
            use std::os::windows::process::CommandExt;
            let _ = std::process::Command::new("explorer.exe").arg(&dir).creation_flags(0x0800_0000).spawn();
        })
        .into_any_element()]));

    // Active profile details
    let details = section("Active profile details", "Version and loader can also be changed from the top bar.").child(
        card()
            .child(stat_row("Name", profile.name.clone(), false))
            .child(stat_row("Minecraft", profile.mc_version.clone(), false))
            .child(stat_row("Loader", profile.loader.clone(), false))
            .child(stat_row("Memory", format!("{mem} GB"), false))
            .child(stat_row("Content on profile", if profile.owned.is_empty() { enabled } else { owned_count }.to_string(), true)),
    );

    let tab = shell.settings.tab;
    let mut tabs = crate::ui::tab_bar().flex_wrap().flex_shrink().min_w_0();
    for (t, key, name) in Tab::ALL {
        tabs = tabs.child(crate::ui::tab(format!("settings-tab-{key}"), name, t == tab).on_click(cx.listener(move |this, _, _, cx| {
            this.settings.tab = t;
            this.content_scroll.set_offset(gpui::Point::default());
            cx.notify();
        })));
    }
    // Tests click controls all over the page, so there every tab is drawn at once.
    let sections = [
        (Tab::General, startup),
        (Tab::General, shortcuts),
        (Tab::General, privacy),
        (Tab::General, discord),
        (Tab::General, folder),
        (Tab::Look, appearance),
        (Tab::Crosshair, crosshair),
        (Tab::Profiles, accounts_section),
        (Tab::Profiles, profiles),
        (Tab::Profiles, share),
        (Tab::Profiles, details),
        (Tab::Performance, fps_section),
        (Tab::Performance, memory),
        (Tab::Java, java_section),
        (Tab::Java, launch),
        (Tab::Recording, recording),
    ];
    div()
        .id("settings-page")
        .debug_selector(|| "settings-page".into())
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(26.))
        .max_w(px(900.))
        .w_full()
        .min_w_0()
        .pb(px(16.))
        .child(div().flex().child(tabs))
        .children(sections.into_iter().filter(|(t, _)| *t == tab || cfg!(test)).map(|(_, s)| s))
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
