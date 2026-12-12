//! The taskbar: what Windows pins, and what clicking the pin does.
//!
//! X Client names itself to the shell (an app ID, plus a relaunch command, name and icon on its
//! window), so "Pin to taskbar" pins X Client itself, labelled "X Client", and the pinned icon and
//! the open window share one taskbar button. Clicking the pin while X Client is already open
//! brings that window forward instead of starting a second copy.
//!
//! Plain FFI to user32 / shell32 / kernel32, so no extra Windows crate features are needed.

#![cfg_attr(not(windows), allow(dead_code))]

/// The shell app ID. Shortcuts X Client makes carry the same one, so they group with the window.
pub const APP_ID: &str = "XClient.Launcher";

#[cfg(windows)]
mod ffi {
    use std::ffi::c_void;

    pub type Hwnd = *mut c_void;

    #[repr(C)]
    pub struct Guid(pub u32, pub u16, pub u16, pub [u8; 8]);

    #[repr(C)]
    pub struct PropertyKey {
        pub fmtid: Guid,
        pub pid: u32,
    }

    /// PROPVARIANT holding a wide string (VT_LPWSTR) or a bool (VT_BOOL).
    #[repr(C)]
    pub struct PropVariant {
        pub vt: u16,
        pub r: [u16; 3],
        pub data: usize,
        pub pad: usize,
    }

    #[repr(C)]
    pub struct PropertyStoreVtbl {
        pub query_interface: usize,
        pub add_ref: usize,
        pub release: unsafe extern "system" fn(*mut c_void) -> u32,
        pub get_count: usize,
        pub get_at: usize,
        pub get_value: usize,
        pub set_value: unsafe extern "system" fn(*mut c_void, *const PropertyKey, *const PropVariant) -> i32,
        pub commit: unsafe extern "system" fn(*mut c_void) -> i32,
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        pub fn SetCurrentProcessExplicitAppUserModelID(id: *const u16) -> i32;
        pub fn SHGetPropertyStoreForWindow(hwnd: Hwnd, riid: *const Guid, out: *mut *mut c_void) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn EnumWindows(f: unsafe extern "system" fn(Hwnd, isize) -> i32, l: isize) -> i32;
        pub fn EnumThreadWindows(thread: u32, f: unsafe extern "system" fn(Hwnd, isize) -> i32, l: isize) -> i32;
        pub fn GetWindowThreadProcessId(h: Hwnd, pid: *mut u32) -> u32;
        pub fn IsWindowVisible(h: Hwnd) -> i32;
        pub fn IsIconic(h: Hwnd) -> i32;
        pub fn ShowWindow(h: Hwnd, cmd: i32) -> i32;
        pub fn SetForegroundWindow(h: Hwnd) -> i32;
        pub fn GetWindowLongW(h: Hwnd, index: i32) -> i32;
        pub fn GetWindowTextW(h: Hwnd, buf: *mut u16, len: i32) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn CreateMutexW(attrs: *const c_void, owner: i32, name: *const u16) -> *mut c_void;
        pub fn GetLastError() -> u32;
        pub fn GetCurrentThreadId() -> u32;
        pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        pub fn QueryFullProcessImageNameW(p: *mut c_void, flags: u32, buf: *mut u16, len: *mut u32) -> i32;
        pub fn CloseHandle(h: *mut c_void) -> i32;
    }

