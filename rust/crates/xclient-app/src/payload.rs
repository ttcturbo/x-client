//! The assets a packaged exe carries (electron/ assets and overlay pages, ffmpeg): embedded as a
//! zip by scripts/release.cjs and unpacked once per build under %LOCALAPPDATA%\xclient-rs.
//! A dev build has an empty payload and finds the checkout's files instead.

static PAYLOAD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/payload.zip"));

pub fn is_packaged() -> bool {
    !PAYLOAD.is_empty()
}

/// Unpack (if needed) and point the app at the files: XCLIENT_ELECTRON_DIR and the ffmpeg path.
pub fn install() {
    if !is_packaged() {
        return;
    }
    let Some(local) = std::env::var_os("LOCALAPPDATA") else { return };
    let tag = format!("{}-{}", env!("XCLIENT_VERSION"), PAYLOAD.len());
    let dir = std::path::PathBuf::from(local).join("xclient-rs").join(format!("payload-{tag}"));
    let done = dir.join(".done");
    if !done.exists() {
        let _ = std::fs::remove_dir_all(&dir);
        if unpack(&dir).is_err() {
            crate::applog::warn("could not unpack the bundled assets");
            return;
        }
        let _ = std::fs::write(&done, b"ok");
        // Older unpacked copies are no longer needed.
        if let Some(parent) = dir.parent()
            && let Ok(rd) = std::fs::read_dir(parent)
        {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.starts_with("payload-") && e.path() != dir {
                    let _ = std::fs::remove_dir_all(e.path());
                }
            }
        }
    }
    // SAFETY: called once at startup before any other thread reads the environment.
    unsafe {
        std::env::set_var("XCLIENT_ELECTRON_DIR", dir.join("electron"));
        std::env::set_var("XCLIENT_FFMPEG", dir.join("ffmpeg.exe"));
    }
}

fn unpack(dir: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(PAYLOAD))?;
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let Some(rel) = f.enclosed_name() else { continue };
        let out = dir.join(rel);
        if f.is_dir() {
            std::fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p)?;
        }
        std::io::copy(&mut f, &mut std::fs::File::create(&out)?)?;
    }
    Ok(())
}
