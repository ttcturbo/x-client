//! Release plumbing: the version from package.json (the number the update feed uses), the asset
//! payload (payload.zip, made by scripts/release.cjs) embedded in the exe, and the exe icon.

fn main() {
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());

    let pkg = manifest.join("../../../package.json");
    println!("cargo:rerun-if-changed={}", pkg.display());
    let version = std::fs::read_to_string(&pkg)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["version"].as_str().map(str::to_string))
        .unwrap_or_else(|| "0.0.0".into());
    println!("cargo:rustc-env=XCLIENT_VERSION={version}");

    let payload = manifest.join("payload.zip");
    println!("cargo:rerun-if-changed={}", payload.display());
    let dest = out.join("payload.zip");
    if payload.is_file() {
        std::fs::copy(&payload, &dest).unwrap();
    } else {
        std::fs::write(&dest, []).unwrap();
    }

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let rc = out.join("xclient.rc");
        // GPUI's own manifest resource is turned off (Cargo.toml) because the linker keeps only one
        // resource file: this one carries the icon and the same DPI / common-controls manifest.
        let path = |p: &str| {
            let f = manifest.join(p).canonicalize().unwrap();
            println!("cargo:rerun-if-changed={}", f.display());
            f.display().to_string().trim_start_matches(r"\\?\").replace('\\', "/")
        };
        let (icon, xml) = (path("../../../resources/icon.ico"), path("xclient.manifest.xml"));
        // Version info: Windows names the app "X Client" from FileDescription in the taskbar,
        // its pin and Task Manager (without it, the bare file name shows).
        let mut n = version.split('.').map(|p| p.parse::<u16>().unwrap_or(0)).chain(std::iter::repeat(0));
        let nums = format!("{},{},{},0", n.next().unwrap(), n.next().unwrap(), n.next().unwrap());
        let info = format!(
            "1 VERSIONINFO\nFILEVERSION {nums}\nPRODUCTVERSION {nums}\nFILEOS 0x40004\nFILETYPE 0x1\n\
             BEGIN\n BLOCK \"StringFileInfo\"\n BEGIN\n  BLOCK \"040904b0\"\n  BEGIN\n\
             \x20  VALUE \"CompanyName\", \"X Client\"\n\
             \x20  VALUE \"FileDescription\", \"X Client\"\n\
             \x20  VALUE \"FileVersion\", \"{version}\"\n\
             \x20  VALUE \"InternalName\", \"X-Client\"\n\
             \x20  VALUE \"OriginalFilename\", \"X-Client.exe\"\n\
             \x20  VALUE \"ProductName\", \"X Client\"\n\
             \x20  VALUE \"ProductVersion\", \"{version}\"\n\
             \x20 END\n END\n BLOCK \"VarFileInfo\"\n BEGIN\n  VALUE \"Translation\", 0x409, 1200\n END\nEND\n"
        );
        std::fs::write(&rc, format!("1 ICON \"{icon}\"\n1 24 \"{xml}\"\n{info}")).unwrap();
        embed_resource::compile(&rc, embed_resource::NONE).manifest_required().unwrap();
    }
}
