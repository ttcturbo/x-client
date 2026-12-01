//! What the screens show, read from the same files the Electron app uses (through
//! xclient-core): the launcher state (profiles, library), the signed-in account, playtime.

use serde_json::Value;
use std::path::{Path, PathBuf};
use xclient_core::{auth, js, launcher_store, playtime::Playtime};

/// `%APPDATA%`, or `XCLIENT_APPDATA` to point the app at a copy of the data.
pub fn app_data() -> PathBuf {
    std::env::var_os("XCLIENT_APPDATA")
        .or_else(|| std::env::var_os("APPDATA"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

#[derive(Clone, Debug, Default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub mc_version: String,
    pub loader: String,
    pub memory_gb: f64,
    pub enabled: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Account {
    pub name: String,
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub profiles: Vec<Profile>,
    pub active: usize,
    /// Library items: (id, kind).
    pub library: Vec<(String, String)>,
    pub account: Option<Account>,
    pub total_ms: f64,
    pub session_ms: f64,
}

fn s(v: &Value, k: &str) -> String {
    js::or_empty(v.get(k))
}

/// The React app's default profile when nothing is saved yet.
fn default_profile() -> Profile {
    Profile { id: "default".into(), name: "Default".into(), mc_version: "1.21.4".into(), loader: "fabric".into(), memory_gb: 4.0, enabled: vec![] }
}

impl Snapshot {
    pub fn load(app_data: &Path) -> Self {
        let state = launcher_store::load_launcher_state(app_data).unwrap_or(Value::Null);
        let mut profiles: Vec<Profile> = state
            .get("profiles")
            .and_then(Value::as_array)
            .map(|list| {
                list.iter()
                    .filter(|p| p.is_object())
                    .map(|p| Profile {
                        id: s(p, "id"),
                        name: s(p, "name"),
                        mc_version: s(p, "mcVersion"),
                        loader: s(p, "loader"),
                        memory_gb: js::to_number(p.get("memoryMaxGb")),
                        enabled: p.get("enabledIds").and_then(Value::as_array).map(|a| a.iter().map(|v| js::or_empty(Some(v))).collect()).unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        if profiles.is_empty() {
            profiles.push(default_profile());
        }
        let active_id = s(&state, "activeProfileId");
        let active = profiles.iter().position(|p| p.id == active_id).unwrap_or(0);
        let library = state
            .get("library")
            .and_then(Value::as_array)
            .map(|l| l.iter().map(|i| (s(i, "id"), s(i, "kind"))).collect())
            .unwrap_or_default();

        let data = app_data.to_string_lossy().into_owned();
        let info = auth::get_account_info(&data);
        let account = (info.get("signedIn") == Some(&Value::Bool(true))).then(|| Account { name: s(&info["profile"], "name") });
        let mut pt = Playtime::new();
        let play = pt.get_playtime(app_data, &profiles[active].id);
        Self {
            profiles,
            active,
            library,
            account,
            total_ms: js::to_number(play.get("totalMs")).max(0.0),
            session_ms: js::to_number(play.get("sessionMs")).max(0.0),
        }
    }

    pub fn profile(&self) -> &Profile {
        &self.profiles[self.active]
    }

    /// Enabled items of one kind in the active profile.
    pub fn enabled_count(&self, kind: &str) -> usize {
        let p = self.profile();
        self.library.iter().filter(|(id, k)| k == kind && p.enabled.contains(id)).count()
    }
}

/// usePlaytime.ts's formatPlaytime.
pub fn format_playtime(ms: f64) -> String {
    let total = (ms / 1000.0).floor().max(0.0) as u64;
    let (h, m, sec) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        return if m > 0 { format!("{h}h {m}m") } else { format!("{h}h") };
    }
    if m > 0 {
        return if sec > 0 && m < 10 { format!("{m}m {sec}s") } else { format!("{m}m") };
    }
    format!("{sec}s")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playtime_text() {
        assert_eq!(format_playtime(0.0), "0s");
        assert_eq!(format_playtime(65_000.0), "1m 5s");
        assert_eq!(format_playtime(600_000.0), "10m");
        assert_eq!(format_playtime(3_600_000.0), "1h");
        assert_eq!(format_playtime(3_660_000.0), "1h 1m");
    }
}
