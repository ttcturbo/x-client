//! Port of electron/shortcuts.cjs: Desktop and Start menu shortcuts for the portable
//! X-Client.exe. Updates replace the exe in place, so a shortcut keeps opening the newest
//! version; at every start the shortcuts X Client made are pointed at the running exe again if
//! it was moved, renamed or a different copy is running.
//!
//! Reading and writing `.lnk` files (Electron's `shell.readShortcutLink` /
//! `writeShortcutLink`, IShellLink underneath) is the [`LinkStore`]'s job.

use crate::js;
use serde_json::{Value, json};

pub const NAME: &str = "X Client.lnk";
pub const DESCRIPTION: &str = "X Client launcher";

/// A shortcut's details, as `shell.readShortcutLink` gives them.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Link {
    pub target: String,
    pub cwd: String,
    pub description: String,
    pub icon: String,
    pub icon_index: i32,
}

pub trait LinkStore {
    /// None when the file is missing or not a readable shortcut.
    fn read(&self, file: &str) -> Option<Link>;
    /// Create (or replace) the shortcut; false when Windows refused.
    fn write(&self, file: &str, replace: bool, link: &Link) -> Result<bool, String>;
}

pub struct Places {
    /// The running portable exe ("" when not packaged / not Windows: shortcuts unsupported).
    pub exe: String,
    pub desktop_dir: String,
    pub app_data: String,
}

impl Places {
    fn locations(&self) -> [(&'static str, String); 2] {
        [
            ("desktop", js::path_join(&self.desktop_dir, NAME)),
            ("startMenu", js::path_join(&self.app_data, &format!(r"Microsoft\Windows\Start Menu\Programs\{NAME}"))),
        ]
    }
}

/// A shortcut X Client made (or any "X Client.lnk" that opens an X Client exe).
pub fn is_ours(link: &Link) -> bool {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| js::regex(r"x[-\s]?client[^\\/]*\.exe$", true));
    link.description == DESCRIPTION || RE.is_match(&link.target)
}

fn same_path(a: &str, b: &str) -> bool {
    js::resolve(a).to_lowercase() == js::resolve(b).to_lowercase()
}

fn read_link(store: &dyn LinkStore, file: &str) -> Option<Link> {
    if !std::path::Path::new(file).exists() {
        return None;
    }
    store.read(file)
}

fn write_link(store: &dyn LinkStore, file: &str, exe: &str) -> Result<bool, String> {
    std::fs::create_dir_all(js::dirname(file)).map_err(|e| e.to_string())?;
    // 'replace' only works on a shortcut that already exists.
    let replace = std::path::Path::new(file).exists();
    store.write(file, replace, &Link { target: exe.into(), cwd: js::dirname(exe), description: DESCRIPTION.into(), icon: exe.into(), icon_index: 0 })
}

fn log(app_data: &str, line: &str) {
    let file = js::path_join(app_data, r".xclient\logs\shortcuts.log");
    let _ = std::fs::create_dir_all(js::dirname(&file));
    let stamp = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ");
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&file) {
        let _ = writeln!(f, "[{stamp}] {line}");
    }
}

/// `shortcuts-get`: whether shortcuts work here and which of ours exist.
pub fn get_state(places: &Places, store: &dyn LinkStore) -> Value {
    let mut out = json!({ "supported": !places.exe.is_empty(), "exe": places.exe });
    for (key, file) in places.locations() {
        out[key] = json!(read_link(store, &file).is_some_and(|l| is_ours(&l)));
    }
    out
}

/// `shortcuts-set`: create or remove the Desktop / Start menu shortcut.
pub fn set_shortcut(places: &Places, store: &dyn LinkStore, which: &str, on: bool) -> Result<Value, String> {
    if places.exe.is_empty() {
        return Ok(get_state(places, store));
    }
    let Some((_, file)) = places.locations().into_iter().find(|(k, _)| *k == which) else { return Ok(get_state(places, store)) };
    if on {
        if !write_link(store, &file, &places.exe)? {
            return Err("Windows would not create the shortcut".into());
        }
    } else if read_link(store, &file).is_some_and(|l| is_ours(&l)) {
        let _ = std::fs::remove_file(&file);
    }
    Ok(get_state(places, store))
}

/// The IPC payload's choice: "startMenu", anything else is the Desktop.
pub fn which_of(payload: &Value) -> &'static str {
    if payload.get("which") == Some(&json!("startMenu")) { "startMenu" } else { "desktop" }
}