    pub const IID_IPROPERTYSTORE: Guid = Guid(0x886d8eeb, 0x8cf2, 0x4446, [0x8d, 0x02, 0xcd, 0xba, 0x1d, 0xbd, 0xcf, 0x99]);
    pub const fn appid_key(pid: u32) -> PropertyKey {
        PropertyKey { fmtid: Guid(0x9f4c2855, 0x9f79, 0x4b39, [0xa8, 0xd0, 0xe1, 0xd4, 0x2d, 0xe1, 0xd5, 0xf3]), pid }
    }
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn exe() -> String {
    std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()
}

/// Call first thing in a normal start (no command-line switches). Takes the app ID, and if this
/// exe is already open, brings its window forward and returns false: the caller should quit.
pub fn claim() -> bool {
    #[cfg(windows)]
    unsafe {
        ffi::SetCurrentProcessExplicitAppUserModelID(wide(APP_ID).as_ptr());
        // One copy per exe file, so a test build can still run next to the installed one.
        let path = exe().to_lowercase();
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in path.bytes() {
            h = (h ^ b as u64).wrapping_mul(0x0100_0000_01b3);
        }
        let name = wide(&format!("Local\\XClient-{h:016x}"));
        // Kept for the life of the process: Windows frees it when X Client exits.
        let m = ffi::CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        const ERROR_ALREADY_EXISTS: u32 = 183;
        if !m.is_null() && ffi::GetLastError() == ERROR_ALREADY_EXISTS {
            // The other copy may still be opening its window: give it a few seconds.
            for _ in 0..20 {
                if focus_other(&path) {
                    return false;
                }
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            // No window after all (it is closing, or stuck): start normally.
            eprintln!("taskbar: another copy holds the lock but has no window to bring forward");
        }
    }
    true
}

/// Bring forward the X Client window of another process running `path` (lower case).
#[cfg(windows)]
unsafe fn focus_other(path: &str) -> bool {
    struct Find<'a> {
        path: &'a str,
        me: u32,
        hit: ffi::Hwnd,
    }
    unsafe extern "system" fn each(h: ffi::Hwnd, l: isize) -> i32 {
        unsafe {
            let f = &mut *(l as *mut Find);
            let mut pid = 0u32;
            ffi::GetWindowThreadProcessId(h, &mut pid);
            if pid == f.me || ffi::IsWindowVisible(h) == 0 && ffi::IsIconic(h) == 0 {
                return 1;
            }
            const WS_EX_TOOLWINDOW: i32 = 0x80;
            if ffi::GetWindowLongW(h, -20) & WS_EX_TOOLWINDOW != 0 {
                return 1;
            }
            let mut t = [0u16; 64];
            let n = ffi::GetWindowTextW(h, t.as_mut_ptr(), t.len() as i32);
            if String::from_utf16_lossy(&t[..n.max(0) as usize]) != "X Client" {
                return 1;
            }
            const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
            let p = ffi::OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if p.is_null() {
                return 1;
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = ffi::QueryFullProcessImageNameW(p, 0, buf.as_mut_ptr(), &mut len) != 0;
            ffi::CloseHandle(p);
            // The lock already says it is this exe; match on the file name, since one file can
            // report two spellings of its path (8.3 names, app-container redirection).
            let name = |p: &str| p.rsplit(['\\', '/']).next().unwrap_or("").to_string();
            if ok && name(&String::from_utf16_lossy(&buf[..len as usize]).to_lowercase()) == name(f.path) {
                f.hit = h;
                return 0;
            }
            1
        }
    }
    let mut f = Find { path, me: std::process::id(), hit: std::ptr::null_mut() };
    unsafe {
        ffi::EnumWindows(each, &mut f as *mut Find as isize);
        if f.hit.is_null() {
            return false;
        }
        const SW_RESTORE: i32 = 9;
        const SW_SHOW: i32 = 5;
        ffi::ShowWindow(f.hit, if ffi::IsIconic(f.hit) != 0 { SW_RESTORE } else { SW_SHOW });
        ffi::SetForegroundWindow(f.hit);
    }
    true
}

/// Label this thread's app windows for the shell: the app ID, and how to start X Client again
/// from a pin (this exe, its name, its icon). Call once the main window exists.
pub fn label_windows() {
    #[cfg(windows)]
    unsafe {
        unsafe extern "system" fn each(h: ffi::Hwnd, l: isize) -> i32 {
            unsafe {
                const WS_EX_APPWINDOW: i32 = 0x40000;
                if ffi::GetWindowLongW(h, -20) & WS_EX_APPWINDOW != 0 {
                    label(h);
                    *(l as *mut u32) += 1;
                }
            }
            1
        }
        let mut n = 0u32;
        ffi::EnumThreadWindows(ffi::GetCurrentThreadId(), each, &mut n as *mut u32 as isize);
        crate::applog::info(&format!("taskbar: labelled {n} window(s) as {APP_ID}"));
    }
}

#[cfg(windows)]
unsafe fn label(h: ffi::Hwnd) {
    let exe = exe();
    let mut store: *mut std::ffi::c_void = std::ptr::null_mut();
    unsafe {
        if ffi::SHGetPropertyStoreForWindow(h, &ffi::IID_IPROPERTYSTORE, &mut store) != 0 || store.is_null() {
            crate::applog::warn("taskbar: no property store for the window");
            return;
        }
        let vt = &**(store as *mut *const ffi::PropertyStoreVtbl);
        const VT_LPWSTR: u16 = 31;
        // Relaunch details first: Windows reads them when the app ID is set.
        let props = [(2u32, format!("\"{exe}\"")), (4, "X Client".to_string()), (3, format!("{exe},0")), (5, APP_ID.to_string())];
        for (pid, value) in props {
            let w = wide(&value);
            let v = ffi::PropVariant { vt: VT_LPWSTR, r: [0; 3], data: w.as_ptr() as usize, pad: 0 };
            let hr = (vt.set_value)(store, &ffi::appid_key(pid), &v);
            if hr < 0 {
                crate::applog::warn(&format!("taskbar: setting property {pid} failed ({hr:#x})"));
            }
        }
        (vt.commit)(store);
        (vt.release)(store);
    }
}
