//! Port of electron/playtime.cjs: per-profile play time in `<appData>/.xclient/playtime.json`.
//!
//! A running session is checkpointed into the file (`active`), so a launcher crash loses at
//! most one checkpoint interval; the next load folds an orphaned session into the totals.
//! The Node version runs its own 10 s interval; here the app calls `checkpoint` on a timer.

use crate::{clock, js};
use serde_json::{Map, Value, json};
use std::fs;
use std::path::{Path, PathBuf};

pub const CHECKPOINT_MS: u64 = 10_000;

pub struct Playtime {
    profiles: Map<String, Value>,
    /// `null`, or whatever object the file had (written back as-is unless replaced).
    active: Value,
    store_path: Option<PathBuf>,
    session_started_at: Option<f64>,
    session_profile_id: String,
    session_accumulated_ms: f64,
}

impl Default for Playtime {
    fn default() -> Self {
        Self {
            profiles: Map::new(),
            active: Value::Null,
            store_path: None,
            session_started_at: None,
            session_profile_id: "default".into(),
            session_accumulated_ms: 0.0,
        }
    }
}

/// `Math.max(0, x)`, which is NaN when x is NaN.
fn max0(x: f64) -> f64 {
    if x.is_nan() { f64::NAN } else { x.max(0.0) }
}

/// `Number(x) || 0`
fn num_or0(v: Option<&Value>) -> f64 {
    let x = js::to_number(v);
    if x.is_nan() { 0.0 } else { x }
}

fn num(x: f64) -> Value {
    serde_json::Number::from_f64(x).map_or(Value::Null, Value::Number)
}

impl Playtime {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn ensure_store(&mut self, app_data: &Path) -> PathBuf {
        let root = app_data.join(".xclient");
        let _ = fs::create_dir_all(&root);
        let next = root.join("playtime.json");
        if self.store_path.as_ref() != Some(&next) {
            self.store_path = Some(next.clone());
            self.load();
        }
        next
    }

    fn load(&mut self) {
        self.profiles = Map::new();
        self.active = Value::Null;
        let Some(path) = &self.store_path else { return };
        let Ok(bytes) = fs::read(path) else { return };
        if let Ok(Value::Object(raw)) = serde_json::from_str::<Value>(&String::from_utf8_lossy(&bytes)) {
            if let Some(Value::Object(p)) = raw.get("profiles") {
                self.profiles = p.clone();
            }
            if let Some(a @ (Value::Object(_) | Value::Array(_))) = raw.get("active") {
                self.active = a.clone();
            }
        }

        // Recover a session left open by a launcher crash / force-quit.
        let (pid, started) = (self.active.get("profileId").cloned(), self.active.get("startedAt").cloned());
        if js::truthy(pid.as_ref()) && js::truthy(started.as_ref()) {
            let orphan = max0(num_or0(self.active.get("accumulatedMs")))
                + max0(clock::now_ms() - js::to_number(started.as_ref()));
            if orphan >= 1000.0 {
                let now = clock::now_ms();
                let row = self.entry(&js::to_string(pid.as_ref().unwrap()));
                add(row, "totalMs", orphan);
                add(row, "sessions", 1.0);
                row.insert("lastPlayedAt".into(), num(now));
            }
            self.active = Value::Null;
            self.write_disk();
        }
    }

