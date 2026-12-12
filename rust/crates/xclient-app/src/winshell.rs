//! Start with Windows (the HKCU Run key) and the Desktop / Start menu shortcuts, for this exe.
//!
//! The core's `shortcuts` module holds the rules; this is its `LinkStore` (WScript.Shell through a
//! hidden PowerShell, so no COM bindings are needed) and the Run key (`reg.exe`). Under test both
//! use plain files in the temp app-data folder instead of touching the real machine.

use crate::data;
use serde_json::Value;
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;
use xclient_core::shortcuts::{self, Link, LinkStore, Places};

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "X Client";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SysState {
    pub startup: bool,
    pub desktop: bool,
    pub start_menu: bool,
}

fn hidden(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

fn exe() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()
}

fn powershell(script: &str, env: &[(&str, &str)]) -> Option<String> {
    let mut cmd = Command::new("powershell.exe");
    cmd.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = hidden(&mut cmd).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The real Desktop folder (OneDrive often redirects it).
fn desktop_dir() -> String {
    static DIR: OnceLock<String> = OnceLock::new();
    DIR.get_or_init(|| {
        if cfg!(test) {
            return data::app_data().join("Desktop").display().to_string();
        }
        powershell("[Console]::OutputEncoding=[Text.Encoding]::UTF8; [Environment]::GetFolderPath('Desktop')", &[])
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!(r"{}\Desktop", std::env::var("USERPROFILE").unwrap_or_default()))
    })
    .clone()
}

fn places() -> Places {
    Places { exe: exe(), desktop_dir: desktop_dir(), app_data: data::app_data().display().to_string() }
}

struct Links;

impl LinkStore for Links {
    fn read(&self, file: &str) -> Option<Link> {
        if cfg!(test) {
            let text = std::fs::read_to_string(file).ok()?;
            let mut l = text.lines();
            let mut next = || l.next().unwrap_or("").to_string();
            return Some(Link { target: next(), cwd: next(), description: next(), icon: next(), icon_index: 0 });
        }
        let out = powershell(
            "[Console]::OutputEncoding=[Text.Encoding]::UTF8; $s=(New-Object -ComObject WScript.Shell).CreateShortcut($env:XC_FILE); $s.TargetPath; $s.WorkingDirectory; $s.Description; $s.IconLocation",
            &[("XC_FILE", file)],
        )?;
        let mut l = out.lines();
        let mut next = || l.next().unwrap_or("").trim_end().to_string();
        let (target, cwd, description, icon_loc) = (next(), next(), next(), next());
        let (icon, idx) = match icon_loc.rsplit_once(',') {
            Some((p, i)) => (p.to_string(), i.trim().parse().unwrap_or(0)),
            None => (icon_loc, 0),
        };
        Some(Link { target, cwd, description, icon, icon_index: idx })
    }

    fn write(&self, file: &str, _replace: bool, link: &Link) -> Result<bool, String> {
        if let Some(dir) = std::path::Path::new(file).parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        if cfg!(test) {
            std::fs::write(file, format!("{}\n{}\n{}\n{}\n", link.target, link.cwd, link.description, link.icon)).map_err(|e| e.to_string())?;
            return Ok(true);
        }
        let icon = format!("{},{}", link.icon, link.icon_index);
        let ok = powershell(
            "$s=(New-Object -ComObject WScript.Shell).CreateShortcut($env:XC_FILE); $s.TargetPath=$env:XC_TARGET; $s.WorkingDirectory=$env:XC_CWD; $s.Description=$env:XC_DESC; $s.IconLocation=$env:XC_ICON; $s.Save()",
            &[("XC_FILE", file), ("XC_TARGET", &link.target), ("XC_CWD", &link.cwd), ("XC_DESC", &link.description), ("XC_ICON", &icon)],
        )
        .is_some();
        Ok(ok)
    }
}

fn startup_flag() -> PathBuf {
    data::app_data().join("startup-test.flag")
}

fn startup_on() -> bool {
    if cfg!(test) {
        return startup_flag().exists();
    }
    let mut cmd = Command::new("reg");
    cmd.args(["query", RUN_KEY, "/v", RUN_NAME]);
    match hidden(&mut cmd).output() {
        Ok(o) if o.status.success() => String::from_utf8_lossy(&o.stdout).to_lowercase().contains(&exe().to_lowercase()),
        _ => false,
    }
}

/// Current Start-with-Windows and shortcut states (does blocking work: call off the UI thread).
pub fn load() -> SysState {
    let st = shortcuts::get_state(&places(), &Links);
    SysState { startup: startup_on(), desktop: st["desktop"] == Value::Bool(true), start_menu: st["startMenu"] == Value::Bool(true) }
}

pub fn set_startup(on: bool) -> Result<(), String> {
    if cfg!(test) {
        return if on { std::fs::write(startup_flag(), "1") } else { std::fs::remove_file(startup_flag()).or(Ok(())) }.map_err(|e| e.to_string());
    }
    let mut cmd = Command::new("reg");
    if on {
        cmd.args(["add", RUN_KEY, "/v", RUN_NAME, "/t", "REG_SZ", "/d", &format!("\"{}\"", exe()), "/f"]);
    } else {
        cmd.args(["delete", RUN_KEY, "/v", RUN_NAME, "/f"]);
    }
    let out = hidden(&mut cmd).output().map_err(|e| e.to_string())?;
    if out.status.success() || !on { Ok(()) } else { Err("Windows would not change the startup entry".into()) }
}

pub fn set_shortcut(which: &str, on: bool) -> Result<(), String> {
    shortcuts::set_shortcut(&places(), &Links, which, on).map(|_| ())
}

/// Point existing X Client shortcuts (the Electron app's included) at this exe, once per start.
pub fn refresh() {
    if cfg!(test) || !crate::payload::is_packaged() {
        return;
    }
    xclient_core::shortcuts::refresh_shortcuts(&places(), &Links);
}

/// Explorer with the file selected (Electron's shell.showItemInFolder).
pub fn show_in_folder(path: &str) {
    let _ = std::process::Command::new("explorer.exe").arg(format!("/select,{path}")).spawn();
}

/// Put text on the clipboard from anywhere (Electron's clipboard.writeText), through clip.exe.
pub fn copy_text(text: &str) {
    use std::io::Write;
    use std::os::windows::process::CommandExt;
    if let Ok(mut child) = std::process::Command::new("clip.exe").stdin(std::process::Stdio::piped()).creation_flags(0x0800_0000).spawn() {
        if let Some(mut stdin) = child.stdin.take() {
            // clip.exe reads UTF-16 with a BOM as Unicode.
            let mut bytes = vec![0xff, 0xfe];
            for u in text.encode_utf16() {
                bytes.extend_from_slice(&u.to_le_bytes());
            }
            let _ = stdin.write_all(&bytes);
        }
        let _ = child.wait();
    }
}