/// Point existing X Client shortcuts at the exe that is running now; the ones fixed.
pub fn refresh_shortcuts(places: &Places, store: &dyn LinkStore) -> Vec<String> {
    let exe = &places.exe;
    if exe.is_empty() {
        return vec![];
    }
    let mut fixed = vec![];
    for (key, file) in places.locations() {
        let Some(link) = read_link(store, &file) else { continue };
        if !is_ours(&link) {
            continue;
        }
        let icon = if link.icon.is_empty() { exe.as_str() } else { link.icon.as_str() };
        if same_path(&link.target, exe) && same_path(icon, exe) && link.description == DESCRIPTION {
            continue;
        }
        match write_link(store, &file, exe) {
            Ok(done) => {
                if done {
                    fixed.push(key.to_string());
                }
                log(&places.app_data, &format!("{key} shortcut {} \u{2192} {exe} \u{b7} {}", link.target, if done { "updated" } else { "Windows refused" }));
            }
            Err(m) => log(&places.app_data, &format!("{key} shortcut update failed \u{b7} {m}")),
        }
    }
    fixed
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Store {
        links: RefCell<HashMap<String, Link>>,
        refuse: bool,
    }

    impl LinkStore for Store {
        fn read(&self, file: &str) -> Option<Link> {
            self.links.borrow().get(file).cloned()
        }
        fn write(&self, file: &str, _replace: bool, link: &Link) -> Result<bool, String> {
            if self.refuse {
                return Ok(false);
            }
            std::fs::write(file, "lnk").map_err(|e| e.to_string())?;
            self.links.borrow_mut().insert(file.to_string(), link.clone());
            Ok(true)
        }
    }

    fn places(dir: &std::path::Path, exe: &str) -> Places {
        Places { exe: exe.into(), desktop_dir: dir.join("Desktop").to_string_lossy().into(), app_data: dir.join("Roaming").to_string_lossy().into() }
    }

    #[test]
    fn ours() {
        assert!(is_ours(&Link { description: DESCRIPTION.into(), ..Default::default() }));
        assert!(is_ours(&Link { target: r"D:\Games\X-Client 2.exe".into(), ..Default::default() }));
        assert!(is_ours(&Link { target: r"D:\xclient.EXE".into(), ..Default::default() }));
        assert!(!is_ours(&Link { target: r"D:\X-Client\other.exe".into(), ..Default::default() }));
    }

    #[test]
    fn set_get_refresh() {
        let dir = std::env::temp_dir().join(format!("xclient-shortcuts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Store::default();
        let p = places(&dir, r"C:\Apps\X-Client.exe");
        assert_eq!(get_state(&p, &store), json!({ "supported": true, "exe": r"C:\Apps\X-Client.exe", "desktop": false, "startMenu": false }));
        let s = set_shortcut(&p, &store, "desktop", true).unwrap();
        assert_eq!(s["desktop"], json!(true));
        assert_eq!(set_shortcut(&p, &store, "startMenu", true).unwrap()["startMenu"], json!(true));
        // Same exe: nothing to fix. Moved exe: both pointed at it.
        assert!(refresh_shortcuts(&p, &store).is_empty());
        let moved = places(&dir, r"D:\New\X-Client.exe");
        assert_eq!(refresh_shortcuts(&moved, &store), vec!["desktop", "startMenu"]);
        let desk = js::path_join(&p.desktop_dir, NAME);
        assert_eq!(store.read(&desk).unwrap().target, r"D:\New\X-Client.exe");
        assert_eq!(store.read(&desk).unwrap().cwd, r"D:\New");
        let log = std::fs::read_to_string(dir.join(r"Roaming\.xclient\logs\shortcuts.log")).unwrap();
        assert!(log.contains("desktop shortcut C:\\Apps\\X-Client.exe \u{2192} D:\\New\\X-Client.exe \u{b7} updated"));
        assert_eq!(set_shortcut(&moved, &store, "desktop", false).unwrap()["desktop"], json!(false));
        // Not packaged: unsupported, nothing touched.
        let none = places(&dir, "");
        assert_eq!(set_shortcut(&none, &store, "desktop", true).unwrap()["supported"], json!(false));
        let refuse = Store { refuse: true, ..Default::default() };
        assert_eq!(set_shortcut(&p, &refuse, "desktop", true).unwrap_err(), "Windows would not create the shortcut");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