    fn write_disk(&self) -> bool {
        let Some(path) = &self.store_path else { return false };
        let body = js::stringify(&json!({ "profiles": Value::Object(self.profiles.clone()), "active": self.active }), 2);
        let tmp = path.with_extension("json.tmp");
        let atomic = path
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|_| fs::write(&tmp, &body))
            .and_then(|_| js::node_rename(&tmp, path));
        atomic.is_ok() || fs::write(path, &body).is_ok()
    }

    /// The row for a profile, created if missing, with totals cleaned up to numbers >= 0.
    fn entry(&mut self, profile_id: &str) -> &mut Map<String, Value> {
        let id = if profile_id.is_empty() { "default" } else { profile_id };
        if !js::truthy(self.profiles.get(id)) || !self.profiles[id].is_object() {
            self.profiles.insert(id.into(), json!({ "totalMs": 0, "sessions": 0, "lastPlayedAt": null }));
        }
        let row = self.profiles.get_mut(id).unwrap().as_object_mut().unwrap();
        let total = num_or0(row.get("totalMs")).max(0.0);
        let sessions = num_or0(row.get("sessions")).max(0.0);
        row.insert("totalMs".into(), num(total));
        row.insert("sessions".into(), num(sessions));
        row
    }

    fn live_elapsed_ms(&self) -> f64 {
        match self.session_started_at {
            None => 0.0,
            Some(start) => self.session_accumulated_ms + (clock::now_ms() - start).max(0.0),
        }
    }

    fn persist_active_snapshot(&mut self) {
        self.active = match self.session_started_at {
            None => Value::Null,
            Some(start) => json!({
                "profileId": self.session_profile_id,
                "startedAt": num(start),
                "accumulatedMs": num(self.session_accumulated_ms),
            }),
        };
        self.write_disk();
    }

    pub fn set_launch_profile(&mut self, app_data: &Path, profile_id: &str) {
        self.ensure_store(app_data);
        self.session_profile_id = if profile_id.is_empty() { "default".into() } else { profile_id.into() };
    }

    pub fn has_active_session(&self) -> bool {
        self.session_started_at.is_some()
    }

    pub fn start_session(&mut self, app_data: &Path, profile_id: &str) {
        self.ensure_store(app_data);
        if self.session_started_at.is_some() {
            self.end_session(app_data);
        }
        if !profile_id.is_empty() {
            self.session_profile_id = profile_id.into();
        } else if self.session_profile_id.is_empty() {
            self.session_profile_id = "default".into();
        }
        self.session_started_at = Some(clock::now_ms());
        self.session_accumulated_ms = 0.0;
        self.persist_active_snapshot();
    }

    /// Ends the session; returns the counted time (0 for sessions under a second).
    pub fn end_session(&mut self, app_data: &Path) -> f64 {
        if self.session_started_at.is_none() {
            return 0.0;
        }
        self.ensure_store(app_data);
        let elapsed = self.live_elapsed_ms();
        self.session_started_at = None;
        self.session_accumulated_ms = 0.0;
        self.active = Value::Null;
        if elapsed < 1000.0 {
            self.write_disk();
            return 0.0;
        }
        let id = self.session_profile_id.clone();
        let now = clock::now_ms();
        let row = self.entry(&id);
        add(row, "totalMs", elapsed);
        add(row, "sessions", 1.0);
        row.insert("lastPlayedAt".into(), num(now));
        self.write_disk();
        elapsed
    }

    pub fn get_playtime(&mut self, app_data: &Path, profile_id: &str) -> Value {
        self.ensure_store(app_data);
        let id = match (profile_id.is_empty(), self.session_profile_id.is_empty()) {
            (false, _) => profile_id.to_string(),
            (true, false) => self.session_profile_id.clone(),
            (true, true) => "default".into(),
        };
        let running = self.session_started_at.is_some() && id == self.session_profile_id;
        let session_ms = if running { self.live_elapsed_ms() } else { 0.0 };
        let now = clock::now_ms();
        let path = self.store_path.clone();
        let row = self.entry(&id).clone();
        let stored = js::to_number(row.get("totalMs"));
        let sessions = js::to_number(row.get("sessions"));
        let mut out = Map::new();
        out.insert("profileId".into(), json!(id));
        out.insert("totalMs".into(), num(stored + session_ms));
        out.insert("storedMs".into(), num(stored));
        out.insert("sessionMs".into(), num(session_ms));
        out.insert("sessions".into(), num(sessions + if session_ms > 0.0 { 1.0 } else { 0.0 }));
        // `undefined` drops out of JSON, so a row without lastPlayedAt has no such key.
        if session_ms > 0.0 {
            out.insert("lastPlayedAt".into(), num(now));
        } else if let Some(v) = row.get("lastPlayedAt") {
            out.insert("lastPlayedAt".into(), v.clone());
        }
        out.insert("running".into(), json!(running));
        out.insert("path".into(), json!(path.map(|p| p.to_string_lossy().into_owned())));
        Value::Object(out)
    }

    /// Save now; with a session running, also checkpoint it without ending it.
    pub fn flush(&mut self, app_data: &Path) -> bool {
        self.ensure_store(app_data);
        if self.session_started_at.is_none() {
            return self.write_disk();
        }
        self.session_accumulated_ms = self.live_elapsed_ms();
        self.session_started_at = Some(clock::now_ms());
        self.persist_active_snapshot();
        true
    }

    /// The periodic checkpoint (every `CHECKPOINT_MS` while a session runs).
    pub fn checkpoint(&mut self, app_data: &Path) {
        if self.session_started_at.is_some() {
            self.flush(app_data);
        }
    }
}

fn add(row: &mut Map<String, Value>, key: &str, by: f64) {
    let cur = js::to_number(row.get(key));
    row.insert(key.into(), num(cur + by));
}
