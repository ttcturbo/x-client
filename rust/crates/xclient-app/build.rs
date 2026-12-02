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
        let icon = manifest.join("../../icon.ico").canonicalize().unwrap_or_default();
        std::fs::write(&rc, format!("1 ICON \"{}\"\n", icon.display().to_string().trim_start_matches(r"\\?\").replace('\\', "/"))).unwrap();
        let _ = embed_resource::compile(&rc, embed_resource::NONE);
    }
}
