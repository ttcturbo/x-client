//! The native launcher's own log: `<appData>\.xclient\logs\launcher-native-<time>.log`, one file
//! per run (the newest 10 are kept). It records what the launcher does (start-up, sign-in, Play,
//! the launch's own messages until Minecraft is up, errors and panics), so a failed run can be
//! read back afterwards. The game's output keeps going to `xclient-<time>.log` as before.
//!
//! Never log tokens or the sign-in code: only messages and outcomes.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

static FILE: Mutex<Option<(File, PathBuf)>> = Mutex::new(None);
const KEEP: usize = 10;
const PREFIX: &str = "launcher-native-";

/// Open this run's file and record a panic hook. Safe to call more than once (the first wins).
pub fn init(app_data: &Path) {
    let mut slot = FILE.lock().unwrap();
    if slot.is_some() {
        return;
    }
    let dir = app_data.join(".xclient").join("logs");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    prune(&dir);
    let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
    let path = dir.join(format!("{PREFIX}{stamp}.log"));
    if let Ok(f) = OpenOptions::new().create(true).append(true).open(&path) {
        *slot = Some((f, path));
    }
    drop(slot);

    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
        line("error", &format!("panic on thread '{thread}': {info}"));
        prev(info);
    }));
}

/// The file this run writes to, if one is open.
pub fn path() -> Option<PathBuf> {
    FILE.lock().unwrap().as_ref().map(|(_, p)| p.clone())
}

/// One line: `2026-11-30 22:49:06.123 [info] text`. Multi-line text is indented under it.
pub fn line(level: &str, text: &str) {
    let mut slot = FILE.lock().unwrap();
    let Some((f, _)) = slot.as_mut() else { return };
    let time = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
    let body = text.trim_end().replace('\n', "\n    ");
    let _ = writeln!(f, "{time} [{level}] {body}");
    let _ = f.flush();
}

pub fn info(text: &str) {
    line("info", text);
}

pub fn warn(text: &str) {
    line("warn", text);
}

pub fn error(text: &str) {
    line("error", text);
}

/// Keep the newest `KEEP - 1` older files, so this run's makes `KEEP`.
fn prune(dir: &Path) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    let mut old: Vec<PathBuf> = read
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(PREFIX) && n.ends_with(".log")))
        .collect();
    // The stamp sorts by time.
    old.sort();
    let extra = old.len().saturating_sub(KEEP - 1);
    for p in &old[..extra] {
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_lines_and_panics() {
        let dir = std::env::temp_dir().join(format!("xclient-applog-init-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        init(&dir);
        info("starting");
        warn("two\nlines");
        let _ = std::thread::Builder::new().name("boom".into()).spawn(|| panic!("test panic")).unwrap().join();
        let p = path().unwrap();
        assert!(p.starts_with(dir.join(".xclient").join("logs")));
        let text = std::fs::read_to_string(&p).unwrap();
        assert!(text.contains("[info] starting\n"), "{text}");
        assert!(text.contains("[warn] two\n    lines\n"), "{text}");
        assert!(text.contains("[error] panic on thread 'boom'") && text.contains("test panic"), "{text}");
        let _ = std::panic::take_hook();
        *FILE.lock().unwrap() = None;
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn prune_keeps_the_newest() {
        let dir = std::env::temp_dir().join(format!("xclient-applog-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..14 {
            std::fs::write(dir.join(format!("{PREFIX}2026-11-{:02}_00-00-00.log", i + 1)), "").unwrap();
        }
        std::fs::write(dir.join("xclient-game.log"), "").unwrap();
        prune(&dir);
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        left.sort();
        assert_eq!(left.len(), KEEP);
        assert_eq!(left[0], format!("{PREFIX}2026-11-06_00-00-00.log"));
        assert!(left.contains(&"xclient-game.log".to_string()));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
