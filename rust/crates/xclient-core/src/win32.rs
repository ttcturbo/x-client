//! Port of electron/winFocus.cjs, winInput.cjs, psHost.cjs and fpsProbe.cjs: the Win32 helpers
//! for the game overlay. Node ran them as C# inside a PowerShell host; here they are direct
//! Win32 calls, so there is no helper process to start, keep warm or restart.
//!
//! - foreground process, and a process with all its descendants (the game's tree)
//! - a process's main window (first visible window with a title), its bounds, focusing it
//! - tapping Escape or another key into it (pause / Iris reload)
//! - the FPS probe: frame changes in a small BitBlt sample of the game window

use serde_json::{Value, json};
use std::collections::HashSet;

#[cfg(windows)]
mod sys {
    use windows_sys::Win32::Foundation::{BOOL, CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM, RECT};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClientRect, GetForegroundWindow, GetWindowRect, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_RESTORE,
        SetForegroundWindow, ShowWindow,
    };

    pub fn foreground_pid() -> u32 {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
        pid
    }

    /// Every process as (pid, parent pid).
    pub fn processes() -> Vec<(u32, u32)> {
        let mut out = vec![];
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap == INVALID_HANDLE_VALUE {
                return out;
            }
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            if Process32FirstW(snap, &mut e) != 0 {
                loop {
                    out.push((e.th32ProcessID, e.th32ParentProcessID));
                    if Process32NextW(snap, &mut e) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
        out
    }

    struct Find {
        pid: u32,
        skip_iconic: bool,
        found: HWND,
    }

    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let f = unsafe { &mut *(lparam as *mut Find) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid != f.pid {
            return 1;
        }
        if unsafe { IsWindowVisible(hwnd) } == 0 || (f.skip_iconic && unsafe { IsIconic(hwnd) } != 0) {
            return 1;
        }
        if unsafe { GetWindowTextLengthW(hwnd) } <= 0 {
            return 1;
        }
        f.found = hwnd;
        0
    }

    /// The first visible window with a title that belongs to `pid` (EnumWindows order).
    pub fn find_main_window(pid: u32, skip_iconic: bool) -> HWND {
        let mut f = Find { pid, skip_iconic, found: std::ptr::null_mut() };
        unsafe { EnumWindows(Some(each), &mut f as *mut Find as LPARAM) };
        f.found
    }

    pub fn focus_pid(pid: u32) -> bool {
        let h = find_main_window(pid, false);
        if h.is_null() {
            return false;
        }
        unsafe {
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            SetForegroundWindow(h) != 0
        }
    }

    pub fn send_key(vk: u16) {
        let key = |flags| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
        let inputs = [key(0), key(KEYEVENTF_KEYUP)];
        unsafe { SendInput(2, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
    }

    pub fn window_rect(pid: u32) -> Option<(i32, i32, i32, i32)> {
        let h = find_main_window(pid, false);
        if h.is_null() {
            return None;
        }
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        if unsafe { GetWindowRect(h, &mut rc) } == 0 {
            return None;
        }
        Some((rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top))
    }

    pub fn client_size(h: HWND) -> Option<(i32, i32)> {
        let mut rc: RECT = unsafe { std::mem::zeroed() };
        if unsafe { GetClientRect(h, &mut rc) } == 0 {
            return None;
        }
        Some((rc.right - rc.left, rc.bottom - rc.top))
    }
}

/// The process that owns the foreground window (0 when none).
pub fn get_foreground_pid() -> u32 {
    #[cfg(windows)]
    {
        sys::foreground_pid()
    }
    #[cfg(not(windows))]
    {
        0
    }
}

/// `root` and every process descended from it, sorted.
pub fn process_tree(root: u32) -> Vec<u32> {
    let mut pids: HashSet<u32> = HashSet::from([root]);
    #[cfg(windows)]
    {
        let procs = sys::processes();
        let mut changed = true;
        while changed {
            changed = false;
            for (pid, parent) in &procs {
                if pids.contains(parent) && !pids.contains(pid) {
                    pids.insert(*pid);
                    changed = true;
                }
            }
        }
    }
    let mut v: Vec<u32> = pids.into_iter().collect();
    v.sort_unstable();
    v
}

/// winFocus's `queryGameFocus`: the foreground pid, the game's process tree and whether the
/// game has focus.
pub fn query_game_focus(root: u32) -> Value {
    if root == 0 {
        return json!({ "fgPid": 0, "relatedPids": [], "gameFocused": false });
    }
    let fg = get_foreground_pid();
    let related = process_tree(root);
    let focused = fg > 0 && related.contains(&fg);
    json!({ "fgPid": fg, "relatedPids": related, "gameFocused": focused })
}

/// winInput's `focusProcess`: bring the process's main window to the front.
pub fn focus_process(pid: u32) -> bool {
    #[cfg(windows)]
    {
        pid != 0 && sys::focus_pid(pid)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        false
    }
}

/// Focus the game, then tap a virtual key (Escape opens / closes Minecraft's pause screen).
pub fn focus_and_send_key(pid: u32, vk: u32) -> bool {
    #[cfg(windows)]
    {
        if pid == 0 || vk == 0 || vk >= 256 || !sys::focus_pid(pid) {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
        sys::send_key(vk as u16);
        true
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, vk);
        false
    }
}

pub fn focus_and_send_escape(pid: u32) -> bool {
    focus_and_send_key(pid, 0x1B)
}

/// The process main window's screen rectangle, or null (none, or smaller than 32 px).
pub fn get_main_window_bounds(pid: u32) -> Value {
    #[cfg(windows)]
    {
        if pid == 0 {
            return Value::Null;
        }
        match sys::window_rect(pid) {
            Some((x, y, w, h)) if w >= 32 && h >= 32 => json!({ "x": x, "y": y, "width": w, "height": h }),
            _ => Value::Null,
        }
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        Value::Null
    }
}

// ---------------------------------------------------------------- FPS probe

/// FNV-1a over every `len / 2048`-th byte, as the C# probe hashed its sample.
pub fn hash_bits(bits: &[u8]) -> u64 {
    let mut h: u64 = 14695981039346656037;
    let step = (bits.len() / 2048).max(1);
    let mut i = 0;
    while i < bits.len() {
        h ^= bits[i] as u64;
        h = h.wrapping_mul(1099511628211);
        i += step;
    }
    h
}

/// Frames per second from `changes` hash changes over `seconds`, clamped to 0..=1000.
pub fn fps_from_changes(changes: u32, seconds: f64) -> i64 {
    let fps = crate::js::round(changes as f64 / seconds.max(0.001)) as i64;
    fps.clamp(0, 1000)
}

/// Count frame changes in a 96×54 sample of the game window for `sample_ms`; -1 when the
/// window is missing, minimized, tiny or the sample too short.
#[cfg(windows)]
pub fn sample_fps(pid: u32, sample_ms: u64) -> i64 {
    use windows_sys::Win32::Graphics::Gdi::{BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetBitmapBits, GetDC, ReleaseDC, SRCCOPY, SelectObject};
    let hwnd = sys::find_main_window(pid, true);
    if hwnd.is_null() {
        return -1;
    }
    let Some((cw, ch)) = sys::client_size(hwnd) else { return -1 };
    if cw < 32 || ch < 32 {
        return -1;
    }
    let (sw, sh) = (96, 54);
    let sx = ((cw - sw) / 2).max(0);
    let sy = ((ch - sh) / 3).max(0);
    unsafe {
        let hdc_win = GetDC(hwnd);
        if hdc_win.is_null() {
            return -1;
        }
        let hdc_mem = CreateCompatibleDC(hdc_win);
        let hbmp = CreateCompatibleBitmap(hdc_win, sw, sh);
        let old = SelectObject(hdc_mem, hbmp);
        let mut buf = vec![0u8; (sw * sh * 4) as usize];
        let (mut changes, mut samples) = (0u32, 0u32);
        let mut last: Option<u64> = None;
        let start = std::time::Instant::now();
        while start.elapsed().as_millis() < sample_ms as u128 {
            BitBlt(hdc_mem, 0, 0, sw, sh, hdc_win, sx, sy, SRCCOPY);
            let got = GetBitmapBits(hbmp, buf.len() as i32, buf.as_mut_ptr().cast());
            if got > 0 {
                let h = hash_bits(&buf[..got as usize]);
                if last.is_some_and(|l| l != h) {
                    changes += 1;
                }
                last = Some(h);
                samples += 1;
            }
            // ~120 Hz sample cadence
            std::thread::sleep(std::time::Duration::from_millis(8));
        }
        SelectObject(hdc_mem, old);
        DeleteObject(hbmp);
        DeleteDC(hdc_mem);
        ReleaseDC(hwnd, hdc_win);
        if samples < 4 {
            return -1;
        }
        fps_from_changes(changes, start.elapsed().as_secs_f64())
    }
}

/// The probe's smoothing: the rounded mean of the last three readings; a failed reading
/// (negative) clears them and reports null.
#[derive(Default)]
pub struct FpsSmoother {
    window: Vec<i64>,
}

impl FpsSmoother {
    pub fn push(&mut self, raw: i64) -> Option<i64> {
        if raw < 0 {
            self.window.clear();
            return None;
        }
        self.window.push(raw);
        if self.window.len() > 3 {
            self.window.remove(0);
        }
        let sum: i64 = self.window.iter().sum();
        Some(crate::js::round(sum as f64 / self.window.len() as f64) as i64)
    }
}

/// A running FPS probe: samples the game window every 500 ms on its own thread and reports
/// each smoothed reading (null when the window can't be read). Dropping it stops it.
pub struct FpsProbe {
    pub pid: u32,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl FpsProbe {
    #[cfg(windows)]
    pub fn start(pid: u32, on_fps: impl Fn(Option<i64>) + Send + 'static) -> Self {
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::spawn(move || {
            let mut smooth = FpsSmoother::default();
            while !flag.load(std::sync::atomic::Ordering::SeqCst) {
                let v = sample_fps(pid, 500);
                if flag.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                on_fps(smooth.push(v));
            }
        });
        Self { pid, stop }
    }
}

impl Drop for FpsProbe {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

// ---------------------------------------------------------------- processes and memory (the launch)

/// `os.totalmem()` and `os.freemem()` in bytes.
pub fn memory() -> (f64, f64) {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    unsafe {
        let mut m: MEMORYSTATUSEX = std::mem::zeroed();
        m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut m) == 0 {
            return (0.0, 0.0);
        }
        (m.ullTotalPhys as f64, m.ullAvailPhys as f64)
    }
}

/// `process.kill(pid, 0)` succeeding: the process exists and hasn't exited.
pub fn is_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    if pid == 0 {
        return false;
    }
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let mut code = 0u32;
        let ok = GetExitCodeProcess(h, &mut code) != 0 && code == STILL_ACTIVE as u32;
        CloseHandle(h);
        ok
    }
}

/// Process priority classes, as `os.setPriority` maps its levels on Windows.
#[derive(Clone, Copy)]
pub enum Priority {
    High,
    AboveNormal,
}

/// `os.setPriority(pid, level)`: false when Windows refused.
pub fn set_priority(pid: u32, level: Priority) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{ABOVE_NORMAL_PRIORITY_CLASS, HIGH_PRIORITY_CLASS, OpenProcess, PROCESS_SET_INFORMATION, SetPriorityClass};
    unsafe {
        let h = OpenProcess(PROCESS_SET_INFORMATION, 0, pid);
        if h.is_null() {
            return false;
        }
        let class = match level {
            Priority::High => HIGH_PRIORITY_CLASS,
            Priority::AboveNormal => ABOVE_NORMAL_PRIORITY_CLASS,
        };
        let ok = SetPriorityClass(h, class) != 0;
        CloseHandle(h);
        ok
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoothing() {
        let mut s = FpsSmoother::default();
        assert_eq!(s.push(60), Some(60));
        assert_eq!(s.push(61), Some(61)); // 60.5 rounds up like Math.round
        assert_eq!(s.push(90), Some(70));
        assert_eq!(s.push(30), Some(60));
        assert_eq!(s.push(-1), None);
        assert_eq!(s.push(10), Some(10));
    }

    #[test]
    fn fps_math() {
        assert_eq!(fps_from_changes(30, 0.5), 60);
        assert_eq!(fps_from_changes(5000, 0.5), 1000);
        assert_eq!(fps_from_changes(1, 0.0), 1000);
        assert_eq!(hash_bits(&[]), 14695981039346656037);
    }

    #[test]
    fn own_tree_and_foreground() {
        let me = std::process::id();
        assert!(process_tree(me).contains(&me));
        let q = query_game_focus(0);
        assert_eq!(q["relatedPids"], json!([]));
    }
}
